//! `tyr webui` and `tyr mcp --port`: the servers started as the user starts them.
#![cfg(all(feature = "webui", feature = "mcp-http"))]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use common::*;

/// A server running in the background, killed when dropped, with the lines it printed
/// first.
struct Running {
    child: Child,
    lines: Vec<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start `tyr ARGS` in `dir` and read `n` lines of its standard output. The runtime
/// directory is `runtime`, so registrations and tokens stay in the test's copy.
/// The note of a tyr built without the browser app is not counted, and the rest of the
/// output is read until the server stops: a write to a closed pipe would end it.
fn start(dir: &Path, runtime: &Path, args: &[&str], n: usize) -> Running {
    start_with(dir, runtime, args, n, &[])
}

/// [`start`] with these environment variables set.
fn start_with(
    dir: &Path,
    runtime: &Path,
    args: &[&str],
    n: usize,
    env: &[(&str, &str)],
) -> Running {
    let mut child = Command::new(EXE)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("TYR_RUNTIME_DIR", runtime.join("tyr"))
        .env_remove("TYR_MCP_TOKEN")
        .env_remove("TYR_PROJECTS")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut lines = Vec::new();
    while lines.len() < n {
        let mut l = String::new();
        if out.read_line(&mut l).unwrap() == 0 {
            break;
        }
        if !l.trim_start().starts_with("this tyr has no browser app") {
            lines.push(l.trim_end().to_string());
        }
    }
    std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
    Running { child, lines }
}

fn http(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String) {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out[9..12].parse().unwrap();
    (status, out)
}

fn port_of(line: &str) -> u16 {
    let at = line.find("127.0.0.1:").unwrap() + 10;
    line[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

/// <tyr-item id="e2c4a7b9-31d6-4f0a-8c55-9b7d2e6f1a04" type="integrationtest">
/// `tyr webui` serves the project and is found again by a second `tyr webui`.
///
/// `tyr webui --no-open --port 0` serves the project and prints a one-time login address
/// that sets the session cookie; its registration in the runtime directory is the
/// user's only, and its token reaches the API; a second `tyr webui` for the project
/// opens the running server with a new address instead of starting one; stopped with
/// SIGTERM it removes its registration.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// </tyr-item>
#[test]
fn webui_serves_and_is_found_again() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    assert!(
        s.lines[0].starts_with("tyr webui: serving "),
        "{:?}",
        s.lines
    );
    let port = port_of(&s.lines[0]);
    let login = s
        .lines
        .iter()
        .find(|l| l.contains("/auth?code="))
        .unwrap()
        .trim()
        .to_string();
    let path = &login[login.find("/auth").unwrap()..];
    let (status, answer) = http(port, "GET", path, &[], "");
    assert_eq!(status, 303, "{answer}");
    assert!(answer.contains(&format!("tyr-session-{port}=")), "{answer}");

    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let bearer = format!("Bearer {}", v["token"].as_str().unwrap());
    let (status, answer) = http(
        port,
        "GET",
        "/api/v1/hello",
        &[("Authorization", &bearer)],
        "",
    );
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains("\"id\":\"tyr/brake-example\""), "{answer}");

    let again = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "SW-BRK-1"],
        2,
    );
    assert!(
        again.lines[0].starts_with("tyr webui: already serving"),
        "{:?}",
        again.lines
    );
    assert!(
        again.lines[1].contains("next=/p/tyr/brake-example/item/SW-BRK-1"),
        "{:?}",
        again.lines
    );

    // Stopped with SIGTERM (`kill`), the server removes its registration as on Ctrl+C.
    #[cfg(unix)]
    {
        let mut s = s;
        let pid = s.child.id().to_string();
        let killed = Command::new("kill").args(["-TERM", &pid]).status().unwrap();
        assert!(killed.success());
        s.child.wait().unwrap();
        assert!(!file.exists(), "{}", file.display());
    }
}

