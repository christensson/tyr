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
/// directory is `runtime`, so discovery files and tokens stay in the test's copy.
fn start(dir: &Path, runtime: &Path, args: &[&str], n: usize) -> Running {
    let mut child = Command::new(EXE)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .env("XDG_RUNTIME_DIR", runtime)
        .env("TMPDIR", runtime)
        .env_remove("TYR_MCP_TOKEN")
        .env_remove("TYR_PROJECTS")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut lines = Vec::new();
    for _ in 0..n {
        let mut l = String::new();
        if out.read_line(&mut l).unwrap() == 0 {
            break;
        }
        lines.push(l.trim_end().to_string());
    }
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
/// `tyr webui --no-open --port 0` serves the project and prints a one-time login address
/// that sets the session cookie; the discovery file in the runtime directory is the
/// user's only, and its token reaches the API; a second `tyr webui` for the project
/// opens the running server with a new address instead of starting one.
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
        .find(|e| e.file_name().to_string_lossy().starts_with("webui-"))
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
