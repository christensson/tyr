//! `tyr webui` and `tyr mcp --port`: start the server of `tyr-server` (ADR 0020).
//!
//! The web UI writes a discovery file in the user's runtime directory (port and token,
//! readable by the user only), so a second `tyr webui` for the same project asks the
//! running server for a login code and opens the browser on it instead of starting
//! another.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tyr_core::model::Model;

#[cfg(feature = "webui")]
use crate::cli::WebuiCli;

/// The runtime file for `kind` (`webui`, `mcp`) of the project at `root`.
fn runtime_file(root: &Path, kind: &str, ext: &str) -> Result<PathBuf> {
    let dir = tyr_core::lock::runtime_dir().map_err(anyhow::Error::from)?;
    Ok(dir.join(format!("{kind}-{}.{ext}", tyr_core::lock::root_key(root))))
}

/// Write a file only its owner may read.
fn write_private(path: &Path, text: &str) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options
        .open(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    f.write_all(text.as_bytes())?;
    Ok(())
}

#[cfg(feature = "webui")]
/// A small HTTP/1.1 POST to the local server, for the discovery handshake; the body of a
/// 200 answer.
fn post_local(port: u16, path: &str, token: &str) -> Option<String> {
    match post_json(port, path, token, "") {
        Some((200, body)) => Some(body),
        _ => None,
    }
}

#[cfg(feature = "webui")]
/// POST `body` (JSON, may be empty) to the local server: its status and body.
fn post_json(port: u16, path: &str, token: &str, body: &str) -> Option<(u16, String)> {
    use std::io::Read;
    let mut s = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        std::time::Duration::from_millis(500),
    )
    .ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .ok()?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut answer = String::new();
    s.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    let status = head.get(9..12)?.parse().ok()?;
    Some((status, body.to_string()))
}

#[cfg(feature = "webui")]
/// Point the user at places in the running UI of the project at `dir` (`tyr point`, the
/// tool `tyr_point`; ADR 0023): `args` as the tool takes them, `from` who asks. With
/// `status` say what became of a request, with `withdraw` take one back. The structured
/// answer and its text.
pub fn point(
    dir: &Path,
    mut args: serde_json::Value,
    from: &str,
) -> tyr_core::Result<(serde_json::Value, String)> {
    let model = Model::discover(dir)?;
    let none = || {
        tyr_core::err!(
            NotFound,
            "no UI is running for this project; ask the user to start it with `tyr webui` (or the terminal UI with `tyr tui --mcp`)"
        )
    };
    let discovery =
        runtime_file(&model.root, "webui", "json").map_err(|e| tyr_core::err!(Io, "{e:#}"))?;
    let text = std::fs::read_to_string(&discovery).map_err(|_| none())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| none())?;
    let (Some(port), Some(token)) = (v["port"].as_u64(), v["token"].as_str()) else {
        return Err(none());
    };
    // The places are checked here first: the same refusals without a running UI.
    let asking = args["status"].is_null() && args["withdraw"].is_null();
    if asking {
        tyr_core::api::point::targets_of(&args)?;
    }
    if let Some(m) = args.as_object_mut() {
        m.retain(|_, v| !v.is_null());
        m.insert("from".into(), serde_json::json!(from));
    }
    let (status, body) =
        post_json(port as u16, "/api/v1/point", token, &args.to_string()).ok_or_else(none)?;
    let answer: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    if status != 200 {
        let message = answer["message"].as_str().unwrap_or(&body).to_string();
        let kind = match status {
            404 => tyr_core::ErrorKind::NotFound,
            409 => tyr_core::ErrorKind::Ambiguous,
            _ => tyr_core::ErrorKind::InvalidInput,
        };
        return Err(tyr_core::Error::new(kind, message));
    }
    if !args["status"].is_null() {
        let text = answer["text"].as_str().unwrap_or_default().to_string();
        return Ok((answer["status"].clone(), text));
    }
    if let Some(id) = args["withdraw"].as_str() {
        let text = match answer["answer"].as_str() {
            Some("withdrawn") => format!("Withdrew {id}: it left every window."),
            Some(a) => format!("{id} was answered already ({a}): nothing to withdraw."),
            None => String::new(),
        };
        return Ok((answer, text));
    }
    let windows = answer["windows"].as_u64().unwrap_or(0);
    let id = answer["request"].as_str().unwrap_or_default();
    let tui = v["ui"] == "tui";
    let (targets, _) = tyr_core::api::point::targets_of(&args)?;
    let what = match targets.as_slice() {
        [t] => t.place.label(),
        ts => format!("{} places", ts.len()),
    };
    let replaced = if answer["replaced"] == true {
        " It replaces your open request with the same places."
    } else {
        ""
    };
    let after = format!(
        "{replaced} Request {id}: `tyr point --status {id}` says later what the user did; do not wait for it."
    );
    let text = if tui {
        format!("Pointed the terminal UI at {what}; the user decides whether to go there.{after}")
    } else if windows == 0 {
        format!(
            "No window of the web UI is open: the user will see it when they open one (`tyr webui` prints its address).{after}"
        )
    } else {
        format!(
            "Pointed the web UI ({windows} window{}) at {what}; the user decides whether to go there.{after}",
            if windows == 1 { "" } else { "s" }
        )
    };
    let result = serde_json::json!({
        "request": answer["request"],
        "windows": windows,
        "replaced": answer["replaced"],
    });
    Ok((result, text))
}