/// <tyr-item id="f5a8c3d1-62b0-4e97-a1d4-0c3e7b9f2a05" type="integrationtest">
/// `tyr mcp --port 0 --files` serves MCP over HTTP: it prints the address and a
/// `claude mcp add` line with its token, answers `initialize` with the file mode's
/// instructions and lists the tools with the token, and refuses a request without it.
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// </tyr-item>
#[test]
fn mcp_over_http() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["mcp", "--port", "0", "--files"],
        2,
    );
    assert!(s.lines[0].contains("file mode"), "{:?}", s.lines);
    let port = port_of(&s.lines[0]);
    let add = &s.lines[1];
    assert!(add.contains("claude mcp add --transport http tyr"), "{add}");
    let token = add
        .rsplit("Bearer ")
        .next()
        .unwrap()
        .trim_end_matches('"')
        .to_string();
    let bearer = format!("Bearer {token}");
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
        ("Accept", "application/json, text/event-stream"),
    ];
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let (status, answer) = http(port, "POST", "/mcp", &headers, init);
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains("tyr_assign_ids"), "{answer}");
    let (status, _) = http(port, "POST", "/mcp", &headers[1..], init);
    assert_eq!(status, 401);
    // The token is kept for the project: a restart offers the same.
    drop(s);
    let again = start(d.path(), runtime.path(), &["mcp", "--port", "0"], 2);
    assert!(
        again.lines[1].ends_with(&format!("{token}\"")),
        "{:?}",
        again.lines
    );
}

