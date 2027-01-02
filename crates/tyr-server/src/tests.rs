//! The server's tests: its routes and checks, live updates, writes, results and pins.

use super::*;
use std::io::{Read, Write};
use std::path::Path;
use tyr_core::api::shared::Round;
use tyr_core::api::wire::Event;

mod anew;
mod entries;
mod family;
mod forms;
mod gone;
mod report;
mod results;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// A copy of examples/brake and its library, without version control; the opened
/// project's root (canonical, as tests elsewhere use it).
fn example() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let ex = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["brake", "brake-customer-reqs"] {
        copy_dir(&ex.join(name), &d.path().join(name));
        let m = d.path().join(name).join("tyr-model.yaml");
        if let Ok(text) = std::fs::read_to_string(&m) {
            let kept: String = text
                .lines()
                .filter(|l| !l.starts_with("vcs:"))
                .map(|l| format!("{l}\n"))
                .collect();
            std::fs::write(&m, kept).unwrap();
        }
    }
    let root = d.path().join("brake").canonicalize().unwrap();
    (d, root)
}

struct Answer {
    status: u16,
    head: String,
    body: String,
    /// The body as sent, for one that is not text.
    bytes: Vec<u8>,
}

/// One HTTP/1.1 request with the given headers, by hand (no client library here).
fn http(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    let end = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(out.len());
    let head = String::from_utf8_lossy(&out[..end]).into_owned();
    let bytes = out.get(end + 4..).unwrap_or_default().to_vec();
    let status = head[9..12].parse().unwrap();
    Answer {
        status,
        head,
        body: String::from_utf8_lossy(&bytes).into_owned(),
        bytes,
    }
}

async fn serve(root: &Path) -> (u16, String, Arc<LocalSession>, Arc<Hub>) {
    let server = Server::bind(Options::new(root.to_path_buf()), None)
        .await
        .unwrap();
    let port = server.addr.port();
    let (auth, hub) = (server.auth.clone(), server.hub.clone());
    let token = auth.token.clone();
    tokio::spawn(server.run());
    (port, token, auth, hub)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.unwrap()
}

/// <tyr-item id="9a0f3c52-6a2e-4d0e-b5b1-7c4e3a2d8f01" type="unittest">
/// The server refuses a foreign `Host`, an API request without a session or token, a
/// browser write from another origin or without a JSON body, the live connection for a page of
/// another origin, and a login code used twice
/// (a browser already logged in goes on to the page, never to another server's); a code gives an HttpOnly, SameSite=Strict cookie, with which the page's own requests
/// run, and a bearer token works without a cookie.
/// <tyr-link type="verifies" target="aefe026c-e036-40fa-a917-3f0f3938b36f"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn local_security() {
    let (_d, root) = example();
    let (port, token, auth, _) = serve(&root).await;
    let ops = "/api/v1/projects/_/ops/info";
    let json = ("Content-Type", "application/json");
    let r = blocking(move || {
        http(
            port,
            "GET",
            "/api/v1/hello",
            &[("Host", "evil.example:80")],
            "",
        )
    })
    .await;
    assert_eq!(r.status, 421);
    let r = blocking(move || http(port, "GET", "/api/v1/hello", &[], "")).await;
    assert_eq!(r.status, 401, "{}", r.body);

    let code = auth.new_code();
    let path = format!("/auth?code={code}&next=/p/x");
    let p2 = path.clone();
    let r = blocking(move || http(port, "GET", &p2, &[], "")).await;
    assert_eq!(r.status, 303, "{}", r.head);
    assert!(r.head.contains("location: /p/x"), "{}", r.head);
    let cookie_line = r
        .head
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("set-cookie:"))
        .unwrap()
        .to_string();
    assert!(cookie_line.contains("HttpOnly") && cookie_line.contains("SameSite=Strict"));
    let cookie = cookie_line[12..]
        .split(';')
        .next()
        .unwrap()
        .trim()
        .to_string();
    let p2 = path.clone();
    let r = blocking(move || http(port, "GET", &p2, &[], "")).await;
    assert_eq!(r.status, 401, "a code works once");
    // Used again in a browser already logged in: on to the page, no new cookie.
    let c = cookie.clone();
    let r = blocking(move || http(port, "GET", &path, &[("Cookie", &c)], "")).await;
    assert_eq!(r.status, 303, "{}", r.head);
    assert!(r.head.contains("location: /p/x"), "{}", r.head);
    assert!(
        !r.head.to_ascii_lowercase().contains("set-cookie"),
        "{}",
        r.head
    );

    // Only a page of this server follows a login: a browser reads `\\` as `/` and drops a tab.
    for next in [
        "//evil.example/",
        "/%5Cevil.example/",
        "/%09/evil.example/",
        "evil",
    ] {
        let path = format!("/auth?code={}&next={next}", auth.new_code());
        let r = blocking(move || http(port, "GET", &path, &[], "")).await;
        assert_eq!(r.status, 303, "{next}: {}", r.head);
        assert!(r.head.contains("location: /\r\n"), "{next}: {}", r.head);
    }

    let origin = format!("http://127.0.0.1:{port}");
    let (c, o) = (cookie.clone(), origin.clone());
    let r = blocking(move || {
        http(
            port,
            "POST",
            ops,
            &[("Cookie", &c), ("Origin", &o), json],
            "{}",
        )
    })
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.body.contains("\"revision\":"), "{}", r.body);
    let c = cookie.clone();
    let r = blocking(move || {
        http(
            port,
            "POST",
            ops,
            &[("Cookie", &c), ("Origin", "http://evil.example"), json],
            "{}",
        )
    })
    .await;
    assert_eq!(r.status, 403);
    let c = cookie.clone();
    let r = blocking(move || http(port, "POST", ops, &[("Cookie", &c), json], "{}")).await;
    assert_eq!(r.status, 403, "no Origin and no Sec-Fetch-Site");
    // The live connection tells of every change: no page of another site opens it. Without
    // `Connection: Upgrade` the page's own gets past the guard, and no further.
    for (from, status) in [("http://evil.example", 403), (origin.as_str(), 400)] {
        let (c, o) = (cookie.clone(), from.to_string());
        let r = blocking(move || {
            let headers = [("Cookie", &*c), ("Origin", &*o), ("Upgrade", "websocket")];
            http(port, "GET", "/api/v1/events", &headers, "")
        })
        .await;
        assert_eq!(r.status, status, "{from}: {}", r.body);
    }
    let (c, o) = (cookie.clone(), origin.clone());
    let r = blocking(move || {
        http(
            port,
            "POST",
            ops,
            &[
                ("Cookie", &c),
                ("Origin", &o),
                ("Content-Type", "text/plain"),
            ],
            "{}",
        )
    })
    .await;
    assert_eq!(r.status, 415);
    let bearer = format!("Bearer {token}");
    let r =
        blocking(move || http(port, "POST", ops, &[("Authorization", &bearer), json], "{}")).await;
    assert_eq!(r.status, 200, "{}", r.body);
}

/// <tyr-item id="4d2b7e61-0c8f-4a53-9e27-3f5a1c6b9d02" type="unittest">
/// Operations run through the API with their JSON arguments: a read answers at the current
/// revision, an error carries its kind and HTTP status (not found 404, read-only 403,
/// conflict 409), and a write raises the revision.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn operations_over_http() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let first = hub.home().revision();
    let bearer = format!("Bearer {token}");
    let post = move |path: &'static str, body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                path,
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let r = post("/api/v1/projects/_/ops/show", r#"{"item":"SW-BRK-1"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let hash = v["result"]["hash"].as_str().unwrap().to_string();
    assert_eq!(v["revision"], first);
    let r = post("/api/v1/projects/_/ops/show", r#"{"item":"NOPE-1"}"#).await;
    assert_eq!(r.status, 404);
    assert!(r.body.contains("\"kind\":\"not-found\""), "{}", r.body);
    let r = post("/api/v1/projects/_/ops/nonsense", "{}").await;
    assert_eq!(r.status, 404);
    let r = post(
        "/api/v1/projects/_/ops/set",
        r#"{"item":"SW-BRK-1","title":"Brake fast","expected":"0000000000000000"}"#,
    )
    .await;
    assert_eq!(r.status, 409, "{}", r.body);
    let body: &'static str = Box::leak(
        format!(r#"{{"item":"SW-BRK-1","title":"Brake fast","expected":"{hash}"}}"#)
            .into_boxed_str(),
    );
    let r = post("/api/v1/projects/_/ops/set", body).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["revision"], first + 1);
    // An external, which these options serve read-only.
    let r = post(
        "/api/v1/projects/tyr%2Fbrake-customer-reqs/ops/set",
        r#"{"item":"CUS-BRK-2","title":"Brake fast"}"#,
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    assert!(r.body.contains("\"kind\":\"read-only\""), "{}", r.body);
}

/// <tyr-item id="b16f3c70-28da-4b1e-9d5f-c04a7e92b8d1" type="unittest">
/// The web UI looks at a chapter's move with `edit_doc`'s arguments, as the outline gives
/// them for a place: in words the level and the links it would lose, and the hash, nothing
/// written. It is told which of the links a move broke are not mended yet. A heading that is not there and a file that leads out of the project are refused
/// with the operations' kinds.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_look_at_a_chapters_move() {
    use tyr_core::api::place::ChapterAt;
    use tyr_core::api::wire::ChapterSays;
    let (_d, root) = example();
    let lamp = "requirements/software/lamp.md";
    let text = "# Lamp\n\nSee [x](#rear), [y](#gone).\n\n## Rear\n\nIts text.\n\n## Front\n";
    std::fs::write(root.join(lamp), text).unwrap();
    #[cfg(unix)]
    let _out = {
        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join("o.md"), "# Secret\n").unwrap();
        std::os::unix::fs::symlink(out.path().join("o.md"), root.join("out.md")).unwrap();
        out
    };
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |op: &'static str, body: String| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body,
            )
        })
    };
    let ask = |body: String| post("chapter", body);
    let model = tyr_core::model::Model::load(&root.join("tyr-model.yaml")).unwrap();
    let o = tyr_core::edit::places::outline(&model, &root.join(lamp)).unwrap();
    let args = o
        .chapter_args(5, &o, &ChapterAt::Under { line: 9 })
        .unwrap();
    let r = ask(serde_json::to_string(&args).unwrap()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["revision"], hub.home().revision());
    let l: ChapterSays = serde_json::from_value(v["result"].clone()).unwrap();
    assert_eq!(l.says, ["its heading goes from level 2 to 3"]);
    assert!(l.links.is_empty() && l.expected.is_some() && !l.unchanged);
    let r = ask(format!(r#"{{"file":"{lamp}","move":"Rear","to":"b.md"}}"#)).await;
    assert!(
        r.body.contains("the link #rear would lead nowhere"),
        "{}",
        r.body
    );
    assert_eq!(std::fs::read_to_string(root.join(lamp)).unwrap(), text);
    assert!(!root.join("b.md").exists());
    // `#rear` leads to its heading; one that leads nowhere is still to change.
    for (link, left) in [("#rear", 0), ("#gone", 1)] {
        let l = format!(r#"{{"links":[{{"file":"{lamp}","line":3,"link":"{link}"}}]}}"#);
        let r = post("still_lost", l).await;
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["result"]["links"].as_array().unwrap().len(), left, "{v}");
    }
    let r = post("still_lost", "3".into()).await;
    assert_eq!(r.status, 400, "{}", r.body);
    for (body, status) in [
        (
            format!(r#"{{"file":"{lamp}","move":"Nowhere","under":"Front"}}"#),
            404,
        ),
        (
            r#"{"file":"out.md","move":"Secret","to":"b.md"}"#.to_string(),
            422,
        ),
        (r#"{"file":"a.md"}"#.to_string(), 400),
    ] {
        #[cfg(not(unix))]
        if body.contains("out.md") {
            continue;
        }
        let r = ask(body).await;
        assert_eq!(r.status, status, "{}", r.body);
    }
}

/// <tyr-item id="a8cf1d10-ebff-4027-a76d-d84f573d6e5e" type="unittest">
/// The web UI asks where an entry of the model, or what an error says, stands in the text it
/// sends, also while the model on disk does not load; the lines are those of that text, and
/// nothing is written. Arguments of another shape are refused.
/// <tyr-link type="verifies" target="c76a0155-1b82-404f-afb6-ec2ebfb01eea"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn lines_of_the_models_text() {
    let (_d, root) = example();
    let (port, token, _, _hub) = serve(&root).await;
    std::fs::write(root.join("tyr-model.yaml"), "items: [\n").unwrap();
    let bearer = format!("Bearer {token}");
    let ask = move |body: serde_json::Value| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                "/api/v1/projects/_/ops/model_lines",
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            )
        })
    };
    let text = "items:\r\n  - name: a\r\nlinks:\r\n  - {name: a, from: a, to: b}\r\n";
    let r = ask(serde_json::json!({
        "text": text, "message": "2 problems:\n- links 'a': unknown item type 'b'",
        "entry": {"section": "items", "name": "a"}
    }))
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(
        v["result"],
        serde_json::json!({"said": [[], [4]], "entry": 2})
    );
    let r = ask(serde_json::json!({"text": text, "line": 3})).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert_eq!(
        std::fs::read_to_string(root.join("tyr-model.yaml")).unwrap(),
        "items: [\n"
    );
}

