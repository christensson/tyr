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
    use std::io::Read;
    let mut s = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        std::time::Duration::from_millis(500),
    )
    .ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .ok()?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut answer = String::new();
    s.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.1 200").then(|| body.to_string())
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
        let _ = std::fs::remove_file(&discovery);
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