/// <tyr-item id="d3e8b1f6-2a47-4c95-8e0d-7f1a9c5b3e06" type="integrationtest">
/// A write from the web UI carries the item's hash as read: with the current hash it is
/// made, with a stale one (another writer changed the item meanwhile) it is refused as a
/// conflict and the file keeps its bytes.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn web_writes_refuse_stale_hashes() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let port = port_of(&s.lines[0]);
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let bearer = format!("Bearer {}", v["token"].as_str().unwrap());
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let (_, shown) = http(
        port,
        "POST",
        "/api/v1/projects/_/ops/show",
        &headers,
        r#"{"item":"SW-BRK-2"}"#,
    );
    let hash = shown.split("\"hash\":\"").nth(1).unwrap()[..16].to_string();
    let path = d.path().join("requirements/software/brake-sw.md");
    let set = |expected: &str| {
        http(
            port,
            "POST",
            "/api/v1/projects/_/ops/set",
            &headers,
            &format!(
                r#"{{"item":"SW-BRK-2","fields":["status=approved"],"expected":"{expected}"}}"#
            ),
        )
    };
    let (status, answer) = set(&hash);
    assert_eq!(status, 200, "{answer}");
    let before = std::fs::read(&path).unwrap();
    let (status, answer) = set(&hash);
    assert_eq!(status, 409, "{answer}");
    assert!(answer.contains("changed since it was read"), "{answer}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// <tyr-item id="5c1e9a47-d0b3-4f2e-a86c-71e4b9d2f308" type="integrationtest">
/// The Document perspective edits the text between items with the hash of that text as
/// read (`doc` gives it): the edit is made once, and made again with that hash (the text
/// changed meanwhile) it is refused as a conflict and the file keeps its bytes. A change
/// to an item of the same file meanwhile does not stop it.
/// <tyr-link type="verifies" target="48a3b6d2-41ca-4520-9ff0-8249d2aefea5"></tyr-link>
/// </tyr-item>
#[test]
fn web_prose_edits_refuse_changed_text() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let port = port_of(&s.lines[0]);
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let bearer = format!("Bearer {}", v["token"].as_str().unwrap());
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let (_, doc) = http(
        port,
        "POST",
        "/api/v1/projects/_/ops/doc",
        &headers,
        r#"{"file":"requirements/software/brake-sw.md","item_text":true}"#,
    );
    let hash = doc.split("\"hash\":\"").nth(1).unwrap()[..16].to_string();
    let edit = || {
        http(
            port,
            "POST",
            "/api/v1/projects/_/ops/edit_doc",
            &headers,
            &format!(
                concat!(
                    r#"{{"file":"requirements/software/brake-sw.md","#,
                    r##""replace":"# Software requirements: braking","##,
                    r##""with":"# Software requirements: braking and holding","##,
                    r#""expected":"{}"}}"#
                ),
                hash
            ),
        )
    };
    let path = d.path().join("requirements/software/brake-sw.md");
    // An agent changes an item of the same file meanwhile.
    let (status, answer) = http(
        port,
        "POST",
        "/api/v1/projects/_/ops/set",
        &headers,
        r#"{"item":"SW-BRK-2","fields":["status=approved"]}"#,
    );
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = edit();
    assert_eq!(status, 200, "{answer}");
    let before = std::fs::read_to_string(&path).unwrap();
    assert!(before.starts_with("# Software requirements: braking and holding\n"));
    let (status, answer) = edit();
    assert_eq!(status, 409, "{answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

/// <tyr-item id="735ebb38-7dd3-4223-968d-9ce80b5ae778" type="integrationtest">
/// Over the web UI's API, the model is read as written with its hash; an invalid model
/// is refused with its error and the file kept; a valid one is written; a change based
/// on the file before that write is refused as a conflict; and a model broken on disk
/// is repaired.
/// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
/// </tyr-item>
#[test]
fn web_model_edits_are_checked() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let port = port_of(&s.lines[0]);
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let bearer = format!("Bearer {}", v["token"].as_str().unwrap());
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let op = |name: &str, args: serde_json::Value| {
        let (status, out) = http(
            port,
            "POST",
            &format!("/api/v1/projects/_/ops/{name}"),
            &headers,
            &args.to_string(),
        );
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (status, body)
    };
    let (status, raw) = op("model", serde_json::json!({"raw": true}));
    assert_eq!(status, 200, "{raw}");
    let raw: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let raw = &raw["result"];
    let (text, hash) = (raw["text"].as_str().unwrap(), raw["hash"].as_str().unwrap());
    let path = d.path().join("tyr-model.yaml");
    let bad = text.replacen("version: 1", "version: 1\nbogus_key: 1", 1);
    let (status, answer) = op(
        "edit_model",
        serde_json::json!({"content": bad, "expected": hash, "check": true}),
    );
    assert!(status >= 400, "{answer}");
    assert!(answer.contains("bogus_key"), "{answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let good = text.replacen("name: Brake controller", "name: Brake unit", 1);
    let (status, answer) = op(
        "edit_model",
        serde_json::json!({"content": good, "expected": hash}),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), good);
    let (status, answer) = op(
        "edit_model",
        serde_json::json!({"content": text, "expected": hash}),
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), good);
    // A model left broken on disk (by an agent, say) is repaired from the web UI.
    std::fs::write(&path, &bad).unwrap();
    let (status, broken) = op("model", serde_json::json!({"raw": true}));
    assert_eq!(status, 200, "{broken}");
    let broken: serde_json::Value = serde_json::from_str(&broken).unwrap();
    let hash = broken["result"]["hash"].as_str().unwrap().to_string();
    let (status, answer) = op(
        "edit_model",
        serde_json::json!({"content": text, "expected": hash}),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// <tyr-item id="a6f2c8d4-1b39-4e70-9c5a-3d8e7b2f1c07" type="integrationtest">
/// `tyr point` asks the running web UI, says what became of a request and refuses bad ones.
///
/// `tyr point` finds the running web UI by its registration and points it at places,
/// saying how many windows are open and the request's id; `--status` says what the user
/// did (open, never shown while no window was open; then withdrawn after `--withdraw`);
/// the same places from the same sender replace the open request. Refused: an unknown
/// item, perspective or kind of place, a link the item does not have, a change without
/// version control, more than 20 places and a request naming nothing; with the server
/// killed it removes the registration left behind and says to start one with `tyr webui`.
/// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
/// <tyr-link type="verifies" target="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d"></tyr-link>
/// </tyr-item>
#[test]
fn point_asks_the_running_web_ui() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let rt = runtime.path().join("tyr");
    let rt = rt.to_str().unwrap();
    let env = [("TYR_RUNTIME_DIR", rt)];
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let r = tyr_env(
        d.path(),
        &["point", "SW-BRK-1", "-m", "Look at the budget"],
        &env,
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("No window is open"), "{}", r.stdout);
    assert!(r.stdout.contains("do not wait"), "{}", r.stdout);
    // Two places, as JSON: the answer has the id.
    let targets = r#"[{"kind":"item","item":"SW-BRK-1","note":"the budget"},
        {"kind":"problems","file":"requirements/overview.md"}]"#;
    let r = tyr_env(
        d.path(),
        &[
            "--format",
            "json",
            "point",
            "--targets",
            targets,
            "-m",
            "**Two** places",
        ],
        &env,
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    let id = v["request"].as_str().expect("an id").to_string();
    assert_eq!(v["windows"], 0);
    assert_eq!(v["uis"], serde_json::json!([{"ui": "web", "windows": 0}]));
    assert_eq!(v["replaced"], false);
    // The same places again replace it.
    let r = tyr_env(
        d.path(),
        &["--format", "json", "point", "--targets", targets],
        &env,
    );
    let again: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(again["replaced"], true, "{}", r.stdout);
    let id = again["request"].as_str().unwrap_or(&id).to_string();
    // Its status: open, never shown.
    let r = tyr_env(d.path(), &["point", "--status", &id], &env);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("Not seen"), "{}", r.stdout);
    assert!(r.stdout.contains("no UI was open"), "{}", r.stdout);
    let r = tyr_env(
        d.path(),
        &["--format", "json", "point", "--status", &id],
        &env,
    );
    let st: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(st["answer"], "open", "{}", r.stdout);
    assert_eq!(st["windows_shown"], 0);
    assert_eq!(st["places"].as_array().map(Vec::len), Some(2));
    // Withdrawn: then its status says so.
    let r = tyr_env(d.path(), &["point", "--withdraw", &id], &env);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("Withdrew"), "{}", r.stdout);
    let r = tyr_env(
        d.path(),
        &["--format", "json", "point", "--status", &id],
        &env,
    );
    let st: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(st["answer"], "withdrawn", "{}", r.stdout);
    let r = tyr_env(d.path(), &["point", "--status", "0000000000"], &env);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("may not have seen it"), "{}", r.stderr);
    // Refusals.
    let refused = |args: &[&str], says: &str| {
        let r = tyr_env(d.path(), args, &env);
        assert_ne!(r.code, 0, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    };
    refused(&["point", "NOPE-1"], "NOPE-1");
    refused(
        &["point", "--perspective", "nowhere"],
        "unknown perspective",
    );
    refused(&["point"], "give a place to show");
    refused(
        &["point", "--targets", r#"[{"kind":"teleport"}]"#],
        "unknown kind 'teleport'",
    );
    refused(
        &[
            "point",
            "--targets",
            r#"[{"kind":"link","item":"SW-BRK-1","link_type":"refines","target":"SW-BRK-2"}]"#,
        ],
        "no refines link to",
    );
    refused(
        &[
            "point",
            "--targets",
            r#"[{"kind":"change","item":"SW-BRK-1"}]"#,
        ],
        "vcs",
    );
    let many = format!(
        "[{}]",
        vec![r#"{"kind":"item","item":"SW-BRK-1"}"#; 21].join(",")
    );
    refused(&["point", "--targets", &many], "at most 20");
    // Killed, the server leaves its registration: the next `tyr point` removes it.
    let registered = |rt: &str| {
        std::fs::read_dir(rt)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("ui-"))
            .count()
    };
    assert_eq!(registered(rt), 1);
    drop(s);
    assert_eq!(registered(rt), 1);
    let r = tyr_env(d.path(), &["point", "SW-BRK-1"], &env);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("no UI is running"), "{}", r.stderr);
    assert!(r.stderr.contains("`tyr webui`"), "{}", r.stderr);
    assert_eq!(registered(rt), 0);
}

