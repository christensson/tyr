//! `tyr webui` and `tyr mcp --port`: the servers started as the user starts them.
#![cfg(all(feature = "webui", feature = "mcp-http"))]

mod common;
#[path = "webui/readonly.rs"]
mod readonly;
#[path = "webui/report.rs"]
mod report;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Stdio};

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
/// directory is `runtime`, so registrations and tokens stay in the test's copy; what it
/// writes to standard error is there in `stderr.txt`.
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
    let mut child = tyr_core::vcs::command_outside_repository(EXE)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("TYR_RUNTIME_DIR", runtime.join("tyr"))
        .env("TYR_STATE_DIR", common::state_dir())
        .env_remove("TYR_MCP_TOKEN")
        .env_remove("TYR_PROJECTS")
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(runtime.join("stderr.txt")).unwrap())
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

/// The JSON body of an answer [`http`] gave.
fn body(answer: &str) -> serde_json::Value {
    serde_json::from_str(answer.split("\r\n\r\n").nth(1).unwrap()).unwrap()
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

/// The web API's bearer header of the `tyr webui` whose runtime directory is `runtime`.
fn web_bearer(runtime: &Path) -> String {
    let file = std::fs::read_dir(runtime.join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap()
        .path();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    format!("Bearer {}", v["token"].as_str().unwrap())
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
        let killed = std::process::Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap();
        assert!(killed.success());
        s.child.wait().unwrap();
        assert!(!file.exists(), "{}", file.display());
    }
}

/// <tyr-item id="859bc001-ede2-4b33-8e5d-1a2bd57a4750" type="integrationtest">
/// `tyr webui` serves on `webui.port` of tyr-config.yml, which it names where another program
/// has that port, and `--port` goes before it.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// </tyr-item>
#[test]
fn the_port_is_the_one_given_else_the_configured() {
    let d = example();
    // Held by this test, so that which port was asked for shows without a free one.
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let held = (held.local_addr().unwrap().port(), held);
    let config = d.path().join(".no-user-config");
    std::fs::create_dir_all(&config).unwrap();
    let port = format!("webui:\n  port: {}\n", held.0);
    std::fs::write(config.join("tyr-config.yml"), port).unwrap();
    let started = |args: &[&str]| {
        let runtime = tempfile::tempdir().unwrap();
        let s = start(d.path(), runtime.path(), args, 1);
        let said = std::fs::read_to_string(runtime.path().join("stderr.txt")).unwrap();
        (s.lines.clone(), said)
    };
    let (lines, said) = started(&["webui", "--no-open", "--port", "0"]);
    assert!(lines.len() == 1, "--port was not taken: {said}");
    assert_ne!(port_of(&lines[0]), held.0);
    let (lines, said) = started(&["webui", "--no-open"]);
    assert!(lines.is_empty(), "{lines:?}");
    let refused = format!("cannot listen on 127.0.0.1:{}:", held.0);
    assert!(said.contains(&refused), "{said}");
}

// The other systems have one loopback address unless more are set up.
/// <tyr-item id="dc0dd794-e9d3-45d2-b8e9-fbd4a6b40bab" type="integrationtest" runs_on="linux">
/// With `--host 127.0.0.2`, `tyr webui --mcp` and `tyr mcp --port` print the address they
/// listen on: the login address logs a browser in there, a second `tyr webui` finds the
/// server and names the same address, `tyr point` reaches it, and it answers to no other
/// name than before; an older tyr leaves its registration alone. With `--host 0.0.0.0` the
/// address printed is loopback's, and works. A URL as `--allowed-host` is refused.
/// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
/// <tyr-link type="verifies" target="aefe026c-e036-40fa-a917-3f0f3938b36f"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
fn the_address_printed_is_the_one_served() {
    // GET `url` as a browser does, its host in the `Host` header or `host`.
    let get = |url: &str, host: Option<&str>| -> String {
        let (at, path) = url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let mut s = std::net::TcpStream::connect(at).unwrap();
        let host = host.unwrap_or(at);
        write!(
            s,
            "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    // The address after `before` in a line, up to a blank or a `;`.
    let after = |line: &str, before: &str| -> String {
        let at = line
            .find(before)
            .unwrap_or_else(|| panic!("{before} in {line}"))
            + before.len();
        line[at..].split([' ', ';']).next().unwrap().to_string()
    };
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let web = ["webui", "--no-open", "--port", "0", "--mcp", "--host"];
    let s = start(
        d.path(),
        runtime.path(),
        &[&web[..], &["127.0.0.2"]].concat(),
        4,
    );
    let base = after(&s.lines[0], " at ");
    assert!(base.starts_with("http://127.0.0.2:"), "{:?}", s.lines);
    assert!(!s.lines.concat().contains("127.0.0.1"), "{:?}", s.lines);
    let login = get(s.lines[1].trim(), None);
    assert!(login.contains("set-cookie: "), "{login}");
    assert_eq!(after(&s.lines[2], ": "), format!("{base}mcp"));
    assert!(get(&base, Some("other:80")).starts_with("HTTP/1.1 421"));

    let again = start(d.path(), runtime.path(), &["webui", "--no-open"], 2);
    assert!(
        again.lines[0].ends_with(&format!(" at {base}")),
        "{:?}",
        again.lines
    );
    let login = get(again.lines[1].trim(), None);
    assert!(login.contains("set-cookie: "), "{login}");
    // An older tyr would look on 127.0.0.1, and remove the registration.
    let file = std::fs::read_dir(runtime.path().join("tyr"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
        .unwrap();
    let kept = std::fs::read_to_string(file.path()).unwrap();
    assert!(!kept.contains("\"port\""), "{kept}");
    let point = tyr_core::vcs::command_outside_repository(EXE)
        .args(["point", "SW-BRK-1"])
        .current_dir(d.path())
        .env("TYR_RUNTIME_DIR", runtime.path().join("tyr"))
        .env("TYR_STATE_DIR", common::state_dir())
        .output()
        .unwrap();
    assert!(point.status.success(), "{point:?}");

    let mcp = ["mcp", "--port", "0", "--host", "127.0.0.2"];
    let m = start(d.path(), runtime.path(), &mcp, 2);
    let url = after(&m.lines[0], " on ");
    assert!(url.starts_with("http://127.0.0.2:"), "{:?}", m.lines);
    assert!(
        m.lines[1].contains(&format!(" tyr {url} ")),
        "{:?}",
        m.lines
    );
    assert!(
        get(&url, None).starts_with("HTTP/1.1 401"),
        "it asks for the token"
    );
    drop(s);

    let all = [&web[..], &["0.0.0.0", "--allowed-host", "box"]].concat();
    let s = start(d.path(), runtime.path(), &all, 2);
    assert!(
        s.lines[0].contains(" at http://127.0.0.1:"),
        "{:?}",
        s.lines
    );
    let login = get(s.lines[1].trim(), None);
    assert!(login.contains("set-cookie: "), "{login}");

    let url = ["--allowed-host", "http://box/"];
    let refused = tyr(d.path(), &[&web[..], &["0.0.0.0"], &url].concat());
    assert_ne!(refused.code, 0);
    assert!(refused.stderr.contains("alone"), "{}", refused.stderr);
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
    let bearer = web_bearer(runtime.path());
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

/// <tyr-item id="323f0bef-fbfb-4f0f-b088-dd190c8dfe39" type="integrationtest">
/// A write that still waits for the project's write lock at its limit is refused as `busy`, by the
/// web API with HTTP status 503 and by a tool of MCP alike, and changes no file; once the
/// lock is free both write.
/// <tyr-link type="verifies" target="968627a8-cf9e-4104-bc7a-e4ac76f8c148"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_past_the_limit_is_refused_as_busy() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let args = ["webui", "--no-open", "--port", "0", "--mcp"];
    let limit = [("TYR_LOCK_WAIT", "0.5")];
    let (_s, port, token, bearer) = with_mcp(
        start_with(d.path(), runtime.path(), &args, 4, &limit),
        runtime.path(),
    );
    let mcp = Mcp::open(port, &token);
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let title = |t: &str| serde_json::json!({"item": "SW-BRK-2", "title": t});
    let web = |t: &str| {
        let path = "/api/v1/projects/_/ops/set";
        http(port, "POST", path, &headers, &title(t).to_string())
    };
    // The first write makes the lock file, which another process then holds.
    let (status, answer) = web("Brake at once");
    assert_eq!(status, 200, "{answer}");
    let lock = (std::fs::read_dir(runtime.path().join("tyr")).unwrap())
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "lock"))
        .expect("a lock file");
    let held = std::fs::File::options()
        .read(true)
        .write(true)
        .open(lock)
        .unwrap();
    held.lock().unwrap();
    let file = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read(&file).unwrap();
    let (status, answer) = web("Brake later");
    assert_eq!(status, 503, "{answer}");
    assert_eq!(body(&answer)["error"]["kind"], "busy", "{answer}");
    let r = mcp.call("tyr_set", title("Brake later"));
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(r["structuredContent"]["error"]["kind"], "busy", "{r}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    held.unlock().unwrap();
    let (status, answer) = web("Brake again");
    assert_eq!(status, 200, "{answer}");
    let r = mcp.call("tyr_set", title("Brake last"));
    assert_ne!(r["isError"], true, "{r}");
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
    let bearer = web_bearer(runtime.path());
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
    let bearer = web_bearer(runtime.path());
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
    text_frames_until(s, until, |_| false)
}

/// The text frames a server sends on a WebSocket until `until`, or until those read are
/// `enough` (between frames: a frame begun is read whole).
fn text_frames_until(
    s: &mut std::net::TcpStream,
    until: std::time::Instant,
    enough: impl Fn(&[String]) -> bool,
) -> Vec<String> {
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
        if buf.is_empty() && enough(&frames) {
            return frames;
        }
    }
}

/// <tyr-item id="c29f72a9-b953-4584-bc83-708161277d76" type="integrationtest">
/// Marking a link reviewed in `tyr webui` sends one `changed` event, for the served
/// project at its next revision, and no echo of it from the watcher's rescan that
/// follows.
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
    let bearer = web_bearer(runtime.path());
    let mut ws = events(port, &bearer);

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
    let changed = changes(&mut ws);
    assert_eq!(changed.len(), 1, "{changed:?}");
    let ev = &changed[0];
    assert_eq!(ev["project"], "tyr/brake-example", "{ev}");
    let answer = body(&answer);
    assert_eq!(ev["revision"], answer["revision"], "{ev}");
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
    let bearer = web_bearer(runtime.path());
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

/// <tyr-item id="46f5b49b-cf5c-408c-9bed-d858eba08ad3" type="integrationtest">
/// The user's scenario in `tyr webui`: an item pinned in the project opened and one
/// pinned while looking at its external project, then another project's item pinned
/// from the opened project (as the Log's item pane does, by id), are one list, which
/// `pins` gives alike for both projects, in pin order; every pin sends `pins` on the
/// events socket for both projects.
/// <tyr-link type="verifies" target="4c7238a1-f62f-4e70-83de-aac6670f91f1"></tyr-link>
/// </tyr-item>
#[test]
fn pins_shown_in_every_project() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let s = start(
        d.path(),
        runtime.path(),
        &["webui", "--no-open", "--port", "0"],
        2,
    );
    let port = port_of(&s.lines[0]);
    let bearer = web_bearer(runtime.path());
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Content-Type", "application/json"),
    ];
    let mut ws = events(port, &bearer);
    let op = |project: &str, name: &str, body: &str| {
        let path = format!("/api/v1/projects/{project}/ops/{name}");
        let (status, answer) = http(port, "POST", &path, &headers, body);
        assert_eq!(status, 200, "{answer}");
    };
    // The projects each `pins` event of one pin is for: the first two, and any in a short
    // while after them (a third would be one too many).
    let sent = |ws: &mut std::net::TcpStream| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let two = |f: &[String]| (f.iter().filter(|f| f.contains(r#""type":"pins""#))).count() >= 2;
        let mut frames = text_frames_until(ws, until, two);
        let quiet = std::time::Instant::now() + std::time::Duration::from_millis(300);
        frames.extend(text_frames(ws, quiet));
        let mut p: Vec<String> = frames
            .iter()
            .filter_map(|f| serde_json::from_str::<serde_json::Value>(f).ok())
            .filter(|v| v["type"] == "pins")
            .map(|v| v["project"].as_str().unwrap().to_string())
            .collect();
        p.sort();
        p
    };
    let both = ["tyr/brake-customer-reqs", "tyr/brake-example"];
    op("_", "pin", r#"{"items":["SYS-BRK-1"]}"#);
    assert_eq!(sent(&mut ws), both);
    op("brake-customer-reqs", "pin", r#"{"items":["CUS-BRK-2"]}"#);
    assert_eq!(sent(&mut ws), both);
    let id = tyr(d.path(), &["show", "CUS-BRK-1", "--format", "json"]).json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    op("_", "pin", &format!(r#"{{"items":["{id}"]}}"#));
    assert_eq!(sent(&mut ws), both);
    let pins = |project: &str| {
        let path = format!("/api/v1/projects/{project}/ops/pins");
        let (status, answer) = http(port, "POST", &path, &headers, "{}");
        assert_eq!(status, 200, "{answer}");
        let body = &answer[answer.find("\r\n\r\n").unwrap() + 4..];
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        let v = if v.get("result").is_some() {
            v["result"].clone()
        } else {
            v
        };
        (v["pins"].as_array().unwrap().iter())
            .map(|p| match p["project"].as_str() {
                Some(project) => format!("{project}:{}", p["key"].as_str().unwrap()),
                None => p["key"].as_str().unwrap().to_string(),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pins("_"),
        [
            "SYS-BRK-1",
            "tyr/brake-customer-reqs:CUS-BRK-2",
            "tyr/brake-customer-reqs:CUS-BRK-1"
        ]
    );
    // In the external project: its own items plain, the Log's pin among them.
    assert_eq!(
        pins("brake-customer-reqs"),
        ["tyr/brake-example:SYS-BRK-1", "CUS-BRK-2", "CUS-BRK-1"]
    );
    drop(s);
}

/// `tyr webui --mcp` started in `dir`: the server, its port, its MCP token and the web
/// API's bearer header.
fn webui_with_mcp(dir: &Path, runtime: &Path, extra: &[&str]) -> (Running, u16, String, String) {
    let mut args = vec!["webui", "--no-open", "--port", "0", "--mcp"];
    args.extend(extra);
    with_mcp(start(dir, runtime, &args, 4), runtime)
}

/// `s`, a `tyr webui --mcp`, with its port, its MCP token and the web API's bearer header.
fn with_mcp(s: Running, runtime: &Path) -> (Running, u16, String, String) {
    let port = port_of(&s.lines[0]);
    let mcp = (s.lines.iter())
        .find_map(|l| Some(l.split("Bearer ").nth(1)?.trim_end_matches('"').to_string()))
        .unwrap_or_else(|| panic!("no token: {:?}", s.lines));
    let web = web_bearer(runtime);
    (s, port, mcp, web)
}

/// The server's events WebSocket, opened with the web API's bearer header, its `hello`
/// read.
fn events(port: u16, bearer: &str) -> std::net::TcpStream {
    let mut ws = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let req = format!(
        "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {bearer}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    ws.write_all(req.as_bytes()).unwrap();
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
    ws
}

/// How long [`changes`] waits for an echo after the first `changed` event.
const QUIET: std::time::Duration = std::time::Duration::from_secs(1);

/// The `changed` events of one write: the first, which must come within 10 s, and any in
/// the second after it. A watcher's event rescans 150 ms after the write's files changed,
/// so an echo of the write would come in that second; the 2 s look and the walk are
/// checked in tyr-server's `a_write_is_not_read_again`.
fn changes(ws: &mut std::net::TcpStream) -> Vec<serde_json::Value> {
    let changed = |frames: &[String]| -> Vec<serde_json::Value> {
        (frames.iter())
            .filter_map(|f| serde_json::from_str::<serde_json::Value>(f).ok())
            .filter(|v| v["type"] == "changed")
            .collect()
    };
    let first = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut frames = text_frames_until(ws, first, |f| !changed(f).is_empty());
    frames.extend(text_frames(ws, std::time::Instant::now() + QUIET));
    changed(&frames)
}

/// An MCP session over HTTP.
struct Mcp {
    port: u16,
    headers: Vec<(String, String)>,
    next: std::cell::Cell<u64>,
}

impl Mcp {
    fn open(port: u16, token: &str) -> Mcp {
        let mut m = Mcp {
            port,
            headers: vec![
                ("Authorization".into(), format!("Bearer {token}")),
                ("Content-Type".into(), "application/json".into()),
                (
                    "Accept".into(),
                    "application/json, text/event-stream".into(),
                ),
            ],
            next: std::cell::Cell::new(1),
        };
        let init = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
        let (status, answer) = m.post(init);
        assert_eq!(status, 200, "{answer}");
        let session = (answer.lines())
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("mcp-session-id")
                    .then(|| v.trim().to_string())
            })
            .expect("a session");
        m.headers.push(("Mcp-Session-Id".into(), session));
        m.post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        m
    }

    fn post(&self, body: &str) -> (u16, String) {
        let h: Vec<(&str, &str)> = (self.headers.iter())
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        http(self.port, "POST", "/mcp", &h, body)
    }

    /// Call the tool `name`: its result (`isError`, `structuredContent`, `content`).
    fn call(&self, name: &str, args: serde_json::Value) -> serde_json::Value {
        self.request(
            "tools/call",
            serde_json::json!({"name": name, "arguments": args}),
        )
    }

    fn request(&self, method: &str, params: serde_json::Value) -> serde_json::Value {
        let id = self.next.get();
        self.next.set(id + 1);
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        });
        let (status, answer) = self.post(&body.to_string());
        assert_eq!(status, 200, "{answer}");
        let v: serde_json::Value = (answer.lines())
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|l| serde_json::from_str(l.trim()).ok())
            .find(|v: &serde_json::Value| v["id"] == id)
            .unwrap_or_else(|| panic!("no answer: {answer}"));
        v["result"].clone()
    }
}

/// <tyr-item id="14b7f20d-ceb9-404f-95d5-880e1d40ff98" type="integrationtest">
/// A write through `tyr webui --mcp`'s MCP endpoint is published once, as the agent's:
/// one `changed` event from `mcp` by "the agent (MCP)", the name of the principal the MCP
/// token authenticates as, at the next revision, with the file it wrote, and no echo
/// from the disk, also when the write takes longer than the watcher waits for more
/// events (a project of a few thousand items).
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// </tyr-item>
#[test]
fn mcp_writes_are_published_once_as_the_agents() {
    let d = example();
    // Enough items that a write takes longer than the watcher's 150 ms.
    let mut big = String::from("# Notes\n");
    for i in 0..3000u32 {
        big.push_str(&format!(
            "\n```xml tyr\n<tyr-item id=\"{i:08x}-0000-4000-8000-{i:012x}\" type=\"note\">\n```\n\nNote {i}.\n\n```xml tyr\n</tyr-item>\n```\n"
        ));
    }
    std::fs::write(d.path().join("requirements/notes.md"), big).unwrap();
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, web) = webui_with_mcp(d.path(), runtime.path(), &[]);
    let mut ws = events(port, &web);
    let (_, read) = http(
        port,
        "POST",
        "/api/v1/projects/_/ops/pins",
        &[
            ("Authorization", &web),
            ("Content-Type", "application/json"),
        ],
        "{}",
    );
    let read = body(&read);
    let before = read["revision"].as_u64().unwrap();
    let mcp = Mcp::open(port, &token);
    let t = std::time::Instant::now();
    let r = mcp.call(
        "tyr_set",
        serde_json::json!({"item": "SW-BRK-1", "replace": "within 10 ms", "with": "within 8 ms"}),
    );
    let took = t.elapsed();
    assert_ne!(r["isError"], true, "{r}");
    let changed = changes(&mut ws);
    assert_eq!(changed.len(), 1, "write took {took:?}: {changed:?}");
    let ev = &changed[0];
    assert_eq!(ev["source"], "mcp", "{ev}");
    assert_eq!(ev["actor"], "the agent (MCP)", "{ev}");
    assert_eq!(ev["revision"], before + 1, "{ev}");
    assert_eq!(
        ev["files"],
        serde_json::json!(["requirements/software/brake-sw.md"]),
        "{ev}"
    );
}

/// <tyr-item id="3e47e82e-cb5d-4370-851d-15c9daab0aab" type="integrationtest">
/// `tyr webui --mcp`'s two tokens reach only their own routes: the MCP token is refused
/// by the web API, the web API's token by the MCP endpoint, which says which token to
/// send, and the MCP token sent from a page of another site is refused too.
/// <tyr-link type="verifies" target="aefe026c-e036-40fa-a917-3f0f3938b36f"></tyr-link>
/// </tyr-item>
#[test]
fn tokens_reach_only_their_routes() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, web) = webui_with_mcp(d.path(), runtime.path(), &[]);
    let mcp = format!("Bearer {token}");
    let (status, answer) = http(port, "GET", "/api/v1/hello", &[("Authorization", &web)], "");
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = http(port, "GET", "/api/v1/hello", &[("Authorization", &mcp)], "");
    assert_eq!(status, 401, "{answer}");
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let to_mcp = |bearer: &str, origin: Option<&str>| {
        let mut h = vec![
            ("Authorization", bearer),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
        ];
        h.extend(origin.map(|o| ("Origin", o)));
        http(port, "POST", "/mcp", &h, init)
    };
    let (status, answer) = to_mcp(&web, None);
    assert_eq!(status, 401, "{answer}");
    assert!(
        answer.ends_with("send the token `tyr mcp` printed as Authorization: Bearer TOKEN"),
        "{answer}"
    );
    let (status, answer) = to_mcp(&mcp, Some("http://evil.example"));
    assert_eq!(status, 403, "{answer}");
    let own = format!("http://127.0.0.1:{port}");
    let (status, answer) = to_mcp(&mcp, Some(&own));
    assert_eq!(status, 200, "{answer}");
}

/// <tyr-item id="93a5c99b-df70-4133-94c7-221b0ee72abc" type="integrationtest">
/// Over HTTP `tyr_guide` answers as on stdio, though it is no operation the hub runs: the
/// sections, one section's text, and a refusal of an unknown one.
/// <tyr-link type="verifies" target="19692e7c-7e74-4bb3-925d-ca9c531d7ff0"></tyr-link>
/// </tyr-item>
#[test]
fn mcp_guide_over_http() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, _) = webui_with_mcp(d.path(), runtime.path(), &[]);
    let mcp = Mcp::open(port, &token);
    let r = mcp.call("tyr_guide", serde_json::json!({}));
    let title = &r["structuredContent"]["sections"][0]["section"];
    assert_eq!(title, "Order of work", "{r}");
    let r = mcp.call("tyr_guide", serde_json::json!({"section": title}));
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("## Order of work\n"), "{r}");
    let r = mcp.call("tyr_guide", serde_json::json!({"section": "Baking"}));
    assert_eq!(r["structuredContent"]["error"]["kind"], "not-found", "{r}");
}

