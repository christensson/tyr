//! `tyr webui` and `tyr mcp --port`: start the server of `tyr-server` (ADR 0020).
//!
//! Every process serving a UI of a project (`tyr webui`, `tyr tui --mcp`) registers
//! itself in the user's runtime directory: a file of its own with the UI, port and token,
//! readable by the user only, removed when it stops. A second `tyr webui` for the same
//! project asks a running web UI for a login code and opens the browser on it instead of
//! starting another; `tyr point` asks the UIs registered. A registration left behind by
//! a killed process is removed by the next reader. A UI is sent its token only after its
//! port answered with the server's instance as registered, never to another program that
//! took the port.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tyr_core::api::projects::Opener;
use tyr_core::model::Model;

#[cfg(feature = "webui")]
use crate::cli::WebuiCli;

#[cfg(feature = "webui")]
mod flags;
#[cfg(feature = "webui")]
use flags::Flags;

/// The runtime file for `kind` (`mcp`) of the project at `root`.
#[cfg(feature = "mcp-http")]
fn runtime_file(root: &Path, kind: &str, ext: &str) -> Result<PathBuf> {
    let dir = tyr_core::lock::runtime_dir().map_err(anyhow::Error::from)?;
    Ok(dir.join(format!("{kind}-{}.{ext}", tyr_core::lock::root_key(root))))
}

/// Write a file only its owner may read: written beside it first, then renamed over it,
/// so that a reader never sees it half written.
fn write_private(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options
        .open(&tmp)
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    f.write_all(text.as_bytes())?;
    drop(f);
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

/// A UI serving a project, as its registration file in the runtime directory says: which
/// (`web`, `tui`), its address and its token.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
#[derive(Debug, Clone)]
pub struct Registered {
    path: PathBuf,
    pub ui: String,
    address: tyr_server::Address,
    token: String,
    /// The server's instance ([`tyr_server::Hub::instance`]): it names every answer.
    instance: String,
}

/// This process's registration as a UI serving a project: one file per serving process,
/// `ui-<project>-<pid>-<port>.json`, readable by the user only, removed when dropped.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
pub struct Registration {
    path: PathBuf,
}

#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
impl Drop for Registration {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Register this process as UI `ui` serving the project at `root` on `port` with
/// `server`'s token and instance.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn register(root: &Path, ui: &str, server: &tyr_server::Server) -> Result<Registration> {
    let (port, token) = (server.addr.port(), &server.auth.token);
    let dir = tyr_core::lock::runtime_dir().map_err(anyhow::Error::from)?;
    let path = dir.join(format!(
        "ui-{}-{}-{port}.json",
        tyr_core::lock::root_key(root),
        std::process::id()
    ));
    let mut about = serde_json::json!({
        "ui": ui,
        "connect": server.address.connect.to_string(),
        "host": server.address.host,
        "token": token,
        "instance": server.hub.instance,
        "pid": std::process::id(),
        "root": root,
    });
    // For an older tyr, which looks on 127.0.0.1 and removes the file of a server it does not
    // find there: only where it does.
    if server.address.connect.ip() == std::net::Ipv4Addr::LOCALHOST {
        about["port"] = port.into();
    }
    write_private(&path, &about.to_string())?;
    Ok(Registration { path })
}

/// The UIs registered for the project at `root`, the web UIs first, then in the order
/// they started. A registration whose process no longer runs is removed; whether the
/// others still serve is found when they are asked ([`ask`]). One without an instance
/// (of an older tyr) cannot be told from another program on its port, and is left out.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn registrations(root: &Path) -> Vec<Registered> {
    let Ok(dir) = tyr_core::lock::runtime_dir() else {
        return Vec::new();
    };
    let prefix = format!("ui-{}-", tyr_core::lock::root_key(root));
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(bool, std::time::SystemTime, Registered)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with(&prefix) || !name.ends_with(".json") {
                return None;
            }
            let path = e.path();
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            let pid = v["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
            if pid.is_some_and(|p| !running(p)) {
                let _ = std::fs::remove_file(&path);
                return None;
            }
            let address = match (v["connect"].as_str(), v["host"].as_str()) {
                (Some(connect), Some(host)) => tyr_server::Address::read(connect, host)?,
                // Of an older tyr, which looks on loopback only.
                _ => {
                    let port = u16::try_from(v["port"].as_u64()?).ok()?;
                    tyr_server::Address::new(([127, 0, 0, 1], port).into(), &[])
                }
            };
            let r = Registered {
                ui: v["ui"].as_str()?.to_string(),
                address,
                token: v["token"].as_str()?.to_string(),
                instance: v["instance"].as_str()?.to_string(),
                path,
            };
            let started = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((r.ui != "web", started, r))
        })
        .collect();
    out.sort_by(|a, b| (a.0, a.1, &a.2.path).cmp(&(b.0, b.1, &b.2.path)));
    out.into_iter().map(|(_, _, r)| r).collect()
}

/// Whether the process `pid` runs: on Unix one that exists (also another user's), on
/// Windows one that can be opened and has not ended. Elsewhere taken to run.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Some(pid) = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return false;
        };
        !matches!(
            rustix::process::test_kill_process(pid),
            Err(rustix::io::Errno::SRCH)
        )
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
        };
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: plain calls on a process id; the handle opened is closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                // No such process; any other refusal is about one that exists.
                return GetLastError() != ERROR_INVALID_PARAMETER;
            }
            let mut code = 0u32;
            let read = GetExitCodeProcess(h, &mut code) != 0;
            CloseHandle(h);
            !read || code == STILL_ACTIVE as u32
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