/// The text frames a server sends on a WebSocket until `until`, read by hand (a server's
/// frames are not masked); pings and other control frames are skipped.
fn text_frames(s: &mut std::net::TcpStream, until: std::time::Instant) -> Vec<String> {
    let mut frames = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return frames;
        }
        s.set_read_timeout(Some(left)).unwrap();
        let mut chunk = [0u8; 65536];
        match s.read(&mut chunk) {
            Ok(0) => return frames,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return frames;
            }
            Err(e) => panic!("{e}"),
        }
        while buf.len() >= 2 {
            let (len, at) = match buf[1] & 127 {
                126 if buf.len() >= 4 => (u16::from_be_bytes([buf[2], buf[3]]) as usize, 4),
                127 if buf.len() >= 10 => (
                    u64::from_be_bytes(buf[2..10].try_into().unwrap()) as usize,
                    10,
                ),
                126 | 127 => break,
                n => (n as usize, 2),
            };
            if buf.len() < at + len {
                break;
            }
            if buf[0] & 15 == 1 {
                frames.push(String::from_utf8_lossy(&buf[at..at + len]).into_owned());
            }
            buf.drain(..at + len);
        }
    }
}

/// <tyr-item id="c29f72a9-b953-4584-bc83-708161277d76" type="integrationtest">
/// Marking a link reviewed in `tyr webui` sends one `changed` event, for the served
/// project at its next revision, and no echo of it from the rescans that follow.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[test]
fn a_review_sends_one_change() {
    let d = example();
    let r = tyr(
        d.path(),
        &[
            "set",
            "SYS-BRK-1",
            "--replace",
            "when the driver",
            "--with",
            "as soon as the driver",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let port = port_of(&s.lines[0]);
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let token = v["token"].as_str().unwrap().to_string();
    let mut ws = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let req = format!(
        "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    ws.write_all(req.as_bytes()).unwrap();
    // The answer's head, up to its blank line; the frames follow.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        ws.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    assert!(
        head.starts_with(b"HTTP/1.1 101"),
        "{}",
        String::from_utf8_lossy(&head)
    );
    let soon = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let hello = text_frames(&mut ws, soon);
    assert!(
        hello.iter().any(|f| f.contains(r#""type":"hello""#)),
        "{hello:?}"
    );

    let bearer = format!("Bearer {token}");
    let (status, answer) = http(
        port,
        "POST",
        "/api/v1/projects/_/ops/review",
        &[
            ("Authorization", &bearer),
            ("Content-Type", "application/json"),
        ],
        r#"{"items":["SW-BRK-1"],"to":"SYS-BRK-1","link":"refines"}"#,
    );
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains(r#""state":"reviewed""#), "{answer}");
    // Long enough for the watcher (150 ms) and a poll (2 s) to look at the files.
    let later = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let changed: Vec<String> = text_frames(&mut ws, later)
        .into_iter()
        .filter(|f| f.contains(r#""type":"changed""#))
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    let ev: serde_json::Value = serde_json::from_str(&changed[0]).unwrap();
    assert_eq!(ev["project"], "tyr/brake-example", "{ev}");
    assert_eq!(ev["revision"], 2, "{ev}");
}

/// <tyr-item id="d81b5e6f-2c3a-4f70-9e14-b6a0c7d39e25" type="integrationtest">
/// `tyr webui` walks the tree as often as `watch.walk_every` in tyr-config.yml says:
/// with the watcher off and a walk every second, a file without tags that gains its first
/// item in place is served within seconds.
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[test]
fn webui_walks_as_often_as_configured() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join(".no-user-config")).unwrap();
    std::fs::write(
        d.path().join(".no-user-config/tyr-config.yml"),
        "watch:\n  walk_every: 1\n",
    )
    .unwrap();
    let notes = d.path().join("requirements/notes.md");
    std::fs::write(&notes, "# Notes\n").unwrap();
    let s = start_with(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
        &[("TYR_WATCH", "poll")],
    );
    let port = port_of(&s.lines[0]);
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let bearer = format!("Bearer {}", v["token"].as_str().unwrap());
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let id = "5f0e2d4c-9b8a-4c71-a3e6-0d1f2b7c8e95";
    std::fs::write(
        &notes,
        format!(
            "# Notes\n\n```xml tyr\n<tyr-item id=\"{id}\" type=\"sw-req\">\n```\n\n\
             ### A note\n\nThe note shall be served.\n\n```xml tyr\n</tyr-item>\n```\n"
        ),
    )
    .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let show = format!(r#"{{"item":"{id}"}}"#);
    let mut answer = String::new();
    while std::time::Instant::now() < end {
        let (status, a) = http(port, "POST", "/api/v1/projects/_/ops/show", &headers, &show);
        answer = a;
        if status == 200 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    panic!("the item was not served: {answer}");
}