/// <tyr-item id="76e6acac-05f2-4dc3-b15c-1ce50236bc51" type="integrationtest">
/// A read through `tyr webui --mcp`'s MCP endpoint sees a file as it is: an item edited
/// in its file by another program a moment before is read as edited.
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// </tyr-item>
#[test]
fn mcp_reads_see_the_files_as_they_are() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, _) = webui_with_mcp(d.path(), runtime.path(), &[]);
    let mcp = Mcp::open(port, &token);
    let text = |r: &serde_json::Value| r["content"][0]["text"].as_str().unwrap().to_string();
    let r = mcp.call("tyr_show", serde_json::json!({"item": "SW-BRK-1"}));
    assert!(text(&r).contains("within 10 ms"), "{r}");
    let f = d.path().join("requirements/software/brake-sw.md");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replacen("within 10 ms", "within 8 ms", 1)).unwrap();
    let r = mcp.call("tyr_show", serde_json::json!({"item": "SW-BRK-1"}));
    assert!(text(&r).contains("within 8 ms"), "{r}");
}

/// <tyr-item id="e4d5dbd1-be04-4793-abb8-3580d3a1e243" type="integrationtest">
/// A call through `tyr webui --mcp`'s MCP endpoint with `project` runs in that external
/// project as the server serves it: a read there, and with `--write-externals` a write
/// published once as the agent's change of the external; without it the write is refused
/// as read-only, and an unknown project is refused naming the projects served.
/// <tyr-link type="verifies" target="6081e63c-c3ef-40d4-a435-26414bd6395e"></tyr-link>
/// </tyr-item>
#[test]
fn mcp_calls_reach_the_external_projects() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let set = serde_json::json!({
        "project": "brake-customer-reqs", "item": "CUS-BRK-2",
        "replace": "150 ms", "with": "120 ms"
    });
    {
        let (_s, port, token, _) = webui_with_mcp(d.path(), runtime.path(), &[]);
        let mcp = Mcp::open(port, &token);
        let r = mcp.call("tyr_set", set.clone());
        assert_eq!(r["isError"], true, "{r}");
        assert_eq!(r["structuredContent"]["error"]["kind"], "read-only", "{r}");
        let r = mcp.call(
            "tyr_show",
            serde_json::json!({"project": "nowhere", "item": "CUS-BRK-2"}),
        );
        assert_eq!(r["isError"], true, "{r}");
        assert!(r.to_string().contains("nowhere"), "{r}");
    }
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, web) = webui_with_mcp(d.path(), runtime.path(), &["--write-externals"]);
    let mut ws = events(port, &web);
    let mcp = Mcp::open(port, &token);
    let show = serde_json::json!({"project": "brake-customer-reqs", "item": "CUS-BRK-2"});
    let r = mcp.call("tyr_show", show.clone());
    assert!(r.to_string().contains("150 ms"), "{r}");
    let r = mcp.call("tyr_set", set);
    assert_ne!(r["isError"], true, "{r}");
    let changed: Vec<serde_json::Value> = changes(&mut ws)
        .into_iter()
        .filter(|v| v["project"] == "tyr/brake-customer-reqs")
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(changed[0]["source"], "mcp", "{changed:?}");
    assert_eq!(changed[0]["actor"], "the agent (MCP)", "{changed:?}");
    let r = mcp.call("tyr_show", show);
    assert!(r.to_string().contains("120 ms"), "{r}");
}