#[cfg(feature = "webui")]
/// The id the API uses for the opened project.
fn project_id(model: &Model) -> String {
    model.id.clone().unwrap_or_else(|| "_".into())
}

#[cfg(feature = "webui")]
fn open_or_print(url: &str, no_open: bool, browser: Option<&str>) {
    if no_open {
        return;
    }
    let opened = match browser {
        Some(b) => crate::config::split_words(b).and_then(|mut words| {
            words.push(url.to_string());
            let (program, args) = words.split_first().expect("a program");
            std::process::Command::new(program)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(|_| ())
                .with_context(|| format!("cannot run {program}"))
        }),
        None => crate::opener::open_url(url),
    };
    if let Err(e) = opened {
        eprintln!("tyr webui: cannot open the browser ({e:#}); open the address above");
    }
}

#[cfg(feature = "webui")]
pub fn run(dir: &Path, a: WebuiCli) -> Result<()> {
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let (config, _) = crate::config::load().unwrap_or_default();
    let next = match &a.item {
        Some(item) => format!("/p/{}/item/{item}", project_id(&model)),
        None => "/".into(),
    };
    let discovery = runtime_file(&root, "webui", "json")?;

    // A server for this project runs already: open it.
    if let Ok(text) = std::fs::read_to_string(&discovery)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        && let (Some(port), Some(token)) = (v["port"].as_u64(), v["token"].as_str())
        && let Some(answer) = post_local(port as u16, "/api/v1/codes", token)
        && let Ok(code) = serde_json::from_str::<serde_json::Value>(&answer)
        && let Some(code) = code["code"].as_str()
    {
        let url = format!("http://127.0.0.1:{port}/auth?code={code}&next={next}");
        println!(
            "tyr webui: already serving {} at http://127.0.0.1:{port}/",
            root.display()
        );
        println!("  {url}");
        open_or_print(&url, a.no_open, config.webui.browser.as_deref());
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let mut opts = tyr_server::Options::new(root.clone());
        opts.readonly = a.readonly;
        opts.write_externals = a.write_externals;
        opts.locations = crate::config::locations();
        if let Some(h) = a.host {
            opts.host = h;
        }
        opts.port = a.port.or(config.webui.port).unwrap_or(0);
        opts.allowed_hosts = a.allowed_host.clone();
        let mcp = if a.mcp {
            Some(mcp_mount(
                &root,
                a.mcp_readonly,
                a.write_externals,
                a.mcp_files,
            )?)
        } else {
            None
        };
        let token = mcp.as_ref().map(|m| m.1.clone());
        let server = tyr_server::Server::bind(opts, mcp.map(|m| (m.0, m.1)))
            .await
            .map_err(anyhow::Error::msg)?;
        if let Some(n) = NOTIFY.get() {
            let _ = n.set(server.notifier());
        }
        let port = server.addr.port();
        write_private(
            &discovery,
            &serde_json::json!({
                "port": port,
                "token": server.auth.token,
                "pid": std::process::id(),
                "root": root,
            })
            .to_string(),
        )?;
        let url = server.login_url(&next);
        println!(
            "tyr webui: serving {} at http://127.0.0.1:{port}/ ({}); Ctrl+C stops it",
            root.display(),
            if a.readonly {
                "read-only"
            } else {
                "read-write"
            }
        );
        if !tyr_server::has_web() {
            println!(
                "  this tyr has no browser app built in: `cargo xtask web`, then build tyr again"
            );
        }
        println!("  {url}");
        if let Some(t) = token {
            print_mcp(port, &t, a.mcp_readonly);
        }
        open_or_print(&url, a.no_open, config.webui.browser.as_deref());
        let r = server.run().await.map_err(anyhow::Error::msg);
        remove_own(&discovery);
        r
    })
}