/// <tyr-item id="95573db6-11d2-4c09-8f12-98a344b6dd02" type="unittest">
/// The web UI reads the places of a document as an operation: its headings with their
/// lines and what stands under each, from which the browser offers the core's words and
/// `create`'s arguments. A file that is not there and arguments without one are refused
/// with the operations' kinds, a link out of the project too; a source file gives its code
/// in place of headings, and with a new item's type where that starts; the files such an item
/// may go in are read as well, those without items last; and neither is in a registry.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_documents_places_are_read() {
    use tyr_core::api::place::{At, Outline};
    let (_d, root) = example();
    std::fs::write(
        root.join("requirements/software/lamp.md"),
        "# Lamp\n\n## Rear\n\nIts text.\n\n## Front\n",
    )
    .unwrap();
    #[cfg(unix)]
    let _out = {
        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join("o.md"), "# Secret\n").unwrap();
        std::os::unix::fs::symlink(out.path().join("o.md"), root.join("out.md")).unwrap();
        out
    };
    std::fs::write(
        root.join("src/lamp.py"),
        "def lamp():\n    pass\n\n\ndef test_lamp():\n    lamp()\n",
    )
    .unwrap();
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str, body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let places = |body: &'static str| ask("places", body);
    let r = places(r#"{"file":"requirements/software/lamp.md"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["revision"], hub.home().revision());
    let o: Outline = serde_json::from_value(v["result"].clone()).unwrap();
    let said: Vec<String> = o.places().into_iter().map(|(_, p)| p.text).collect();
    assert_eq!(
        said,
        [
            "under Lamp",
            "under Rear, after its text",
            "first under Rear, above its text",
            "under Front"
        ]
    );
    let args = o.args(&At::Under {
        line: 7,
        first: false,
    });
    assert_eq!(args.unwrap().under.as_deref(), Some("Front"));
    let r = places(r#"{"file":"requirements/none.md"}"#).await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = places(r#"{"file":"src/none.cpp"}"#).await;
    assert_eq!(r.status, 404, "{}", r.body);
    // A source file has code in place of headings.
    let r = places(r#"{"file":"src/lamp.py"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let o: Outline = serde_json::from_value(v["result"].clone()).unwrap();
    let said: Vec<String> = o.places_down().into_iter().map(|(_, p)| p.text).collect();
    assert_eq!(said, ["above def test_lamp", "at the end of lamp.py"]);
    assert_eq!(o.args(&At::Line(5)).unwrap().line, Some(5));
    // For a new item: where it starts; and the files one may go in, that one with them.
    assert_eq!(o.start, None);
    let r = places(r#"{"file":"src/lamp.py","new":{"type":"test"}}"#).await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let o: Outline = serde_json::from_value(v["result"].clone()).unwrap();
    assert_eq!(o.start, Some(At::Line(5)), "{}", r.body);
    let r = ask("files", r#"{"type":"test","down":"SYS-BRK-1"}"#).await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let files: Vec<String> = serde_json::from_value(v["result"].clone()).unwrap();
    let held = files.iter().position(|f| f == "tests/test_light.py");
    let empty = files.iter().position(|f| f == "src/lamp.py");
    assert!(held < empty && held.is_some(), "{files:?}");
    let r = ask("files", r#"{"type":"test","down":"NONE-1"}"#).await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = places("{}").await;
    assert_eq!(r.status, 400, "{}", r.body);
    // Nothing of a file outside the project, though a link in it leads there.
    #[cfg(unix)]
    {
        let r = places(r#"{"file":"out.md"}"#).await;
        assert_ne!(r.status, 200, "{}", r.body);
        assert!(!r.body.contains("Secret"), "{}", r.body);
        assert!(
            r.body.contains("is a link to a file outside the project"),
            "{}",
            r.body
        );
    }
    assert!(tyr_core::api::ops::find("places").is_err());
    assert!(tyr_core::api::ops::find("files").is_err());
}

/// <tyr-item id="6b59f5a2-05dc-464e-8a60-38eb877ad00b" type="unittest">
/// The web UI reads what a new item downstream of one may be as an operation: the types with
/// their links, first the one whose required link the item lacks, each with its likeliest
/// file. An item that is not there and arguments without one are refused with the
/// operations' kinds. It is in no registry.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_likely_items_downstream_are_read() {
    use tyr_core::api::wire::Way;
    let (_d, root) = example();
    // Nothing verifies SYS-BRK-2 now; a software requirement refines it.
    let rust = root.join("src/lib.rs");
    let text = std::fs::read_to_string(&rust).unwrap();
    let left: Vec<&str> = (text.lines())
        .filter(|l| !l.contains("90d90628-8b5a-426d-8caf-9f707e50f4ff"))
        .collect();
    std::fs::write(&rust, left.join("\n")).unwrap();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                "/api/v1/projects/_/ops/downstream",
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let r = ask(r#"{"item":"SYS-BRK-2"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let ways: Vec<Way> = serde_json::from_value(v["result"].clone()).unwrap();
    let said: Vec<(&str, &str, Option<&str>)> = (ways.iter())
        .map(|w| (w.item_type.as_str(), w.link.as_str(), w.file.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            ("test", "verifies", Some("tests/test_latency.cpp")),
            (
                "sw_req",
                "refines",
                Some("requirements/software/brake-sw.md")
            )
        ]
    );
    let r = ask(r#"{"item":"SYS-BRK-99"}"#).await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = ask("{}").await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("downstream").is_err());
}

/// <tyr-item id="ef99ad8b-64f2-446b-adbc-f2736e30186a" type="unittest">
/// The web UI's Review reads the groups of the links to review, and what they can be narrowed
/// to, from the server: a query leaves the links of the items it finds, one with a mistake is
/// refused, as are arguments it does not know. Neither is in the registry.
/// <tyr-link type="verifies" target="341fe634-bb24-4a69-a1a4-34a2e44e5d09"></tyr-link>
/// <tyr-link type="verifies" target="40b61202-92bd-4e24-a37c-7c5177bd5f03"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn groups_and_what_narrows_them_are_read() {
    let (_d, root) = example();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str, body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let read = |r: &str| serde_json::from_str::<serde_json::Value>(r).unwrap()["result"].clone();
    let r = ask("groups", "{}").await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(
        read(&r.body),
        serde_json::json!({"groups": [], "alone": []})
    );
    let r = ask("narrow", "{}").await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(read(&r.body)["links"].is_null(), "{}", r.body);
    let r = ask("narrow", r#"{"query":"type == 'note'"}"#).await;
    assert_eq!(read(&r.body)["links"], serde_json::json!([]), "{}", r.body);
    for (op, body) in [
        ("narrow", r#"{"query":"type =="}"#),
        ("groups", r#"{"query":"type =="}"#),
        ("groups", r#"{"group":"g"}"#),
    ] {
        let r = ask(op, body).await;
        assert!(r.body.contains("invalid-input"), "{op} {body}: {}", r.body);
    }
    assert!(
        tyr_core::api::ops::operations()
            .iter()
            .all(|o| !["groups", "narrow"].contains(&o.name))
    );
}

/// <tyr-item id="021f9fbe-98a1-49dc-8e43-4a2b2a40b109" type="unittest">
/// The web UI reads what Review shows of a link beside its change as an operation, of one state
/// of the project: the target's hash, which `review` then takes as `expected`, its text and its
/// fields without its key, one that is no part of a review saying so, the other links to it with
/// their states, and the code below the test's comment. It is in no registry; a target that is
/// not there and arguments it does not know are refused.
/// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_link_is_read_as_it_is_judged() {
    use tyr_core::api::review::card::Judged;
    let (_d, root) = example();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str, body: String| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body,
            )
        })
    };
    let link = r#"{"item":"1cb97a70","link":"verifies","target":"SW-BRK-1"}"#;
    let r = ask("judged", link.to_string()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let j: Judged = serde_json::from_value(v["result"].clone()).unwrap();
    assert_eq!(
        (j.item_type.as_str(), j.title.as_str()),
        ("sw_req", "Pedal to actuator latency")
    );
    assert!(j.text.contains("10 ms"), "{}", j.text);
    let fields: Vec<(&str, bool)> = (j.fields.iter())
        .map(|f| (f.name.as_str(), f.counts))
        .collect();
    assert!(!fields.iter().any(|(n, _)| *n == "key"), "{fields:?}");
    assert!(fields.contains(&("status", false)), "{fields:?}");
    let others: Vec<_> = (j.beside.others.iter())
        .map(|(_, o)| (o.link_type.as_str(), o.title.as_str(), o.state.as_str()))
        .collect();
    assert_eq!(others, [("relates", "Sensor filtering", "")]);
    let up = r#"{"item":"SW-BRK-1","link":"refines","target":"SYS-BRK-1"}"#;
    let r = ask("judged", up.to_string()).await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let up: Judged = serde_json::from_value(v["result"].clone()).unwrap();
    let test = &up
        .beside
        .others
        .iter()
        .find(|(_, o)| o.link_type == "verifies")
        .unwrap()
        .1;
    assert_eq!(test.state, "reviewed");
    assert!(up.beside.code.is_none());
    let code = j.beside.code.as_ref().unwrap();
    assert!(code.lines[0].contains("test_pedal_latency"), "{code:?}");
    let mark = format!(
        r#"{{"items":["1cb97a70"],"to":"SW-BRK-1","link":"verifies","expected":"{}"}}"#,
        j.hash
    );
    let r = ask("review", mark).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let gone = r#"{"item":"1cb97a70","link":"verifies","target":"SW-BRK-99"}"#;
    let r = ask("judged", gone.to_string()).await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = ask("judged", r#"{"item":"1cb97a70"}"#.to_string()).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("judged").is_err());
}

/// <tyr-item id="88a02264-0ede-412b-acbf-d806b398dd93" type="unittest">
/// The web UI asks when the links of an item, or of the project, were reviewed: each with what
/// is known of the commit and no author. It is in no registry; an item that is not there and
/// arguments it does not know are refused.
/// <tyr-link type="verifies" target="f512d460-0fd0-446e-a338-31acd8d7ab81"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn reviewed_links_are_read_when_asked() {
    let (_d, root) = example();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |body: &'static str| {
        let b = bearer.clone();
        let path = "/api/v1/projects/_/ops/reviewed";
        let headers = move || {
            [
                ("Authorization", b.clone()),
                ("Content-Type", "application/json".into()),
            ]
        };
        blocking(move || {
            let h = headers();
            let h: Vec<(&str, &str)> = h.iter().map(|(n, v)| (*n, v.as_str())).collect();
            http(port, "POST", path, &h, body)
        })
    };
    let r = ask(r#"{"item":"SW-BRK-1"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let links = v["result"]["links"].as_array().unwrap();
    assert!(!links.is_empty());
    for l in links {
        assert!(
            l["item"]["key"] == "SW-BRK-1" || l["target"]["key"] == "SW-BRK-1",
            "{l}"
        );
        assert_eq!(l["when"], "when is not known: no version control");
        assert!(l["author"].is_null());
    }
    let r = ask("{}").await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert!(v["result"]["links"].as_array().unwrap().len() > links.len());
    assert_eq!(ask(r#"{"item":"SW-BRK-99"}"#).await.status, 404);
    assert_eq!(ask(r#"{"of":"SW-BRK-1"}"#).await.status, 400);
    assert!(tyr_core::api::ops::find("reviewed").is_err());
}

/// <tyr-item id="0a87c86c-19cf-4c5b-94ea-65d23ded0976" type="unittest">
/// The web UI asks what a delete would do before it asks the user: what goes of a test, the
/// function that stays, the target that loses its last test and the item's hash. An item that
/// others link to is refused there already, and an argument it does not know. It is no operation
/// of the registry.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn what_a_delete_would_do_is_asked_first() {
    let (_d, root) = example();
    std::fs::write(
        root.join("requirements/software/new.md"),
        concat!(
            "<tyr-item id=\"54f2a735-0000-4000-8000-000000000001\" type=\"sw_req\" ",
            "key=\"SW-BRK-9\" asil=\"B\" status=\"draft\" latency_ms=\"9\">\n\nIt turns.\n\n",
            "<tyr-link type=\"refines\" target=\"SYS-BRK-1\"/>\n</tyr-item>\n",
        ),
    )
    .unwrap();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                "/api/v1/projects/_/ops/deleting",
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let r = ask(r#"{"item":"a40ea637"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let says: Vec<&str> = (v["result"]["says"].as_array().unwrap().iter())
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    let all = [
        "Its comment goes from src/lib.rs:10-13.",
        "fn light_on_while_braking stays, without a test item.",
        "No other item verifies SYS-BRK-2.",
    ];
    assert_eq!(says, all);
    assert!(v["result"]["hash"].as_str().is_some_and(|h| !h.is_empty()));
    // Back into text: what goes but its key, and nothing while it is as it was made.
    let r = ask(r#"{"item":"SW-BRK-9","keep_text":true}"#).await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    let goes = "Asil, Status and Latency ms go, and 1 link.";
    assert_eq!(v["result"]["says"][0]["text"], goes, "{v}");
    let hash = v["result"]["hash"].as_str().unwrap();
    let made = format!(r#"{{"item":"SW-BRK-9","keep_text":true,"made":"{hash}"}}"#);
    let r = ask(made.leak()).await;
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["result"]["says"], serde_json::json!([]), "{v}");
    assert_eq!(v["result"]["hash"], hash);
    let r = ask(r#"{"item":"SW-BRK-2"}"#).await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("SW-BRK-2 is linked from"), "{}", r.body);
    let r = ask(r#"{"items":["a40ea637"]}"#).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("deleting").is_err());
}

/// <tyr-item id="b87cebad-309e-4f42-baf3-975d0ef71b8c" type="unittest">
/// The web UI finds an item to link to as an operation, in the project and those its model
/// lists; words of no item find none, and arguments it does not know are refused. It is in
/// no registry.
/// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn items_to_link_to_are_found() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let find = move |body: &'static str| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                "/api/v1/projects/_/ops/find",
                &[("Authorization", &b), ("Content-Type", "application/json")],
                body,
            )
        })
    };
    let r = find(r#"{"from": ["sys_req"], "link": "satisfies", "words": "CUS-BRK-1"}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["revision"], hub.home().revision());
    let first = &v["result"]["items"][0];
    assert_eq!(first["key"], "CUS-BRK-1", "{v}");
    assert_eq!(first["project"], "tyr/brake-customer-reqs", "{v}");
    let r = find(r#"{"words": "no such words 99"}"#).await;
    assert!(r.body.contains(r#""items":[]"#), "{}", r.body);
    assert_eq!(find("").await.status, 200);
    let r = find(r#"{"word": "x"}"#).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("find").is_err());
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a21" type="unittest">
/// The web UI asks which links some items have and what pointing them at another item would
/// do; the call it is given writes just that, and the link has no fingerprint after it. The
/// question itself writes nothing, and is in no registry.
/// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn links_are_looked_at_and_pointed() {
    let (_d, root) = example();
    let (port, token, _, _hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |op: &'static str, body: serde_json::Value| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            )
        })
    };
    let get = |r: &str| serde_json::from_str::<serde_json::Value>(r).unwrap();
    let file = root.join("requirements/software/brake-sw.md");
    let read = || std::fs::read_to_string(&file).unwrap();
    let before = read();
    let r = post("links", serde_json::json!({"items": ["SW-BRK-1"]})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let link = get(&r.body)["result"]["links"][0].clone();
    assert_eq!(link["to"]["key"], "SYS-BRK-1", "{link}");
    let ask = serde_json::json!({"items": ["SW-BRK-1"], "ask": {
        "link_type": link["link_type"], "old": link["target"], "to": "SYS-BRK-2"}});
    let look = get(&post("links", ask).await.body)["result"]["look"].clone();
    assert_eq!(look["main"], "SW-BRK-1 refines SYS-BRK-1 → SYS-BRK-2.");
    assert_eq!(look["warns"][0], "It will need a review.");
    assert_eq!(read(), before);
    let r = post("link", look["args"].clone()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let after = read();
    let old = link["target"].as_str().unwrap();
    let was = before.lines().find(|l| l.contains(old)).unwrap();
    assert!(was.contains(" reviewed="), "{was}");
    let now = after
        .lines()
        .find(|l| l.contains("type=\"refines\""))
        .unwrap();
    assert!(
        now.contains("90d90628") && !now.contains("reviewed"),
        "{now}"
    );
    assert_eq!(before.replacen(was, now, 1), after);
    let r = post("links", serde_json::json!({"item": "x"})).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("links").is_err());
}

/// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c836" type="unittest">
/// The web UI asks what a new item like another takes of it, which writes nothing and is in no
/// registry. Created with that item and its hash, the new one has the link without a
/// fingerprint and not the status; with a hash from before a change it is refused and nothing
/// is written.
/// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_new_item_like_another_is_looked_at_and_made() {
    let (_d, root) = example();
    let (port, token, _, _hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |op: &'static str, body: serde_json::Value| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            )
        })
    };
    let get = |r: &str| serde_json::from_str::<serde_json::Value>(r).unwrap();
    let file = root.join("requirements/software/brake-sw.md");
    let read = || std::fs::read_to_string(&file).unwrap();
    let before = read();
    let r = post("like", serde_json::json!({"item": "SW-BRK-1"})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let look = get(&r.body)["result"].clone();
    assert_eq!(look["links"][0]["review"], true, "{look}");
    assert!(look["linked"].as_u64() > Some(0), "{look}");
    let left = look["left_out"].to_string();
    assert!(left.contains("Status (a status is never taken)"), "{left}");
    assert_eq!(read(), before);
    let new = |hash: &serde_json::Value| serde_json::json!({"like": look["item"]["id"], "expected_like": hash, "title": "Another"});
    let r = post("create", new(&serde_json::json!("0123456789abcdef"))).await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(read(), before);
    let r = post("create", new(&look["hash"])).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let after = read();
    let made = &after[after.find("Another").unwrap()..];
    let made = &made[..made.find("</tyr-item>").unwrap()];
    let target = look["links"][0]["target"].as_str().unwrap();
    let link = made.lines().find(|l| l.contains(target)).unwrap();
    assert!(!link.contains("reviewed"), "{link}");
    let id = get(&r.body)["result"]["id"].as_str().unwrap().to_string();
    let tag = after.lines().find(|l| l.contains(&id)).unwrap();
    assert!(!tag.contains("status"), "{tag}");
    let r = post("like", serde_json::json!({"items": ["x"]})).await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert!(tyr_core::api::ops::find("like").is_err());
}

/// <tyr-item id="6645ed23-81da-4bfd-80ef-af914f0d01de" type="unittest">
/// The web UI asks what the form that splits an item shows, which writes nothing, and sends
/// what was answered in it: both files are written and published as one change. Sent again,
/// or after a change on disk that the server has not seen yet, it is refused and nothing is
/// written. A person who may only read the project, and an assistant, cannot split.
/// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
/// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn an_item_is_split_over_http() {
    use tyr_core::api::Access;
    use tyr_core::api::split::form::Form;
    use tyr_core::api::split::pieces::Answer;
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |op: &'static str, body: serde_json::Value| {
        let b = bearer.clone();
        blocking(move || {
            http(
                port,
                "POST",
                &format!("/api/v1/projects/_/ops/{op}"),
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            )
        })
    };
    let get = |r: &str| serde_json::from_str::<serde_json::Value>(r).unwrap()["result"].clone();
    let file = root.join("requirements/software/brake-sw.md");
    let read = || std::fs::read_to_string(&file).unwrap();
    let before = read();
    let r = post("split_look", serde_json::json!({"item": "SW-BRK-1"})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let mut form = Form::new(serde_json::from_value(get(&r.body)).unwrap());
    assert!(!form.shown.links.is_empty());
    assert!(form.links.iter().all(Option::is_none));
    assert_eq!(read(), before);
    form.given.fill(Some(Answer::Both));
    form.edit(true, "It logs it.".into());
    form.title = "Log it".into();
    form.links.fill(Some(Answer::New));
    assert_eq!(form.waits(&[]), None);
    let refused = |e: tyr_core::Error, kind| assert_eq!(e.kind, kind, "{}", e.message);
    let who = Principal::local();
    let (out, _) = hub.run("_", "split", form.args(), Source::Mcp, &who).await;
    refused(out.unwrap_err(), tyr_core::ErrorKind::NotFound);
    let by = By {
        source: Source::Web,
        who: &who,
        look: false,
        form: true,
        access: Some(Arc::new(|_| Access::ReadOnly)),
        saw: Default::default(),
    };
    let (out, _) = (hub.run_then("_", "split", form.args(), &by, |o| o.to_json())).await;
    refused(out.unwrap_err(), tyr_core::ErrorKind::ReadOnly);
    // Changed on disk a moment before: the server reads it with the lock held.
    std::fs::write(&file, before.replacen("shall", "will", 1)).unwrap();
    let changed = read();
    let r = post("split", form.args()).await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(read(), changed);
    std::fs::write(&file, &before).unwrap();
    let r = post("split", form.args()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let done = get(&r.body);
    assert_eq!(done["to_review"], form.to_review(), "{done}");
    let went = format!("{} links went to", form.links.len());
    assert!(done["said"].as_str().unwrap().contains(&went), "{done}");
    assert!(read().contains("Log it"));
    // Those to review are counted, not named again as findings.
    assert!(
        !done["findings"].to_string().contains("unreviewed-link"),
        "{done}"
    );
    let id = done["new"].as_str().unwrap().to_string();
    let r = post("show", serde_json::json!({"item": id})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let written = read();
    let r = post("split", form.args()).await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(read(), written);
    // Taken back, once, and only while no file is another.
    let undo = serde_json::json!({"undo": done["undo"]});
    let ask = serde_json::json!({"undo": done["undo"], "new": done["new"]});
    let may = |may: bool, why: Option<&str>| serde_json::json!({"may": may, "why": why});
    let r = post("may_undo_split", ask.clone()).await;
    assert_eq!(get(&r.body), may(true, None));
    std::fs::write(&file, format!("{written}\n")).unwrap();
    let r = post("undo_split", undo.clone()).await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert!(r.body.contains("not undone: "), "{}", r.body);
    assert_eq!(read(), format!("{written}\n"));
    let r = post("may_undo_split", ask.clone()).await;
    let why = "requirements/software/brake-sw.md was changed since";
    assert_eq!(get(&r.body), may(false, Some(why)));
    // One that this server never heard of, as after a restart.
    let r = post(
        "may_undo_split",
        serde_json::json!({"undo": "x", "new": done["new"]}),
    );
    let why = "tyr was started again since, or many others were split";
    assert_eq!(get(&r.await.body), may(false, Some(why)));
    std::fs::write(&file, &written).unwrap();
    let r = post("undo_split", undo.clone()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(read(), before);
    let r = post("may_undo_split", ask).await;
    assert_eq!(get(&r.body), may(false, None));
    for op in ["split", "split_look", "undo_split", "may_undo_split"] {
        assert!(tyr_core::api::ops::find(op).is_err());
    }
}

/// <tyr-item id="b7e19d24-5f3a-4c86-8e0b-2a6d4f1c7e03" type="unittest">
/// A write through the hub sends `changed` from the web with the changed item; a rescan
/// after it sends nothing (no echo of tyr's own write); an edit on disk sends `changed`
/// from the disk; and a change in a library file raises the revision of the project that
/// loads it as well as the library's.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn changes_become_events() {
    let (d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let home = hub.home().id.clone();
    let first = hub.home().revision();
    let (out, rev) = hub
        .run(
            &home,
            "set",
            serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"}),
            Source::Web,
            &Principal::local(),
        )
        .await;
    out.unwrap();
    assert_eq!(rev, first + 1);
    let Ok(Event::Changed {
        source,
        items,
        files,
        revision,
        ..
    }) = rx.try_recv()
    else {
        panic!("no changed event")
    };
    assert_eq!((source, revision), (Source::Web, first + 1));
    assert_eq!(items.changed.len(), 1);
    assert_eq!(files, vec!["requirements/software/brake-sw.md".to_string()]);
    hub.rescan(Source::Disk).await;
    assert!(rx.try_recv().is_err(), "an echo of the write");

    // An editor changes a file; times may not move within one tick, so wait a little.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let f = root.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replace("Brake fast", "Brake at once")).unwrap();
    hub.rescan(Source::Disk).await;
    let Ok(Event::Changed { source, items, .. }) = rx.try_recv() else {
        panic!("no changed event")
    };
    assert_eq!(source, Source::Disk);
    assert_eq!(items.changed.len(), 1);

    // A library file: both projects change.
    let lib = d.path().join("brake-customer-reqs");
    let md = std::fs::read_dir(&lib)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "md"))
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let text = std::fs::read_to_string(&md).unwrap();
    std::fs::write(&md, format!("{text}\nOne more paragraph.\n")).unwrap();
    hub.rescan(Source::Disk).await;
    let mut projects = Vec::new();
    while let Ok(Event::Changed { project, .. }) = rx.try_recv() {
        projects.push(project);
    }
    assert_eq!(projects.len(), 2, "{projects:?}");
}

/// <tyr-item id="abf22371-b19f-4aa4-bcac-21ff6cbc1938" type="unittest">
/// A server started again on a project counts its revisions on from later than any the one
/// before it gave, also after a write: a window left open over the restart takes what the
/// new one says as newer than what it shows.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_server_counts_on() {
    let (_d, root) = example();
    let open = || {
        let r = root.clone();
        blocking(move || Arc::new(Hub::open(&r, false, false, Locations::default()).unwrap()))
    };
    let before = open().await;
    let home = before.home().id.clone();
    let args = serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"});
    let (out, last) = before
        .run(&home, "set", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    let after = open().await;
    assert_ne!(before.instance, after.instance);
    assert_eq!(after.projects().len(), 2);
    for p in &after.projects() {
        assert!(
            p.revision() > last,
            "{}: {} after {last}",
            p.id,
            p.revision()
        );
    }
}

/// <tyr-item id="51b298fa-3749-43cf-a416-db745d31fc1f" type="unittest">
/// A served project says whether its model defines event types, as the web UI's project
/// selector reads it: false without event types, true with them, and current again after
/// the model changes on disk, with `projects` told once to every window.
/// <tyr-link type="verifies" target="738e17a1-bcb8-42ce-a40b-a96577cbc1fa"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn served_projects_say_when_they_have_events() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("p");
    std::fs::create_dir_all(&root).unwrap();
    let plain = "id: demo/p\nitems:\n  - name: req\n";
    let with_events = concat!(
        "id: demo/p\n",
        "items:\n",
        "  - name: req\n",
        "event_sources:\n",
        "  - name: run\n",
        "events:\n",
        "  - name: res\n",
        "    sources: [run]\n",
        "    targets: [req]\n",
    );
    std::fs::write(root.join("tyr-model.yaml"), plain).unwrap();
    let root = root.canonicalize().unwrap();
    let r = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r, false, false, Locations::default()).unwrap()).await,
    );
    assert!(!hub.home().served().events);
    assert_eq!(
        serde_json::to_value(hub.home().served()).unwrap()["events"],
        false
    );
    let mut rx = hub.subscribe(&Principal::local());
    let told = |rx: &mut tokio::sync::broadcast::Receiver<Event>| {
        let (mut changed, mut events, mut projects_told) = (false, None, 0);
        while let Ok(e) = rx.try_recv() {
            match e {
                Event::Changed { project, model, .. } => {
                    assert_eq!(project, "demo/p");
                    assert!(model);
                    changed = true;
                }
                Event::Projects { projects } => {
                    projects_told += 1;
                    events = Some(projects[0].events);
                }
                other => panic!("{other:?}"),
            }
        }
        (changed, events, projects_told)
    };
    std::fs::write(root.join("tyr-model.yaml"), with_events).unwrap();
    hub.rescan(Source::Disk).await;
    assert!(hub.home().served().events);
    assert_eq!(
        serde_json::to_value(hub.home().served()).unwrap()["events"],
        true
    );
    assert_eq!(told(&mut rx), (true, Some(true), 1));
    std::fs::write(root.join("tyr-model.yaml"), plain).unwrap();
    hub.rescan(Source::Disk).await;
    assert!(!hub.home().served().events);
    assert_eq!(told(&mut rx), (true, Some(false), 1));
}

/// <tyr-item id="94129004-7428-46f4-b9b6-11ad2715a832" type="unittest">
/// An external the opened project's model gains while the server runs is served from then
/// on, and every window is told: read, watched like the others, written only where the
/// server and the model allow it. One listed without a location, or with a wrong one, is
/// served once that is put right, and one that is not there yet once it is.
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn an_external_added_is_served() {
    let (d, root) = example();
    let lib = |name: &str| {
        let dir = d.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let model = format!(
            "id: demo/{name}\nname: Lib {name}\nitems:\n  - name: req\n    files: [markdown]\n"
        );
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let id = uuid::Uuid::new_v4();
        std::fs::write(
            dir.join("r.md"),
            format!("<tyr-item id=\"{id}\" type=\"req\">\n\n## One\n\n</tyr-item>\n"),
        )
        .unwrap();
        dir
    };
    let one = lib("one");
    lib("two");
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, true, Locations::default()).unwrap()).await,
    );
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let mut rx = hub.subscribe(&Principal::local());
    let mut told = || {
        let (mut projects, mut changed) = (None, Vec::new());
        while let Ok(e) = rx.try_recv() {
            match e {
                Event::Projects { projects: p } => projects = Some(p),
                Event::Changed { project, .. } => changed.push(project),
                other => panic!("{other:?}"),
            }
        }
        (projects, changed)
    };
    let file = root.join("tyr-model.yaml");
    let base = std::fs::read_to_string(&file).unwrap();
    let with = |more: &str| {
        assert!(base.contains("externals:\n"));
        let text = base.replacen("externals:\n", &format!("externals:\n{more}"), 1);
        std::fs::write(&file, text).unwrap();
    };
    let count = |id: &str| {
        hub.project(id)
            .and_then(|p| p.workspace())
            .map(|(w, _)| w.project().items.len())
    };

    // Added, one of them read-only, one that is not there, one without a location.
    let listed = concat!(
        "  - {id: demo/one, path: ../one}\n",
        "  - {id: demo/two, path: ../two, readonly: true}\n",
        "  - {id: demo/later, path: ../later}\n",
        "  - {id: demo/typo, path: ../tpyo}\n",
    );
    with(&format!("{listed}  - {{id: demo/lost}}\n"));
    hub.rescan(Source::Disk).await;
    let (projects, changed) = told();
    assert_eq!(changed, [hub.home().id.clone()]);
    let projects = projects.unwrap();
    let of = |id: &str| projects.iter().find(|p| p.id == id).unwrap();
    assert_eq!(
        (of("demo/one").name.as_str(), of("demo/one").readonly),
        ("Lib one", false)
    );
    assert!(of("demo/two").readonly && of("demo/two").maintained_in.is_some());
    assert!(of("demo/later").unavailable.is_some() && of("demo/lost").unavailable.is_some());
    assert_eq!(count("demo/one").unwrap(), 1);
    assert!(
        hub.watched().iter().any(|w| w.ends_with("one")),
        "{:?}",
        hub.watched()
    );

    // The files just written are looked at once more; then nothing is told. Its own change
    // is.
    hub.rescan(Source::Disk).await;
    told();
    hub.rescan(Source::Disk).await;
    assert_eq!(told().1, Vec::<String>::new());
    let text = std::fs::read_to_string(one.join("r.md")).unwrap();
    std::fs::write(one.join("r.md"), text.replace("## One", "## Another")).unwrap();
    hub.rescan(Source::Disk).await;
    assert!(told().1.contains(&"demo/one".to_string()));

    // There now, and with a location now.
    lib("later");
    lib("lost");
    lib("typo");
    let listed = listed.replace("../tpyo", "../typo");
    with(&format!("{listed}  - {{id: demo/lost, path: ../lost}}\n"));
    hub.rescan(Source::Disk).await;
    let projects = told().0.unwrap();
    assert!(
        projects.iter().all(|p| p.unavailable.is_none()),
        "{projects:?}"
    );
    for id in ["demo/later", "demo/lost", "demo/typo"] {
        assert_eq!(count(id).unwrap(), 1, "{id}");
    }
}

/// <tyr-item id="186271e0-95a9-4567-9684-db9d5e3c88e4" type="unittest">
/// A model left invalid on disk is told to every window once, with the error and since
/// when, and in `hello`, while what was read before is still served; another error in it
/// is told with the time kept, and a write refused meanwhile hides nothing. The model as it
/// was, its bytes and time put back, is told as readable with no change; one repaired with
/// `edit_model` as a change first. An assistant's reads give the error, but for the model as
/// written. An external project's model is told as the external's.
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_cannot_be_read_is_told() {
    let (d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, true, Locations::default()).unwrap()).await,
    );
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let mut rx = hub.subscribe(&Principal::local());
    let home = hub.home().id.clone();
    // The events sent now: `changed PROJECT`, or `broken` with the projects that are.
    let mut sent = || {
        let mut out = Vec::new();
        while let Ok(e) = rx.try_recv() {
            out.push(match e {
                Event::Changed { project, .. } => format!("changed {project}"),
                Event::Projects { projects } => {
                    let of: Vec<_> = (projects.iter())
                        .filter(|p| p.broken.is_some())
                        .map(|p| p.id.clone())
                        .collect();
                    format!("broken [{}]", of.join(" "))
                }
                other => panic!("{other:?}"),
            });
        }
        out
    };
    let is_broken = [format!("broken [{home}]")];
    let look = || hub.rescan_by(Source::Disk, "", crate::hub::Scan::Look(Default::default()));
    let run = |args: serde_json::Value| {
        let (hub, home) = (hub.clone(), home.clone());
        async move {
            let who = Principal::local();
            let (out, _) = hub.run(&home, "edit_model", args, Source::Web, &who).await;
            out
        }
    };
    let file = root.join("tyr-model.yaml");
    let good = std::fs::read_to_string(&file).unwrap();
    let time = std::fs::metadata(&file).unwrap().modified().unwrap();

    std::fs::write(&file, format!("{good}\nitems: [\n")).unwrap();
    look().await;
    assert_eq!(sent(), is_broken);
    let first = hub.home().served().broken.unwrap();
    assert!(first.since > 1_700_000_000);
    assert!(
        first.message.starts_with("invalid model tyr-model.yaml: "),
        "{}",
        first.message
    );
    assert!(hub.home().workspace().is_ok(), "what was read is served");
    look().await;
    hub.rescan(Source::Disk).await;
    assert!(sent().is_empty(), "told once");

    // An assistant is not given what was read before; the model as written it is.
    let agent = Principal::agent();
    let by = crate::By {
        source: Source::Mcp,
        who: &agent,
        look: true,
        form: false,
        access: None,
        saw: Default::default(),
    };
    let args = || serde_json::json!({});
    let (out, _) = hub.run_then(&home, "check", args(), &by, |_| ()).await;
    assert_eq!(out.unwrap_err().message, first.message);
    let raw = serde_json::json!({"raw": true});
    let (out, _) = hub.run_then(&home, "model", raw, &by, |_| ()).await;
    out.unwrap();

    // Refused: the file is as broken as before, and a look says nothing else.
    let bad = serde_json::json!({"content": "items: 1\n"});
    assert!(run(bad).await.is_err());
    look().await;
    assert!(sent().is_empty());
    assert!(hub.home().served().broken.is_some());

    std::fs::write(&file, "nonsense: true\n").unwrap();
    look().await;
    assert_eq!(sent(), is_broken);
    let other = hub.home().served().broken.unwrap();
    assert_ne!(other.message, first.message);
    assert_eq!(other.since, first.since);

    // As it was, to the byte and the time.
    std::fs::write(&file, &good).unwrap();
    let f = std::fs::File::options().write(true).open(&file).unwrap();
    f.set_modified(time).unwrap();
    drop(f);
    look().await;
    assert_eq!(sent(), ["broken []"]);

    std::fs::write(&file, "nonsense: true\n").unwrap();
    look().await;
    assert_eq!(sent(), is_broken);
    run(serde_json::json!({"content": format!("{good}\n# Mended\n")}))
        .await
        .unwrap();
    assert_eq!(sent(), [format!("changed {home}"), "broken []".to_string()]);
    look().await;
    assert!(sent().is_empty());

    // Broken and at once a refused `edit_model`, before any look: the look finds it.
    let mended = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "nonsense: true\n").unwrap();
    assert!(
        run(serde_json::json!({"content": "items: 1\n"}))
            .await
            .is_err()
    );
    look().await;
    assert_eq!(sent(), is_broken);
    std::fs::write(&file, format!("{mended}\n# Again\n")).unwrap();
    look().await;
    assert_eq!(sent(), [format!("changed {home}"), "broken []".to_string()]);
    // A refused one after another program's valid change: that change is told once.
    std::fs::write(&file, format!("{mended}\n# Once\n")).unwrap();
    assert!(
        run(serde_json::json!({"content": "items: 1\n"}))
            .await
            .is_err()
    );
    look().await;
    assert_eq!(sent(), [format!("changed {home}")]);

    let ext = d.path().join("brake-customer-reqs/tyr-model.yaml");
    std::fs::write(&ext, "nonsense: true\n").unwrap();
    look().await;
    let said = sent();
    assert!(
        said.contains(&"broken [tyr/brake-customer-reqs]".to_string()),
        "{said:?}"
    );
    assert!(hub.home().served().broken.is_none());
}

