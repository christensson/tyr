//! `cargo xtask bench locks`: writers of several front ends at once against a generated
//! project, with a release build of tyr, measured end to end and through the lock trace
//! (`TYR_LOCK_TRACE`, ADR 0022).
//!
//! The project is generated once per size into `target/bench/<size>/` (a model, many
//! directories and Markdown files, some of them tagged, items linking to earlier ones) and
//! kept: each run sets the `status` of other items to the other value. Writers each set
//! `--count` items of their own, all at once:
//!
//! - `cli`: `tyr set` per write;
//! - `stdio`: one `tyr mcp` each, `tyr_set` per write;
//! - `http`: one MCP session each with the server's endpoint (`tyr webui --mcp`);
//! - `web`: the web API's `set` with the server's token;
//! - `read`: MCP over HTTP `tyr_show` calls, one after another until the writers are done
//!   (read latency while writes run).
//!
//! The report gives the total time, throughput, latency percentiles per kind, and from the
//! trace the lock wait and hold per front end, the phases of the writes and the longest
//! queue of a server's writes.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn usage() -> &'static str {
    "cargo xtask bench locks [--size mid|huge] [--writers cli:3,stdio:3,web:1,http:3,read:1]\n  \
     [--count N] [--tyr PATH]\n  \
     writers of each kind at once against a generated project (in target/bench), a release\n  \
     tyr (built unless --tyr names one); reports latencies and, from TYR_LOCK_TRACE, lock\n  \
     waits and holds\n"
}

/// The shape of a generated project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    name: &'static str,
    dirs: usize,
    files: usize,
    tagged: usize,
    items: usize,
    ignored: usize,
}

const MID: Size = Size {
    name: "mid",
    dirs: 1000,
    files: 8500,
    tagged: 400,
    items: 2000,
    ignored: 2000,
};

const HUGE: Size = Size {
    name: "huge",
    dirs: 5000,
    files: 50_000,
    tagged: 1500,
    items: 7500,
    ignored: 0,
};

/// The kinds of writers (and the reader).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Cli,
    Stdio,
    Http,
    Web,
    Read,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "cli" => Kind::Cli,
            "stdio" => Kind::Stdio,
            "http" => Kind::Http,
            "web" => Kind::Web,
            "read" => Kind::Read,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Cli => "cli",
            Kind::Stdio => "stdio",
            Kind::Http => "http",
            Kind::Web => "web",
            Kind::Read => "read",
        }
    }

    fn served(self) -> bool {
        matches!(self, Kind::Http | Kind::Web | Kind::Read)
    }
}

pub struct Options {
    size: Size,
    writers: Vec<(Kind, usize)>,
    count: usize,
    tyr: Option<PathBuf>,
}

/// `locks` and its flags; `None` when they are not understood.
pub fn options(args: &[String]) -> Option<Options> {
    let mut args = args.iter();
    if args.next()?.as_str() != "locks" {
        return None;
    }
    let mut opts = Options {
        size: HUGE,
        writers: writers("http:3,web:1")?,
        count: 20,
        tyr: None,
    };
    while let Some(a) = args.next() {
        let (flag, value) = match a.split_once('=') {
            Some((f, v)) => (f, v.to_string()),
            None => (a.as_str(), args.next()?.clone()),
        };
        match flag {
            "--size" => {
                opts.size = match value.as_str() {
                    "mid" => MID,
                    "huge" => HUGE,
                    _ => return None,
                }
            }
            "--writers" => opts.writers = writers(&value)?,
            "--count" => opts.count = value.parse().ok().filter(|&n| n > 0)?,
            "--tyr" => opts.tyr = Some(PathBuf::from(value)),
            _ => return None,
        }
    }
    Some(opts)
}

/// `cli:3,web:1`: the writers of each kind.
fn writers(s: &str) -> Option<Vec<(Kind, usize)>> {
    s.split(',')
        .map(|w| {
            let (k, n) = w.trim().split_once(':')?;
            Some((Kind::parse(k)?, n.parse().ok()?))
        })
        .collect()
}

/// One call measured.
struct Call {
    kind: Kind,
    start: Instant,
    end: Instant,
    ok: bool,
    error: String,
}

type Calls = Arc<Mutex<Vec<Call>>>;