/// What a registered UI answered.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
#[cfg_attr(not(feature = "webui"), allow(dead_code))]
enum Reached {
    /// Its HTTP status and body.
    Answer(u16, String),
    /// Nothing listens on its port, another server does (it answers without the
    /// registered instance) or it refused the token: the registration was left behind (the
    /// process was killed) and is removed.
    Gone,
    /// It did not answer in time: kept, it may be busy.
    Silent,
}

/// What a server on a port answered: its status, the instance it named (`tyr-instance`)
/// and its body.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
enum Http {
    Answer(u16, Option<String>, String),
    /// Nothing listens.
    Refused,
    /// No answer in time, or not one of HTTP.
    Silent,
}

/// POST `body` (JSON, may be empty) to the registered UI `r` at its address with its token,
/// once the port proved to be that UI (it named the registered instance without the
/// token); a registration whose UI is gone is removed.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn ask(r: &Registered, path: &str, body: &str) -> Reached {
    let ours = |instance: &Option<String>| instance.as_deref() == Some(r.instance.as_str());
    let reached = match http(&r.address, "GET", "/api/v1/hello", None, "") {
        Http::Answer(_, instance, _) if ours(&instance) => {
            match http(&r.address, "POST", path, Some(&r.token), body) {
                Http::Answer(401, ..) => Reached::Gone,
                Http::Answer(status, instance, text) if ours(&instance) => {
                    Reached::Answer(status, text)
                }
                Http::Answer(..) | Http::Refused => Reached::Gone,
                Http::Silent => Reached::Silent,
            }
        }
        Http::Answer(..) | Http::Refused => Reached::Gone,
        Http::Silent => Reached::Silent,
    };
    if matches!(reached, Reached::Gone) {
        let _ = std::fs::remove_file(&r.path);
    }
    reached
}

/// Send `body` (JSON, may be empty) to the server at `to`, with the bearer
/// `token` when given.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
fn http(
    to: &tyr_server::Address,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> Http {
    use std::io::Read;
    // Long enough for a refused connection to say so on every system.
    let mut s = match std::net::TcpStream::connect_timeout(
        &to.connect,
        std::time::Duration::from_millis(2500),
    ) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Http::Silent,
        Err(_) => return Http::Refused,
    };
    if s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .is_err()
    {
        return Http::Silent;
    }
    let auth = token.map_or_else(String::new, |t| format!("Authorization: Bearer {t}\r\n"));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        to.host,
        body.len()
    );
    let mut answer = String::new();
    if s.write_all(req.as_bytes()).is_err() || s.read_to_string(&mut answer).is_err() {
        return Http::Silent;
    }
    let Some((head, body)) = answer.split_once("\r\n\r\n") else {
        return Http::Silent;
    };
    let instance = head.lines().skip(1).find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(tyr_server::INSTANCE_HEADER)
            .then(|| value.trim().to_string())
    });
    match head.get(9..12).and_then(|s| s.parse().ok()) {
        Some(status) => Http::Answer(status, instance, body.to_string()),
        None => Http::Silent,
    }
}

/// Where this UI listens, once it does.
#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
type OwnAddress = std::sync::Arc<std::sync::OnceLock<std::net::SocketAddr>>;

#[cfg(any(feature = "webui", all(feature = "tui", feature = "mcp-http")))]
/// The relay a UI serving the project at `root` passes its users' answers on with: to
/// every other UI registered for it, in order, on a thread of its own. The cell takes
/// this UI's address once it is bound, so that it does not send to itself.
fn relay(root: &Path) -> (tyr_server::Relay, OwnAddress) {
    let own = std::sync::Arc::new(std::sync::OnceLock::new());
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let (root, me) = (root.to_path_buf(), own.clone());
    std::thread::spawn(move || {
        while let Ok(body) = rx.recv() {
            for r in registrations(&root) {
                if Some(&r.address.connect) != me.get() {
                    let _ = ask(&r, "/api/v1/point/answer", &body);
                }
            }
        }
    });
    let tx = std::sync::Mutex::new(tx);
    let f: tyr_server::Relay = std::sync::Arc::new(move |a: &serde_json::Value| {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(a.to_string());
        }
    });
    (f, own)
}