/// <tyr-item id="d4638d04-63e0-4d7b-a33d-271907c8b3a4" type="unittest">
/// A write through MCP that the hub could not run, found by the rescan after it, is
/// published as the agent's, by the name it is given; a rescan of a change on disk names
/// no one.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_fallback_mcp_write_names_the_agent() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let mut rx = hub.subscribe(&Principal::local());
    let f = root.join("requirements/software/brake-sw.md");
    let edit = |from: &str, to: &str| {
        // Times may not move within one tick.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains(from));
        std::fs::write(&f, text.replace(from, to)).unwrap();
    };
    let mut changed = || match rx.try_recv() {
        Ok(Event::Changed { source, actor, .. }) => (source, actor),
        other => panic!("no changed event: {other:?}"),
    };
    edit("within 10 ms", "within 8 ms");
    hub.rescan_as(Source::Mcp, "the agent (MCP)").await;
    assert_eq!(changed(), (Source::Mcp, "the agent (MCP)".to_string()));
    edit("within 8 ms", "within 6 ms");
    hub.rescan(Source::Disk).await;
    assert_eq!(changed(), (Source::Disk, String::new()));
}

/// <tyr-item id="5ef06a1c-9e1d-4c55-8f7e-3d1f7a2b6c16" type="unittest">
/// The web UI's server lists the known gaps, looks at what would be accepted, and refuses to
/// accept any, writing nothing.
/// <tyr-link type="verifies" target="e901bcb1-be1e-4b07-93c9-62fe693cefc2"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_accepts_no_gap() {
    let (_d, root) = example();
    let (port, token, _, _) = serve(&root).await;
    let post = move |body: &'static str| {
        let bearer = format!("Bearer {token}");
        blocking(move || {
            let headers = [
                ("Authorization", bearer.as_str()),
                ("Content-Type", "application/json"),
            ];
            let path = "/api/v1/projects/_/ops/known_gaps";
            http(port, "POST", path, &headers, body)
        })
    };
    let r = post(r#"{"add":true,"rules":["verifies"],"reason":"x"}"#).await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("tyr known-gaps --add"), "{}", r.body);
    let r = post(r#"{"add":true,"rules":["verifies"],"reason":"x","check":true}"#).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let r = post("{}").await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(!root.join("tyr-known-gaps.yaml").exists());
}

/// <tyr-item id="5c3e8a14-7d2f-4b69-a0e1-6f9b2d4c8a37" type="unittest">
/// The local sessions give every principal the access the project is served with; a
/// principal the authenticator gives only read access is refused a write in a project
/// served for writing, as read-only with its name, and may still read it. The web API asks it
/// for each write.
/// <tyr-link type="verifies" target="15eeb3d8-6a62-4958-9e24-f6264a1ca612"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn access_comes_from_the_authenticator() {
    use tyr_core::api::Access;
    let (_d, root) = example();
    let hub = Arc::new(
        blocking(move || Hub::open(&root, false, false, Locations::default()).unwrap()).await,
    );
    let local = LocalSession::new(0);
    for p in &hub.projects() {
        assert_eq!(local.access(&Principal::local(), p), p.access(), "{}", p.id);
    }
    let home = hub.home();
    assert_eq!(home.access(), Access::ReadWrite);
    let reader = Principal {
        id: "reader".into(),
        name: "a reader".into(),
    };
    let by = By {
        source: Source::Web,
        who: &reader,
        look: false,
        form: true,
        access: Some(Arc::new(|_| Access::ReadOnly)),
        saw: Default::default(),
    };
    let set = serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"});
    let (out, _) = hub
        .run_then(&home.id, "set", set, &by, |o| o.to_json())
        .await;
    let e = out.unwrap_err();
    assert_eq!(e.kind, tyr_core::ErrorKind::ReadOnly);
    assert_eq!(
        e.message,
        "'set' changes files, but a reader may only read this project"
    );
    let show = serde_json::json!({"item": "SW-BRK-1"});
    let (out, _) = hub
        .run_then(&home.id, "show", show, &by, |o| o.to_json())
        .await;
    assert!(
        !out.unwrap()["title"]
            .as_str()
            .unwrap()
            .contains("Brake fast")
    );

    // A write through the web API is refused where its authenticator says so.
    struct Reading(LocalSession);
    impl Authenticator for Reading {
        fn by_cookie(&self, headers: &HeaderMap) -> Option<Principal> {
            self.0.by_cookie(headers)
        }
        fn by_token(&self, token: &str) -> Option<Principal> {
            self.0.by_token(token)
        }
        fn access(&self, who: &Principal, _: &hub::Project) -> Access {
            match who.id.as_str() {
                "reader" => Access::ReadOnly,
                _ => Access::ReadWrite,
            }
        }
    }
    let app = App {
        hub,
        local: Arc::new(LocalSession::new(0)),
        auth: Arc::new(Reading(local)),
        mcp_auth: None,
        hosts: Arc::default(),
        port: 0,
        mcp_url: None,
        flags: Arc::default(),
    };
    for (who, status) in [
        (reader, StatusCode::FORBIDDEN),
        (Principal::local(), StatusCode::OK),
    ] {
        let r = run_op(
            State(app.clone()),
            Extension(who),
            Extension(Browser(true)),
            UrlPath(("_".into(), "set".into())),
            Query(Saw::default()),
            r#"{"item":"SW-BRK-1","title":"Brake fast"}"#.into(),
        )
        .await;
        assert_eq!(r.status(), status);
    }
}