pub fn run(root: PathBuf, opts: Options) -> Result<(), String> {
    let bench = root.join("target/bench");
    let tyr = match &opts.tyr {
        Some(t) => t.clone(),
        None => {
            crate::run(
                Command::new(env!("CARGO"))
                    .args(["build", "--release", "-p", "tyr"])
                    .current_dir(&root),
            )?;
            root.join("target/release")
                .join(format!("tyr{}", std::env::consts::EXE_SUFFIX))
        }
    };
    let proj = bench.join(opts.size.name);
    if !proj.join("tyr-model.yaml").exists() {
        eprintln!(
            "generating the {} project in {}",
            opts.size.name,
            proj.display()
        );
        let _ = std::fs::remove_dir_all(&proj);
        generate(&proj, opts.size).map_err(|e| format!("cannot generate: {e}"))?;
    }
    let slots: usize = (opts.writers.iter())
        .filter(|(k, _)| *k != Kind::Read)
        .map(|(_, n)| n)
        .sum();
    if slots * opts.count > opts.size.items {
        return Err(format!(
            "{slots} writers of {} items each need more items than the {} the project has",
            opts.count, opts.size.items
        ));
    }
    let runtime = bench.join("runtime");
    std::fs::create_dir_all(&runtime).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700));
    }
    let trace = bench.join(format!("{}.trace", opts.size.name));
    std::fs::write(&trace, "").map_err(|e| e.to_string())?;
    // Each run sets the other value, so that every write writes.
    let turn = bench.join(format!("{}.turn", opts.size.name));
    let n: u64 = (std::fs::read_to_string(&turn).ok())
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let _ = std::fs::write(&turn, (n + 1).to_string());
    let value = if n.is_multiple_of(2) {
        "approved"
    } else {
        "draft"
    };
    let env = Env {
        tyr: tyr.clone(),
        proj: proj.clone(),
        runtime: runtime.clone(),
        trace: trace.clone(),
        config: bench.join("no-config.yml"),
    };
    let server = match opts.writers.iter().any(|(k, n)| k.served() && *n > 0) {
        true => Some(Server::start(&env)?),
        false => None,
    };
    let (calls, total) = {
        let calls: Calls = Default::default();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut threads = Vec::new();
        let mut readers = Vec::new();
        let mut slot = 0;
        let t0 = Instant::now();
        for &(kind, n) in &opts.writers {
            for _ in 0..n {
                let (env, calls, done) = (env.clone(), calls.clone(), done.clone());
                let server = server
                    .as_ref()
                    .map(|s| (s.port, s.mcp.clone(), s.web.clone()));
                let first = 1 + slot * opts.count;
                let count = opts.count;
                let t = std::thread::spawn(move || {
                    let w = Writer {
                        env: &env,
                        calls: &calls,
                        server,
                        value,
                    };
                    if let Err(e) = w.run(kind, first, count, &done) {
                        w.record(kind, Instant::now(), false, &e);
                    }
                });
                if kind == Kind::Read {
                    readers.push(t);
                } else {
                    slot += 1;
                    threads.push(t);
                }
            }
        }
        for t in threads {
            let _ = t.join();
        }
        let total = t0.elapsed();
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        for t in readers {
            let _ = t.join();
        }
        let calls = std::mem::take(&mut *calls.lock().unwrap());
        (calls, total)
    };
    if let Some(s) = server {
        s.stop();
    }
    let text = std::fs::read_to_string(&trace).unwrap_or_default();
    print!(
        "{}",
        report(&opts, &calls, total, &text, &tyr, &proj, &trace)
    );
    Ok(())
}

/// What every process of a run is started with.
#[derive(Clone)]
struct Env {
    tyr: PathBuf,
    proj: PathBuf,
    runtime: PathBuf,
    trace: PathBuf,
    /// A configuration file that does not exist: not the user's.
    config: PathBuf,
}

impl Env {
    fn command(&self) -> Command {
        let mut c = Command::new(&self.tyr);
        c.current_dir(&self.proj)
            .env("TYR_RUNTIME_DIR", &self.runtime)
            .env("TYR_LOCK_TRACE", &self.trace)
            .env("TYR_CONFIG", &self.config)
            .env("NO_COLOR", "1")
            .env_remove("TYR_MCP_TOKEN")
            .env_remove("TYR_LOCK_WAIT")
            .env_remove("TYR_PROJECTS");
        c
    }
}