#[cfg(feature = "webui")]
fn print_mcp(port: u16, token: &str, readonly: bool) {
    println!(
        "  MCP{}: http://127.0.0.1:{port}/mcp\n  claude mcp add --transport http tyr http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {token}\"",
        if readonly { " (read-only)" } else { "" }
    );
}

/// The notifier of the server the MCP endpoint is mounted on, set once it is bound.
static NOTIFY: std::sync::OnceLock<std::sync::Arc<std::sync::OnceLock<tyr_server::Notifier>>> =
    std::sync::OnceLock::new();

#[cfg(feature = "webui")]
/// The MCP endpoint and its token: `--token`, else `$TYR_MCP_TOKEN`, else one kept per
/// project in the runtime directory.
fn mcp_mount(
    root: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
) -> Result<(tyr_server::axum::Router, String)> {
    mcp_mount_with(root, readonly, write_externals, files, None)
}

fn mcp_mount_with(
    root: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    token: Option<String>,
) -> Result<(tyr_server::axum::Router, String)> {
    #[cfg(feature = "mcp-http")]
    {
        let token = match token.or_else(|| {
            std::env::var("TYR_MCP_TOKEN")
                .ok()
                .filter(|t| !t.is_empty())
        }) {
            Some(t) => t,
            None => {
                let f = runtime_file(root, "mcp", "token")?;
                match std::fs::read_to_string(&f) {
                    Ok(t) if t.trim().len() >= 32 => t.trim().to_string(),
                    _ => {
                        let t = format!(
                            "{}{}",
                            tyr_server::auth::secret(),
                            tyr_server::auth::secret()
                        );
                        write_private(&f, &t)?;
                        t
                    }
                }
            }
        };
        let cell = NOTIFY
            .get_or_init(|| std::sync::Arc::new(std::sync::OnceLock::new()))
            .clone();
        let router = crate::mcp::http_router(root, readonly, write_externals, files, cell);
        Ok((router, token))
    }
    #[cfg(not(feature = "mcp-http"))]
    {
        let _ = (root, readonly, write_externals, files, token);
        anyhow::bail!("this tyr was built without MCP over HTTP (feature 'mcp-http')")
    }
}

/// `tyr mcp --port N`: MCP over Streamable HTTP, without the web UI.
#[cfg(feature = "mcp-http")]
pub fn mcp_http(dir: &Path, a: crate::cli::McpCli) -> Result<()> {
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let mut opts = tyr_server::Options::new(root.clone());
        opts.readonly = a.readonly;
        opts.write_externals = a.write_externals;
        opts.locations = crate::config::locations();
        opts.web = false;
        if let Some(h) = a.host {
            opts.host = h;
        }
        opts.port = a.port.unwrap_or(0);
        opts.allowed_hosts = a.allowed_host.clone();
        let (router, token) =
            mcp_mount_with(&root, a.readonly, a.write_externals, a.files, a.token.clone())?;
        let server = tyr_server::Server::bind(opts, Some((router, token.clone())))
            .await
            .map_err(anyhow::Error::msg)?;
        if let Some(n) = NOTIFY.get() {
            let _ = n.set(server.notifier());
        }
        let port = server.addr.port();
        println!(
            "tyr mcp: serving {} ({}{}) on http://127.0.0.1:{port}/mcp; Ctrl+C stops it",
            root.display(),
            if a.readonly { "read-only" } else { "read-write" },
            if a.files { ", file mode" } else { "" }
        );
        println!(
            "  claude mcp add --transport http tyr http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {token}\""
        );
        server.run().await.map_err(anyhow::Error::msg)
    })
}