#[cfg(feature = "webui")]
/// Point the user at places in every UI running for the project at `dir` (`tyr point`,
/// the tool `tyr_point`; ADR 0023): `args` as the tool takes them, `from` who asks. The
/// first UI that answers makes the request's id, the others get the request under it.
/// With `status` say what became of a request, from what every UI knows of it; with
/// `withdraw` take one back from every UI. The structured answer and its text.
pub fn point(
    dir: &Path,
    mut args: serde_json::Value,
    from: &str,
) -> tyr_core::Result<(serde_json::Value, String)> {
    use serde_json::{Value, json};
    let model = Model::discover(dir)?;
    let none = || {
        tyr_core::err!(
            NotFound,
            "no UI is running for this project; ask the user to start it with `tyr webui` (or the terminal UI with `tyr tui --mcp`)"
        )
    };
    // The names here only: a UI of another version takes what it knows.
    tyr_core::api::point::only_known(&args)?;
    // The places are checked here first: the same refusals without a running UI.
    let asking = args["status"].is_null() && args["withdraw"].is_null();
    if asking {
        tyr_core::api::point::targets_of(&args)?;
    }
    if let Some(m) = args.as_object_mut() {
        m.retain(|_, v| !v.is_null());
        m.insert("from".into(), json!(from));
    }
    let refusal = |status: u16, body: &str| {
        let answer: Value = serde_json::from_str(body).unwrap_or_default();
        let message = answer["message"].as_str().unwrap_or(body).to_string();
        let kind = match status {
            404 => tyr_core::ErrorKind::NotFound,
            409 => tyr_core::ErrorKind::Ambiguous,
            _ => tyr_core::ErrorKind::InvalidInput,
        };
        tyr_core::Error::new(kind, message)
    };
    // Every UI that answers: which, and its answer; the first refusal. A request is asked
    // of one UI at a time until one makes its id, then of the others at once; a status or
    // a withdrawal of all at once.
    let mut answers: Vec<(String, Value)> = Vec::new();
    let mut refused = None;
    let regs = registrations(&model.root);
    let mut rest = &regs[..];
    let mut body = args.clone();
    if asking {
        while let Some((r, more)) = rest.split_first() {
            rest = more;
            match ask(r, "/api/v1/point", &body.to_string()) {
                Reached::Answer(200, text) => {
                    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
                    body["request"] = answer["request"].clone();
                    answers.push((r.ui.clone(), answer));
                    break;
                }
                // The first UI asked refuses the places: so would the others.
                Reached::Answer(status, text) => return Err(refusal(status, &text)),
                Reached::Gone | Reached::Silent => {}
            }
        }
    }
    let body = body.to_string();
    let reached: Vec<Reached> = std::thread::scope(|s| {
        let asked: Vec<_> = rest
            .iter()
            .map(|r| s.spawn(|| ask(r, "/api/v1/point", &body)))
            .collect();
        asked
            .into_iter()
            .map(|h| h.join().unwrap_or(Reached::Silent))
            .collect()
    });
    for (r, reached) in rest.iter().zip(reached) {
        match reached {
            Reached::Answer(200, text) => {
                answers.push((
                    r.ui.clone(),
                    serde_json::from_str(&text).unwrap_or_default(),
                ));
            }
            Reached::Answer(status, text) => {
                refused.get_or_insert_with(|| refusal(status, &text));
            }
            Reached::Gone | Reached::Silent => {}
        }
    }
    if answers.is_empty() {
        return Err(refused.unwrap_or_else(none));
    }
    if let Some(asked) = args["status"].as_str() {
        let all = answers
            .iter()
            .filter_map(|(_, a)| serde_json::from_value(a["status"].clone()).ok())
            .collect();
        let Some(mut st) = tyr_core::api::point::Status::merge(all) else {
            return Err(none());
        };
        st.request = asked.to_string();
        let text = st.text(tyr_server::point::now());
        let v = serde_json::to_value(&st).map_err(|e| tyr_core::err!(Io, "{e}"))?;
        return Ok((v, text));
    }
    if let Some(id) = args["withdraw"].as_str() {
        let said: Vec<&str> = answers
            .iter()
            .filter_map(|(_, a)| a["answer"].as_str())
            .collect();
        let (answer, text) = if said.contains(&"withdrawn") {
            ("withdrawn", format!("Withdrew {id}: it left every UI."))
        } else {
            let a = said.first().copied().unwrap_or("open");
            (
                a,
                format!("{id} was answered already ({a}): nothing to withdraw."),
            )
        };
        return Ok((json!({"request": id, "answer": answer}), text));
    }
    let id = answers[0].1["request"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let uis: Vec<Value> = answers
        .iter()
        .map(|(ui, a)| json!({"ui": ui, "windows": a["windows"].as_u64().unwrap_or(0)}))
        .collect();
    let windows: u64 = uis.iter().filter_map(|u| u["windows"].as_u64()).sum();
    let replaced = answers.iter().any(|(_, a)| a["replaced"] == true);
    // The UIs with a window open, by name.
    let named: Vec<String> = uis
        .iter()
        .filter_map(|u| {
            let n = u["windows"].as_u64().unwrap_or(0);
            match (u["ui"].as_str(), n) {
                (_, 0) => None,
                (Some("tui"), _) => Some("the terminal UI".to_string()),
                _ => Some(format!(
                    "the web UI ({n} window{})",
                    if n == 1 { "" } else { "s" }
                )),
            }
        })
        .collect();
    let (targets, _) = tyr_core::api::point::targets_of(&args)?;
    let what = match targets.as_slice() {
        [t] => t.place.label(),
        ts => format!("{} places", ts.len()),
    };
    let after = format!(
        "{} Request {id}: `tyr point --status {id}` says later what the user did; do not wait for it.",
        if replaced {
            " It replaces your open request with the same places."
        } else {
            ""
        }
    );
    let text = match named.as_slice() {
        [] => format!(
            "No window is open: the user will see it when they open one (`tyr webui` prints its address).{after}"
        ),
        [one] => format!("Pointed {one} at {what}; the user decides whether to go there.{after}"),
        [first @ .., last] => format!(
            "Pointed {} and {last} at {what}; the user decides whether to go there.{after}",
            first.join(", ")
        ),
    };
    let result = json!({
        "request": id,
        "windows": windows,
        "uis": uis,
        "replaced": replaced,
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

/// The result files `paths` of `tyr webui --events`, as they are looked up in `ws`, to judge at
/// version `head`; refused for a version there is not, and for a model without event types,
/// whatever they hold.
#[cfg(feature = "webui")]
pub fn results_named(
    ws: &tyr_core::api::Workspace,
    paths: Vec<String>,
    head: Option<String>,
) -> Result<tyr_server::results::Named> {
    use tyr_core::api::events::results::{ResultsArgs, check_version, places, results};
    let args = ResultsArgs { paths, head };
    check_version(ws, &args)?;
    if ws.project().model.events.is_empty()
        && let Some(why) = results(ws, &args, &Default::default()).refused
    {
        anyhow::bail!("{why}");
    }
    Ok(tyr_server::results::Named {
        places: places(ws, &args),
        opened: ws.as_opened(),
        args,
    })
}

#[cfg(feature = "webui")]
pub fn run(
    dir: &Path,
    a: WebuiCli,
    results: Option<tyr_server::results::Named>,
    started: tyr_server::report::Started,
    (shell, home, opened_by): (&Path, Option<&tyr_core::api::Home>, Option<Opener>),
) -> Result<()> {
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let (config, _) = crate::config::load().unwrap_or_default();
    let project = project_id(&model);
    let next = match (&a.item, &results) {
        (Some(item), None) => format!("/p/{project}/item/{item}"),
        // The address is itself a value in the login address.
        (Some(item), _) => format!("/p/{project}/check?item={item}%26view=results"),
        (None, Some(_)) => format!("/p/{project}/check?view=results"),
        (None, None) => "/".into(),
    };
    // A web UI for this project runs already: open it.
    let running = registrations(&root)
        .into_iter()
        .filter(|r| r.ui == "web")
        .find_map(|r| match ask(&r, "/api/v1/codes", "") {
            Reached::Answer(200, answer) => {
                let v = serde_json::from_str::<serde_json::Value>(&answer).ok()?;
                let named = serde_json::from_value(v["events"].clone()).unwrap_or_default();
                let head = v["events_head"].as_str().map(str::to_string);
                let flags = serde_json::from_value::<Flags>(v["flags"].clone()).ok();
                let code = v["code"].as_str()?.to_string();
                Some((r.address, code, named, head, flags))
            }
            _ => None,
        });
    if let Some((address, code, named, head, flags)) = running {
        // It serves as it was started, not as this command asks.
        let port = address.connect.port();
        if let Some((why, again)) = flags::differs(&a, flags.as_ref(), port) {
            anyhow::bail!(
                "a web UI of {} runs already at {}, {why}: stop it (Ctrl+C) and start again with {again}",
                root.display(),
                address.url("/"),
            );
        }
        let flags = flags.unwrap_or_default();
        let named: Vec<String> = named;
        let at = |head: &Option<String>| match head {
            Some(rev) => format!(", judged at {rev}"),
            None => String::new(),
        };
        // It shows the files it was started with, and no others under their name.
        if let Some(asked) = (results.as_ref()).filter(|r| r.places != named || r.args.head != head)
        {
            let has = match named.is_empty() {
                true => "without result files".to_string(),
                false if asked.places == named => match &head {
                    Some(rev) => format!("which judges these result files at {rev}"),
                    None => "which judges these result files by the project as it is now".into(),
                },
                false => format!(
                    "with other result files ({}{})",
                    named.join(", "),
                    at(&head)
                ),
            };
            anyhow::bail!(
                "a web UI of {} runs already at {}, {has}: stop it (Ctrl+C) and start again to see {}{}",
                root.display(),
                address.url("/"),
                asked.places.join(", "),
                at(&asked.args.head)
            );
        }
        let url = address.login_url(&code, &next);
        println!(
            "tyr webui: already serving {} at {}{}{}",
            root.display(),
            address.url("/"),
            if flags.readonly { " (read-only)" } else { "" },
            address.listening()
        );
        println!("  {url}");
        if a.mcp {
            let how = if flags.mcp_readonly {
                " (read-only)"
            } else {
                ""
            };
            println!("  MCP{how}: {}", address.url("/mcp"));
        }
        let no_open = a.no_open || !address.opens_here();
        open_or_print(&url, no_open, config.webui.browser.as_deref());
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let mut opts = tyr_server::Options::new(root.clone());
        opts.readonly = a.readonly;
        let flags = Flags::of(&a);
        opts.flags = serde_json::to_value(&flags)?;
        // The web UI writes the project chosen in the top bar, an external one too, unless
        // `--readonly` or the opened project's model says otherwise (ADR 0013); the MCP
        // endpoint needs `--write-externals`.
        opts.externals_writable = true;
        opts.locations = crate::config::locations();
        opts.results = results;
        opts.opened = Some(tyr_core::api::AsOpened::of(&model, dir, shell, home));
        opts.opened_by = opened_by;
        opts.started = started;
        if let Some(h) = a.host {
            opts.host = h;
        }
        opts.port = a.port.or(config.webui.port).unwrap_or(0);
        opts.walk_every = config.watch.walk_every();
        opts.allowed_hosts = a.allowed_host.clone();
        let (relay, own_address) = relay(&root);
        opts.relay = Some(relay);
        let mcp = if a.mcp {
            Some(mcp_mount(
                &root,
                flags.mcp_readonly,
                a.write_externals,
                flags.mcp_files,
            )?)
        } else {
            None
        };
        let token = mcp.as_ref().map(|m| m.1.clone());
        let server = tyr_server::Server::bind(opts, mcp.map(|m| (m.0, m.1)))
            .await
            .map_err(anyhow::Error::msg)?;
        let _ = own_address.set(server.address.connect);
        // Removed when the server stops (Ctrl+C, SIGTERM).
        let _registration = register(&root, "web", &server)?;
        let url = server.login_url(&next);
        println!(
            "tyr webui: serving {} at {} ({}{}); Ctrl+C stops it",
            root.display(),
            server.address.url("/"),
            if a.readonly {
                "read-only"
            } else {
                "read-write"
            },
            server.address.listening()
        );
        if !tyr_server::has_web() {
            println!(
                "  this tyr has no browser app built in: `cargo xtask web`, then build tyr again"
            );
        }
        println!("  {url}");
        if let Some(t) = token {
            print_mcp(&server.address.url("/mcp"), &t, flags.mcp_readonly);
        }
        let no_open = a.no_open || !server.address.opens_here();
        open_or_print(&url, no_open, config.webui.browser.as_deref());
        server.run().await.map_err(anyhow::Error::msg)
    })
}

#[cfg(feature = "webui")]
fn print_mcp(url: &str, token: &str, readonly: bool) {
    println!(
        "  MCP{}: {url}\n  claude mcp add --transport http tyr {url} --header \"Authorization: Bearer {token}\"",
        if readonly { " (read-only)" } else { "" }
    );
}

#[cfg(feature = "webui")]
/// The MCP endpoint and its token: `--token`, else `$TYR_MCP_TOKEN`, else one kept per
/// project in the runtime directory.
fn mcp_mount(
    root: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
) -> Result<(tyr_server::Mount, String)> {
    mcp_mount_with(root, readonly, write_externals, files, None)
}

fn mcp_mount_with(
    root: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    token: Option<String>,
) -> Result<(tyr_server::Mount, String)> {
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
        let root = root.to_path_buf();
        let mount: tyr_server::Mount = Box::new(move |hub| {
            crate::mcp::http_router(&root, readonly, write_externals, files, hub)
        });
        Ok((mount, token))
    }
    #[cfg(not(feature = "mcp-http"))]
    {
        let _ = (root, readonly, write_externals, files, token);
        anyhow::bail!("this tyr was built without MCP over HTTP (feature 'mcp-http')")
    }
}

/// `tyr mcp --port N`: MCP over Streamable HTTP, without the web UI.
#[cfg(feature = "mcp-http")]
pub fn mcp_http(dir: &Path, a: crate::cli::McpCli, opened_by: Option<Opener>) -> Result<()> {
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let mut opts = tyr_server::Options::new(root.clone());
        opts.readonly = a.readonly;
        opts.externals_writable = a.write_externals;
        opts.opened_by = opened_by;
        opts.locations = crate::config::locations();
        opts.walk_every = crate::config::walk_every();
        opts.web = false;
        if let Some(h) = a.host {
            opts.host = h;
        }
        opts.port = a.port.unwrap_or(0);
        opts.allowed_hosts = a.allowed_host.clone();
        let (router, token) = mcp_mount_with(
            &root,
            a.readonly,
            a.write_externals,
            a.files,
            a.token.clone(),
        )?;
        let server = tyr_server::Server::bind(opts, Some((router, token.clone())))
            .await
            .map_err(anyhow::Error::msg)?;
        let url = server.address.url("/mcp");
        println!(
            "tyr mcp: serving {} ({}{}{}) on {url}; Ctrl+C stops it",
            root.display(),
            if a.readonly {
                "read-only"
            } else {
                "read-write"
            },
            if a.files { ", file mode" } else { "" },
            server.address.listening()
        );
        println!(
            "  claude mcp add --transport http tyr {url} --header \"Authorization: Bearer {token}\""
        );
        server.run().await.map_err(anyhow::Error::msg)
    })
}