/// `tyr webui --mcp` serving the project.
struct Server {
    child: Child,
    port: u16,
    mcp: String,
    web: String,
}

impl Server {
    fn start(env: &Env) -> Result<Server, String> {
        // A registration left by a server that was killed would be found first.
        for e in std::fs::read_dir(&env.runtime)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            if e.file_name().to_string_lossy().starts_with("ui-") {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let mut child = env
            .command()
            .args(["webui", "--no-open", "--mcp", "--port", "0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", env.tyr.display()))?;
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let (mut port, mut mcp) = (None, None);
        while mcp.is_none() {
            let mut l = String::new();
            if out.read_line(&mut l).unwrap_or(0) == 0 {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the server stopped before it printed its MCP token".into());
            }
            if let Some(at) = l.find("http://127.0.0.1:").filter(|_| l.contains("/mcp")) {
                port = l[at + 17..]
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|p| p.parse::<u16>().ok());
            }
            if let Some(at) = l.find("Bearer ") {
                mcp = Some(l[at + 7..].trim().trim_end_matches('"').to_string());
            }
        }
        std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        let port = port.ok_or("no port in the server's output")?;
        let web = (std::fs::read_dir(&env.runtime).map_err(|e| e.to_string())?)
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("ui-"))
            .and_then(|e| std::fs::read_to_string(e.path()).ok())
            .and_then(|t| json_string(&t, "token"))
            .ok_or("no registration with a token")?;
        // Let it settle: its first look and walk.
        std::thread::sleep(Duration::from_secs(3));
        Ok(Server {
            child,
            port,
            mcp: mcp.unwrap_or_default(),
            web,
        })
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A writer's thread.
struct Writer<'a> {
    env: &'a Env,
    calls: &'a Calls,
    /// The server's port and its MCP and web tokens.
    server: Option<(u16, String, String)>,
    value: &'static str,
}