/// <tyr-item id="09f2558e-2a62-4a74-9a22-863fd067fe38" type="unittest">
/// A write a browser sends with its session cookie is published under the name of the
/// principal the request authenticated as (`you`), and hello names the same user. It says that
/// the server runs on Windows, where it does, for the commands the browser shows.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_names_its_principal() {
    let (_d, root) = example();
    let (port, _, auth, hub) = serve(&root).await;
    let code = auth.new_code();
    let r = blocking(move || http(port, "GET", &format!("/auth?code={code}"), &[], "")).await;
    let cookie = (r.head.lines())
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|c| c.split(';').next())
        .unwrap()
        .to_string();
    let mut rx = hub.subscribe(&Principal::local());
    let origin = format!("http://127.0.0.1:{port}");
    let c = cookie.clone();
    let r = blocking(move || {
        http(
            port,
            "POST",
            "/api/v1/projects/_/ops/set",
            &[
                ("Cookie", &c),
                ("Origin", &origin),
                ("Content-Type", "application/json"),
            ],
            r#"{"item":"SW-BRK-1","title":"Brake fast"}"#,
        )
    })
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let actor = loop {
        match rx.recv().await {
            Ok(Event::Changed { actor, source, .. }) => {
                assert_eq!(source, Source::Web);
                break actor;
            }
            Ok(_) => continue,
            Err(e) => panic!("no changed event: {e}"),
        }
    };
    assert_eq!(actor, "you");
    let r = blocking(move || http(port, "GET", "/api/v1/hello", &[("Cookie", &cookie)], "")).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let hello: serde_json::Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(hello["user"], "you");
    assert_eq!(hello["windows"] == true, cfg!(windows));
}

/// <tyr-item id="2d487cdb-f908-4f9d-9d6a-840fca63f5e4" type="unittest">
/// A file written while a rescan reads the files is read on the next rescan, which sends
/// `changed` with it, and the rescan after that sends nothing.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_during_a_rescan_is_read_later() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let f = root.join("requirements/software/brake-sw.md");
    let edit = |from: &str, to: &str| {
        // Times may not move within one tick: wait a little.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains(from));
        std::fs::write(&f, text.replacen(from, to, 1)).unwrap();
    };
    // A first write is seen; the second lands after the rescan read the files.
    edit("<tyr-item", "Some prose.\n\n<tyr-item");
    let h = hub.clone();
    let home = hub.home();
    let second = || edit("Some prose.", "Other prose.");
    h.rescan_one(&home, Source::Disk, &second);
    assert!(matches!(rx.try_recv(), Ok(Event::Changed { .. })));
    hub.rescan(Source::Disk).await;
    let Ok(Event::Changed { files, .. }) = rx.try_recv() else {
        panic!("the write during the rescan was not read")
    };
    assert_eq!(files, vec!["requirements/software/brake-sw.md".to_string()]);
    hub.rescan(Source::Disk).await;
    assert!(rx.try_recv().is_err(), "read twice");
}

/// <tyr-item id="90cb8236-8f2b-4d0b-9e3d-fa0ba933f365" type="unittest">
/// An external project unavailable at the start is opened once it is back, and a file of
/// it written while it is being read is read on the next rescan.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_while_an_external_reopens_is_read_later() {
    let (d, root) = example();
    let lib = d.path().join("brake-customer-reqs");
    let away = d.path().join("away");
    std::fs::rename(&lib, &away).unwrap();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let ext = hub.project("brake-customer-reqs").unwrap();
    assert!(ext.workspace().is_err());
    std::fs::rename(&away, &lib).unwrap();
    let mut rx = hub.subscribe(&Principal::local());
    let f = lib.join("requirements/customer.md");
    let write = || {
        std::thread::sleep(std::time::Duration::from_millis(20));
        let text = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    };
    hub.rescan_one(&ext, Source::Disk, &write);
    assert!(ext.workspace().is_ok(), "not opened again");
    while rx.try_recv().is_ok() {}
    hub.rescan(Source::Disk).await;
    let mut changed = 0;
    while let Ok(ev) = rx.try_recv() {
        if let Event::Changed { project, items, .. } = ev
            && project == ext.id
        {
            changed += items.changed.len();
        }
    }
    assert_eq!(changed, 1, "the write while it was read was not read");
    hub.rescan(Source::Disk).await;
    while let Ok(ev) = rx.try_recv() {
        if let Event::Changed { project, .. } = ev {
            assert_ne!(project, ext.id, "read twice");
        }
    }
}

/// <tyr-item id="23fc3d31-3321-49fc-b312-898119c7f9dc" type="unittest">
/// A web write into an external project answers in its findings what the served project's
/// links to the item now give: a link made suspect, once.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_into_an_external_names_the_served_projects_links() {
    let (_d, root) = example();
    let hub = Arc::new(
        blocking(move || Hub::open(&root, false, true, Locations::default()).unwrap()).await,
    );
    let ext = hub.project("brake-customer-reqs").unwrap().id.clone();
    let set = |from: &str, to: &str| serde_json::json!({"item": "CUS-BRK-2", "replace": from, "with": to});
    let (out, _) = hub
        .run(
            &ext,
            "set",
            set("150 ms", "120 ms"),
            Source::Web,
            &Principal::local(),
        )
        .await;
    let findings = out.unwrap()["findings"].to_string();
    assert!(
        findings.contains(
            "warning[suspect-link]: in project 'tyr/brake-example', the link from SYS-BRK-1 to \
             CUS-BRK-2 is suspect now (`tyr review SYS-BRK-1 --to CUS-BRK-2` once it is \
             checked)"
        ),
        "{findings}"
    );
    // Already said: not again.
    let (out, _) = hub
        .run(
            &ext,
            "set",
            set("120 ms", "100 ms"),
            Source::Web,
            &Principal::local(),
        )
        .await;
    let findings = out.unwrap()["findings"].to_string();
    assert!(!findings.contains("suspect"), "{findings}");
}

/// <tyr-item id="093c11ed-23f4-451d-869d-57ee76b19d86" type="unittest">
/// An external the served project's model marks `readonly: true` is served read-only though
/// the hub writes externals, and a write there is refused naming the model's entry and the
/// web UI started in its own directory.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_readonly_external_is_served_read_only() {
    let (_d, root) = example();
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
    let hub = Arc::new(
        blocking(move || Hub::open(&root, false, true, Locations::default()).unwrap()).await,
    );
    let p = hub.project("brake-customer-reqs").unwrap();
    assert!(p.readonly_here() && p.served().readonly);
    let set = serde_json::json!({"item": "CUS-BRK-2", "replace": "150 ms", "with": "120 ms"});
    let (out, _) = hub
        .run(&p.id, "set", set, Source::Web, &Principal::local())
        .await;
    let e = out.unwrap_err();
    assert_eq!(e.kind, tyr_core::ErrorKind::ReadOnly);
    assert!(
        e.message
            .starts_with("project 'tyr/brake-customer-reqs' is read-only from this one")
            && e.message.ends_with(&format!(
                "(`{}`)",
                tyr_core::api::projects::in_own_directory(&p.dir, &"webui".into()).or_why()
            )),
        "{}",
        e.message
    );
}

/// <tyr-item id="2b03e4b3-f61f-4249-bd49-bd44a8a9fd5f" type="unittest">
/// A write that changes no item (a document's prose) is sent as
/// `changed` from the window that wrote it, with its file, and the next rescan sends
/// nothing.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_without_items_is_no_disk_change() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let id = hub.home().id.clone();
    let args = serde_json::json!({"file": "requirements/overview.md", "replace": "holds no requirement of its own", "with": "holds no requirements"});
    let (out, _) = hub
        .run(&id, "edit_doc", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    let Ok(Event::Changed { files, source, .. }) = rx.try_recv() else {
        panic!("the write was not sent")
    };
    assert_eq!(source, Source::Web);
    assert_eq!(files, vec!["requirements/overview.md".to_string()]);
    hub.rescan(Source::Disk).await;
    assert!(
        rx.try_recv().is_err(),
        "the write came back as a change on disk"
    );
}

/// <tyr-item id="a7933f38-eb94-4b7b-ae26-1c2dfc868d78" type="unittest">
/// The rescan after a write, of an item in a file in a subdirectory or of a new file
/// beside it, reads nothing, whether it looks (at the files known to hold tags, or at the
/// written file as a watcher's event names it) or walks: the written files and their
/// directory are taken as read. A file another program adds there meanwhile is read. A
/// file without tags that another program gives one in place just before a write is read
/// by the write, and sent with it.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_is_not_read_again() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let home = hub.home();
    let read = std::cell::Cell::new(false);
    let writes = [
        serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"}),
        serde_json::json!({"type": "sw_req", "file": "requirements/software/more.md",
            "title": "Brake again", "fields": {"key": "SW-BRK-99", "asil": "B"}}),
    ];
    let files = [
        "requirements/software/brake-sw.md",
        "requirements/software/more.md",
    ];
    for ((op, args), file) in ["set", "create"].into_iter().zip(writes).zip(files) {
        // Times may not move within one tick: wait a little.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let (out, _) = hub
            .run(&home.id, op, args, Source::Web, &Principal::local())
            .await;
        out.unwrap();
        let look = crate::hub::Scan::Look(Default::default());
        hub.rescan_one_by(
            &home,
            Source::Disk,
            "",
            &look,
            &Round::new(&hub.shared),
            &|| read.set(true),
        );
        assert!(!read.get(), "{op}: its write was read again by a look");
        let named = crate::hub::Scan::Look([root.join(file)].into());
        hub.rescan_one_by(
            &home,
            Source::Disk,
            "",
            &named,
            &Round::new(&hub.shared),
            &|| read.set(true),
        );
        assert!(
            !read.get(),
            "{op}: its write was read again by the watcher's look"
        );
        hub.rescan_one(&home, Source::Disk, &|| read.set(true));
        assert!(!read.get(), "{op}: its write was read again by a walk");
    }
    // Another program's file in the same directory is read.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let notes = root.join("requirements/software/notes.md");
    std::fs::write(&notes, "# Notes\n").unwrap();
    hub.rescan_one(&home, Source::Disk, &|| read.set(true));
    assert!(read.get(), "a new file was not read");

    // Given a tag in place (its directory's time stays): a look misses it, the write not.
    let mut rx = hub.subscribe(&Principal::local());
    std::fs::write(
        &notes,
        "# Notes\n\n```xml tyr\n<tyr-item id=\"6f1d2c3b-4a5e-4f60-9b7c-8d9e0a1b2c3d\" \
         type=\"sw_req\" asil=\"B\" status=\"draft\">\n```\n\n### Noted\n\n\
         The brake software shall note.\n\n```xml tyr\n\
         <tyr-field name=\"key\">SW-BRK-77</tyr-field>\n</tyr-item>\n```\n",
    )
    .unwrap();
    let args = serde_json::json!({"item": "SW-BRK-1", "title": "Brake faster"});
    let (out, _) = hub
        .run(&home.id, "set", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    let (ws, _) = home.workspace().unwrap();
    assert!(
        ws.resolve("SW-BRK-77").is_ok(),
        "the tag in place was not read"
    );
    let Ok(Event::Changed { files, .. }) = rx.try_recv() else {
        panic!("the write was not sent")
    };
    assert!(
        files.contains(&"requirements/software/notes.md".to_string()),
        "{files:?}"
    );
}

/// <tyr-item id="dfe84ab1-4a6f-4a96-a8e5-01c7e6fe2a41" type="unittest">
/// A write through the server checks the project once (but the first, whose findings
/// before it check the state opened): its findings before it read the check of the
/// published state, a racy file read again before it keeps that state, and the counts
/// sent with the write read the check of its findings after it. The counts are those of
/// `tyr check` on the files.
/// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_is_checked_once() {
    let (_d, root) = example();
    let file = root.join("requirements/software/brake-sw.md");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(concat!(
        "\n```xml tyr\n<tyr-item id=\"0b9b3ad2-6c1f-4a52-9f0e-3d1c5a7e8f10\" type=\"sw_req\" ",
        "asil=\"B\" key=\"SW-BRK-70\">\n```\n\n### Pump\n\nThe software shall run the pump.\n\n",
        "```xml tyr\n</tyr-item>\n```\n"
    ));
    std::fs::write(&file, text).unwrap();
    // Aged: a model copied a moment ago is racy, and a write would scan everything again.
    fn age(dir: &Path, t: std::time::SystemTime) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                age(&e.path(), t);
            } else {
                let f = std::fs::File::options().write(true).open(e.path()).unwrap();
                f.set_modified(t).unwrap();
            }
        }
    }
    age(
        root.parent().unwrap(),
        std::time::SystemTime::now() - std::time::Duration::from_secs(60),
    );
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let home = hub.home();
    let top = home.workspace().unwrap().0.project().model.root.clone();
    let mut rx = hub.subscribe(&Principal::local());
    for (k, title) in ["Brake", "Brake fast", "Brake faster", "Brake fastest"]
        .into_iter()
        .enumerate()
    {
        let runs = tyr_core::check::runs(&top);
        let args = serde_json::json!({"item": "SW-BRK-1", "title": title});
        let (out, _) = hub
            .run(&home.id, "set", args, Source::Web, &Principal::local())
            .await;
        out.unwrap();
        if k > 0 {
            assert_eq!(tyr_core::check::runs(&top) - runs, 1, "{title}");
        }
        let Ok(Event::Changed { check, .. }) = rx.try_recv() else {
            panic!("{title}: the write was not sent")
        };
        let mut ws =
            tyr_core::api::Workspace::open(&root, tyr_core::api::Access::ReadOnly).unwrap();
        let fresh = tyr_core::api::check::run(&mut ws, &Default::default()).unwrap();
        // The two links the new item lacks are errors of the check and gaps of the event.
        assert_eq!(check.gaps, 2, "{title}");
        assert_eq!(
            (check.errors + check.gaps, check.warnings),
            (fresh.errors, fresh.warnings),
            "{title}"
        );
    }
}

/// <tyr-item id="68204b91-3a7f-4784-8d8d-2a4cc52562b1" type="unittest">
/// A read answers while a write's change is being published, with the snapshot from
/// before it; the write's revision is there once it is published. A write whose request
/// is dropped meanwhile keeps the other writes out until it is published.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn reads_do_not_wait_for_a_publish() {
    use std::sync::mpsc;
    use std::time::Duration;
    let (_d, root) = example();
    let hub = Arc::new(
        blocking(move || Hub::open(&root, false, false, Locations::default()).unwrap()).await,
    );
    let (entered, in_publish) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let released = std::sync::Mutex::new(released);
    *hub.publishing.lock().unwrap() = Some(Box::new(move || {
        let _ = entered.send(());
        let _ = released
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10));
    }));
    let h = hub.clone();
    let write = tokio::spawn(async move {
        let id = h.home().id.clone();
        let args = serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"});
        h.run(&id, "set", args, Source::Web, &Principal::local())
            .await
    });
    let home = hub.home();
    let first = home.revision();
    let h = hub.clone();
    let revision = blocking(move || {
        in_publish.recv_timeout(Duration::from_secs(10)).unwrap();
        // The request goes away; its write is still being published.
        write.abort();
        assert!(h.gate.try_lock().is_err(), "the gate was let go");
        // On a thread of its own: a read stuck behind the publish would wait for ever.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(home.workspace().map(|(_, r)| r).unwrap());
        });
        let read = rx.recv_timeout(Duration::from_secs(2));
        release.send(()).unwrap();
        read
    })
    .await;
    assert_eq!(revision, Ok(first), "the read waited for the publish");
    let _gate = hub.gate.lock().await;
    assert_eq!(hub.home().revision(), first + 1);
}