/// `tyr tui --mcp`: MCP over HTTP for this project on a thread of its own while the
/// terminal UI runs. The UI cannot print, so the address goes into the discovery file (for
/// `tyr point`) and into what [`crate::tui::Link`] says; writes through MCP and on disk
/// reach the UI at once, and so do requests to point the user at places, which it answers.
#[cfg(all(feature = "tui", feature = "mcp-http"))]
pub fn tui_server(
    dir: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    port: Option<u16>,
) -> Result<crate::tui::Link> {
    use crate::tui::Incoming;
    use tyr_core::api::wire::Event;
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let (to_ui, rx) = std::sync::mpsc::channel::<Incoming>();
    let (answers, from_ui) = std::sync::mpsc::channel::<serde_json::Value>();
    let (ready, started) = std::sync::mpsc::channel::<Result<String>>();
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = ready.send(Err(anyhow::anyhow!("cannot start the async runtime: {e}")));
                return;
            }
        };
        rt.block_on(async move {
            let bound = async {
                let mut opts = tyr_server::Options::new(root.clone());
                opts.readonly = readonly;
                opts.write_externals = write_externals;
                opts.locations = crate::config::locations();
                opts.web = false;
                opts.point = true;
                opts.port = port.unwrap_or(0);
                let (router, token) =
                    mcp_mount_with(&root, readonly, write_externals, files, None)?;
                let server = tyr_server::Server::bind(opts, Some((router, token.clone())))
                    .await
                    .map_err(anyhow::Error::msg)?;
                if let Some(n) = NOTIFY.get() {
                    let _ = n.set(server.notifier());
                }
                let port = server.addr.port();
                let discovery = runtime_file(&root, "webui", "json")?;
                // A web UI already open keeps the requests (`tyr point`).
                let taken = other_ui(&discovery);
                if !taken {
                    write_private(
                        &discovery,
                        &serde_json::json!({
                            "port": port,
                            "token": server.auth.token,
                            "pid": std::process::id(),
                            "root": root,
                            "ui": "tui",
                        })
                        .to_string(),
                    )?;
                }
                // Where `tyr point` goes first: what the user most needs of the line.
                let about = format!(
                    "{}MCP{} at http://127.0.0.1:{port}/mcp, token {token}",
                    if taken {
                        "`tyr point` goes to the web UI open for this project, not here; "
                    } else {
                        ""
                    },
                    if readonly { " (read-only)" } else { "" },
                );
                anyhow::Ok((server, about))
            };
            let (server, about) = match bound.await {
                Ok(b) => b,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok(about));
            // Changes and requests to point at places to the UI; its answers to the server.
            let mut events = server.hub.events.subscribe();
            let hub = server.hub.clone();
            tokio::spawn(async move {
                loop {
                    let incoming = match events.recv().await {
                        Ok(Event::Changed { .. } | Event::Hello(_)) => Incoming::Changed,
                        Ok(Event::Point(r)) => Incoming::Point(r),
                        Ok(Event::Vcs { .. }) => Incoming::History,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            Incoming::Changed
                        }
                        Err(_) => return,
                    };
                    if to_ui.send(incoming).is_err() {
                        return;
                    }
                }
            });
            tokio::task::spawn_blocking(move || {
                // The terminal UI is a window: requests reach it.
                hub.window(true);
                while let Ok(a) = from_ui.recv() {
                    let _ = tyr_server::point::answer_to(&hub, &a);
                }
            });
            let _ = server.run().await;
        });
    });
    let about = started
        .recv()
        .map_err(|_| anyhow::anyhow!("the MCP server stopped before it started"))??;
    Ok(crate::tui::Link { rx, answers, about })
}

/// Remove the discovery file the terminal UI wrote, unless another UI took it over since.
#[cfg(all(feature = "tui", feature = "mcp-http"))]
pub fn tui_server_stopped(dir: &Path) {
    let Ok(model) = Model::discover(dir) else {
        return;
    };
    if let Ok(f) = runtime_file(&model.root, "webui", "json") {
        remove_own(&f);
    }
}

/// The discovery file names a UI of another process that still answers.
#[cfg(all(feature = "tui", feature = "mcp-http"))]
fn other_ui(discovery: &Path) -> bool {
    let Ok(t) = std::fs::read_to_string(discovery) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else {
        return false;
    };
    v["pid"].as_u64() != Some(u64::from(std::process::id()))
        && v["port"].as_u64().is_some_and(|p| {
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([127, 0, 0, 1], p as u16)),
                std::time::Duration::from_millis(300),
            )
            .is_ok()
        })
}

/// Remove the discovery file if this process wrote it: another UI may have taken it over.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn remove_own(discovery: &Path) {
    if let Ok(t) = std::fs::read_to_string(discovery)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
        && v["pid"].as_u64() == Some(u64::from(std::process::id()))
    {
        let _ = std::fs::remove_file(discovery);
    }
}