/// `tyr tui --mcp`: MCP over HTTP for this project on a thread of its own while the
/// terminal UI runs. The UI cannot print, so the address goes into its registration (for
/// `tyr point`; removed when the [`Registration`] is dropped, as the terminal UI quits) and
/// into what [`crate::tui::Link`] says; writes through MCP and on disk reach the UI at
/// once, and so do requests to point the user at places, which it answers. Stopped by the
/// link, it says so once no write of an agent is under way and its answer is sent.
#[cfg(all(feature = "tui", feature = "mcp-http"))]
pub fn tui_server(
    dir: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    port: Option<u16>,
    opened_by: Option<Opener>,
) -> Result<(crate::tui::Link, Registration)> {
    use crate::tui::Incoming;
    use tyr_core::api::wire::Event;
    let model = Model::discover(dir)?;
    let root = model.root.clone();
    let (to_ui, rx) = std::sync::mpsc::channel::<Incoming>();
    let (answers, from_ui) = std::sync::mpsc::channel::<serde_json::Value>();
    let (ready, started) = std::sync::mpsc::channel::<Result<(String, Registration)>>();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (at_end, ended) = std::sync::mpsc::channel::<()>();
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
                opts.externals_writable = write_externals;
                opts.opened_by = opened_by;
                opts.locations = crate::config::locations();
                opts.walk_every = crate::config::walk_every();
                opts.web = false;
                opts.point = true;
                opts.port = port.unwrap_or(0);
                let (relay, own_address) = relay(&root);
                opts.relay = Some(relay);
                let (router, token) =
                    mcp_mount_with(&root, readonly, write_externals, files, None)?;
                let server = tyr_server::Server::bind(opts, Some((router, token.clone())))
                    .await
                    .map_err(anyhow::Error::msg)?;
                let _ = own_address.set(server.address.connect);
                let registration = register(&root, "tui", &server)?;
                let about = format!(
                    "MCP{} at {}, token {token}",
                    if readonly { " (read-only)" } else { "" },
                    server.address.url("/mcp"),
                );
                anyhow::Ok((server, about, registration))
            };
            let (server, about, registration) = match bound.await {
                Ok(b) => b,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok((about, registration)));
            // Changes and requests to point at places to the UI; its answers to the server.
            // The terminal UI's link is the local user's.
            let mut events = server.hub.subscribe(&tyr_server::Principal::local());
            let hub = server.hub.clone();
            let shown = hub.home().id.clone();
            tokio::spawn(async move {
                loop {
                    let incoming = match events.recv().await {
                        // Another project's: read again, but its files are not this one's,
                        // though they may have the same names.
                        Ok(Event::Changed { project, .. }) if project != shown => {
                            Incoming::Changed(None)
                        }
                        Ok(Event::Changed {
                            source,
                            actor,
                            files,
                            items,
                            ..
                        }) => {
                            let mut ids = items.added;
                            ids.extend(items.changed);
                            ids.extend(items.removed);
                            Incoming::Changed(Some(crate::tui::activity::Change {
                                source,
                                actor,
                                ids,
                                files,
                            }))
                        }
                        Ok(Event::Hello(_)) => Incoming::Changed(None),
                        Ok(Event::Point(r)) => Incoming::Point(r),
                        Ok(Event::Vcs { .. }) => Incoming::History,
                        // Only a write of the web API waits in the hub; the TUI says its own.
                        Ok(Event::Waiting { .. }) => continue,
                        // Its own rescan says why the project can't be read.
                        Ok(Event::Projects { .. }) => Incoming::Changed(None),
                        // The terminal UI looks at the pins file itself.
                        Ok(Event::Pins { .. }) => continue,
                        // Looked at by the terminal UI too.
                        Ok(Event::Check { .. } | Event::Results { .. }) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            Incoming::Changed(None)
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
            let hub = server.hub.clone();
            #[cfg(test)]
            tests::HUBS
                .lock()
                .unwrap()
                .push((root.clone(), hub.clone()));
            let (stop_serving, no_more) = tokio::sync::oneshot::channel::<()>();
            let serving =
                server.run_until(async move { drop(no_more.await) }, tyr_server::READS_END);
            // An agent that listens for events keeps its connection open for good: the server
            // is not waited for, but the writes are.
            let writes = async {
                let _ = stopped.await;
                let _ = stop_serving.send(());
                if hub.writes_end().await {
                    tokio::time::sleep(ANSWER_SENT).await;
                }
            };
            tokio::select! {
                _ = serving => { hub.writes_end().await; }
                _ = writes => {}
            }
            let _ = at_end.send(());
        });
    });
    let (about, registration) = started
        .recv()
        .map_err(|_| anyhow::anyhow!("the MCP server stopped before it started"))??;
    let link = crate::tui::Link {
        rx,
        answers,
        about,
        stop: Box::new(move || {
            let _ = stop.send(());
        }),
        ended,
    };
    Ok((link, registration))
}