/// <tyr-item id="a1faeab4-b826-426b-a796-4b2652fbf25c" type="unittest">
/// A write whose request is dropped while it waits for its turn is made and published when
/// its turn comes.
/// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_write_outlives_its_client() {
    let (_d, root) = example();
    let hub = Arc::new(
        blocking(move || Hub::open(&root, false, false, Locations::default()).unwrap()).await,
    );
    let first = hub.home().revision();
    let gate = hub.enter().await;
    let h = hub.clone();
    let write = tokio::spawn(async move {
        let args = serde_json::json!({"item": "SW-BRK-1", "title": "Brake fast"});
        h.run("_", "set", args, Source::Web, &Principal::local())
            .await
    });
    let until = |done: Box<dyn Fn() -> bool + Send>, what: &'static str| {
        blocking(move || {
            let end = std::time::Instant::now() + Duration::from_secs(30);
            while !done() {
                assert!(std::time::Instant::now() < end, "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    };
    let h = hub.clone();
    until(
        Box::new(move || h.queued.load(std::sync::atomic::Ordering::SeqCst) == 1),
        "the write does not wait",
    )
    .await;
    write.abort();
    assert!(write.await.unwrap_err().is_cancelled());
    assert_eq!(hub.home().revision(), first);
    drop(gate);
    let h = hub.clone();
    until(
        Box::new(move || h.home().revision() == first + 1),
        "the write is lost",
    )
    .await;
}

/// A read that never ends by itself, for [`Hub::reading`]'s hook: lists over and over, and
/// says on `started` that it began. Gives up after a minute.
fn endless(root: &Path, started: std::sync::mpsc::Sender<()>) -> Arc<dyn Fn() + Send + Sync> {
    let ws = tyr_core::api::Workspace::open(root, tyr_core::api::Access::ReadOnly).unwrap();
    let ws = std::sync::Mutex::new(ws);
    Arc::new(move || {
        let list = tyr_core::api::ops::find("list").unwrap();
        let mut ws = ws.lock().unwrap_or_else(|e| e.into_inner()).clone();
        started.send(()).unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(60);
        while std::time::Instant::now() < end {
            let args = serde_json::json!({"query": "title == \"\""});
            list.run(&mut ws, args).unwrap();
        }
    })
}

/// The bytes of a `POST` of `args` to operation `name` of the opened project.
fn op_request(port: u16, token: &str, name: &str, args: &str) -> String {
    format!(
        "POST /api/v1/projects/_/ops/{name} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{args}",
        args.len()
    )
}

/// <tyr-item id="0ed33630-34ca-4d37-801d-d7e4a34104e6" type="unittest">
/// A read whose client closes its connection is stopped where it is, an operation as well
/// as a read that is none (`find`) and a report to be saved; the same reads asked again are answered.
/// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_read_ends_with_its_client() {
    use std::sync::atomic::Ordering::SeqCst;
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let (tx, started) = std::sync::mpsc::channel();
    blocking(move || {
        let asked = [
            ("check", "{}"),
            ("find", r#"{"words": "brake"}"#),
            ("save_report", "{}"),
        ];
        *hub.reading.lock().unwrap() = Some(endless(&root, tx));
        for (n, (name, args)) in asked.into_iter().enumerate() {
            let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            client
                .write_all(op_request(port, &token, name, args).as_bytes())
                .unwrap();
            started.recv_timeout(Duration::from_secs(30)).unwrap();
            assert_eq!(
                hub.stopped.load(SeqCst),
                n,
                "{name} stopped with its client there"
            );
            drop(client);
            let end = std::time::Instant::now() + Duration::from_secs(30);
            while hub.stopped.load(SeqCst) == n {
                assert!(std::time::Instant::now() < end, "{name} goes on");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        *hub.reading.lock().unwrap() = None;
        let bearer = format!("Bearer {token}");
        let headers = [
            ("Authorization", bearer.as_str()),
            ("Content-Type", "application/json"),
        ];
        for (name, args) in asked {
            let path = format!("/api/v1/projects/_/ops/{name}");
            let r = http(port, "POST", &path, &headers, args);
            assert_eq!(r.status, 200, "{}", r.body);
        }
        assert_eq!(hub.stopped.load(SeqCst), asked.len());
    })
    .await;
}

/// <tyr-item id="6ba67883-c326-463d-88d3-64f2f834c8a4" type="unittest">
/// A server told to stop lets the reads under way end for a while and answers them; one
/// that still runs then is stopped, its client told that tyr is stopping (busy), and the
/// server ends.
/// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_stopping_server_ends_its_reads() {
    for ends in [true, false] {
        let (_d, root) = example();
        let server = Server::bind(Options::new(root.clone()), None)
            .await
            .unwrap();
        let (port, token) = (server.addr.port(), server.auth.token.clone());
        let hub = server.hub.clone();
        let (tx, started) = std::sync::mpsc::channel();
        let (go, going) = std::sync::mpsc::channel::<()>();
        *hub.reading.lock().unwrap() = Some(match ends {
            true => {
                let going = std::sync::Mutex::new(going);
                Arc::new(move || {
                    tx.send(()).unwrap();
                    let _ = going.lock().unwrap().recv_timeout(Duration::from_secs(30));
                })
            }
            false => endless(&root, tx),
        });
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        // Far beyond the test for the read that ends by itself.
        let after = Duration::from_millis(if ends { 3_600_000 } else { 50 });
        let run = tokio::spawn(server.run_until(async move { drop(stopped.await) }, after));
        let asked = tokio::task::spawn_blocking(move || {
            let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let ask = op_request(port, &token, "info", "{}");
            client.write_all(ask.as_bytes()).unwrap();
            let mut answer = String::new();
            client.read_to_string(&mut answer).unwrap();
            answer
        });
        blocking(move || started.recv_timeout(Duration::from_secs(30)).unwrap()).await;
        stop.send(()).unwrap();
        if ends {
            // The server no longer listens: it is stopping.
            blocking(move || {
                while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .await;
            go.send(()).unwrap();
        }
        let answer = asked.await.unwrap();
        match ends {
            true => assert!(answer.starts_with("HTTP/1.1 200"), "{answer}"),
            false => {
                assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
                let told = r#"{"kind":"busy","message":"tyr is stopping"}"#;
                assert!(answer.contains(told), "{answer}");
            }
        }
        let ended = tokio::time::timeout(Duration::from_secs(30), run).await;
        ended.expect("the server goes on").unwrap().unwrap();
    }
}

/// <tyr-item id="b6f86f90-16b3-4695-8fca-e70f016ec934" type="unittest">
/// A reader opens a link in Review, its target changes on disk, and the review asked with the
/// hash that was read is answered as a conflict, so that the link still waits; asked again with
/// the hash the target has now, it is marked.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_review_of_a_text_not_read_is_refused() {
    let (_d, root) = example();
    let sys = root.join("requirements/system/brake.md");
    let change = |from: &str, to: &str| {
        let text = std::fs::read_to_string(&sys).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(&sys, text.replacen(from, to, 1)).unwrap();
    };
    change(
        "when the driver presses",
        "within 6 s when the driver presses",
    );
    let (port, token, _, _hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |op: &str, body: serde_json::Value| {
        let (b, path) = (bearer.clone(), format!("/api/v1/projects/_/ops/{op}"));
        blocking(move || {
            let a = http(
                port,
                "POST",
                &path,
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            );
            (
                a.status,
                serde_json::from_str::<serde_json::Value>(&a.body).unwrap_or_default(),
            )
        })
    };
    let show = serde_json::json!({"item": "SYS-BRK-1"});
    let mark = |v: &serde_json::Value| {
        serde_json::json!({"items": ["SW-BRK-1"], "to": "SYS-BRK-1", "link": "refines",
            "expected": v["result"]["hash"]})
    };
    let (_, was) = post("show", show.clone()).await;
    assert!(was["result"]["hash"].is_string(), "{was}");
    change("within 6 s when", "within 60 s, or never, when");
    let (status, v) = post("review", mark(&was)).await;
    assert_eq!(
        (status, &v["error"]["kind"]),
        (409, &"conflict".into()),
        "{v}"
    );
    // What the browser makes of it: its message comes in the web UI's words.
    let said = tyr_core::api::review::changed_while_read(
        "SYS-BRK-1",
        "conflict",
        v["error"]["message"].as_str().unwrap(),
    );
    assert_eq!(
        said.as_deref(),
        Some("SYS-BRK-1 changed while you read it: look again, then R")
    );
    let list = serde_json::json!({"list": true, "items": ["SW-BRK-1"]});
    let (_, v) = post("review", list.clone()).await;
    assert_eq!(v["result"]["links"][0]["state"], "suspect", "{v}");
    let (_, now) = post("show", show).await;
    let (status, v) = post("review", mark(&now)).await;
    assert_eq!(
        (status, &v["result"]["reviewed"]),
        (200, &true.into()),
        "{v}"
    );
    let (_, v) = post("review", list).await;
    assert_eq!(v["result"]["links"], serde_json::json!([]), "{v}");
}

/// <tyr-item id="e90baa8f-a4cb-4ac0-8044-04bef6dc571d" type="unittest">
/// A request to point the user at places is kept by the server: its status counts the
/// windows it was shown in (none before a window opens, then the one that opens later
/// and gets it with the others), a place whose item changes after it is marked "changed
/// since", and a request whose only place is a link that gets reviewed is settled as
/// "already reviewed" and goes stale, unless the user went there (then it waits for their
/// answer); each change is sent to the windows again. The same places pointed at again
/// replace the request, its marks reset. An answer for a place it does not have, and a
/// status asked with places, are refused.
/// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn requests_are_kept_and_marked() {
    let (_d, root) = example();
    // SYS-BRK-1 changed: the links to it wait for review.
    let sys = root.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    assert!(text.contains("when the driver presses"));
    std::fs::write(
        &sys,
        text.replacen("when the driver presses", "once the driver presses", 1),
    )
    .unwrap();
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let post = move |path: &'static str, body: String| {
        let b = bearer.clone();
        blocking(move || {
            let a = http(
                port,
                "POST",
                path,
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body,
            );
            (
                a.status,
                serde_json::from_str::<serde_json::Value>(&a.body).unwrap_or_default(),
            )
        })
    };
    let (_, v) = post("/api/v1/projects/_/ops/review", r#"{"list":true}"#.into()).await;
    let ends = |l: &serde_json::Value| {
        (
            l["item"]["id"].as_str().unwrap().to_string(),
            l["type"].as_str().unwrap().to_string(),
            l["target"]["id"].as_str().unwrap().to_string(),
        )
    };
    let links: Vec<_> = v["result"]["links"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["state"] == "suspect")
        .map(ends)
        .collect();
    assert!(links.len() >= 2, "{v}");
    let (from, ty, to) = links[0].clone();
    let (from2, _, to2) = links[1].clone();
    let mut rx = hub.subscribe(&Principal::local());
    let ask = |targets: serde_json::Value| {
        serde_json::json!({"from": "a test", "message": "Look", "targets": targets}).to_string()
    };
    let (status, a) = post(
        "/api/v1/point",
        ask(serde_json::json!([{"kind": "link", "item": from, "link_type": ty, "target": to}])),
    )
    .await;
    assert_eq!(status, 200, "{a}");
    assert_eq!(a["windows"], 0);
    let link_req = a["request"].as_str().unwrap().to_string();
    let (_, a) = post(
        "/api/v1/point",
        ask(serde_json::json!([{"kind": "item", "item": "SW-BRK-2", "note": "the second"}])),
    )
    .await;
    let item_req = a["request"].as_str().unwrap().to_string();
    // The user goes to this one, then reviews it: it stays theirs to answer.
    let (_, a) = post(
        "/api/v1/point",
        ask(serde_json::json!([{"kind": "link", "from": from2, "to": to2}])),
    )
    .await;
    assert!(a["request"].is_string(), "{a}");
    let seen_req = a["request"].as_str().unwrap().to_string();
    let (s, _) = post(
        "/api/v1/point/answer",
        serde_json::json!({"request": seen_req, "seen": 0}).to_string(),
    )
    .await;
    assert_eq!(s, 200);
    let status = |id: &str| {
        let id = id.to_string();
        let post = post.clone();
        async move {
            post(
                "/api/v1/point",
                serde_json::json!({"status": id}).to_string(),
            )
            .await
            .1
        }
    };
    let st = status(&link_req).await;
    assert_eq!(st["status"]["answer"], "open", "{st}");
    assert_eq!(st["status"]["windows_shown"], 0);
    assert!(
        st["text"].as_str().unwrap().contains("no UI was open"),
        "{st}"
    );
    // A window opens: it gets both, and they count it.
    assert_eq!(hub.points.for_new_window().len(), 3);
    assert_eq!(status(&link_req).await["status"]["windows_shown"], 1);
    // A place it does not have is refused.
    let (s, _) = post(
        "/api/v1/point/answer",
        serde_json::json!({"request": item_req, "seen": 5}).to_string(),
    )
    .await;
    assert_eq!(s, 400);
    // Read the requests sent again until `id` comes with `f` true.
    async fn sent(
        rx: &mut tokio::sync::broadcast::Receiver<Event>,
        id: &str,
        f: impl Fn(&tyr_core::api::point::PointRequest) -> bool,
    ) -> tyr_core::api::point::PointRequest {
        let wait = async {
            loop {
                if let Ok(Event::Point(r)) = rx.recv().await
                    && r.request == id
                    && f(&r)
                {
                    return r;
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), wait)
            .await
            .expect("the request sent again")
    }
    // The item changes: "changed since".
    let home = hub.home().id.clone();
    let (out, _) = hub
        .run(
            &home,
            "set",
            serde_json::json!({"item": "SW-BRK-2", "title": "Brake later"}),
            Source::Web,
            &Principal::local(),
        )
        .await;
    out.unwrap();
    let r = sent(&mut rx, &item_req, |r| r.marks[0].since.is_some()).await;
    assert_eq!(r.marks[0].since.as_deref(), Some("changed since"));
    assert_eq!(r.answer, tyr_core::api::point::Answer::Open);
    // Pointed at again: replaced, and compared with the item as it is now.
    let (_, a) = post(
        "/api/v1/point",
        ask(serde_json::json!([{"kind": "item", "item": "SW-BRK-2", "note": "the second"}])),
    )
    .await;
    assert_eq!(
        (a["replaced"].as_bool(), a["request"].as_str()),
        (Some(true), Some(item_req.as_str()))
    );
    let st = status(&item_req).await;
    assert!(st["status"]["places"][0].get("since").is_none(), "{st}");
    // The link is reviewed: settled, and the request goes stale.
    let (out, _) = hub
        .run(
            &home,
            "review",
            serde_json::json!({"items": [from], "to": to}),
            Source::Web,
            &Principal::local(),
        )
        .await;
    out.unwrap();
    let r = sent(&mut rx, &link_req, |r| r.marks[0].settled).await;
    assert_eq!(r.marks[0].since.as_deref(), Some("already reviewed"));
    assert_eq!(r.answer, tyr_core::api::point::Answer::Stale);
    let st = status(&link_req).await;
    assert_eq!(st["status"]["answer"], "stale", "{st}");
    let (out, _) = hub
        .run(
            &home,
            "review",
            serde_json::json!({"items": [from2], "to": to2}),
            Source::Web,
            &Principal::local(),
        )
        .await;
    out.unwrap();
    let r = sent(&mut rx, &seen_req, |r| r.marks[0].settled).await;
    assert_eq!(r.answer, tyr_core::api::point::Answer::Open);
    // Status and withdraw take no places.
    let (s, _) = post(
        "/api/v1/point",
        serde_json::json!({"status": seen_req, "item": "SW-BRK-1"}).to_string(),
    )
    .await;
    assert_eq!(s, 400);
}

/// <tyr-item id="f8887ad6-60b4-43eb-948d-6e07717c8cb5" type="unittest">
/// Every page carries a Content-Security-Policy that runs no inline script and loads and
/// connects only to the server itself (its fonts too), forbids framing, and sends no
/// referrer; the app's page itself has no inline script.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn pages_carry_a_policy() {
    let (_d, root) = example();
    let (port, ..) = serve(&root).await;
    let page = blocking(move || http(port, "GET", "/p/x/browse", &[], "")).await;
    assert_eq!(page.status, 200, "{}", page.head);
    let head = page.head.to_lowercase();
    let csp = head
        .lines()
        .find_map(|l| l.strip_prefix("content-security-policy: "))
        .unwrap_or_else(|| panic!("{head}"));
    assert!(
        csp.contains("script-src 'self' 'wasm-unsafe-eval';"),
        "{csp}"
    );
    assert!(!csp.contains("script-src 'self' 'unsafe-inline'"), "{csp}");
    assert!(csp.contains("connect-src 'self'"), "{csp}");
    assert!(csp.contains("font-src 'self'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert!(head.contains("referrer-policy: no-referrer"), "{head}");
    let index = include_str!("../../tyr-web/static/index.html");
    assert!(
        !index.contains("<script>") && !index.contains("type=\"module\">"),
        "{index}"
    );
}

/// <tyr-item id="a20bd142-5bd7-4be4-93e3-83c559b89743" type="unittest">
/// The images of a project are asked for with their sizes, or why one can't be shown, and
/// handed out with their type: only to someone signed in, only from the project named, no
/// other file, however its path is spelled; an SVG opened by itself runs nothing, and loads
/// nothing but the pictures and fonts its file holds. An unchanged one is answered 304.
/// <tyr-link type="verifies" target="76bea085-b95e-479e-9dfc-dd2706620ade"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn images_are_handed_out() {
    let (_d, root) = example();
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"20\"><script>x</script></svg>";
    std::fs::create_dir(root.join("requirements/a b")).unwrap();
    std::fs::write(root.join("requirements/a b/ü.svg"), svg).unwrap();
    std::fs::write(root.join("page.png"), "<html></html>").unwrap();
    let customer = root.parent().unwrap().join("brake-customer-reqs");
    std::fs::write(customer.join("theirs.svg"), svg).unwrap();
    let (port, token, ..) = serve(&root).await;
    blocking(move || {
        let bearer = format!("Bearer {token}");
        let signed = [
            ("Authorization", bearer.as_str()),
            ("Content-Type", "application/json"),
        ];
        let at = |project: &str, file: &str| format!("/api/v1/projects/{project}/images/{file}");
        let get = |path: &str| http(port, "GET", path, &signed, "");
        let ours = at("_", "requirements/a%20b/%C3%BC.svg?v=1");

        let ask = serde_json::json!({"of": [
            {"file": "requirements/overview.md", "addresses": ["a%20b/ü.svg", "no.png"]},
            {"file": "x.md", "addresses": ["page.png", "../brake-customer-reqs/theirs.svg"]},
        ]});
        let path = "/api/v1/projects/_/ops/images";
        let r = http(port, "POST", path, &signed, &ask.to_string());
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let says = &v["result"];
        assert_eq!(says[0]["shown"]["file"], "requirements/a b/ü.svg", "{v}");
        assert_eq!(says[0]["shown"]["width"], 30.0, "{v}");
        assert_eq!(says[1]["not"], "image not found: no.png");
        assert!(
            says[2]["not"]
                .as_str()
                .unwrap()
                .contains("page.png is not a PNG")
        );
        assert!(
            says[3]["not"]
                .as_str()
                .unwrap()
                .contains("not a file of the project")
        );

        for path in [ours.as_str(), &at("_", "none.png"), path] {
            let r = http(port, "GET", path, &[], "");
            assert_eq!((r.status, r.body.contains("<svg")), (401, false), "{path}");
        }
        let r = get(&ours);
        assert_eq!((r.status, r.body.as_str()), (200, svg), "{}", r.head);
        let head = r.head.to_lowercase();
        for line in [
            "content-type: image/svg+xml",
            "x-content-type-options: nosniff",
            // Nothing from an address: only `data:`, which is in the file.
            concat!(
                "content-security-policy: default-src 'none'; img-src data:; font-src data:; ",
                "style-src 'unsafe-inline'; sandbox",
            ),
            "cross-origin-resource-policy: same-origin",
            "cache-control: private, no-cache",
        ] {
            assert!(head.lines().any(|l| l == line), "{line}: {head}");
        }
        let tag = head.lines().find_map(|l| l.strip_prefix("etag: ")).unwrap();
        let again = [signed[0], ("If-None-Match", tag)];
        let r = http(port, "GET", &ours, &again, "");
        assert_eq!((r.status, r.body.as_str()), (304, ""));
        assert!(r.head.to_lowercase().contains("sandbox"), "{}", r.head);

        // Another project's image is that project's alone.
        assert_eq!(
            get(&at("tyr%2Fbrake-customer-reqs", "theirs.svg")).status,
            200
        );
        assert_eq!(get(&at("_", "theirs.svg")).status, 404);
        assert_eq!(get(&at("none", "theirs.svg")).status, 404);
        for file in [
            "../brake-customer-reqs/theirs.svg",
            "%2e%2e/brake-customer-reqs/theirs.svg",
            "..%2Fbrake-customer-reqs%2Ftheirs.svg",
            "%2E%2E%5Cbrake-customer-reqs%5Ctheirs.svg",
            "requirements/%2e%2e/%2e%2e/brake-customer-reqs/theirs.svg",
            "%2Fetc%2Fpasswd",
            "/etc/passwd",
            "tyr-model.yaml",
            "requirements/overview.md",
            "page.png",
            "page.png%00.svg",
            "%ff.png",
        ] {
            let r = get(&at("_", file));
            assert!((400..500).contains(&r.status), "{file}: {}", r.head);
            assert!(
                !r.body.contains("<svg") && !r.body.contains("<html>"),
                "{file}"
            );
        }
    })
    .await;
}

/// <tyr-item id="927e7e13-1c93-46e5-8af8-ff6fcab6d3df" type="unittest">
/// The app's files are checked again on each use: they carry an ETag of their bytes and
/// `no-cache`, and a request naming that ETag is answered 304 without the file. Fonts,
/// whose names never change, are served as fonts and kept for a year.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn assets_are_revalidated() {
    assert_eq!(etag(b"a", ""), etag(b"a", ""));
    assert_ne!(etag(b"a", ""), etag(b"b", ""));
    if !has_web() {
        return;
    }
    let (_d, root) = example();
    let (port, ..) = serve(&root).await;
    let first = blocking(move || http(port, "GET", "/tyr.css", &[], "")).await;
    assert_eq!(first.status, 200, "{}", first.head);
    let head = first.head.to_lowercase();
    assert!(head.contains("cache-control: no-cache"), "{head}");
    let tag = head
        .lines()
        .find_map(|l| l.strip_prefix("etag: "))
        .unwrap()
        .to_string();
    let again =
        blocking(move || http(port, "GET", "/tyr.css", &[("If-None-Match", &tag)], "")).await;
    assert_eq!(again.status, 304, "{}", again.head);
    assert!(again.body.is_empty());
    let font = blocking(move || {
        http(
            port,
            // HEAD: the body is binary, and only the head is checked.
            "HEAD",
            "/fonts/IBMPlexSans-Regular-Latin1.woff2",
            &[],
            "",
        )
    })
    .await;
    let head = font.head.to_lowercase();
    assert!(head.contains("content-type: font/woff2"), "{head}");
    assert!(head.contains("max-age=31536000, immutable"), "{head}");
}

/// <tyr-item id="a0d01d2e-55c7-4720-aebf-0ef8268bc74f" type="unittest">
/// The app's text and wasm are sent gzipped (with `Vary: Accept-Encoding` and an ETag of
/// their own) to a client that takes gzip, and inflated to the same bytes for one that
/// does not or refuses it with `q=0`; either answers 304 to its own ETag; fonts are
/// never compressed.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn assets_are_compressed() {
    let text = b"tyr tyr tyr tyr tyr tyr tyr tyr, a text that compresses".repeat(50);
    assert_eq!(gz::gunzip(&gz::gzip(&text)), text);
    assert_eq!(gz::gunzip(&gz::gzip(b"")), b"");
    assert!(gz::compressible("/tyr-web_bg.wasm") && gz::compressible("/tyr.css"));
    assert!(!gz::compressible("/fonts/a.woff2") && !gz::compressible("/icon.png"));
    let accepts = |v: &str| {
        let mut h = HeaderMap::new();
        h.insert(header::ACCEPT_ENCODING, HeaderValue::from_str(v).unwrap());
        accepts_gzip(&h)
    };
    assert!(accepts("gzip, deflate, br, zstd"));
    assert!(accepts("br;q=1.0, GZIP;q=0.5"));
    assert!(accepts("*"));
    assert!(!accepts("gzip;q=0, *"));
    assert!(!accepts("gzip; Q = 0.0"));
    assert!(!accepts("br, identity"));
    assert!(!accepts_gzip(&HeaderMap::new()));
    if !has_web() {
        return;
    }
    let (_d, root) = example();
    let (port, ..) = serve(&root).await;
    // An address of the app's own (the page, as index.html) too.
    for path in [
        "/tyr.css",
        "/tyr-web_bg.wasm",
        "/index.html",
        "/p/x/search?q=a",
    ] {
        let zipped = blocking(move || {
            http(
                port,
                "GET",
                path,
                &[("Accept-Encoding", "gzip, deflate, br")],
                "",
            )
        })
        .await;
        let plain = blocking(move || http(port, "GET", path, &[], "")).await;
        let refused =
            blocking(move || http(port, "GET", path, &[("Accept-Encoding", "gzip;q=0")], "")).await;
        let (zh, ph) = (zipped.head.to_lowercase(), plain.head.to_lowercase());
        assert!(zh.contains("content-encoding: gzip"), "{path}: {zh}");
        assert!(zh.contains("vary: accept-encoding"), "{path}: {zh}");
        assert!(!ph.contains("content-encoding"), "{path}: {ph}");
        assert!(ph.contains("vary: accept-encoding"), "{path}: {ph}");
        assert!(!refused.head.to_lowercase().contains("content-encoding"));
        assert!(zipped.bytes.len() < plain.bytes.len(), "{path}");
        assert_eq!(gz::gunzip(&zipped.bytes), plain.bytes, "{path}");
        assert_eq!(refused.bytes, plain.bytes, "{path}");
        let tag = |h: &str| {
            h.lines()
                .find_map(|l| l.strip_prefix("etag: "))
                .unwrap()
                .to_string()
        };
        let (ztag, ptag) = (tag(&zh), tag(&ph));
        assert!(ztag.ends_with("-gz\""), "{ztag}");
        assert_ne!(ztag, ptag);
        let again = blocking(move || {
            http(
                port,
                "GET",
                path,
                &[("Accept-Encoding", "gzip"), ("If-None-Match", &ztag)],
                "",
            )
        })
        .await;
        assert_eq!(again.status, 304, "{path}: {}", again.head);
        let again =
            blocking(move || http(port, "GET", path, &[("If-None-Match", &ptag)], "")).await;
        assert_eq!(again.status, 304, "{path}: {}", again.head);
    }
    // HEAD says the length of what GET would send, in either form.
    for (enc, gz) in [("gzip", true), ("identity", false)] {
        let head =
            blocking(move || http(port, "HEAD", "/tyr.css", &[("Accept-Encoding", enc)], "")).await;
        let get =
            blocking(move || http(port, "GET", "/tyr.css", &[("Accept-Encoding", enc)], "")).await;
        let h = head.head.to_lowercase();
        assert!(head.bytes.is_empty(), "{h}");
        assert_eq!(h.contains("content-encoding: gzip"), gz, "{h}");
        let length = format!("content-length: {}", get.bytes.len());
        assert!(h.contains(&length), "{h} / {length}");
    }
    let font = blocking(move || {
        http(
            port,
            "HEAD",
            "/fonts/IBMPlexSans-Regular-Latin1.woff2",
            &[("Accept-Encoding", "gzip")],
            "",
        )
    })
    .await;
    let head = font.head.to_lowercase();
    assert!(!head.contains("content-encoding"), "{head}");
    assert!(!head.contains("vary"), "{head}");
}

/// <tyr-item id="69cab424-7db4-419b-89f1-ee629812beb0" type="unittest">
/// tyr's icon is served as SVG before signing in, with the app or without it (whose
/// placeholder page names it too), also for a browser asking `/favicon.ico`. That page says how
/// to build the app.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_icon_is_served_before_sign_in() {
    assert!(PLACEHOLDER.contains(r#"<link rel="icon" type="image/svg+xml" href="/favicon.svg">"#));
    let (_d, root) = example();
    let (port, ..) = serve(&root).await;
    for path in ["/favicon.svg", "/favicon.ico"] {
        let icon = blocking(move || http(port, "GET", path, &[], "")).await;
        assert_eq!(icon.status, 200, "{path}: {}", icon.head);
        let head = icon.head.to_lowercase();
        assert!(head.contains("content-type: image/svg+xml"), "{head}");
        assert_eq!(
            icon.body,
            include_str!("../../tyr-web/static/favicon.svg"),
            "{path}"
        );
    }
    // Every address of the app: the app's page, or how to build it.
    assert!(PLACEHOLDER.contains("<code>cargo xtask web</code>"));
    for path in ["/", "/p/x/browse"] {
        let page = blocking(move || http(port, "GET", path, &[], "")).await;
        assert_eq!(page.status, 200, "{path}");
        let says = page.body.contains("<code>cargo xtask web</code>");
        assert_eq!(says, !has_web(), "{path}: {}", page.body);
    }
}

/// <tyr-item id="6088d085-eba8-466f-923c-e3359f40cb86" type="unittest">
/// A window open on the events counts while it answers; one that goes silent (put to
/// sleep, or gone without closing) is no longer counted after three pings.
/// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn silent_windows_are_not_counted() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    // A WebSocket opened by hand that never reads or answers again.
    let stream = blocking(move || {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!(
            "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut head = [0u8; 12];
        s.read_exact(&mut head).unwrap();
        assert_eq!(&head[9..12], b"101", "{}", String::from_utf8_lossy(&head));
        s
    })
    .await;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while hub.windows() == 0 && std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(hub.windows(), 1);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while hub.windows() == 1 && std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(hub.windows(), 0, "a silent window is still counted");
    drop(stream);
}

/// <tyr-item id="b47e2a91-3c6d-4f05-8e1a-92d0c5f7a3b6" type="unittest">
/// A request shared with other UIs keeps the id the first UI gave it.
///
/// A request another UI made the id of keeps that id; the same places held under an id
/// of this server's own take the given one as an alias, by which an answer and a status
/// find it; a malformed id is refused. An answer given here goes to the relay once, with
/// its aliases and marked relayed; a relayed answer is applied and not passed on again.
/// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn requests_shared_with_other_uis() {
    let (_d, root) = example();
    let relayed = Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
    let mut opts = Options::new(root.clone());
    let into = relayed.clone();
    opts.relay = Some(Arc::new(move |a: &serde_json::Value| {
        into.lock().unwrap().push(a.clone())
    }));
    let server = Server::bind(opts, None).await.unwrap();
    let (port, token, hub) = (
        server.addr.port(),
        server.auth.token.clone(),
        server.hub.clone(),
    );
    tokio::spawn(server.run());
    let bearer = format!("Bearer {token}");
    let post = move |path: &'static str, body: serde_json::Value| {
        let b = bearer.clone();
        blocking(move || {
            let a = http(
                port,
                "POST",
                path,
                &[("Authorization", &b), ("Content-Type", "application/json")],
                &body.to_string(),
            );
            (
                a.status,
                serde_json::from_str::<serde_json::Value>(&a.body).unwrap_or_default(),
            )
        })
    };
    let ask = |request: Option<&str>, item: &str| {
        let mut v = serde_json::json!({"from": "a test", "item": item});
        if let Some(r) = request {
            v["request"] = serde_json::json!(r);
        }
        v
    };
    // A given id is used.
    let (s, a) = post("/api/v1/point", ask(Some("0123456789ab"), "SW-BRK-1")).await;
    assert_eq!(
        (s, a["request"].as_str()),
        (200, Some("0123456789ab")),
        "{a}"
    );
    // Malformed ids are refused.
    for bad in ["0123", "0123456789AB", "0123456789az"] {
        let (s, a) = post("/api/v1/point", ask(Some(bad), "SW-BRK-1")).await;
        assert_eq!(s, 400, "{bad}: {a}");
    }
    // Held under its own id, the same places asked with another id take it as an alias.
    let (_, a) = post("/api/v1/point", ask(None, "SW-BRK-2")).await;
    let own = a["request"].as_str().unwrap().to_string();
    let (_, a) = post("/api/v1/point", ask(Some("ffffffffffff"), "SW-BRK-2")).await;
    assert_eq!(a["request"].as_str(), Some(own.as_str()), "{a}");
    assert_eq!(a["replaced"], true);
    assert_eq!(hub.points.all().len(), 2);
    let (s, st) = post(
        "/api/v1/point",
        serde_json::json!({"status": "ffffffffffff"}),
    )
    .await;
    assert_eq!(
        (s, &st["status"]["request"]),
        (200, &serde_json::json!(own))
    );
    // An answer given here is relayed once, with the alias.
    let (s, _) = post(
        "/api/v1/point/answer",
        serde_json::json!({"request": own, "seen": 0}),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(
        relayed.lock().unwrap().clone(),
        vec![serde_json::json!({
            "request": own, "also": ["ffffffffffff"], "seen": 0, "relayed": true
        })]
    );
    // A relayed answer, naming the request by the other UI's id, is applied, not passed on.
    let (s, _) = post(
        "/api/v1/point/answer",
        serde_json::json!({
            "request": "eeeeeeeeeeee", "also": ["ffffffffffff"],
            "answer": "done", "relayed": true
        }),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(relayed.lock().unwrap().len(), 1);
    let (_, st) = post("/api/v1/point", serde_json::json!({"status": own})).await;
    assert_eq!(st["status"]["answer"], "done", "{st}");
}

/// <tyr-item id="486c2e8d-f327-4568-be73-8a889bd4925d" type="unittest">
/// Two states of 100,000 file times compare in one pass: the changed, added and removed
/// files are found, in that order, and a written state takes the written file's new time
/// and keeps every other file's time from before, each in a few seconds at most.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// </tyr-item>
#[test]
fn file_times_compare_in_linear_time() {
    use crate::hub::changed_files;
    use std::time::SystemTime;
    use tyr_core::disk::{DiskState, Entry, Kind};
    // Paths only: nothing is created there.
    let root = Path::new("/no-such-dir").join("p");
    let at = |s: u64| {
        Some((
            SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(s),
            9,
        ))
    };
    let path = |i: usize| {
        root.join(format!("d{:04}", i / 100))
            .join(format!("f{i:05}.md"))
    };
    let file = |path, stamp| Entry {
        path,
        stamp,
        kind: Kind::Other,
        member: 0,
        racy: false,
    };
    let old: Vec<Entry> = (0..100_000).map(|i| file(path(i), at(i as u64))).collect();
    let mut new = old.clone();
    let changed = new.iter().position(|e| e.path == path(500)).unwrap();
    new[changed].stamp = at(1_000_000);
    new.retain(|e| e.path != path(700));
    new.push(file(root.join("d0007").join("g.md"), at(5)));
    let old = DiskState::from_entries(old);
    let limit = std::time::Duration::from_secs(10);

    let t = std::time::Instant::now();
    let (files, elsewhere) = changed_files(&old, &DiskState::from_entries(new.clone()), &root);
    assert!(!elsewhere);
    assert!(t.elapsed() < limit, "{:?}", t.elapsed());
    assert_eq!(files, ["d0005/f00500.md", "d0007/g.md", "d0007/f00700.md"]);

    let written = path(100);
    let i = new.iter().position(|e| e.path == written).unwrap();
    new[i].stamp = at(2_000_000);
    let new = DiskState::from_entries(new);
    let t = std::time::Instant::now();
    let read = old.as_written(new.clone(), std::slice::from_ref(&written));
    assert!(t.elapsed() < limit, "{:?}", t.elapsed());
    let stamp = |p: &Path| read.get(p).unwrap().stamp;
    assert_eq!(stamp(&written), at(2_000_000), "the written file");
    assert_eq!(stamp(&path(500)), at(500), "another program's change");
    assert_eq!(stamp(&root.join("d0007").join("g.md")), None, "a new file");
    assert_eq!(read.entries().len(), new.entries().len());
    assert!((read.entries().iter().map(|e| &e.path)).eq(new.entries().iter().map(|e| &e.path)));
}

/// <tyr-item id="e89e9386-e9f1-4fc0-9ed4-78ae48932f4f" type="unittest">
/// A file or directory opened, read or closed after reading does not wake the watcher; a
/// file created, modified, removed or closed after writing does, and so does an event of
/// no known kind or one saying that events were lost.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[test]
fn only_changes_wake_the_watcher() {
    use notify::event::{AccessKind, AccessMode, CreateKind, DataChange, Flag};
    use notify::event::{ModifyKind, RemoveKind};
    use notify::{Event, EventKind};
    let quiet = [
        EventKind::Access(AccessKind::Open(AccessMode::Any)),
        EventKind::Access(AccessKind::Read),
        EventKind::Access(AccessKind::Close(AccessMode::Read)),
        EventKind::Access(AccessKind::Any),
    ];
    for kind in quiet {
        assert!(!watch::wakes(&Event::new(kind)), "{kind:?}");
    }
    let changes = [
        EventKind::Create(CreateKind::File),
        EventKind::Modify(ModifyKind::Data(DataChange::Any)),
        EventKind::Remove(RemoveKind::Folder),
        EventKind::Access(AccessKind::Close(AccessMode::Write)),
        EventKind::Any,
        EventKind::Other,
    ];
    for kind in changes {
        assert!(watch::wakes(&Event::new(kind)), "{kind:?}");
    }
    let lost = Event::new(EventKind::Access(AccessKind::Any)).set_flag(Flag::Rescan);
    assert!(watch::wakes(&lost));
}

/// <tyr-item id="f836d245-8854-429c-9c69-b731277bdb9d" type="unittest">
/// With the poll out of the way, reading every directory and file of a project again and
/// again for a second, as the rescan's own walk and other programs do, rescans nothing; a
/// file written then is rescanned without waiting for the poll.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn reads_do_not_wake_the_watcher() {
    use std::sync::atomic::Ordering::SeqCst;
    use std::time::{Duration, Instant};
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let hour = Duration::from_secs(3600);
    watch::start_polling_every(hub.clone(), hour, hour, true);
    // The first tick rescans at once and arms the watcher; then wait until the count stays
    // put (a watcher may still report the files copied just before it started).
    let count = || hub.rescans.load(SeqCst);
    for _ in 0..40 {
        let c = count();
        tokio::time::sleep(Duration::from_millis(500)).await;
        if c > 0 && count() == c {
            break;
        }
    }
    let before = count();
    assert!(before > 0, "the first tick did not rescan");

    fn read_all(dir: &Path) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                read_all(&e.path());
            } else {
                let _ = std::fs::read(e.path()).unwrap();
            }
        }
    }
    // Fewer reads than Linux keeps events of (16,384, one or two for each file or directory
    // opened), however late the watcher takes them: past that it loses some, and the server
    // rightly walks, since one of them may have been a write.
    let r = root.clone();
    blocking(move || {
        for _ in 0..100 {
            read_all(&r);
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(), before, "reading the files woke the watcher");

    let f = root.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, format!("{text}\nOne more paragraph.\n")).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while count() == before && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(count() > before, "a written file did not wake the watcher");
}

/// <tyr-item id="f4a6ca8e-24fc-4877-b8b5-d518dd33f2b7" type="unittest">
/// The watcher looks again at which directories to watch only when files or directories
/// came or went: not after a rescan that found nothing, nor after a file changed in
/// place, but after a new directory with a file, which it then watches.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn directories_are_listed_again_only_when_they_change() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let listed = hub.listed();
    hub.rescan(Source::Disk).await;
    assert_eq!(hub.listed(), listed, "a rescan that found nothing");

    std::thread::sleep(std::time::Duration::from_millis(20));
    let f = root.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, format!("{text}\nOne more paragraph.\n")).unwrap();
    let mut rx = hub.subscribe(&Principal::local());
    hub.rescan(Source::Disk).await;
    assert!(rx.try_recv().is_ok(), "the edit was not read");
    assert_eq!(hub.listed(), listed, "a file changed in place");

    let new = root.join("requirements/notes");
    std::fs::create_dir(&new).unwrap();
    std::fs::write(new.join("notes.md"), "# Notes\n").unwrap();
    hub.rescan(Source::Disk).await;
    assert_ne!(hub.listed(), listed, "a new directory");
    assert!(hub.watched().contains(&new));
}