#[cfg(all(test, feature = "tui", feature = "mcp-http", feature = "webui"))]
mod tests {
    use super::*;
    use std::io::{Read, Write};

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

    fn post(port: u16, path: &str, token: &str, body: &str) -> (u16, String) {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!(
            concat!(
                "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
                "Authorization: Bearer {}\r\nContent-Type: application/json\r\n",
                "Accept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n{}"
            ),
            path,
            port,
            token,
            body.len(),
            body
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        (out[9..12].parse().unwrap(), out)
    }

    /// <tyr-item id="a902b4c0-2f9a-4530-9600-d4541bcb5d81" type="unittest">
    /// `tyr tui --mcp` serves MCP with its own token beside the terminal UI, registers
    /// itself so that `tyr point` reaches it and says it asked the terminal UI, passes
    /// the request on to the UI, and tells the UI at once of a change on disk. A UI of
    /// another process still open keeps the requests, which the line about the server says
    /// first, and its file is left in place.
    /// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn terminal_ui_serves_mcp() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("brake");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            &dir,
        );
        let model = dir.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
        let link = tui_server(&dir, false, false, false, None).unwrap();
        assert!(
            link.about.starts_with("MCP at http://127.0.0.1:"),
            "{}",
            link.about
        );
        let token = link.about.rsplit("token ").next().unwrap().to_string();
        let port: u16 = link.about["MCP at http://127.0.0.1:".len()..]
            .split('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        // The MCP endpoint answers with its token, and only with it.
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
        assert_eq!(post(port, "/mcp", &token, init).0, 200);
        assert_eq!(post(port, "/mcp", "wrong", init).0, 401);
        // No browser app is served, and the MCP token opens nothing else.
        assert_ne!(post(port, "/api/v1/codes", &token, "").0, 200);
        // `tyr point` finds it.
        let (_, text) = point(
            &dir,
            serde_json::json!({"item": "SW-BRK-1", "message": "look"}),
            "the command line",
        )
        .unwrap();
        assert!(
            text.starts_with("Pointed the terminal UI at SW-BRK-1"),
            "{text}"
        );
        let wait = std::time::Duration::from_secs(10);
        let r = loop {
            match link.rx.recv_timeout(wait).unwrap() {
                crate::tui::Incoming::Point(r) => break r,
                _ => continue,
            }
        };
        assert_eq!(
            (r.targets[0].place.label(), r.message.as_deref()),
            ("SW-BRK-1".to_string(), Some("look"))
        );
        // An answer goes to the others; a change on disk reaches the UI.
        link.answers
            .send(serde_json::json!({"request": r.request, "seen": 0, "answer": "done"}))
            .unwrap();
        let f = dir.join("requirements/software/brake-sw.md");
        let t = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, t.replacen("brake light", "brake lamp", 1)).unwrap();
        let mut seen = (false, false);
        let until = std::time::Instant::now() + wait;
        while !(seen.0 && seen.1) && std::time::Instant::now() < until {
            match link.rx.recv_timeout(wait) {
                Ok(crate::tui::Incoming::Point(a)) if a.request == r.request => {
                    seen.0 = a.answer == tyr_core::api::point::Answer::Done && a.marks[0].seen
                }
                Ok(crate::tui::Incoming::Changed) => seen.1 = true,
                _ => {}
            }
        }
        assert_eq!(seen, (true, true));
        let discovery =
            runtime_file(&Model::discover(&dir).unwrap().root, "webui", "json").unwrap();
        // Another process's UI that answers keeps the requests.
        let other = format!(r#"{{"port":{port},"token":"t","pid":1}}"#);
        std::fs::write(&discovery, &other).unwrap();
        let second = tui_server(&dir, true, false, false, None).unwrap();
        assert!(
            second.about.starts_with(
                "`tyr point` goes to the web UI open for this project, not here; MCP (read-only) at"
            ),
            "{}",
            second.about
        );
        tui_server_stopped(&dir);
        assert_eq!(std::fs::read_to_string(&discovery).unwrap(), other);
        // Its own file is removed when the terminal UI quits.
        std::fs::remove_file(&discovery).unwrap();
        let _third = tui_server(&dir, false, false, false, None).unwrap();
        assert!(discovery.exists());
        tui_server_stopped(&dir);
        assert!(!discovery.exists());
    }
}