/// How long the answer to an agent's write gets on its way out, once the write is done and the
/// terminal UI quits.
#[cfg(all(feature = "tui", feature = "mcp-http"))]
const ANSWER_SENT: std::time::Duration = std::time::Duration::from_millis(500);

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

    /// The hubs of the servers [`tui_server`] started, by their projects: a test sees a write
    /// under way there.
    pub(super) static HUBS: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<tyr_server::Hub>)>> =
        std::sync::Mutex::new(Vec::new());

    /// <tyr-item id="030c4ed0-d518-40f0-878f-e56e9012604d" type="unittest">
    /// Quitting the terminal UI while an agent's `tyr_create` waits for the write lock lets it
    /// finish: the UI goes on once the call is answered, and the item is in the file, also with
    /// an event stream of the agent open, which never ends by itself. With no write under way, that
    /// stream does not hold it up either.
    /// <tyr-link type="verifies" target="02f90230-7a31-4594-8b0a-5e6da7cee4ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quitting_waits_for_an_agents_write() {
        let long = std::time::Duration::from_secs(30);
        for writes in [true, false] {
            let (_tmp, root) = brake();
            let (link, _registration) = tui_server(&root, false, false, false, None, None).unwrap();
            let token = link.about.rsplit("token ").next().unwrap().to_string();
            let at = link.about.find("127.0.0.1:").unwrap() + "127.0.0.1:".len();
            let port: u16 = (link.about[at..].split('/').next())
                .unwrap()
                .parse()
                .unwrap();
            let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
            let answer = post(port, "/mcp", &token, init).1;
            let session = (answer.lines())
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("mcp-session-id"))
                .unwrap()
                .1
                .trim()
                .to_string();
            // The token's header carries the session's too.
            let token = format!("{token}\r\nMcp-Session-Id: {session}");
            let ready = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
            post(port, "/mcp", &token, ready);
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let listen = format!(
                "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n\r\n"
            );
            stream.write_all(listen.as_bytes()).unwrap();
            let mut first = [0u8; 12];
            stream.read_exact(&mut first).unwrap();
            assert_eq!(&first, b"HTTP/1.1 200");
            let hub = (HUBS.lock().unwrap().iter())
                .find(|(r, _)| *r == root)
                .unwrap()
                .1
                .clone();
            let mut call = None;
            if writes {
                let held = tyr_core::lock::WriteLock::acquire(&root).unwrap();
                let body = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tyr_create","arguments":{"type":"sw_req","title":"Written at the end","text":"The unit shall end well.","fields":{"key":"SW-BRK-#","asil":"B"},"file":"requirements/software/brake-sw.md"}}}"#;
                call = Some(std::thread::spawn(move || {
                    post(port, "/mcp", &token, body).1
                }));
                let until = std::time::Instant::now() + long;
                while !hub.writing() {
                    assert!(std::time::Instant::now() < until, "the call never came");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                (link.stop)();
                let early = link
                    .ended
                    .recv_timeout(std::time::Duration::from_millis(100));
                assert!(early.is_err(), "it did not wait");
                drop(held);
            } else {
                (link.stop)();
            }
            link.ended.recv_timeout(long).unwrap();
            if let Some(call) = call {
                let answer = call.join().unwrap();
                assert!(answer.contains(r#""isError":false"#), "{answer}");
                let text = std::fs::read_to_string(root.join("requirements/software/brake-sw.md"));
                assert!(text.unwrap().contains("Written at the end"));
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
    /// `tyr tui --mcp` serves MCP beside the terminal UI and gets point requests.
    ///
    /// `tyr tui --mcp` serves MCP with its own token beside the terminal UI, registers
    /// itself so that `tyr point` reaches it and says it asked the terminal UI, passes
    /// the request on to the UI, and tells the UI at once of a change on disk. Its
    /// registration is readable by the user only and is removed as the terminal UI quits.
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
        let (link, registration) = tui_server(&dir, false, false, false, None, None).unwrap();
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
                // Named as the server tells it: on disk, the item changed.
                Ok(crate::tui::Incoming::Changed(Some(c))) => {
                    assert_eq!(c.source, tyr_core::api::wire::Source::Disk);
                    assert!(
                        c.ids
                            .contains(&"53f01fb8-6050-41b0-82f1-4868135b4f67".to_string()),
                        "{c:?}"
                    );
                    seen.1 = true
                }
                _ => {}
            }
        }
        assert_eq!(seen, (true, true));
        // Its registration is the user's only, and goes when the terminal UI quits.
        let root = Model::discover(&dir).unwrap().root;
        let files = registrations(&root);
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(
            (files[0].ui.as_str(), files[0].address.connect.port()),
            ("tui", port)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&files[0].path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "{mode:o}");
        }
        drop(registration);
        assert!(registrations(&root).is_empty());
    }

    /// <tyr-item id="3c0b9e52-7d41-4f8a-9e26-5a1d8c4f7b03" type="unittest">
    /// A registration left behind by a killed UI is removed by the next reader.
    ///
    /// A registration left behind by a UI that was killed is removed by the next reader:
    /// one whose port refuses the connection, and one whose port answers its token with
    /// 401; `tyr point` then reaches the UI that runs, and says no UI is running once that
    /// one's registration is gone.
    /// <tyr-link type="verifies" target="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn stale_registrations_are_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("brake");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            &dir,
        );
        let model = dir.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
        let root = Model::discover(&dir).unwrap().root;
        let (_link, registration) = tui_server(&dir, false, false, false, None, None).unwrap();
        let live = registrations(&root)[0].clone();
        // A port nothing listens on, and a live port that refuses the token; both read
        // as web UIs, which are asked first.
        let dead = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let runtime = tyr_core::lock::runtime_dir().unwrap();
        let key = tyr_core::lock::root_key(&root);
        let left: Vec<PathBuf> = [(dead, "t"), (live.address.connect.port(), "wrong")]
            .iter()
            .enumerate()
            .map(|(k, (port, token))| {
                let f = runtime.join(format!("ui-{key}-{}-{port}.json", 4_000_000 + k));
                let v = serde_json::json!({"ui": "web", "port": port, "token": token,
                    "instance": live.instance, "pid": std::process::id()});
                write_private(&f, &v.to_string()).unwrap();
                f
            })
            .collect();
        assert_eq!(registrations(&root).len(), 3);
        let (_, text) = point(
            &dir,
            serde_json::json!({"item": "SW-BRK-1"}),
            "the command line",
        )
        .unwrap();
        assert!(text.starts_with("Pointed the terminal UI"), "{text}");
        assert!(left.iter().all(|f| !f.exists()), "{left:?}");
        assert_eq!(registrations(&root).len(), 1);
        drop(registration);
        let e = point(&dir, serde_json::json!({"item": "SW-BRK-1"}), "a test").unwrap_err();
        assert!(e.message.contains("no UI is running"), "{}", e.message);
    }

    /// <tyr-item id="2ec81da2-e8da-4059-b1cc-2389e7b6a6a6" type="unittest">
    /// `tyr tui --mcp` is told of a change in an external project without its files and items:
    /// a file of the same name in the project it shows is not taken for changed by an agent.
    /// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_elsewhere_names_no_file_to_the_terminal_ui() {
        let (tmp, root) = brake();
        let customer = tmp.path().join("brake-customer-reqs");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake-customer-reqs"),
            &customer,
        );
        let (link, _registration) = tui_server(&root, false, false, false, None, None).unwrap();
        let f = customer.join("requirements/customer.md");
        let t = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, t.replacen("150 ms", "120 ms", 1)).unwrap();
        // The project's own event, which names nothing of its own, and the other's.
        let (mut own, mut others) = (0, 0);
        while (own, others) != (1, 1) {
            match link.rx.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(crate::tui::Incoming::Changed(Some(c))) => {
                    assert!(c.files.is_empty() && c.ids.is_empty(), "{c:?}");
                    own += 1;
                }
                Ok(crate::tui::Incoming::Changed(None)) => others += 1,
                Ok(_) => {}
                Err(e) => panic!("{own} and {others}: {e}"),
            }
        }
    }

    /// A copy of examples/brake without version control, and its root.
    fn brake() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("brake");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            &dir,
        );
        let model = dir.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
        let root = Model::discover(&dir).unwrap().root;
        (tmp, root)
    }

    /// A web UI for the project at `root` on a thread of its own, registered and relaying
    /// as `tyr webui` does: its hub and its registration.
    fn web_ui(root: &Path) -> (std::sync::Arc<tyr_server::Hub>, Registration) {
        let (tx, rx) = std::sync::mpsc::channel();
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let mut opts = tyr_server::Options::new(root.clone());
                let (relay, own_address) = relay(&root);
                opts.relay = Some(relay);
                let server = tyr_server::Server::bind(opts, None).await.unwrap();
                let _ = own_address.set(server.address.connect);
                let reg = register(&root, "web", &server).unwrap();
                tx.send((server.hub.clone(), reg)).unwrap();
                let _ = server.run().await;
            });
        });
        rx.recv().unwrap()
    }

    /// <tyr-item id="d93a5c17-2e8b-4f60-b1d4-7a0e6c2f9b45" type="unittest">
    /// A request goes to every UI open for the project, a web UI and a terminal UI at
    /// once, under one id, and its answer names both. An answer in the terminal UI reaches
    /// the web UI, and the status says it from either; a withdrawal leaves both. With the
    /// web UI gone, the terminal UI alone still gets the requests.
    /// <tyr-link type="verifies" target="0e77bf56-2dee-4c6f-9e77-08018d1bb815"></tyr-link>
    /// <tyr-link type="verifies" target="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_request_reaches_every_ui() {
        let (_tmp, root) = brake();
        let (web, web_reg) = web_ui(&root);
        let (link, _tui_reg) = tui_server(&root, false, false, false, None, None).unwrap();
        assert_eq!(registrations(&root).len(), 2);
        let wait = std::time::Duration::from_secs(10);
        let ask = |args: serde_json::Value| point(&root, args, "a test").unwrap();
        // No browser window yet: the terminal UI alone is named.
        let (v, text) = ask(serde_json::json!({"item": "SW-BRK-1"}));
        assert!(
            text.starts_with("Pointed the terminal UI at SW-BRK-1"),
            "{text}"
        );
        assert_eq!(v["windows"], 1);
        // A browser window opens: both are named, and both hold the request under one id.
        web.window(true);
        let (v, text) = ask(serde_json::json!({"item": "SW-BRK-2", "message": "look"}));
        assert!(
            text.starts_with("Pointed the web UI (1 window) and the terminal UI at SW-BRK-2;"),
            "{text}"
        );
        assert_eq!(v["windows"], 2);
        assert_eq!(
            v["uis"],
            serde_json::json!([{"ui": "web", "windows": 1}, {"ui": "tui", "windows": 1}])
        );
        let id = v["request"].as_str().unwrap().to_string();
        assert!(web.points.all().iter().any(|r| r.request == id));
        let r = loop {
            match link.rx.recv_timeout(wait).unwrap() {
                crate::tui::Incoming::Point(r) if r.request == id => break r,
                _ => continue,
            }
        };
        // Done in the terminal UI: the web UI hears of it.
        link.answers
            .send(serde_json::json!({"request": r.request, "seen": 0, "answer": "done"}))
            .unwrap();
        let until = std::time::Instant::now() + wait;
        let done = |w: &tyr_server::Hub| {
            w.points
                .all()
                .iter()
                .any(|r| r.request == id && r.answer == tyr_core::api::point::Answer::Done)
        };
        while !done(&web) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(done(&web));
        let (st, text) = ask(serde_json::json!({"status": id}));
        assert_eq!(
            (st["answer"].as_str(), st["windows_shown"].as_u64()),
            (Some("done"), Some(2))
        );
        assert!(
            text.starts_with("The user went through it, 1 of 1 place seen."),
            "{text}"
        );
        // Withdrawn: from both.
        let (v, _) = ask(serde_json::json!({"perspective": "check"}));
        let id = v["request"].as_str().unwrap().to_string();
        let (_, text) = ask(serde_json::json!({"withdraw": id}));
        assert_eq!(text, format!("Withdrew {id}: it left every UI."));
        let (st, _) = ask(serde_json::json!({"status": id}));
        assert_eq!(st["answer"], "withdrawn");
        assert!(
            web.points
                .all()
                .iter()
                .any(|r| r.request == id && r.answer == tyr_core::api::point::Answer::Withdrawn)
        );
        // The web UI gone: the terminal UI alone gets it.
        drop(web_reg);
        let (v, text) = ask(serde_json::json!({"item": "SW-BRK-1", "message": "again"}));
        assert!(
            text.starts_with("Pointed the terminal UI at SW-BRK-1"),
            "{text}"
        );
        assert_eq!(v["uis"].as_array().map(Vec::len), Some(1));
    }

    /// <tyr-item id="b4bd77ea-405b-41c0-80cf-d31d86ab7ddc" type="unittest">
    /// A registration whose process no longer runs is removed unasked, and one whose port
    /// another program took (it answers without the registered instance) is removed
    /// without being sent the token; `tyr point` reaches the UI that runs.
    /// <tyr-link type="verifies" target="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn registrations_of_dead_or_foreign_uis_are_removed() {
        let (_tmp, root) = brake();
        let (_link, registration) = tui_server(&root, false, false, false, None, None).unwrap();
        let live = registrations(&root)[0].clone();
        // Another program on a port: it answers everything with 200 and keeps what it
        // was sent.
        let foreign = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = foreign.local_addr().unwrap().port();
        let heard = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let kept = heard.clone();
        std::thread::spawn(move || {
            for mut s in foreign.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                kept.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n]));
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
            }
        });
        let runtime = tyr_core::lock::runtime_dir().unwrap();
        let key = tyr_core::lock::root_key(&root);
        let write = |pid: u32, port: u16, token: &str| {
            let f = runtime.join(format!("ui-{key}-{pid}-{port}.json"));
            let v = serde_json::json!({"ui": "web", "port": port, "token": token,
                "instance": live.instance, "pid": pid});
            write_private(&f, &v.to_string()).unwrap();
            f
        };
        // A process that is gone, on the live UI's port with its token.
        let dead = write(0x7fff_fff0, live.address.connect.port(), &live.token);
        let taken = write(std::process::id(), port, "secret-token");
        assert_eq!(registrations(&root).len(), 2);
        assert!(!dead.exists());
        let (_, text) = point(&root, serde_json::json!({"item": "SW-BRK-1"}), "a test").unwrap();
        assert!(text.starts_with("Pointed the terminal UI"), "{text}");
        assert!(!taken.exists());
        let heard = heard.lock().unwrap().clone();
        assert!(heard.starts_with("GET /api/v1/hello"), "{heard}");
        assert!(!heard.contains("secret-token"), "{heard}");
        drop(registration);
    }
}