/// <tyr-item id="495a2ae0-293c-4dfa-9bbc-9ed73605182b" type="unittest">
/// The watcher watches each directory once while nothing comes or goes; a directory that
/// cannot be watched yet is tried again on every tick until it can, one removed or renamed
/// is watched again, and one no longer scanned is unwatched.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn missing_directories_are_watched_when_they_can_be() {
    use std::cell::RefCell;
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let software = root.join("requirements/software");
    let fails = RefCell::new(vec![software.clone()]);
    let (tried, unwatched) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let mut watches = watch::Watches::default();
    let mut arm = |dropped: Vec<PathBuf>| {
        tried.borrow_mut().clear();
        watches.arm(
            &hub,
            dropped,
            &mut |d: &Path| {
                tried.borrow_mut().push(d.to_path_buf());
                !fails.borrow().contains(&d.to_path_buf())
            },
            &mut |d: &Path| unwatched.borrow_mut().push(d.to_path_buf()),
        );
        tried.borrow().clone()
    };
    let first = arm(vec![]);
    assert!(
        first.contains(&root) && first.contains(&software),
        "{first:?}"
    );
    assert_eq!(
        arm(vec![]),
        vec![software.clone()],
        "only the missing one again"
    );
    fails.borrow_mut().clear();
    assert_eq!(arm(vec![]), vec![software.clone()]);
    assert_eq!(
        arm(vec![]),
        Vec::<PathBuf>::new(),
        "nothing while nothing changes"
    );
    assert_eq!(
        arm(vec![software.clone()]),
        vec![software.clone()],
        "removed"
    );

    std::fs::remove_dir_all(&software).unwrap();
    hub.rescan(Source::Disk).await;
    arm(vec![]);
    assert!(
        unwatched.borrow().contains(&software),
        "{:?}",
        unwatched.borrow()
    );
}