impl Writer<'_> {
    fn record(&self, kind: Kind, start: Instant, ok: bool, error: &str) {
        self.calls.lock().unwrap().push(Call {
            kind,
            start,
            end: Instant::now(),
            ok,
            error: error.chars().take(300).collect(),
        });
    }

    fn run(
        &self,
        kind: Kind,
        first: usize,
        count: usize,
        done: &std::sync::atomic::AtomicBool,
    ) -> Result<(), String> {
        let items = (first..first + count).map(|k| format!("REQ-{k}"));
        let set = |item: &str| {
            format!(
                r#"{{"item":"{item}","fields":{{"status":"{}"}}}}"#,
                self.value
            )
        };
        match kind {
            Kind::Cli => {
                for item in items {
                    let t = Instant::now();
                    let out = self
                        .env
                        .command()
                        .args(["set", &item, &format!("status={}", self.value)])
                        .output()
                        .map_err(|e| e.to_string())?;
                    let err = String::from_utf8_lossy(&out.stderr);
                    self.record(kind, t, out.status.success(), &err);
                }
            }
            Kind::Stdio => {
                let mut child = self
                    .env
                    .command()
                    .arg("mcp")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                let mut input = child.stdin.take().unwrap();
                let mut output = BufReader::new(child.stdout.take().unwrap());
                let mut answer = |id: u64| -> Result<String, String> {
                    loop {
                        let mut l = String::new();
                        if output.read_line(&mut l).map_err(|e| e.to_string())? == 0 {
                            return Err("tyr mcp ended".into());
                        }
                        if l.contains(&format!(r#""id":{id},"#))
                            || l.contains(&format!(r#""id":{id}}}"#))
                        {
                            return Ok(l);
                        }
                    }
                };
                let mut send = |m: String| -> Result<(), String> {
                    writeln!(input, "{m}")
                        .and_then(|_| input.flush())
                        .map_err(|e| e.to_string())
                };
                send(rpc(0, "initialize", INIT))?;
                answer(0)?;
                send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.into())?;
                for (i, item) in items.enumerate() {
                    let id = i as u64 + 1;
                    let t = Instant::now();
                    send(rpc(id, "tools/call", &tool("tyr_set", &set(&item))))?;
                    let a = answer(id)?;
                    self.record(kind, t, tool_ok(&a), &a);
                }
                drop(send);
                // Its input closed, `tyr mcp` ends.
                drop(input);
                let _ = child.wait();
            }
            Kind::Http | Kind::Read => {
                let (port, token, _) = self.server.clone().ok_or("no server")?;
                let mcp = Mcp::open(port, &token)?;
                if kind == Kind::Read {
                    let mut k = first;
                    while !done.load(std::sync::atomic::Ordering::SeqCst) {
                        let t = Instant::now();
                        let args = format!(r#"{{"item":"REQ-{k}"}}"#);
                        let a = mcp.call(&tool("tyr_show", &args))?;
                        self.record(kind, t, tool_ok(&a), &a);
                        k = k % 1000 + 1;
                    }
                } else {
                    for item in items {
                        let t = Instant::now();
                        let a = mcp.call(&tool("tyr_set", &set(&item)))?;
                        self.record(kind, t, tool_ok(&a), &a);
                    }
                }
            }
            Kind::Web => {
                let (port, _, token) = self.server.clone().ok_or("no server")?;
                let auth = format!("Bearer {token}");
                for item in items {
                    let t = Instant::now();
                    let (status, _, body) = http(
                        port,
                        "/api/v1/projects/_/ops/set",
                        &[("Authorization", &auth)],
                        &set(&item),
                    )?;
                    let ok = status == 200 && !body.contains(r#""error":{"#);
                    self.record(kind, t, ok, &body);
                }
            }
        }
        Ok(())
    }
}

const INIT: &str = r#"{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"bench","version":"0"}}"#;

fn rpc(id: u64, method: &str, params: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#)
}

fn tool(name: &str, args: &str) -> String {
    format!(r#"{{"name":"{name}","arguments":{args}}}"#)
}

/// Whether a JSON-RPC answer is a tool's result that is not an error.
fn tool_ok(answer: &str) -> bool {
    answer.contains(r#""result""#) && !answer.contains(r#""isError":true"#)
}

/// An MCP session over HTTP.
struct Mcp {
    port: u16,
    headers: Vec<(String, String)>,
    next: std::cell::Cell<u64>,
}

impl Mcp {
    fn open(port: u16, token: &str) -> Result<Mcp, String> {
        let mut m = Mcp {
            port,
            headers: vec![
                ("Authorization".into(), format!("Bearer {token}")),
                (
                    "Accept".into(),
                    "application/json, text/event-stream".into(),
                ),
            ],
            next: std::cell::Cell::new(1),
        };
        let (status, head, body) = m.post(&rpc(0, "initialize", INIT))?;
        if status != 200 {
            return Err(format!("initialize: {status} {body}"));
        }
        if let Some(id) = header(&head, "mcp-session-id") {
            m.headers.push(("Mcp-Session-Id".into(), id));
        }
        m.post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)?;
        Ok(m)
    }

    fn post(&self, body: &str) -> Result<(u16, String, String), String> {
        let h: Vec<(&str, &str)> = (self.headers.iter())
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        http(self.port, "/mcp", &h, body)
    }

    /// A `tools/call` with these parameters: its JSON-RPC answer.
    fn call(&self, params: &str) -> Result<String, String> {
        let id = self.next.get();
        self.next.set(id + 1);
        let (status, _, body) = self.post(&rpc(id, "tools/call", params))?;
        if status != 200 {
            return Err(format!("tools/call: {status} {body}"));
        }
        Ok((body.lines())
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .find(|l| l.starts_with('{') && l.contains(r#""id""#))
            .unwrap_or(&body)
            .to_string())
    }
}

/// A POST of JSON to the server: status, head and body (chunks joined).
fn http(
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Result<(u16, String, String), String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, rest) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let chunked = header(head, "transfer-encoding").is_some_and(|v| v.contains("chunked"));
    let body = if chunked {
        dechunk(rest)
    } else {
        rest.to_string()
    };
    Ok((status, head.to_string(), body))
}

/// The value of header `name` in a response's head.
fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| v.trim().to_string())
    })
}

/// A chunked body joined.
fn dechunk(mut s: &str) -> String {
    let mut out = String::new();
    while let Some((size, rest)) = s.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(size.trim(), 16) else {
            break;
        };
        if n == 0 || rest.len() < n {
            out.push_str(rest.get(..n.min(rest.len())).unwrap_or(""));
            break;
        }
        out.push_str(&rest[..n]);
        s = rest[n..].strip_prefix("\r\n").unwrap_or(&rest[n..]);
    }
    out
}

/// The string `"key":"value"` of a JSON text.
fn json_string(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!(r#""{key}""#))? + key.len() + 2;
    let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

/// `n`, min, median, p90 and max of `values` (milliseconds).
fn stats(values: &mut [f64]) -> String {
    if values.is_empty() {
        return "n=0".into();
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let at = |q: f64| values[((q * n as f64) as usize).min(n - 1)];
    format!(
        "n={n:<4} min={:>7.0} med={:>7.0} p90={:>7.0} max={:>7.0}",
        values[0],
        at(0.5),
        at(0.9),
        values[n - 1]
    )
}

/// The trace's lines: (front end, event, value in ms or a count).
fn trace_lines(text: &str) -> Vec<(String, String, f64)> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            let value = f.get(5)?.parse::<f64>().ok()?;
            Some((f[3].to_string(), f[4].to_string(), value))
        })
        .collect()
}

fn report(
    opts: &Options,
    calls: &[Call],
    total: Duration,
    trace: &str,
    tyr: &Path,
    proj: &Path,
    trace_path: &Path,
) -> String {
    let mut out = String::new();
    let writers: Vec<String> = (opts.writers.iter())
        .map(|(k, n)| format!("{}:{n}", k.name()))
        .collect();
    out.push_str(&format!(
        "bench locks: {} ({} files, {} items), writers {}, {} writes each\n  tyr {}\n  project {}\n  trace {}\n",
        opts.size.name,
        opts.size.files,
        opts.size.items,
        writers.join(","),
        opts.count,
        tyr.display(),
        proj.display(),
        trace_path.display()
    ));
    let writes: Vec<&Call> = calls.iter().filter(|c| c.kind != Kind::Read).collect();
    let ok = writes.iter().filter(|c| c.ok).count();
    let failed: Vec<&Call> = calls.iter().filter(|c| !c.ok).collect();
    out.push_str(&format!(
        "total {:.0} ms; {ok} writes, {:.1} writes/s; failed {}{}\n",
        total.as_secs_f64() * 1000.0,
        ok as f64 / total.as_secs_f64(),
        failed.len(),
        failed
            .first()
            .map(|c| format!(" (first: {})", c.error.trim()))
            .unwrap_or_default()
    ));
    let mut kinds: Vec<Kind> = calls.iter().map(|c| c.kind).collect();
    kinds.sort();
    kinds.dedup();
    out.push_str("latency (ms)\n");
    for k in kinds {
        let mut v: Vec<f64> = (calls.iter())
            .filter(|c| c.kind == k)
            .map(|c| (c.end - c.start).as_secs_f64() * 1000.0)
            .collect();
        out.push_str(&format!("  {:<8} {}\n", k.name(), stats(&mut v)));
    }
    let lines = trace_lines(trace);
    let mut by: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    for (tag, event, value) in &lines {
        by.entry((event.clone(), tag.clone()))
            .or_default()
            .push(*value);
    }
    let section = |out: &mut String, title: &str, events: &[&str]| {
        let mut any = false;
        for ((event, tag), v) in &by {
            if events.contains(&event.as_str()) {
                if !any {
                    out.push_str(title);
                    any = true;
                }
                let mut v = v.clone();
                out.push_str(&format!("  {event:<16} {tag:<7} {}\n", stats(&mut v)));
            }
        }
    };
    section(
        &mut out,
        "lock (ms): acquired = the wait, released = the hold\n",
        &["acquired", "released", "busy"],
    );
    section(
        &mut out,
        "phases (ms)\n",
        &[
            "open",
            "walk",
            "read",
            "op",
            "refresh_written",
            "findings",
            "publish",
        ],
    );
    let queue = (lines.iter())
        .filter(|(_, e, _)| e == "queue")
        .map(|(_, _, v)| *v as usize)
        .max();
    if let Some(q) = queue {
        out.push_str(&format!("server queue: at most {q} writes waiting\n"));
    }
    out
}

/// Write a project of `size` into `dir`: `tyr-model.yaml`, `.tyrignore`, the files spread
/// over the directories, the tagged ones holding `items / tagged` items each, most linking
/// to an earlier one, and the ignored files.
fn generate(dir: &Path, size: Size) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(
        dir.join("tyr-model.yaml"),
        "name: Bench\nversion: 1\nid: bench/gen\nfield_types:\n  - name: req_key\n    type: pattern\n    regex: 'REQ-\\d+'\n  - name: status\n    type: enum\n    values: [draft, approved]\nitems:\n  - name: req\n    files: [markdown]\n    paths: [d*/**]\n    fields:\n      - {name: key, type: req_key, required: true, unique: true, show: true}\n      - {name: status, type: status, required: true}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    direction: up\n",
    )?;
    std::fs::write(dir.join(".tyrignore"), "ignored/\n")?;
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut tagged = vec![false; size.files];
    let mut left = size.tagged;
    while left > 0 {
        let i = rng.below(size.files);
        if !tagged[i] {
            tagged[i] = true;
            left -= 1;
        }
    }
    for d in 0..size.dirs {
        std::fs::create_dir_all(dir.join(format!("d{d:04}")))?;
    }
    let filler = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(8) + "\n";
    let per = size.items / size.tagged;
    let mut ids: Vec<String> = Vec::new();
    for (i, &t) in tagged.iter().enumerate() {
        let mut text = format!("# File {i}\n\n{}", filler.repeat(3));
        if t {
            for _ in 0..per {
                let k = ids.len() + 1;
                let id = rng.uuid();
                let link = match ids.is_empty() || rng.below(10) >= 7 {
                    true => String::new(),
                    false => format!(
                        "<tyr-link type=\"refines\" target=\"{}\"/>\n",
                        ids[rng.below(ids.len())]
                    ),
                };
                text.push_str(&format!(
                    "\n```xml tyr\n<tyr-item id=\"{id}\" type=\"req\" status=\"draft\">\n```\n\nThe system shall do thing {k} within {} ms.\n\n```xml tyr\n<tyr-field name=\"key\">REQ-{k}</tyr-field>\n{link}</tyr-item>\n```\n",
                    k % 100
                ));
                ids.push(id);
            }
        }
        std::fs::write(dir.join(format!("d{:04}/f{i:05}.md", i % size.dirs)), text)?;
    }
    std::fs::create_dir_all(dir.join("ignored"))?;
    for i in 0..size.ignored {
        std::fs::write(dir.join(format!("ignored/g{i:05}.md")), &filler)?;
    }
    Ok(())
}