/// <tyr-item id="971219ac-1479-4266-94c8-0931c01adf27" type="integrationtest">
/// The projects `tyr webui` lists in its `hello` are writable, the external too, every one
/// read-only with `--readonly`, and an external the model marks `readonly: true` read-only
/// with its directory: what the web UI says its read-only notes from.
/// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
/// </tyr-item>
#[test]
fn hello_says_which_projects_are_read_only() {
    let d = example();
    let readonly = |extra: &[&str]| -> Vec<(String, bool, bool, bool)> {
        let runtime = tempfile::tempdir().unwrap();
        let mut args = vec!["webui", "--no-open", "--port", "0"];
        args.extend_from_slice(extra);
        let s = start(d.path(), runtime.path(), &args, 2);
        let port = port_of(&s.lines[0]);
        let bearer = web_bearer(runtime.path());
        let (status, answer) = http(
            port,
            "GET",
            "/api/v1/hello",
            &[("Authorization", &bearer)],
            "",
        );
        assert_eq!(status, 200, "{answer}");
        let body = &answer[answer.find("\r\n\r\n").unwrap() + 4..];
        let hello: serde_json::Value =
            serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"));
        (hello["projects"].as_array().unwrap().iter())
            .map(|p| {
                let id = p["id"].as_str().unwrap().to_string();
                let marked = p["maintained_in"].is_string();
                (id, p["home"] == true, p["readonly"] == true, marked)
            })
            .collect()
    };
    let projects = |home: bool, external: bool, marked: bool| {
        vec![
            ("tyr/brake-example".to_string(), true, home, false),
            (
                "tyr/brake-customer-reqs".to_string(),
                false,
                external,
                marked,
            ),
        ]
    };
    assert_eq!(readonly(&[]), projects(false, false, false));
    assert_eq!(
        readonly(&["--mcp", "--write-externals"]),
        projects(false, false, false)
    );
    assert_eq!(readonly(&["--readonly"]), projects(true, true, false));
    mark_readonly(d.path());
    assert_eq!(readonly(&[]), projects(false, true, true));
}