/// An item in a Markdown file, with this id.
fn tagged(id: &str) -> String {
    format!(
        "# Notes\n\n```xml tyr\n<tyr-item id=\"{id}\" type=\"sw-req\">\n```\n\n### A note\n\n\
         The note shall be seen.\n\n```xml tyr\n</tyr-item>\n```\n"
    )
}

/// The ids of the items a `changed` event since the last call added, if one came.
fn added(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Option<Vec<String>> {
    let mut out = None;
    while let Ok(e) = rx.try_recv() {
        if let Event::Changed { items, .. } = e {
            out.get_or_insert_with(Vec::new).extend(items.added);
        }
    }
    out
}

/// <tyr-item id="3c1d9a7e-52f4-4b8a-9e06-d4b7f2a1c835" type="unittest">
/// The server's look sees a file with tags edited and a file added at once, but not a
/// file without tags that gains its first one in place, unless a watcher's event names
/// it (by any spelling of its path); the walk finds that one.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn looks_at_known_files_and_walks_for_new_ones() {
    use crate::hub::Scan;
    use std::collections::BTreeSet;
    let (_d, root) = example();
    let reqs = root.join("requirements");
    let (a, b) = (reqs.join("a.md"), reqs.join("b.md"));
    std::fs::write(&a, "# A\n").unwrap();
    std::fs::write(&b, "# B\n").unwrap();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let look = |paths: &[&Path]| Scan::Look(paths.iter().map(|p| p.to_path_buf()).collect());

    // A file without tags gains one in place: a look misses it, unless named.
    let id_a = "0b6c8e2a-7d41-4f39-a5c2-1e9d3b7f6a01";
    std::fs::write(&a, tagged(id_a)).unwrap();
    hub.rescan_by(Source::Disk, "", look(&[])).await;
    assert_eq!(added(&mut rx), None, "a look stats no file without tags");
    hub.rescan_by(Source::Disk, "", look(&[&a])).await;
    assert_eq!(
        added(&mut rx),
        Some(vec![id_a.to_string()]),
        "named by an event"
    );

    // Another one, found by the walk.
    let id_b = "0b6c8e2a-7d41-4f39-a5c2-1e9d3b7f6a02";
    std::fs::write(&b, tagged(id_b)).unwrap();
    hub.rescan_by(Source::Disk, "", look(&[])).await;
    assert_eq!(added(&mut rx), None);
    hub.rescan_by(Source::Disk, "", Scan::Walk).await;
    assert_eq!(added(&mut rx), Some(vec![id_b.to_string()]), "the walk");

    // Now known: an edit shows at the next look.
    std::fs::write(&b, tagged(id_b).replace("seen", "seen at once")).unwrap();
    hub.rescan_by(Source::Disk, "", look(&[])).await;
    assert!(added(&mut rx).is_some(), "a known file edited");

    // A new file: its directory changed, so the look walks.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let id_c = "0b6c8e2a-7d41-4f39-a5c2-1e9d3b7f6a03";
    std::fs::write(reqs.join("c.md"), tagged(id_c)).unwrap();
    hub.rescan_by(Source::Disk, "", Scan::Look(BTreeSet::new()))
        .await;
    assert_eq!(added(&mut rx), Some(vec![id_c.to_string()]), "a new file");

    // Named by another spelling of its path (FSEvents gives canonical ones): walked.
    #[cfg(unix)]
    {
        let d = reqs.join("d.md");
        std::fs::write(&d, "# D\n").unwrap();
        hub.rescan_by(Source::Disk, "", Scan::Walk).await;
        let alias = root.parent().unwrap().join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        let id_d = "0b6c8e2a-7d41-4f39-a5c2-1e9d3b7f6a05";
        std::fs::write(&d, tagged(id_d)).unwrap();
        let named = alias.join("requirements/d.md");
        hub.rescan_by(Source::Disk, "", look(&[&named])).await;
        assert_eq!(
            added(&mut rx),
            Some(vec![id_d.to_string()]),
            "another spelling"
        );
    }
}

/// <tyr-item id="a4e2f9c1-0d6b-4e57-8b3a-95c7d1e4f2b6" type="unittest">
/// The watcher walks the tree as often as it is told: with the look and the watcher out of
/// the way and a walk every 300 ms, a file without tags that gains its first one in place
/// shows within seconds; the walk is every 15 s unless the options say otherwise.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn the_walk_comes_as_often_as_set() {
    use std::time::{Duration, Instant};
    assert_eq!(
        Options::new(PathBuf::new()).walk_every,
        Duration::from_secs(15)
    );
    let (_d, root) = example();
    let a = root.join("requirements/a.md");
    std::fs::write(&a, "# A\n").unwrap();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let hour = Duration::from_secs(3600);
    watch::start_polling_every(hub.clone(), hour, Duration::from_millis(300), false);
    let id = "0b6c8e2a-7d41-4f39-a5c2-1e9d3b7f6a04";
    std::fs::write(&a, tagged(id)).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let mut seen = Vec::new();
    while seen.is_empty() && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(50)).await;
        seen = added(&mut rx).unwrap_or_default();
    }
    assert_eq!(seen, [id], "not found by the walk");
}

/// <tyr-item id="b2d7e4a9-6c13-4f58-8e0b-1a9c5d3f7e46" type="unittest">
/// A rescan after a file with tags changed reads that file and, the first time, the other
/// files with tags, not every file of a scanned type, and serves what a full scan finds;
/// it keeps their parses, so that the next rescan reads only the file that changed.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_rescan_reads_only_changed_files() {
    use crate::hub::Scan;
    let (d, root) = example();
    // Many files without tags, which a full scan reads.
    let filler = "Prose without tags. ".repeat(200);
    for i in 0..20 {
        std::fs::write(root.join(format!("requirements/prose{i}.md")), &filler).unwrap();
    }
    // A file is given a past time: its parse is reused only once its time lies 2 s
    // before it was read.
    let past = |f: &std::path::Path, secs: u64| {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
        let file = std::fs::File::options().write(true).open(f).unwrap();
        file.set_modified(t).unwrap();
    };
    fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                files(&e.path(), out);
            } else {
                out.push(e.path());
            }
        }
    }
    let mut all = Vec::new();
    files(d.path(), &mut all);
    for f in &all {
        past(f, 60);
    }
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, false, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let f = root.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("### ", "### Then ", 1)).unwrap();
    past(&f, 30);
    let mut rx = hub.subscribe(&Principal::local());
    hub.rescan_by(Source::Disk, "", Scan::Look(Default::default()))
        .await;
    assert!(matches!(rx.try_recv(), Ok(Event::Changed { .. })));
    let (ws, _) = hub.home().workspace().unwrap();
    let full = tyr_core::api::Snapshot::load(&root).unwrap();
    let p = ws.project();
    assert!(
        p.bytes_scanned * 4 < full.project.bytes_scanned,
        "read {} of {} bytes",
        p.bytes_scanned,
        full.project.bytes_scanned
    );
    let titles = |p: &tyr_core::scan::Project| -> Vec<String> {
        p.items
            .iter()
            .map(|i| format!("{} {}", i.id, i.title))
            .collect()
    };
    assert_eq!(titles(p), titles(&full.project));
    assert_eq!(p.files_scanned, full.project.files_scanned);
    assert_eq!(p.parses.len(), p.known_files.len());

    // The next rescan reads only the file that changed.
    let sys = root.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(&sys, text.replacen("### ", "### Now ", 1)).unwrap();
    past(&sys, 20);
    hub.rescan_by(Source::Disk, "", Scan::Look(Default::default()))
        .await;
    assert!(matches!(rx.try_recv(), Ok(Event::Changed { .. })));
    let (ws, _) = hub.home().workspace().unwrap();
    let full = tyr_core::api::Snapshot::load(&root).unwrap();
    let p = ws.project();
    assert_eq!(p.bytes_scanned, std::fs::metadata(&sys).unwrap().len());
    assert_eq!(titles(p), titles(&full.project));
}

/// <tyr-item id="94ff951d-37ab-4ef4-94eb-53ee08f40a3c" type="unittest">
/// A write through the server that waits for the project's write lock, held by another
/// writer, sends a `waiting` event naming the holder by pid, and writes once the lock is
/// free.
/// <tyr-link type="verifies" target="968627a8-cf9e-4104-bc7a-e4ac76f8c148"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_waiting_for_the_lock_says_so() {
    let (_d, root) = example();
    let (_, _, _, hub) = serve(&root).await;
    let home = hub.home();
    let mut rx = hub.subscribe(&Principal::local());
    let held = tyr_core::lock::WriteLock::acquire(&root).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        drop(held);
    });
    let args = serde_json::json!({"item": "SW-BRK-1", "title": "Brake later"});
    let (out, _) = hub
        .run(&home.id, "set", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    release.join().unwrap();
    let mut said = None;
    while let Ok(e) = rx.try_recv() {
        if let Event::Waiting { project, message } = e {
            said = Some((project, message));
        }
    }
    let (project, message) = said.expect("no waiting event");
    assert_eq!(project, home.id);
    let pid = std::process::id();
    assert!(
        message.starts_with(&format!(
            "waiting for another write of this tyr to this project (pid {pid}: "
        )),
        "{message}"
    );
}

/// <tyr-item id="48ffe87a-e84f-4d07-a61a-9915a1cf0b09" type="unittest">
/// Every answer of the server, a refusal too, names its instance in `tyr-instance`, so
/// that a client tells it from another program on its port before sending a token.
/// <tyr-link type="verifies" target="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn every_answer_names_the_instance() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let named = format!("{INSTANCE_HEADER}: {}", hub.instance);
    let bearer = format!("Bearer {token}");
    let (refused, hello) = blocking(move || {
        let refused = http(port, "GET", "/api/v1/hello", &[], "");
        let hello = http(
            port,
            "GET",
            "/api/v1/hello",
            &[("Authorization", &bearer)],
            "",
        );
        (refused, hello)
    })
    .await;
    assert_eq!((refused.status, hello.status), (401, 200));
    for a in [refused, hello] {
        assert!(a.head.to_lowercase().contains(&named), "{}", a.head);
    }
}

/// <tyr-item id="133c8b4c-9456-453a-b9ff-c6eca7ea157a" type="unittest">
/// A read that looks first (MCP over HTTP) sees a file changed a moment before: an item
/// written into a file without tags that the watcher has named, before the watcher's
/// rescan; a read that does not look (the web API, which the events keep up to date)
/// answers from the snapshot as published.
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_looks_first_sees_a_named_file() {
    let (_d, root) = example();
    let notes = root.join("requirements/notes.md");
    std::fs::write(&notes, "# Notes\n").unwrap();
    let hub = Arc::new(
        blocking({
            let root = root.clone();
            move || Hub::open(&root, false, false, Locations::default()).unwrap()
        })
        .await,
    );
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let id = "5f0e2d4c-9b8a-4c71-a3e6-0d1f2b7c8e95";
    std::fs::write(
        &notes,
        format!(
            "# Notes\n\n```xml tyr\n<tyr-item id=\"{id}\" type=\"note\">\n```\n\n\
             A note.\n\n```xml tyr\n</tyr-item>\n```\n"
        ),
    )
    .unwrap();
    let show = || serde_json::json!({ "item": id });
    let home = hub.home().id.clone();
    let agent = Principal::agent();
    let by = |look| crate::By {
        source: Source::Mcp,
        who: &agent,
        look,
        form: false,
        access: None,
        saw: Default::default(),
    };
    // Not looked at: the snapshot as published.
    let (out, _) = hub
        .run_then(&home, "show", show(), &by(false), |o| o.to_json())
        .await;
    assert!(out.is_err(), "{out:?}");
    // Looked at, but the file is not known to hold tags and no watcher named it.
    let (out, _) = hub
        .run_then(&home, "show", show(), &by(true), |o| o.to_json())
        .await;
    assert!(out.is_err(), "{out:?}");
    // Named by the watcher: read.
    hub.pending.lock().unwrap().insert(notes.clone());
    let (out, _) = hub
        .run_then(&home, "show", show(), &by(true), |o| o.to_json())
        .await;
    assert!(out.is_ok(), "{out:?}");
}

/// <tyr-item id="3851c0d2-8961-4360-9744-0628284f69a2" type="unittest">
/// Of two pins made at once, the list sent last has both: one made while the first's list is
/// read and not sent yet is sent after it.
/// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
/// </tyr-item>
#[test]
fn the_list_of_pins_sent_last_is_the_newest() {
    let (_d, root) = example();
    let hub = &Hub::open(&root, true, false, Locations::default()).unwrap();
    let mut rx = hub.subscribe(&Principal::local());
    let home = hub.home().id.clone();
    let pin = &|item: &str| {
        let (ws, _) = hub.home().workspace().unwrap();
        let args = tyr_core::api::pins::PinArgs {
            items: vec![item.into()],
            at: None,
        };
        tyr_core::api::pins::pin(&ws, &args).unwrap();
    };
    pin("SW-BRK-1");
    let second = std::sync::Once::new();
    std::thread::scope(|threads| {
        hub.pins_written_by(&|| {
            second.call_once(|| {
                let (done, sent) = std::sync::mpsc::channel();
                threads.spawn(move || {
                    pin("SW-BRK-2");
                    hub.pins_written();
                    let _ = done.send(());
                });
                // Sent now only if nothing keeps it waiting.
                let _ = sent.recv_timeout(std::time::Duration::from_millis(500));
            });
        });
    });
    let mut last = Vec::new();
    while let Ok(e) = rx.try_recv() {
        if let Event::Pins { project, list } = e
            && project == home
        {
            last = list.pins.iter().map(|p| p.name()).collect();
        }
    }
    assert_eq!(last, ["SW-BRK-1", "SW-BRK-2"]);
}

/// <tyr-item id="f7721091-0714-4704-8a7f-2e406727c9f8" type="unittest">
/// A pin through the hub, on a read-only server too, in the opened project or in its
/// external project, sends `pins` for every served project, each with the one list as it
/// names it, and no `changed` nor a new revision, and the next look sends nothing; a pin
/// another front end writes to the opened project's file is sent by the next look, once,
/// for both projects; one written to the external's own file (opened on its own) sends
/// nothing.
/// <tyr-link type="verifies" target="4c7238a1-f62f-4e70-83de-aac6670f91f1"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn pins_become_events() {
    let (_d, root) = example();
    let r2 = root.clone();
    let hub = Arc::new(
        blocking(move || Hub::open(&r2, true, false, Locations::default()).unwrap()).await,
    );
    {
        let h = hub.clone();
        blocking(move || h.settle()).await;
    }
    let mut rx = hub.subscribe(&Principal::local());
    let home = hub.home().id.clone();
    let ext = "tyr/brake-customer-reqs";
    let look = || hub.rescan_by(Source::Disk, "", crate::hub::Scan::Look(Default::default()));
    // The `pins` events sent now: each project's list, by name.
    let mut sent = || {
        let mut out = std::collections::BTreeMap::new();
        while let Ok(e) = rx.try_recv() {
            match e {
                Event::Pins { project, list } => {
                    let names = (list.pins.iter()).map(|p| p.name()).collect::<Vec<_>>();
                    assert!(out.insert(project, names).is_none(), "sent twice");
                }
                other => panic!("not a pins event: {other:?}"),
            }
        }
        out
    };
    let both = |h: &[&str], e: &[&str]| {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        std::collections::BTreeMap::from([(home.clone(), v(h)), (ext.to_string(), v(e))])
    };
    let args = serde_json::json!({"items": ["SW-BRK-1"]});
    let first = hub.home().revision();
    let (out, rev) = hub
        .run(&home, "pin", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    assert_eq!(rev, first, "a pin is no change of the project");
    assert_eq!(sent(), both(&["SW-BRK-1"], &["tyr/brake-example:SW-BRK-1"]));
    look().await;
    assert!(sent().is_empty(), "an echo of the pin");
    // Pinned while looking at the external project: the same list.
    let args = serde_json::json!({"items": ["CUS-BRK-2"]});
    let (out, _) = hub
        .run(ext, "pin", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    assert_eq!(
        sent(),
        both(
            &["SW-BRK-1", "tyr/brake-customer-reqs:CUS-BRK-2"],
            &["tyr/brake-example:SW-BRK-1", "CUS-BRK-2"]
        )
    );

    // Another front end (the command line) pins.
    let r3 = root.clone();
    blocking(move || {
        let ws = tyr_core::api::Workspace::open(&r3, tyr_core::api::Access::ReadOnly).unwrap();
        let args = tyr_core::api::pins::PinArgs {
            items: vec!["SYS-BRK-1".into()],
            at: None,
        };
        tyr_core::api::pins::pin(&ws, &args).unwrap();
        // The external opened on its own: its own list, not watched.
        let alone = r3.parent().unwrap().join("brake-customer-reqs");
        let ws = tyr_core::api::Workspace::open(&alone, tyr_core::api::Access::ReadOnly).unwrap();
        let args = tyr_core::api::pins::PinArgs {
            items: vec!["CUS-BRK-1".into()],
            at: None,
        };
        tyr_core::api::pins::pin(&ws, &args).unwrap();
    })
    .await;
    look().await;
    let got = sent();
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[&home].last().unwrap(), "SYS-BRK-1");
    assert_eq!(got[ext].last().unwrap(), "tyr/brake-example:SYS-BRK-1");
    assert!(!got[ext].iter().any(|n| n.contains("CUS-BRK-1")), "{got:?}");
    look().await;
    assert!(sent().is_empty(), "sent twice");
    let args = serde_json::json!({"all": true});
    let (out, _) = hub
        .run(ext, "unpin", args, Source::Web, &Principal::local())
        .await;
    out.unwrap();
    assert_eq!(sent(), both(&[], &[]));
}