/// xorshift64*: the same project on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// A random (version 4) UUID.
    fn uuid(&mut self) -> String {
        let (a, b) = (self.next(), self.next());
        let b = (b & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
        let a = (a & 0xffff_ffff_ffff_0fff) | 0x4000;
        format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            a >> 32,
            (a >> 16) & 0xffff,
            a & 0xffff,
            b >> 48,
            b & 0xffff_ffff_ffff
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_and_writers() {
        let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let o = options(&a("locks --size mid --writers cli:3,web:1 --count=5")).unwrap();
        assert_eq!(o.size, MID);
        assert_eq!(o.writers, [(Kind::Cli, 3), (Kind::Web, 1)]);
        assert_eq!(o.count, 5);
        assert!(options(&a("locks --size big")).is_none());
        assert!(options(&a("locks --writers ftp:1")).is_none());
        assert!(options(&a("other")).is_none());
    }

    #[test]
    fn answers_and_traces_are_read() {
        assert_eq!(dechunk("5\r\nhello\r\n3\r\n wo\r\n0\r\n\r\n"), "hello wo");
        assert_eq!(
            json_string(r#"{"pid": 1, "token" : "abc", "x":"y"}"#, "token").as_deref(),
            Some("abc")
        );
        let t =
            "1 2 3 web acquired 1.5 key\n1 2 3 web released 10.000 key\nbad\n1 2 4 http queue 2\n";
        let l = trace_lines(t);
        assert_eq!(l.len(), 3);
        assert_eq!(l[2], ("http".into(), "queue".into(), 2.0));
        let mut v = vec![3.0, 1.0, 2.0];
        assert!(stats(&mut v).contains("med=      2"), "{}", stats(&mut v));
        let u = Rng(1).uuid();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
    }
}