/// Take what [`mark_readonly`] wrote out again.
fn unmark(home: &Path) {
    let model = home.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("    readonly: true\n", "")).unwrap();
}

/// <tyr-item id="c2fb29d3-25e6-4fad-bc39-9bbb90f8e49b" type="integrationtest">
/// `readonly: true` saved in the model in an editor counts for the next call over MCP and for the
/// next write of the web API, in a server of the project that lists the external and in one of
/// the external opened with `--project`: refused with the command of who asks. Taken away, both
/// write again without a new start, but an assistant without `--write-externals` still does not.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_mark_saved_while_a_server_runs_counts() {
    let runs: [(&[&str], bool, bool); 3] = [
        (&["--write-externals"], false, true),
        (&[], false, false),
        (&["--project", "brake-customer-reqs"], true, true),
    ];
    for (extra, there, agent_writes) in runs {
        let d = example();
        let runtime = tempfile::tempdir().unwrap();
        let (_s, port, token, web) = webui_with_mcp(d.path(), runtime.path(), extra);
        let mcp = Mcp::open(port, &token);
        let ext = d.top().join("brake-customer-reqs");
        let file = ext.join("requirements/customer.md");
        let agent = |title: &str| {
            let mut args = serde_json::json!({"item": "CUS-BRK-2", "title": title});
            if !there {
                args["project"] = "brake-customer-reqs".into();
            }
            mcp.call("tyr_set", args)
        };
        let browser = |title: &str| {
            let headers = [
                ("Authorization", web.as_str()),
                ("Content-Type", "application/json"),
            ];
            let body = serde_json::json!({"item": "CUS-BRK-2", "title": title}).to_string();
            let path = "/api/v1/projects/tyr%2Fbrake-customer-reqs/ops/set";
            http(port, "POST", path, &headers, &body)
        };
        let text = || std::fs::read_to_string(&file).unwrap();
        let both_write = |n: u32| {
            let (status, answer) = browser(&format!("By the browser {n}"));
            assert_eq!(status, 200, "{extra:?} {answer}");
            let r = agent(&format!("By the agent {n}"));
            assert_eq!(r["isError"] != true, agent_writes, "{extra:?} {r}");
            assert_eq!(text().contains(&format!("By the agent {n}")), agent_writes);
        };
        both_write(1);
        mark_readonly(d.path());
        let was = text();
        let (status, answer) = browser("Refused");
        assert_eq!(status, 403, "{answer}");
        let own =
            |c: &'static str| tyr_core::api::projects::in_own_directory(&ext, &c.into()).or_why();
        // Read as JSON: a Windows path stands there with its backslashes doubled.
        let refused = body(&answer);
        let said = refused["error"]["message"].as_str().unwrap();
        assert!(said.contains(&own("webui")), "{answer}");
        let r = agent("Refused");
        let e = &r["structuredContent"]["error"];
        assert_eq!(e["kind"], "read-only", "{r}");
        let said = e["message"].as_str().unwrap();
        assert!(
            said.contains(&format!("(`tyr_set` on `{}`)", own("mcp"))),
            "{said}"
        );
        assert_eq!(text(), was);
        unmark(d.path());
        both_write(2);
    }
}