/// <tyr-item id="9eb613a8-da98-4ca7-9e22-e7d52a5cc41d" type="unittest">
/// A read that looks first does not wait for the writes: the temporary file of a
/// published write, still named by the watcher, is passed over while the next write holds
/// the gate, and a file a write wrote and has not yet published holds the read up only
/// until that write lets the gate go; the read then sees it as published, not waiting for
/// the gate behind a write queued before it.
/// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_looks_first_does_not_wait_for_writes() {
    use std::time::Duration;
    let (_d, root) = example();
    let hub = Arc::new(
        blocking({
            let root = root.clone();
            move || Hub::open(&root, false, false, Locations::default()).unwrap()
        })
        .await,
    );
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let home = hub.home();
    let read = |hub: Arc<Hub>| async move {
        let id = hub.home().id.clone();
        let by = crate::By {
            source: Source::Mcp,
            who: &Principal::agent(),
            look: true,
            form: false,
            access: None,
            saw: Default::default(),
        };
        let args = serde_json::json!({ "item": "SW-BRK-1" });
        let (out, _) = hub.run_then(&id, "show", args, &by, |o| o.to_json()).await;
        out.unwrap().to_string()
    };
    let limit = Duration::from_secs(5);
    let sw = root.join("requirements/software/brake-sw.md");
    let tmp = sw.with_file_name(format!(".brake-sw.md.tyr-{}.tmp", std::process::id()));
    // A write as `edit::write_atomic` makes it, the watcher naming its files.
    let write = |from: &str, to: &str| {
        let text = std::fs::read_to_string(&sw).unwrap();
        std::fs::write(&tmp, text.replace(from, to)).unwrap();
        std::fs::rename(&tmp, &sw).unwrap();
        hub.pending
            .lock()
            .unwrap()
            .extend([tmp.clone(), sw.clone()]);
    };
    let publish = || {
        let (h, p) = (hub.clone(), home.clone());
        let look = crate::hub::Scan::Look(Default::default());
        blocking(move || {
            let round = Round::new(&h.shared);
            h.rescan_one_by(&p, Source::Mcp, "the agent (MCP)", &look, &round, &|| {})
        })
    };
    // A write published; the next one holds the gate. Its temporary file, gone, is still
    // named by the watcher: passed over.
    write("a safety review", "a safety review now");
    publish().await;
    let gate = hub.enter().await;
    let shown = tokio::time::timeout(limit, read(hub.clone()))
        .await
        .expect("waited for the gate");
    assert!(shown.contains("safety review now"), "{shown}");
    // Another write waits for the gate; that one writes: a read now waits for it to be
    // published, not for the other.
    let next = tokio::spawn({
        let h = hub.clone();
        async move { h.enter().await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    write("a safety review now", "a safety review now, twice");
    let reading = tokio::spawn(read(hub.clone()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !reading.is_finished(),
        "read before the write was published"
    );
    // Published, as a write publishes what it wrote, and the gate let go: the other write
    // holds it now, and the read answers.
    publish().await;
    drop(gate);
    let next = next.await.unwrap();
    let shown = tokio::time::timeout(limit, reading)
        .await
        .expect("waited for the next write")
        .unwrap();
    assert!(shown.contains("safety review now, twice"), "{shown}");
    drop(next);
}

/// <tyr-item id="a7ccdbc4-02bd-4b98-9646-ad970e6d6bfd" type="unittest">
/// A write through the server whose lock cannot be taken answers the web UI with status 500
/// and the error kind `io`, saying why, and changes no file; it writes once the lock can be
/// taken. Reads go on.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_without_its_lock_is_refused() {
    let (_d, root) = example();
    let (port, token, _, _hub) = serve(&root).await;
    let file = root.join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&file).unwrap();
    let key = tyr_core::lock::root_key(&root);
    let lock = (tyr_core::lock::runtime_dir().unwrap()).join(format!("{key}.lock"));
    // A directory in the lock file's place: it cannot be opened.
    std::fs::create_dir(&lock).unwrap();
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str, body: &'static str| {
        let (path, bearer) = (format!("/api/v1/projects/_/ops/{op}"), bearer.clone());
        blocking(move || {
            let json = ("Content-Type", "application/json");
            http(
                port,
                "POST",
                &path,
                &[("Authorization", &bearer), json],
                body,
            )
        })
    };
    let write = r#"{"item": "SW-BRK-1", "title": "Unlocked"}"#;
    let refused = ask("set", write).await;
    let read = ask("show", r#"{"item": "SW-BRK-1"}"#).await;
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    std::fs::remove_dir(&lock).unwrap();
    let written = ask("set", write).await;
    let error: serde_json::Value = serde_json::from_str(&refused.body).unwrap();
    assert_eq!(refused.status, 500, "{error}");
    assert_eq!(error["error"]["kind"], "io", "{error}");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("nothing written, no write lock: cannot open "),
        "{message}"
    );
    assert_eq!(read.status, 200, "{}", read.body);
    assert_eq!(written.status, 200, "{}", written.body);
}

/// <tyr-item id="f5614953-079e-4459-a096-d470a1ba8310" type="unittest">
/// The web gets the error about several equal headings without the flag the command line
/// names: `say which by its line`, for a new item and in a list of them, and a heading named
/// where an item goes next to says that the item goes under it. Text of the project that
/// reads like a flag stays.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn errors_about_headings_name_no_flag() {
    let (_d, root) = example();
    let text = "# T\n\n## With `--line`\n\nA.\n\n## With `--line`\n\nB.\n\n## Once\n\n## Last\n\n## Last\n";
    std::fs::write(root.join("requirements/software/twice.md"), text).unwrap();
    let (port, token, _, _hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str, body: serde_json::Value| {
        let (path, bearer) = (format!("/api/v1/projects/_/ops/{op}"), bearer.clone());
        blocking(move || {
            let json = ("Content-Type", "application/json");
            let auth = ("Authorization", bearer.as_str());
            let r = http(port, "POST", &path, &[auth, json], &body.to_string());
            let r: serde_json::Value = serde_json::from_str(&r.body).unwrap();
            let message = r["error"]["message"].as_str();
            message.unwrap_or_else(|| panic!("{op}: {r}")).to_string()
        })
    };
    let file = "requirements/software/twice.md";
    let new = |place: &str, at: &str| serde_json::json!({"type": "sw_req", "file": file, "title": "New", place: at});
    let which = "2 headings read 'With `--line`' in requirements/software/twice.md: line 3 (in T), \
                 line 7 (in T); say which by its line, such as 7";
    let one = ask("create", new("under", "With `--line`")).await;
    assert_eq!(one, which);
    let many = ask(
        "create",
        serde_json::json!({"items": [new("under", "With `--line`")]}),
    )
    .await;
    assert!(many.contains(which), "{many}");
    let after = ask("create", new("after", "Once")).await;
    assert!(
        after.ends_with(
            "it is a heading of requirements/software/twice.md: an item goes under it, not next to it"
        ),
        "{after}"
    );
    let section = serde_json::json!(
        {"move": "Last", "line": 13, "after": "With `--line`", "file": file}
    );
    let moved = ask("edit_doc", section).await;
    assert!(
        moved.contains("; say which by its line, such as `With `--line`:7`"),
        "{moved}"
    );
}

/// <tyr-item id="784c4971-41ce-42d9-8e97-940eb62a048b" type="unittest">
/// The web gets an error without the commands that are of no use there: a listing the page
/// itself is, one that reads again what it shows (with the hashes compared), one with ITEM
/// for a name. A command to run as it is stays, and so does a text that only begins like one.
/// <tyr-link type="verifies" target="4d1d97cd-c582-4e78-987d-e9a1cd8e7645"></tyr-link>
/// </tyr-item>
#[test]
fn errors_name_no_command_of_no_use() {
    for (error, said) in [
        (
            "R-1 changed since it was read (its hash is a1, not b2); read it again with `tyr show R-1`",
            "R-1 changed since it was read; look at it as it is now, then try again",
        ),
        (
            "the text in a.md changed since it was read (no prose there has the hash b0 any more); read it again with `tyr doc a.md --outline --format json`",
            "the text in a.md changed since it was read; choose it again",
        ),
        (
            "no heading 'X' outside items in a.md; `tyr doc a.md --outline` shows them",
            "no heading 'X' outside items in a.md",
        ),
        (
            "R-1 is linked from R-2: unlink those first, delete them together (`tyr delete ITEM ITEM`), or retire it (`tyr obsolete ITEM`)",
            "R-1 is linked from R-2: unlink those first, delete them together, or mark it obsolete",
        ),
        (
            "R-1 has no id; assign ids first (`tyr check --fix`)",
            "R-1 has no id; assign ids first (`tyr check --fix`)",
        ),
        (
            "cannot change R-1: it belongs to project 'acme/regs'; do it there (`tyr --project acme/regs`)",
            "cannot change R-1: it belongs to project 'acme/regs'; do it there",
        ),
        (
            "R-1 is in 'a'; do it there (`tyr --project a`), and R-2 is in 'b'; do it there (`tyr --project b`)",
            "R-1 is in 'a'; do it there, and R-2 is in 'b'; do it there",
        ),
        ("no item 'a (its hash is b'", "no item 'a (its hash is b'"),
        (
            "the text may not contain tyr tags other than <tyr-ref>, unless as code within a line of text; change fields with `set` and links with `link` and `unlink`",
            "the text may not contain tyr tags other than <tyr-ref>, unless as code within a line of text",
        ),
        (
            "prose may not contain tyr tags other than <tyr-ref>, unless as code within a line of text; create items with `create`",
            "prose may not contain tyr tags other than <tyr-ref>, unless as code within a line of text",
        ),
    ] {
        assert_eq!(tyr_core::api::flags_in_words(error), said);
    }
}

/// <tyr-item id="b0a6fad9-3609-4423-b37f-4d7f11539069" type="unittest">
/// A request to look at an item of another project names it with its project, so that a
/// window opens it there; one of the project itself by its key alone.
/// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_place_in_another_project_names_it() {
    let (_d, root) = example();
    let (port, token, _, hub) = serve(&root).await;
    let mut rx = hub.subscribe(&Principal::local());
    let bearer = format!("Bearer {token}");
    let status = blocking(move || {
        let body = r#"{"targets": [{"kind": "item", "item": "tyr/brake-customer-reqs:CUS-BRK-1"}, {"kind": "item", "item": "SW-BRK-1"}]}"#;
        let json = ("Content-Type", "application/json");
        let auth = ("Authorization", bearer.as_str());
        http(port, "POST", "/api/v1/point", &[auth, json], body).status
    })
    .await;
    assert_eq!(status, 200);
    let Ok(Event::Point(r)) = rx.recv().await else {
        panic!("no request");
    };
    let names: Vec<_> = r.targets.iter().flat_map(|t| t.place.items()).collect();
    assert_eq!(names, ["tyr/brake-customer-reqs:CUS-BRK-1", "SW-BRK-1"]);
}

/// <tyr-item id="7091be7e-e4b1-4499-bd4f-07edfe5f4cf8" type="unittest">
/// What the windows are told of a model that broke names the project's files by their paths
/// in it, and leaves the directories of a command to run as they are.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[test]
fn a_broken_model_keeps_the_directories_of_a_command() {
    let dir = std::path::Path::new("top").join("a");
    let at = |rel: &str| dir.join(rel).display().to_string();
    let command = format!("`tyr -C {} projects add --local t/p {}`", at("b"), at("p1"));
    let message = format!(
        "invalid model {}: `x` in {}: {command}",
        at("m.yaml"),
        at("p2")
    );
    assert_eq!(
        crate::hub::within(&dir, &message),
        format!("invalid model m.yaml: `x` in p2: {command}")
    );
}

/// <tyr-item id="30799480-f502-4c45-b57e-0c94d3ecfb1f" type="unittest">
/// The first write through a server after one cut off has what that left first of its
/// findings; the second has it no more.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_cut_off_is_said_by_the_next_through_a_server() {
    let (_d, root) = example();
    let (_, _, _, hub) = serve(&root).await;
    let home = hub.home();
    let note = tyr_core::lock::cut_off::note_of(&root).unwrap();
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    let text = concat!(
        "{\"write\":1,\"pid\":1,\"what\":\"tyr move A-1 --to b.md\"}\n",
        "{\"path\":\"requirements/new.md\",\"was\":null,\"now\":\"00\"}\n",
        "{\"path\":\"src/gone.rs\",\"was\":\"00\",\"now\":null}\n",
    );
    std::fs::write(&note, text).unwrap();
    let left = "warning: the last write (tyr move A-1 --to b.md) was cut off: src/gone.rs is \
                written, requirements/new.md is not; ";
    for (title, says) in [("Brake later", true), ("Brake sooner", false)] {
        let args = serde_json::json!({"item": "SW-BRK-1", "title": title});
        let (out, _) = hub
            .run(&home.id, "set", args, Source::Web, &Principal::local())
            .await;
        let out = out.unwrap().to_string();
        assert_eq!(
            out.contains(&format!("\"findings\":[\"{left}")),
            says,
            "{out}"
        );
    }
    assert!(!note.exists());
}

/// <tyr-item id="3c142144-5442-4c07-a543-422e5606def4" type="unittest">
/// A change of the project's list of known gaps on disk reaches an open web UI: a look at the
/// files tells of a changed project, with the number of problems `tyr check` then has, and Check
/// is given the gaps the list accepts; without the list, the problems and none of them.
/// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_list_of_known_gaps_is_told() {
    let (_d, root) = example();
    let sw = root.join("requirements/software/brake-sw.md");
    let id = "00000010-2222-4222-8222-222222222222";
    let item = format!(
        "\n<tyr-item id=\"{id}\" type=\"sw_req\" key=\"SW-BRK-10\" asil=\"B\">\n\n### Horn\n\n\
         It sounds.\n\n<tyr-link type=\"refines\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>\n\
         </tyr-item>\n"
    );
    let text = std::fs::read_to_string(&sw).unwrap() + &item;
    std::fs::write(&sw, text).unwrap();
    let r = root.clone();
    let hub =
        blocking(move || Arc::new(Hub::open(&r, false, false, Locations::default()).unwrap()))
            .await;
    let h = hub.clone();
    blocking(move || h.settle()).await;
    let mut events = hub.subscribe(&Principal::local());
    let mut look = async || {
        hub.rescan_by(Source::Disk, "", crate::hub::Scan::Look(Default::default()))
            .await;
        let mut gaps = None;
        while let Ok(e) = events.try_recv() {
            if let Event::Changed { check, .. } = e {
                gaps = Some(check.gaps);
            }
        }
        let (ws, _) = hub.home().workspace().unwrap();
        let shown = tyr_core::api::check::shown::shown(&ws, Vec::new()).unwrap();
        let known: Vec<String> = (shown.known_gaps.iter().flat_map(|g| &g.items))
            .map(|i| i.id.clone())
            .collect();
        (gaps, known)
    };
    assert_eq!(look().await, (None, vec![]));
    // Past the grain of the root directory's time.
    let pause = || std::thread::sleep(std::time::Duration::from_millis(50));
    pause();
    let list = root.join("tyr-known-gaps.yaml");
    let entry = format!(
        "gaps:\n  - missing: incoming verifies from test\n    reason: Later.\n    items:\n      - {id}\n"
    );
    std::fs::write(&list, entry).unwrap();
    assert_eq!(look().await, (Some(0), vec![id.to_string()]));
    pause();
    std::fs::remove_file(&list).unwrap();
    assert_eq!(look().await, (Some(1), vec![]));
}

/// <tyr-item id="2f6d9b1e-58c4-4a07-9d3e-7c1b0e4f5a66" type="unittest">
/// What the web UI's Check shows, read at once: `tyr check`'s diagnostics, what only `--strict`
/// adds, and what a write cut off left. Cut off while the server runs, the look at the files
/// finds it though no file changed, and says so once in an event; it is kept while another
/// write is under way, and another event says when it is gone. It is in no registry.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn check_shows_strict_findings_and_a_write_cut_off() {
    let (_d, root) = example();
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let rule = "  - name: sw_req\n    forbidden_words: [actuator]\n";
    std::fs::write(&model, text.replace("  - name: sw_req\n", rule)).unwrap();
    let (port, token, _, hub) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let ask = move |op: &'static str| {
        let b = bearer.clone();
        async move {
            let path = format!("/api/v1/projects/_/ops/{op}");
            let r = blocking(move || {
                let headers = [
                    ("Authorization", b.as_str()),
                    ("Content-Type", "application/json"),
                ];
                http(port, "POST", &path, &headers, "{}")
            })
            .await;
            assert_eq!(r.status, 200, "{}", r.body);
            serde_json::from_str::<serde_json::Value>(&r.body).unwrap()["result"].clone()
        }
    };
    let (plain, v) = (ask("check").await, ask("shown").await);
    assert_eq!(v["diagnostics"], plain["diagnostics"]);
    let only = v["only_strict"].as_array().unwrap();
    assert!(!only.is_empty());
    assert!(only.iter().all(|d| d["code"] == "forbidden-word"), "{v}");
    assert!(v.get("beside").is_none(), "{v}");
    assert!(tyr_core::api::ops::find("shown").is_err());

    let mut events = hub.subscribe(&Principal::local());
    let look = || hub.rescan_by(Source::Disk, "", crate::hub::Scan::Look(Default::default()));
    let home = hub.home().id.clone();
    let mut told = move || {
        let mut n = 0;
        while let Ok(e) = events.try_recv() {
            assert!(matches!(&e, Event::Check { project } if *project == home));
            n += 1;
        }
        n
    };
    look().await;
    assert_eq!(told(), 0);
    let root = root.canonicalize().unwrap();
    let note = tyr_core::lock::cut_off::note_of(&root).unwrap();
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    let left = concat!(
        "{\"write\":1,\"pid\":1,\"what\":\"tyr move A-1 --to b.md\"}\n",
        "{\"path\":\"requirements/new.md\",\"was\":null,\"now\":\"00\"}\n",
        "{\"path\":\"src/gone.rs\",\"was\":\"00\",\"now\":null}\n",
    );
    std::fs::write(&note, left).unwrap();
    look().await;
    look().await;
    assert_eq!(told(), 1);
    let says = |v: &serde_json::Value| {
        let said = v["beside"][0].as_str().unwrap_or_default();
        said.contains("(tyr move A-1 --to b.md) was cut off: src/gone.rs is written")
    };
    assert!(says(&ask("shown").await));
    let wait = std::time::Duration::from_secs(5);
    let held = tyr_core::lock::WriteLock::wait(&root, wait, &|_| {}).unwrap();
    look().await;
    assert!(says(&ask("shown").await));
    drop(held);
    assert_eq!(told(), 0);
    // As before that write: nothing of it is left.
    std::fs::write(&note, left.replace("\"was\":\"00\"", "\"was\":null")).unwrap();
    // A process another test starts holds the lock's file for a moment more.
    let start = std::time::Instant::now();
    let mut n = 0;
    while n == 0 && start.elapsed().as_secs() < 30 {
        look().await;
        n = told();
    }
    assert_eq!(n, 1);
    assert!(ask("shown").await.get("beside").is_none());
}