/// Mark the external of the example at `home` `readonly: true` in its model.
fn mark_readonly(home: &Path) {
    let model = home.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
}

/// <tyr-item id="641998a9-7d1f-4512-b448-7761714e11e2" type="integrationtest">
/// `tyr webui`, without any flag, writes an external project through the web API with the
/// item's hash, the change sent as the web's to its windows; with `--readonly` the write
/// is refused as read-only and the file is left as it was (an external the model marks
/// `readonly: true`: tyr-server's `a_readonly_external_is_served_read_only`).
/// `--write-externals` without `--mcp` is refused.
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[test]
fn the_web_ui_writes_an_external_project() {
    let d = example();
    let file = d.top().join("brake-customer-reqs/requirements/customer.md");
    let write = |extra: &[&str]| -> (u16, String, Vec<serde_json::Value>) {
        let runtime = tempfile::tempdir().unwrap();
        let mut args = vec!["webui", "--no-open", "--port", "0"];
        args.extend_from_slice(extra);
        let _s = start(d.path(), runtime.path(), &args, 2);
        let port = port_of(&_s.lines[0]);
        let bearer = web_bearer(runtime.path());
        let mut ws = events(port, &bearer);
        let headers = [
            ("Authorization", bearer.as_str()),
            ("Content-Type", "application/json"),
        ];
        let ops = "/api/v1/projects/brake-customer-reqs/ops";
        let (_, shown) = http(
            port,
            "POST",
            &format!("{ops}/show"),
            &headers,
            r#"{"item":"CUS-BRK-2"}"#,
        );
        let hash = shown.split("\"hash\":\"").nth(1).unwrap()[..16].to_string();
        let (status, answer) = http(
            port,
            "POST",
            &format!("{ops}/set"),
            &headers,
            &format!(
                r#"{{"item":"CUS-BRK-2","replace":"150 ms","with":"120 ms","expected":"{hash}"}}"#
            ),
        );
        let changed = match status {
            200 => changes(&mut ws),
            _ => Vec::new(),
        };
        (status, answer, changed)
    };
    let before = std::fs::read_to_string(&file).unwrap();
    let (status, answer, _) = write(&["--readonly"]);
    assert_eq!(status, 403, "{answer}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    let (status, answer, changed) = write(&[]);
    assert_eq!(status, 200, "{answer}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("120 ms"));
    let ext: Vec<&serde_json::Value> = (changed.iter())
        .filter(|v| v["project"] == "tyr/brake-customer-reqs")
        .collect();
    assert_eq!(ext.len(), 1, "{changed:?}");
    assert_eq!(ext[0]["source"], "web", "{changed:?}");

    let r = tyr(d.path(), &["webui", "--no-open", "--write-externals"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(r.stderr.contains("--mcp"), "{}", r.stderr);
}

/// <tyr-item id="1fd35a9c-eea7-4f4f-ac6a-e943c3656b13" type="integrationtest">
/// A link written in the external project into this one, reviewed and then made suspect by
/// a change here, is marked reviewed through the web API in the external, as in the
/// external's own `tyr review`: none is left to review there; with and without version
/// control. Before, the opened project's `review --list` (text, and over the web API in
/// `elsewhere`) counts it with the command that lists it there; after, no more.
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
/// </tyr-item>
#[test]
fn the_web_ui_reviews_in_an_external_project() {
    for vcs in [false, true] {
        let d = example();
        let (home, ext) = (d.path().to_path_buf(), d.top().join("brake-customer-reqs"));
        let model = ext.join("tyr-model.yaml");
        let mut text = std::fs::read_to_string(&model).unwrap();
        text.push_str(concat!(
            "externals:\n  - id: tyr/brake-example\n    path: ../brake\n",
            "links:\n  - name: allocated_to\n    from: customer_req\n",
            "    to: tyr/brake-example:sys_req\n    review: true\n",
        ));
        std::fs::write(&model, text).unwrap();
        let run = |dir: &Path, args: &[&str]| {
            let r = tyr(dir, args);
            assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
            r
        };
        run(&ext, &["link", "CUS-BRK-1", "allocated_to", "SYS-BRK-1"]);
        run(&ext, &["review", "CUS-BRK-1"]);
        if vcs {
            for m in [&home, &ext] {
                let m = m.join("tyr-model.yaml");
                let t = std::fs::read_to_string(&m).unwrap();
                std::fs::write(&m, format!("vcs: git\n{t}")).unwrap();
            }
            let git = |args: &[&str]| {
                let out = tyr_core::vcs::command_outside_repository("git")
                    .args(args)
                    .current_dir(d.top())
                    .output()
                    .unwrap();
                assert!(out.status.success(), "{args:?}: {out:?}");
            };
            git(&["init", "-q"]);
            git(&["add", "-A"]);
            git(&[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-qm",
                "base",
            ]);
        }
        run(
            &home,
            &["set", "SYS-BRK-1", "--title", "Braking on any demand"],
        );
        let listed = |dir: &Path| {
            run(dir, &["review", "--list", "--format", "json"]).json()["links"]
                .as_array()
                .map_or(0, Vec::len)
        };
        assert_eq!(listed(&ext), 1, "vcs {vcs}");
        let text = run(&home, &["review", "--list"]).stdout;
        assert!(
            text.contains(
                "1 link from tyr/brake-customer-reqs waits for review there \
                 (`tyr --project tyr/brake-customer-reqs review --list`)"
            ),
            "{text}"
        );

        let runtime = tempfile::tempdir().unwrap();
        let s = start(
            &home,
            runtime.path(),
            &["webui", "--no-open", "--port", "0"],
            2,
        );
        let port = port_of(&s.lines[0]);
        let bearer = web_bearer(runtime.path());
        let headers = [
            ("Authorization", bearer.as_str()),
            ("Content-Type", "application/json"),
        ];
        // The opened project's list counts it, with where it is reviewed.
        let home_list = || {
            let (status, answer) = http(
                port,
                "POST",
                "/api/v1/projects/brake-example/ops/review",
                &headers,
                r#"{"list":true}"#,
            );
            assert_eq!(status, 200, "vcs {vcs}: {answer}");
            let body = answer.split_once("\r\n\r\n").map_or("", |(_, b)| b);
            serde_json::from_str::<serde_json::Value>(body).expect(&answer)["result"].take()
        };
        let v = home_list();
        let e = &v["elsewhere"][0];
        assert_eq!(e["project"], "tyr/brake-customer-reqs", "{v}");
        assert_eq!(e["name"], "Brake system, customer requirements", "{v}");
        assert_eq!(e["links"][0]["item"]["key"], "CUS-BRK-1", "{v}");
        assert_eq!(e["links"][0]["target"]["key"], "SYS-BRK-1", "{v}");
        let (status, answer) = http(
            port,
            "POST",
            "/api/v1/projects/brake-customer-reqs/ops/review",
            &headers,
            r#"{"items":["CUS-BRK-1"],"to":"tyr/brake-example:SYS-BRK-1"}"#,
        );
        assert_eq!(status, 200, "vcs {vcs}: {answer}");
        assert_eq!(listed(&ext), 0, "vcs {vcs}");
        // The hub's opened project sees the external's write: nothing left to count.
        let mut left = home_list();
        for _ in 0..50 {
            if left.get("elsewhere").is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            left = home_list();
        }
        assert!(left.get("elsewhere").is_none(), "vcs {vcs}: {left}");
    }
}

/// <tyr-item id="fb9a4200-5132-4aec-8516-b446d4a85a13" type="integrationtest">
/// `tyr webui --events` shows the files named from the directory it is started in, and opens on
/// the results.
///
/// The page it opens is Check's results, of an item when one is given, and the server gives those
/// of the files named. Started again with the same files, also named from another directory, or
/// without any, it opens the running server; with others, or against a server without files, it
/// is refused, naming the files that are shown. So are files a shell made of a pattern without
/// quotes, and a model that knows no events.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[test]
fn webui_shows_the_results_of_the_files_named() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let logs = d.path().join("test-results");
    let run = |dir: &Path, args: &[&str]| {
        tyr_core::vcs::command_outside_repository(EXE)
            .args(args)
            .current_dir(dir)
            .env("NO_COLOR", "1")
            .env(
                "TYR_CONFIG",
                d.path().join(".no-user-config/tyr-config.yml"),
            )
            .env("TYR_RUNTIME_DIR", runtime.path().join("tyr"))
            .env("TYR_STATE_DIR", common::state_dir())
            .output()
            .unwrap()
    };
    let refused = |dir: &Path, args: &[&str]| {
        let o = run(dir, args);
        assert!(!o.status.success(), "{args:?}: {o:?}");
        String::from_utf8(o.stderr).unwrap()
    };
    let web = ["webui", "--no-open", "--port", "0", "--events"];
    let s = start(&logs, runtime.path(), &[&web[..], &["run.log"]].concat(), 2);
    let next = "&next=/p/tyr/brake-example/check?view=results";
    assert!(s.lines[1].ends_with(next), "{:?}", s.lines);
    let port = port_of(&s.lines[0]);
    let headers = [
        ("Authorization", web_bearer(runtime.path())),
        ("Content-Type", "application/json".to_string()),
    ];
    let headers = headers.each_ref().map(|(k, v)| (*k, v.as_str()));
    let ask = "/api/v1/projects/_/ops/results";
    let (status, answer) = http(port, "POST", ask, &headers, "{}");
    assert_eq!(status, 200, "{answer}");
    let v = body(&answer)["result"].clone();
    let shown = tyr_core::api::events::results::Shown::read(&v).unwrap();
    assert!(shown.results.verdict.starts_with("failed: "), "{v}");
    // The command that gives the evidence is the one to type where it was started.
    assert!(shown.results.command.or_why().contains(" run.log"), "{v}");

    // The same files, by another name; and none named.
    let same = [&web[..], &["./test-results/run.log", "SW-BRK-1"]].concat();
    let again = start(d.path(), runtime.path(), &same, 2);
    let lines = again.lines.concat();
    assert!(lines.contains(&format!("127.0.0.1:{port}/")), "{lines}");
    let next = "/check?item=SW-BRK-1%26view=results";
    assert!(lines.contains(next), "{lines}");
    let plain = start(d.path(), runtime.path(), &["webui", "--no-open"], 2);
    let lines = plain.lines.concat();
    assert!(lines.contains(&format!("127.0.0.1:{port}/")), "{lines}");
    // Others.
    let e = refused(d.path(), &[&web[..], &["test-results/hil.xml"]].concat());
    assert!(
        e.contains("with other result files (") && e.contains("run.log"),
        "{e}"
    );
    assert!(e.contains("hil.xml") && e.contains("stop it"), "{e}");
    // What a shell makes of `test-results/*` without quotes.
    let left = ["test-results/hil.xml", "test-results/run.log"];
    let e = refused(d.path(), &[&web[..], &left].concat());
    assert!(e.contains("tyr webui --events"), "{e}");
    let left = [
        "test-results/hil.xml",
        "test-results/run.log",
        "test-results/run.log",
    ];
    let e = refused(d.path(), &[&web[..], &left].concat());
    assert!(e.contains("tyr webui --events"), "{e}");
    let e = refused(d.path(), &["webui", "--no-open", "SW-BRK-1", "SW-BRK-2"]);
    assert!(e.contains("one ITEM"), "{e}");
    drop(s);

    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let (before, rest) = text.split_once("event_sources:").unwrap();
    let after = rest.split_once("\n\n").map_or("", |(_, after)| after);
    std::fs::write(&model, format!("{before}{after}")).unwrap();
    let e = refused(d.path(), &[&web[..], &["test-results/run.log"]].concat());
    assert!(e.contains("event"), "{e}");
}

/// <tyr-item id="8021a52f-902d-404a-b585-14b2bb3815eb" type="integrationtest">
/// `tyr webui --events PATH --head REV` shows the files judged at that revision. Started again it
/// opens the running server for the same revision or without files, and is refused for another one
/// and for none, saying at which that one judges. A revision there is not, one git could take for an
/// option, and one without files or without version control are refused before anything is served.
/// <tyr-link type="verifies" target="ca6c8fd3-2164-4dfd-8c69-266f73219473"></tyr-link>
/// </tyr-item>
#[test]
fn webui_judges_the_files_at_a_version() {
    let d = example();
    let runtime = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(d.path())
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?}: {o:?}");
    };
    let refused = |args: &[&str]| {
        let o = tyr_core::vcs::command_outside_repository(EXE)
            .args(["webui", "--no-open", "--port", "0"])
            .args(args)
            .current_dir(d.path())
            .env("NO_COLOR", "1")
            .env(
                "TYR_CONFIG",
                d.path().join(".no-user-config/tyr-config.yml"),
            )
            .env("TYR_RUNTIME_DIR", runtime.path().join("tyr"))
            .env("TYR_STATE_DIR", common::state_dir())
            .output()
            .unwrap();
        assert!(!o.status.success(), "{args:?}: {o:?}");
        String::from_utf8(o.stderr).unwrap()
    };
    let files = ["--events", "test-results/run.log"];
    let at = |rev| [&files[..], &["--head", rev]].concat();
    assert!(refused(&at("HEAD")).contains("version control"));
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("vcs: git\n{text}")).unwrap();
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    git(&["tag", "v1"]);
    assert!(refused(&["--head", "v1"]).contains("--events"));
    let e = refused(&at("v2"));
    assert!(e.contains("unknown revision 'v2'"), "{e}");
    let e = refused(&[&files[..], &["--head=--output=written"]].concat());
    assert!(e.contains("invalid revision '--output=written'"), "{e}");
    assert!(!d.path().join("written").exists());

    let web = |more: &[&'static str]| [&["webui", "--no-open", "--port", "0"], more].concat();
    let s = start(d.path(), runtime.path(), &web(&at("v1")), 2);
    let port = port_of(&s.lines[0]);
    let headers = [
        ("Authorization", web_bearer(runtime.path())),
        ("Content-Type", "application/json".to_string()),
    ];
    let headers = headers.each_ref().map(|(k, v)| (*k, v.as_str()));
    let ask = "/api/v1/projects/_/ops/results";
    let (status, answer) = http(port, "POST", ask, &headers, "{}");
    assert_eq!(status, 200, "{answer}");
    let shown = tyr_core::api::events::results::Shown::read(&body(&answer)["result"]).unwrap();
    assert_eq!(shown.results.version.as_deref(), Some("v1"));
    assert!(
        shown.results.command.or_why().contains(" --head v1"),
        "{shown:?}"
    );

    for same in [web(&at("v1")), web(&[])] {
        let again = start(d.path(), runtime.path(), &same, 2);
        let lines = again.lines.concat();
        assert!(lines.contains(&format!("127.0.0.1:{port}/")), "{lines}");
    }
    for other in [&files[..], &at("HEAD")] {
        let e = refused(other);
        assert!(e.contains("which judges these result files at v1"), "{e}");
        assert_eq!(e.contains(", judged at HEAD"), other.len() > 2, "{e}");
    }
}

/// <tyr-item id="1b6d9e30-84c7-4f25-a0e3-5d7c2f96b814" type="integrationtest">
/// `tyr_check` through the server says what the last merge did not keep as over standard input,
/// and the server tells it to the web UI beside the check.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_merge_did_not_keep_is_said_over_http() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let git = |args: &[&str]| {
        let out = tyr_core::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(p)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", p.join(".no-global-gitconfig"))
            .output();
        out.is_ok_and(|o| o.status.success())
    };
    common::merge_that_drops(p, &git);
    if !p.join(".git").exists() {
        return;
    }
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, web) = webui_with_mcp(p, runtime.path(), &[]);
    let r = Mcp::open(port, &token).call("tyr_check", serde_json::json!({}));
    let note = r["structuredContent"]["note"].as_str().unwrap();
    assert!(note.contains("a branch changed: R-1; "), "{note}");
    let headers = [
        ("Authorization", web.as_str()),
        ("Content-Type", "application/json"),
    ];
    let path = "/api/v1/projects/_/ops/shown";
    let (_, shown) = http(port, "POST", path, &headers, "{}");
    assert_eq!(body(&shown)["result"]["beside"][0], note, "{shown}");
}

/// <tyr-item id="4f34d12a-862a-45c7-a4a3-ac553edf413d" type="integrationtest">
/// Over MCP on a server's endpoint, `tyr_review` refuses to mark links it does not name, writing nothing: for `.`, a
/// directory, a document's path, a glob, a query, several items without `to`, all of them named,
/// and whatever the call says of who asks, here and in an external project; the refusal gives the
/// calls that work. It lists the same, and marks the links of one item and those of several to one
/// target.
/// <tyr-link type="verifies" target="ecd4e88d-d75b-4c9f-9c8d-1d9113e653cc"></tyr-link>
/// </tyr-item>
#[test]
fn an_assistant_reviews_only_links_it_names_over_http() {
    let d = tempfile::tempdir().unwrap();
    let home = common::waiting_links(d.path());
    let runtime = tempfile::tempdir().unwrap();
    let (_s, port, token, _) = webui_with_mcp(&home, runtime.path(), &["--write-externals"]);
    let mcp = Mcp::open(port, &token);
    common::reviews_only_named_links(d.path(), |name, args| mcp.call(name, args));
}
