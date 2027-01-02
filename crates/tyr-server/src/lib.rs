//! tyr's server (ADR 0020): the hub of workspaces, the HTTP API that runs any registry
//! operation, live events on a WebSocket, the file watcher, the embedded browser app, and
//! a place to mount the MCP endpoint. It knows nothing of the UI.
//!
//! Security, local: it binds to loopback, checks `Host` exactly, requires a same-origin
//! `Origin` (or `Sec-Fetch-Site: same-origin`) and a JSON body on every write a browser
//! sends, and lets a browser in only with a one-time code exchanged for a session cookie;
//! API clients send a bearer token. [`Authenticator`] is the seam for a multi-user
//! service.

mod address;
pub mod auth;
pub mod hub;
pub mod point;
pub mod report;
pub mod results;
mod using;
mod watch;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Extension, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use tyr_core::api::images;
use tyr_core::api::projects::Opener;
use tyr_core::api::wire::{
    ChapterSays, DeletingArgs, DownstreamArgs, ErrorBody, Event, FilesArgs, FindArgs, Hello,
    ImageSays, ImagesArgs, JudgedArgs, LetGo, ModelLinesArgs, NarrowArgs, OpAnswer, PlacesArgs,
    ReviewedArgs, Saw, Source,
};
use tyr_core::resolver::Locations;

pub use address::Address;

pub use auth::{Authenticator, LocalSession, Principal};
pub use axum;
pub use hub::{AccessOf, By, Hub, UnderWay};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}
#[allow(dead_code)]
mod gz;

/// The id of the embedded browser app's build; empty when there is none.
pub fn build_id() -> &'static str {
    assets::BUILD
}

/// Whether the browser app is embedded (built with `cargo xtask web`).
pub fn has_web() -> bool {
    !assets::ASSETS.is_empty()
}

/// What to serve, and where.
pub struct Options {
    pub dir: PathBuf,
    pub readonly: bool,
    /// The externals are served for writing (`tyr webui`; `tyr mcp --port` with
    /// `--write-externals`); `readonly` wins, and so does an external the opened project's
    /// model marks `readonly: true`.
    pub externals_writable: bool,
    pub locations: Locations,
    /// The address to bind; loopback unless told otherwise.
    pub host: IpAddr,
    /// 0: any free port.
    pub port: u16,
    /// Host names besides loopback's that requests may carry (`--allowed-host`), needed
    /// for a host that is not loopback.
    pub allowed_hosts: Vec<String>,
    /// Serve the browser app and its API; off for `tyr mcp --port`.
    pub web: bool,
    /// Without the browser app, still take requests to point the user at places
    /// (`tyr point`) and their answers: for `tyr tui --mcp`, which shows them itself.
    pub point: bool,
    /// Passes an answer to a request given in this UI on to the other UIs serving the
    /// project (ADR 0023): the caller knows where they are, the server does not.
    pub relay: Option<Relay>,
    /// The project that opened this one as its external (`--project`): asked before each write
    /// whether it may still be changed from there.
    pub opened_by: Option<Opener>,
    /// How often the watcher walks the whole tree for files that gained their first tag
    /// in place (ADR 0030); the user's `watch.walk_every`.
    pub walk_every: Duration,
    /// The files of a test run to show in Check (`--events`), named for the opened project.
    pub results: Option<results::Named>,
    /// What it was started with, told to a second `tyr webui` ([`new_code`]): the caller's own.
    pub flags: serde_json::Value,
    /// The workspace the server was started in, where the files a window names are looked up;
    /// the opened project's root without.
    pub opened: Option<tyr_core::api::AsOpened>,
    /// The options it was started with that say where the project is, for the command a report
    /// is shown with.
    pub started: report::Started,
}

/// How often the watcher walks the whole tree unless told otherwise.
pub const WALK_EVERY: Duration = Duration::from_secs(15);

/// Makes the router of the MCP endpoint, given the hub it runs its tools in.
pub type Mount = Box<dyn FnOnce(Arc<Hub>) -> Router + Send>;

/// Called with an answer `{request, also, seen?, answer?, relayed: true}` to pass on; it
/// must not block.
pub type Relay = Arc<dyn Fn(&serde_json::Value) + Send + Sync>;

impl Options {
    pub fn new(dir: PathBuf) -> Options {
        Options {
            dir,
            readonly: false,
            externals_writable: false,
            locations: Locations::default(),
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            allowed_hosts: Vec::new(),
            web: true,
            point: false,
            relay: None,
            opened_by: None,
            walk_every: WALK_EVERY,
            results: None,
            flags: serde_json::Value::Null,
            opened: None,
            started: Default::default(),
        }
    }
}

/// A server bound to its port, ready to run.
pub struct Server {
    pub hub: Arc<Hub>,
    pub auth: Arc<LocalSession>,
    pub addr: SocketAddr,
    /// How it is reached: for every address printed, opened or registered.
    pub address: Address,
    listener: tokio::net::TcpListener,
    router: Router,
    walk_every: Duration,
}

/// Shared by every request.
#[derive(Clone)]
pub(crate) struct App {
    hub: Arc<Hub>,
    /// The local user's sessions: its login routes (`/auth`, the codes) and cookie.
    local: Arc<LocalSession>,
    /// Who a request is and what they may do: the same object as `local`.
    auth: Arc<dyn Authenticator>,
    /// Who a request to the MCP endpoint is: the agent, by its own token. Never the UI's
    /// token, and `auth` never takes this one.
    mcp_auth: Option<Arc<dyn Authenticator>>,
    hosts: Arc<Vec<String>>,
    port: u16,
    mcp_url: Option<String>,
    flags: Arc<serde_json::Value>,
}

/// How long the reads under way may go on once the server is told to stop: most end in it.
pub const READS_END: Duration = Duration::from_secs(2);

/// Ctrl+C, or on Unix SIGTERM.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

impl Server {
    /// Open the projects and bind the port. `mcp`, when given, makes the router mounted at
    /// `/mcp` from the hub, behind its own bearer token.
    pub async fn bind(opts: Options, mcp: Option<(Mount, String)>) -> Result<Server, String> {
        if !opts.host.is_loopback() && opts.allowed_hosts.is_empty() {
            return Err(format!(
                "{} is not a loopback address: name the host clients will use with --allowed-host",
                opts.host
            ));
        }
        if let Some(h) =
            (opts.allowed_hosts.iter()).find(|h| h.is_empty() || h.contains(['/', ' ']))
        {
            return Err(format!(
                "--allowed-host '{h}': give the host's name or address alone, such as `box` or `192.0.2.7`"
            ));
        }
        let dir = opts.dir.clone();
        let (readonly, externals_writable, locations) = (
            opts.readonly,
            opts.externals_writable,
            opts.locations.clone(),
        );
        let hub = tokio::task::spawn_blocking(move || {
            Hub::open(&dir, readonly, externals_writable, locations)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.message)?;
        let mut hub = hub;
        hub.relay = opts.relay.clone();
        hub.opened_by = opts.opened_by.clone();
        hub.runs = results::Runs::new(opts.results.clone(), opts.opened.clone());
        hub.started = opts.started.clone();
        let hub = Arc::new(hub);
        {
            let h = hub.clone();
            let _ = tokio::task::spawn_blocking(move || h.settle()).await;
        }
        let listener = tokio::net::TcpListener::bind(SocketAddr::new(opts.host, opts.port))
            .await
            .map_err(|e| format!("cannot listen on {}:{}: {e}", opts.host, opts.port))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let port = addr.port();
        let address = Address::new(addr, &opts.allowed_hosts);
        let hosts = address::hosts(&address, &opts.allowed_hosts);
        let auth = Arc::new(LocalSession::new(port));
        let mcp_url = mcp.as_ref().map(|_| address.url("/mcp"));
        let mcp_auth = mcp.as_ref().map(|(_, token)| {
            Arc::new(auth::AgentToken {
                token: token.clone(),
            }) as Arc<dyn Authenticator>
        });
        let app = App {
            hub: hub.clone(),
            local: auth.clone(),
            auth: auth.clone(),
            mcp_auth,
            hosts: Arc::new(hosts),
            port,
            mcp_url,
            flags: Arc::new(opts.flags),
        };
        let mut router = Router::new();
        if opts.web {
            router = router
                .route("/auth", get(auth_code))
                .route("/api/v1/hello", get(hello))
                .route("/api/v1/codes", post(new_code))
                .route("/api/v1/projects/{project}/ops/{name}", post(run_op))
                .route("/api/v1/projects/{project}/ops/places", post(places))
                .route("/api/v1/projects/{project}/ops/files", post(files))
                .route("/api/v1/projects/{project}/ops/chapter", post(chapter))
                .route(
                    "/api/v1/projects/{project}/ops/still_lost",
                    post(still_lost),
                )
                .route("/api/v1/projects/{project}/ops/judged", post(judged))
                .route("/api/v1/projects/{project}/ops/deleting", post(deleting))
                .route("/api/v1/projects/{project}/ops/links", post(links))
                .route("/api/v1/projects/{project}/ops/groups", post(groups))
                .route("/api/v1/projects/{project}/ops/narrow", post(narrow))
                .route("/api/v1/projects/{project}/ops/reviewed", post(reviewed))
                .route("/api/v1/projects/{project}/ops/shown", post(shown))
                .route(
                    "/api/v1/projects/{project}/ops/downstream",
                    post(downstream),
                )
                .route("/api/v1/projects/{project}/ops/like", post(like))
                .route(
                    "/api/v1/projects/{project}/ops/split_look",
                    post(split_look),
                )
                .route(
                    "/api/v1/projects/{project}/ops/may_undo_split",
                    post(may_undo_split),
                )
                .route("/api/v1/projects/{project}/ops/find", post(find))
                .route("/api/v1/projects/{project}/ops/results", post(run_results))
                .route("/api/v1/projects/{project}/ops/how_far", post(how_far))
                .route(
                    "/api/v1/projects/{project}/ops/save_report",
                    post(report::save_report),
                )
                .route("/api/v1/projects/{project}/ops/users", post(users))
                .route(
                    "/api/v1/projects/{project}/ops/model_lines",
                    post(model_lines),
                )
                .route("/api/v1/projects/{project}/ops/images", post(images))
                .route("/api/v1/projects/{project}/images/{*file}", get(image))
                .route("/api/v1/projects/{project}/kept/{name}", get(kept))
                .route("/api/v1/projects/{project}/ops/let_go", post(let_go))
                .route("/api/v1/events", get(events))
                .route("/api/v1/point", post(point::point))
                .route("/api/v1/point/answer", post(point::answer))
                .fallback(get(asset));
        } else if opts.point {
            router = router
                .route("/api/v1/point", post(point::point))
                .route("/api/v1/point/answer", post(point::answer));
        }
        if opts.web || opts.point {
            point::watch(hub.clone());
        }
        if let Some((mcp, _)) = mcp {
            router = router.nest_service("/mcp", mcp(hub.clone()));
        }
        let router = router
            .layer(middleware::from_fn_with_state(app.clone(), guard))
            .layer(middleware::from_fn_with_state(app.clone(), named))
            .with_state(app);
        Ok(Server {
            hub,
            auth,
            addr,
            address,
            listener,
            router,
            walk_every: opts.walk_every,
        })
    }

    /// The address a browser opens: with a one-time code that logs it in.
    pub fn login_url(&self, path: &str) -> String {
        self.address.login_url(&self.auth.new_code(), path)
    }

    /// Serve until Ctrl+C, or on Unix until SIGTERM (`kill`): either way the caller then
    /// removes its registration. Watches the projects' files meanwhile.
    pub async fn run(self) -> Result<(), String> {
        self.run_until(stopped(), READS_END).await
    }

    /// [`Server::run`], until `stopped`; the reads still running `reads_end` later are ended.
    pub async fn run_until(
        self,
        stopped: impl Future<Output = ()> + Send + 'static,
        reads_end: Duration,
    ) -> Result<(), String> {
        watch::start(self.hub.clone(), self.walk_every);
        results::watch(self.hub.clone(), watch::LOOK_EVERY, self.walk_every);
        let hub = self.hub.clone();
        let stopped = async move {
            stopped.await;
            tokio::spawn(async move {
                tokio::time::sleep(reads_end).await;
                hub.stop_reads();
            });
        };
        let served = axum::serve(self.listener, self.router)
            .with_graceful_shutdown(stopped)
            .await
            .map_err(|e| e.to_string());
        // The writes still waiting for their turn, whose clients may be gone, come first.
        drop(self.hub.enter().await);
        served
    }
}

/// The header naming the server's instance ([`Hub::instance`]) on every answer, refusals
/// too: a client that found the server registered (`tyr point`) tells it by that from
/// another program that took its port, before it sends a token.
pub const INSTANCE_HEADER: &str = "tyr-instance";

async fn named(State(app): State<App>, req: Request<Body>, next: Next) -> Response {
    let mut r = next.run(req).await;
    if let Ok(v) = HeaderValue::from_str(&app.hub.instance) {
        r.headers_mut().insert(INSTANCE_HEADER, v);
    }
    r
}

fn plain(status: StatusCode, msg: &str) -> Response {
    (status, msg.to_string()).into_response()
}

/// Every request: an exact `Host`; for MCP, the agent's token and no foreign `Origin`; for
/// the API, a session or a token, and for a write sent with a session cookie, proof that
/// the page sending it is ours. The principal the request authenticated as goes with it
/// to the handler (an [`axum::Extension`]), MCP's tools included.
async fn guard(State(app): State<App>, mut req: Request<Body>, next: Next) -> Response {
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !app.hosts.iter().any(|h| h == host) {
        return plain(StatusCode::MISDIRECTED_REQUEST, "unknown host");
    }
    let path = req.uri().path();
    if path == "/mcp" || path.starts_with("/mcp/") {
        let Some(agent) = &app.mcp_auth else {
            return next.run(req).await;
        };
        let Some(principal) = auth::bearer(headers).and_then(|t| agent.by_token(&t)) else {
            return plain(
                StatusCode::UNAUTHORIZED,
                "send the token `tyr mcp` printed as Authorization: Bearer TOKEN",
            );
        };
        // A browser page of another site must not reach the agent's tools.
        if let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok())
            && origin != format!("http://{host}")
        {
            return plain(StatusCode::FORBIDDEN, "cross-origin request refused");
        }
        req.extensions_mut().insert(principal);
        return next.run(req).await;
    }
    if path.starts_with("/api/") {
        let bearer = auth::bearer(headers);
        let principal = match &bearer {
            Some(t) => app.auth.by_token(t),
            None => app.auth.by_cookie(headers),
        };
        let Some(principal) = principal else {
            return plain(
                StatusCode::UNAUTHORIZED,
                "not logged in: open the address `tyr webui` printed",
            );
        };
        let browser = bearer.is_none();
        let upgrade = headers.contains_key(header::UPGRADE);
        if browser && (req.method() != Method::GET || upgrade) && !same_origin(headers, host) {
            return plain(StatusCode::FORBIDDEN, "cross-origin request refused");
        }
        if req.method() == Method::POST
            && path.contains("/ops/")
            && !headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with("application/json"))
        {
            return plain(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "send the arguments as application/json",
            );
        }
        req.extensions_mut().insert(principal);
        req.extensions_mut().insert(Browser(browser));
    }
    next.run(req).await
}

/// Whether an API request was let in by a session's cookie, so that a person at a form sent it,
/// and not by a token.
#[derive(Clone, Copy)]
struct Browser(bool);

/// The request comes from a page of this server.
fn same_origin(headers: &HeaderMap, host: &str) -> bool {
    match headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) {
        Some(origin) => origin == format!("http://{host}"),
        None => headers
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v == "same-origin"),
    }
}

#[derive(serde::Deserialize)]
struct CodeQuery {
    code: String,
    #[serde(default)]
    next: Option<String>,
}

/// `/auth?code=…`: a one-time code for a session cookie, then on to the page.
async fn auth_code(
    State(app): State<App>,
    headers: HeaderMap,
    Query(q): Query<CodeQuery>,
) -> Response {
    // Only a path of this server: never send the browser elsewhere. It reads `\` as `/`, and
    // drops tabs and line ends before it reads.
    let next = q
        .next
        .filter(|n| n.starts_with('/') && !n.starts_with("//"))
        .filter(|n| !n.contains(|c: char| c == '\\' || c.is_control()))
        .unwrap_or_else(|| "/".into());
    let Some(session) = app.local.redeem(&q.code) else {
        // The address opened again in a browser already logged in: on to the page.
        if app.local.by_cookie(&headers).is_some() {
            return Redirect::to(&next).into_response();
        }
        return plain(
            StatusCode::UNAUTHORIZED,
            "this login address was used already or is unknown: run `tyr webui` again for a new one",
        );
    };
    let mut r = Redirect::to(&next).into_response();
    let cookie = format!(
        "{}={session}; HttpOnly; SameSite=Strict; Path=/",
        app.local.cookie_name()
    );
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    r
}

/// `POST /api/v1/codes` (bearer only): a fresh login code, for a second `tyr webui` that
/// opens the running server, with the result files this one shows and what it was started with.
async fn new_code(State(app): State<App>, headers: HeaderMap) -> Response {
    if auth::bearer(&headers).is_none() {
        return plain(StatusCode::FORBIDDEN, "a token is needed");
    }
    let answer = serde_json::json!({
        "code": app.local.new_code(),
        "port": app.port,
        "events": app.hub.named_results(),
        "events_head": app.hub.runs.started_at(),
        "flags": *app.flags,
    });
    axum::Json(answer).into_response()
}

fn hello_of(app: &App, who: &Principal) -> Hello {
    Hello {
        instance: app.hub.instance.clone(),
        build: build_id().to_string(),
        projects: app.hub.served(),
        user: who.name.clone(),
        mcp: app.mcp_url.clone(),
        requests: app.hub.points.all(),
        window: 0,
        windows: tyr_core::shell::on_windows(),
        events: app.hub.runs.started_with(),
        events_head: app.hub.runs.started_at().unwrap_or_default(),
    }
}

async fn hello(State(app): State<App>, Extension(who): Extension<Principal>) -> Response {
    axum::Json(hello_of(&app, &who)).into_response()
}

/// The HTTP status of an error kind (the table in `docs/architecture.md`).
pub fn status_of(kind: tyr_core::ErrorKind) -> StatusCode {
    use tyr_core::ErrorKind as K;
    match kind {
        K::NotFound => StatusCode::NOT_FOUND,
        K::Ambiguous | K::Conflict => StatusCode::CONFLICT,
        K::InvalidInput => StatusCode::BAD_REQUEST,
        K::NotAllowed => StatusCode::UNPROCESSABLE_ENTITY,
        K::ReadOnly => StatusCode::FORBIDDEN,
        K::Busy | K::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn run_op(
    State(app): State<App>,
    Extension(who): Extension<Principal>,
    Extension(Browser(form)): Extension<Browser>,
    UrlPath((project, name)): UrlPath<(String, String)>,
    Query(saw): Query<Saw>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    // Accepting gaps is for the command line, where the person decides on them (ADR 0065).
    if tyr_core::api::ops::find(&name).is_ok_and(|op| op.by_people() && op.writes(&args)) {
        let why = tyr_core::err!(
            NotAllowed,
            "known gaps are accepted with `tyr known-gaps --add`, not from here"
        );
        return answer(Err(why), 0);
    }
    if let Ok(op) = tyr_core::api::ops::find(&name)
        && let Err(why) = op.not_from_here(&args)
    {
        return answer(Err(why), 0);
    }
    let (auth, asks) = (app.auth.clone(), who.clone());
    let access: AccessOf = Arc::new(move |p| auth.access(&asks, p));
    let by = By {
        source: Source::Web,
        who: &who,
        look: false,
        form,
        access: Some(access),
        saw,
    };
    let (out, revision) = app
        .hub
        .run_then(&project, &name, args, &by, |o| o.to_json())
        .await;
    answer(out, revision)
}

/// `POST …/ops/places`: a file's places for an item ([`PlacesArgs`]), for the web UI's
/// forms.
async fn places(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: PlacesArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "places: {e}"))?;
        let mut outline = tyr_core::api::place::outline(ws, &args.file)?;
        outline.start =
            (args.new.as_ref()).and_then(|new| tyr_core::api::place::start(ws, &outline, new));
        serde_json::to_value(outline).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/files`: the files a new item may go in, the likeliest first ([`FilesArgs`]),
/// for the web UI's form.
async fn files(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: FilesArgs =
            serde_json::from_value(args).map_err(|e| tyr_core::err!(InvalidInput, "files: {e}"))?;
        let down = args.down.map(|d| ws.resolve(&d)).transpose()?;
        let files = tyr_core::api::downstream::offered(ws, &args.item_type, down, false);
        let files: Vec<String> = files.into_iter().map(|f| f.file).collect();
        serde_json::to_value(files).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/downstream`: what a new item downstream of one may be, the likeliest first
/// ([`DownstreamArgs`]), for the web UI's form.
async fn downstream(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: DownstreamArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "downstream: {e}"))?;
        let ways = tyr_core::api::downstream::likely(ws, &args.item)?;
        serde_json::to_value(ways).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/like`: what a new item like another takes of it ([`LikeArgs`]), for the web
/// UI's form.
async fn like(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    use tyr_core::api::create::like::look::{LikeArgs, look};
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: LikeArgs =
            serde_json::from_value(args).map_err(|e| tyr_core::err!(InvalidInput, "like: {e}"))?;
        serde_json::to_value(look(ws, &args.item)?).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/split_look`: what the form shows that splits an item ([`ShownArgs`]), for the web
/// UI. The split itself is `ops/split`, a write as every other ([`run_op`]).
///
/// [`ShownArgs`]: tyr_core::api::split::form::ShownArgs
async fn split_look(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    use tyr_core::api::split::form::{ShownArgs, shown};
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: ShownArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "split_look: {e}"))?;
        serde_json::to_value(shown(ws, &args.item)?).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/may_undo_split`: whether a split made here can be taken back now, for the web UI,
/// which offers it only then, or says why not. The undo itself is `ops/undo_split`, a write as every other.
async fn may_undo_split(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    use tyr_core::api::split::undo::{MayArgs, may};
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: MayArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "may_undo_split: {e}"))?;
        serde_json::to_value(may(ws, &args)).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/deleting`: what deleting an item would do ([`DeletingArgs`]), for the question
/// the web UI asks first.
async fn deleting(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: DeletingArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "deleting: {e}"))?;
        use tyr_core::api::delete::{look, look_keeping};
        let look = match args.keep_text {
            true => look_keeping(ws, &args.item, args.made.as_deref()),
            false => look(ws, &args.item),
        }?;
        serde_json::to_value(look).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/links`: the links of some items, and what pointing some of them at another item,
/// or removing them, would do ([`LinksArgs`]), for the web UI's forms.
///
/// [`LinksArgs`]: tyr_core::api::link::asking::LinksArgs
async fn links(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let ask = match asked("links", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let read = move |ws: &tyr_core::api::Workspace| {
        serde_json::to_value(tyr_core::api::link::asking::asked(ws, &ask))
            .map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/judged`: a link to review with what is read beside its two items
/// ([`JudgedArgs`]), for the web UI's Review, of one state of the project.
async fn judged(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let a: JudgedArgs = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "judged: {e}"))?;
        let v = tyr_core::api::review::card::judged(ws, &a.item, &a.link, &a.target)?;
        serde_json::to_value(v).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/groups`: the links to review with the same small change, for the web UI's Review
/// ([`tyr_core::api::review::shown::groups`]). It reads the history, and ends when nobody waits
/// for it any more.
async fn groups(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let read = |ws: &tyr_core::api::Workspace, a: NarrowArgs| {
        serde_json::to_value(tyr_core::api::review::shown::groups(ws, a.query)?)
            .map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    narrowed(app, project, &body, read).await
}

/// `POST …/ops/reviewed`: the links whose review stands and when it was recorded, of an item or
/// of the project ([`tyr_core::api::review::when`]), when the web UI is asked. It reads the
/// history, and ends when nobody waits for it any more.
async fn reviewed(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args: ReviewedArgs = match asked("reviewed", &body) {
        Ok(a) => a,
        Err(refused) => return *refused,
    };
    let read = move |ws: &tyr_core::api::Workspace| {
        let v = tyr_core::api::review::when::reviewed(ws, args.item.as_deref())?;
        serde_json::to_value(v).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/narrow`: what that list can be narrowed to, or the links a query leaves
/// ([`tyr_core::api::review::shown::narrowed`]).
async fn narrow(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let read = |ws: &tyr_core::api::Workspace, a: NarrowArgs| {
        serde_json::to_value(tyr_core::api::review::shown::narrowed(ws, a.query)?)
            .map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    narrowed(app, project, &body, read).await
}

async fn narrowed(
    app: App,
    project: String,
    body: &[u8],
    read: impl FnOnce(&tyr_core::api::Workspace, NarrowArgs) -> tyr_core::Result<serde_json::Value>
    + Send
    + 'static,
) -> Response {
    let args = match body_of(body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let a = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "links to review: {e}"))?;
        read(ws, a)
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/shown`: what the web UI's Check shows, of one state of the project
/// ([`Shown`](tyr_core::api::check::shown::Shown)). It takes no arguments.
async fn shown(State(app): State<App>, UrlPath(project): UrlPath<String>) -> Response {
    let hub = app.hub.clone();
    let id = project.clone();
    let read = move |ws: &tyr_core::api::Workspace| {
        let v = tyr_core::api::check::shown::shown(ws, hub.beside_check(&*hub.project(&id)?, ws))?;
        serde_json::to_value(v).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/results`: what a window shows of a test run ([`Shown`]), or of one item of it:
/// of the files the server was started with, or of those the window names ([`results::Ask`]).
///
/// [`Shown`]: tyr_core::api::events::results::Shown
async fn run_results(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let ask = match asked("results", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let (out, revision) = app.hub.results(&project, ask).await;
    answer(out, revision)
}

/// A request's arguments as `T`, those it leaves out as they are without; else the refusal,
/// which names the read `op`.
fn asked<T: Default + serde::de::DeserializeOwned>(
    op: &str,
    body: &[u8],
) -> Result<T, Box<Response>> {
    match body_of(body)? {
        serde_json::Value::Null => Ok(T::default()),
        v => serde_json::from_value(v)
            .map_err(|e| Box::new(answer(Err(tyr_core::err!(InvalidInput, "{op}: {e}")), 0))),
    }
}

/// `POST …/ops/how_far`: how far the project is, with the numbers of `tyr info`, for the web
/// UI's first page ([`Page`]), and what is known of the run the window shows
/// ([`results::AskHowFar`]).
///
/// [`Page`]: tyr_core::api::how_far::Page
async fn how_far(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let ask = match asked("how_far", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let (out, revision) = app.hub.how_far(&project, ask).await;
    answer(out, revision)
}

/// `POST …/ops/users`: the projects that use this one and how far each is, some at a time
/// ([`Using`](tyr_core::api::how_far::Using)), for the web UI's first page.
async fn users(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let ask = match asked("users", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let (out, revision) = app.hub.using(&project, ask).await;
    answer(out, revision)
}

/// `POST …/ops/model_lines`: where in the text of a model file an entry or what an error says
/// is ([`ModelLinesArgs`]), for the web UI's Source. Of the text sent alone: the project need
/// not load.
async fn model_lines(body: axum::body::Bytes) -> Response {
    let ask: ModelLinesArgs = match asked("model_lines", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let lines = tyr_core::model::lines::answer(&ask);
    let lines = serde_json::to_value(lines).map_err(|e| tyr_core::err!(Internal, "{e}"));
    answer(lines, 0)
}

/// `POST …/ops/images`: the images that texts of the project name, each with its size or why it
/// can't be shown ([`ImagesArgs`]), for the web UI.
async fn images(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let ask: ImagesArgs = match asked("images", &body) {
        Ok(ask) => ask,
        Err(refused) => return *refused,
    };
    let read = move |ws: &tyr_core::api::Workspace| {
        let root = &ws.project().model.root;
        let mut says = Vec::new();
        for of in &ask.of {
            for address in &of.addresses {
                tyr_core::stop::here();
                says.push(match images::look(root, &of.file, address) {
                    Ok(p) => ImageSays::Shown(p),
                    Err(e) => ImageSays::Not(e.message),
                });
            }
        }
        serde_json::to_value(says).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// What an image may do when it is opened by itself: show what its file holds, pictures and
/// fonts written into it as `data:` too, and nothing else. An SVG is a document then, whose
/// scripts would run as the app's; in the page, an `<img>`, no browser runs them.
const IMAGE_CSP: &str = concat!(
    "default-src 'none'; img-src data:; font-src data:; ",
    "style-src 'unsafe-inline'; sandbox",
);

/// `GET …/images/{file}`: an image of the project, the only files of it that are handed out as
/// they are ([`tyr_core::api::images`]).
async fn image(
    State(app): State<App>,
    UrlPath((project, file)): UrlPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let read = move |ws: &tyr_core::api::Workspace| images::read(&ws.project().model.root, &file);
    let mut r = match app.hub.read(&project, read).await.0 {
        Ok((kind, bytes)) => {
            let tag = etag(&bytes, "");
            let kept = headers
                .get(header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok());
            let fresh = kept.is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
            let of = [
                (header::CONTENT_TYPE, kind.content_type().to_string()),
                (header::ETAG, tag),
            ];
            match fresh {
                true => (StatusCode::NOT_MODIFIED, of).into_response(),
                false => (of, bytes).into_response(),
            }
        }
        Err(e) => plain(status_of(e.kind), &e.message),
    };
    for (k, v) in [
        (header::CACHE_CONTROL, "private, no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, IMAGE_CSP),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        r.headers_mut().insert(k, HeaderValue::from_static(v));
    }
    r
}

/// `GET …/kept/{name}`: the items kept of a project whose folder went, as a Markdown file for the
/// browser to save under the name the address ends in ([`tyr_core::api::kept`]). Not for a page
/// of another site, nor of another port of this machine, whose requests have the cookie too.
async fn kept(
    State(app): State<App>,
    UrlPath((project, _name)): UrlPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let from = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok());
    if from.is_some_and(|v| v != "same-origin" && v != "none") {
        return plain(StatusCode::FORBIDDEN, "cross-origin request refused");
    }
    let made = match app.hub.project(&project) {
        Ok(p) => (app.hub.reading(move || p.kept_file()).await).and_then(|r| r),
        Err(e) => Err(e),
    };
    let mut r = match made {
        Ok(text) => {
            let save = [
                (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
                (header::CONTENT_DISPOSITION, "attachment"),
            ];
            (save, text).into_response()
        }
        Err(e) => plain(status_of(e.kind), &e.message),
    };
    for (k, v) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        r.headers_mut().insert(k, HeaderValue::from_static(v));
    }
    r
}

/// `POST …/ops/let_go`: the items kept of a project that is back are forgotten; every window is
/// told. They may be the last copy, so only those the user saw ([`LetGo`]) are let go.
async fn let_go(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let seen: LetGo = match asked("let_go", &body) {
        Ok(seen) => seen,
        Err(refused) => return *refused,
    };
    let done = (app.hub.project(&project)).and_then(|p| app.hub.let_go(&p, &seen));
    answer(done.map(|()| true.into()), 0)
}

/// `POST …/ops/chapter`: what `edit_doc` with these arguments would do to a chapter
/// ([`tyr_core::api::chapter::look`]), for the web UI's forms, in words ([`ChapterSays`]).
/// Nothing is written.
async fn chapter(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args = serde_json::from_value(args)
            .map_err(|e| tyr_core::err!(InvalidInput, "chapter: {e}"))?;
        let look = tyr_core::api::chapter::look(ws, &args)?;
        serde_json::to_value(ChapterSays::from(look)).map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/still_lost`: which of the `links` a chapter's change broke are not mended yet
/// ([`tyr_core::api::chapter::still_lost`]), for the web UI's bar.
async fn still_lost(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = move |ws: &tyr_core::api::Workspace| {
        let lost: Vec<tyr_core::api::chapter::LostLink> =
            serde_json::from_value(args["links"].clone())
                .map_err(|e| tyr_core::err!(InvalidInput, "still_lost: links: {e}"))?;
        let links = tyr_core::api::chapter::still_lost(ws, &lost);
        Ok(serde_json::json!({ "links": links }))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// `POST …/ops/find`: items to choose one from, of the project and those its model lists
/// ([`FindArgs`]), for the web UI's pickers.
async fn find(
    State(app): State<App>,
    UrlPath(project): UrlPath<String>,
    body: axum::body::Bytes,
) -> Response {
    let args = match body_of(&body) {
        Ok(serde_json::Value::Null) => serde_json::json!({}),
        Ok(v) => v,
        Err(refused) => return *refused,
    };
    let read = |ws: &tyr_core::api::Workspace| {
        let args: FindArgs =
            serde_json::from_value(args).map_err(|e| tyr_core::err!(InvalidInput, "find: {e}"))?;
        serde_json::to_value(tyr_core::api::find::find(ws, &args))
            .map_err(|e| tyr_core::err!(Internal, "{e}"))
    };
    let (out, revision) = app.hub.read(&project, read).await;
    answer(out, revision)
}

/// A request's arguments: its body as a JSON object, none for an empty one; else the refusal. A
/// list is refused: serde reads one as arguments by their place, past the checks of a name.
fn body_of(body: &[u8]) -> Result<serde_json::Value, Box<Response>> {
    if body.is_empty() {
        return Ok(serde_json::Value::Null);
    }
    let read = match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(v) if v.is_object() || v.is_null() => return Ok(v),
        Ok(_) => Err("the body is not a JSON object of arguments".to_string()),
        Err(e) => Err(format!("the body is not JSON: {e}")),
    };
    read.map_err(|message| {
        let a = OpAnswer {
            result: None,
            error: Some(ErrorBody {
                kind: "invalid-input".into(),
                message,
            }),
            revision: 0,
        };
        Box::new((StatusCode::BAD_REQUEST, axum::Json(a)).into_response())
    })
}

/// An operation's answer: its result, or its error with the status of its kind.
fn answer(out: tyr_core::Result<serde_json::Value>, revision: u64) -> Response {
    match out {
        Ok(result) => axum::Json(OpAnswer {
            result: Some(result),
            error: None,
            revision,
        })
        .into_response(),
        Err(e) => (
            status_of(e.kind),
            axum::Json(OpAnswer {
                result: None,
                error: Some(ErrorBody {
                    kind: e.kind.name().to_string(),
                    message: tyr_core::api::flags_in_words(&e.message),
                }),
                revision,
            }),
        )
            .into_response(),
    }
}

pub(crate) fn refused(status: StatusCode, kind: &str, message: String) -> Response {
    (
        status,
        axum::Json(ErrorBody {
            kind: kind.into(),
            message,
        }),
    )
        .into_response()
}

/// How often a window open on the events is pinged; one silent for three times as long is
/// no longer counted.
const PING_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(100)
} else {
    Duration::from_secs(20)
};

/// A window open on the events, counted while it is.
struct Window(Arc<Hub>, u64);

impl Window {
    fn open(hub: &Arc<Hub>) -> Window {
        hub.window(true);
        Window(hub.clone(), hub.runs.window())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.0.window(false);
        self.0.runs.gone(self.1);
    }
}

async fn events(
    State(app): State<App>,
    Extension(who): Extension<Principal>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| send_events(app, who, socket))
}

async fn send_events(app: App, who: Principal, mut socket: WebSocket) {
    let mut rx = app.hub.subscribe(&who);
    // A window: requests reach it from now on, and those kept are shown in it.
    let window = Window::open(&app.hub);
    let hello_of = |app: &App, who: &Principal| Hello {
        window: window.1,
        ..hello_of(app, who)
    };
    let mut hello = hello_of(&app, &who);
    hello.requests = app.hub.points.for_new_window();
    let hello = Event::Hello(hello);
    if let Ok(t) = serde_json::to_string(&hello)
        && socket.send(Message::Text(t.into())).await.is_err()
    {
        return;
    }
    // A window put to sleep or closed without a goodbye would be counted for ever: a ping
    // now and then, and a window that answers nothing for a while is gone.
    let mut tick = tokio::time::interval(PING_EVERY);
    let mut heard = std::time::Instant::now();
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if heard.elapsed() > PING_EVERY * 3
                    || socket.send(Message::Ping(Vec::new().into())).await.is_err()
                {
                    return;
                }
            }
            ev = rx.recv() => match ev {
                Ok(ev) => {
                    let Ok(t) = serde_json::to_string(&ev) else { continue };
                    if socket.send(Message::Text(t.into())).await.is_err() {
                        return;
                    }
                }
                // Too slow to keep up: say hello again, so the client loads everything.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let Ok(t) = serde_json::to_string(&Event::Hello(hello_of(&app, &who))) else { continue };
                    if socket.send(Message::Text(t.into())).await.is_err() {
                        return;
                    }
                }
                Err(_) => return,
            },
            msg = socket.recv() => match msg {
                // `subscribe` and later presence: nothing to do yet.
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => heard = std::time::Instant::now(),
            },
        }
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json",
        // The licences of the fonts and icons, to read in the browser.
        Some("txt") | Some("md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

const PLACEHOLDER: &str = concat!(
    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>tyr</title>",
    "<link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"></head>",
    "<body style=\"font-family:system-ui,sans-serif;max-width:40rem;margin:4rem auto;line-height:1.5\">",
    "<h1>tyr web UI</h1><p>This tyr was built without the web UI's browser app.</p>",
    "<p>Build it with <code>cargo xtask web</code> (needs the <code>wasm32-unknown-unknown</code> ",
    "target and <code>wasm-bindgen-cli</code>), then build tyr again.</p>",
    "<p>The API and MCP endpoint work without it.</p></body></html>"
);

/// What the app's pages may load and do: its own files and the server's API only. No
/// inline or foreign script runs, so text from a project that slipped through the
/// app's escaping still cannot act; WebAssembly needs `wasm-unsafe-eval`; style
/// attributes place the popups; the fonts are the app's own. No other site may frame
/// the app, and links leave without telling where they came from.
const CSP: &str = concat!(
    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; ",
    "style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; ",
    "connect-src 'self'; ",
    "base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
);

/// The browser app's files; any other path is the app itself, which routes it. tyr's
/// icon is served with or without the app, also for `/favicon.ico`, which browsers ask
/// for on a page that names no icon (a plain-text answer such as a used login address).
async fn asset(req: Request<Body>) -> Response {
    let path = req.uri().path();
    let icon = matches!(path, "/favicon.svg" | "/favicon.ico") && !assets::FAVICON.is_empty();
    if !has_web() && !icon {
        return (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CONTENT_SECURITY_POLICY, CSP),
                (header::REFERRER_POLICY, "no-referrer"),
            ],
            PLACEHOLDER,
        )
            .into_response();
    }
    let (name, bytes, gzipped, n) = if icon {
        ("/favicon.svg", assets::FAVICON, false, usize::MAX)
    } else {
        let at = |path: &str| assets::ASSETS.iter().position(|(p, ..)| *p == path);
        at(path)
            .or_else(|| at("/index.html"))
            .map(|n| {
                let (p, b, z) = assets::ASSETS[n];
                (p, b, z, n)
            })
            .unwrap_or(("/index.html", b"", false, usize::MAX))
    };
    // Text and wasm are embedded gzipped: sent so to a client that takes gzip (every
    // browser), else inflated once. Each has its own ETag; both are of the gzipped bytes.
    let send_gzip = gzipped && accepts_gzip(req.headers());
    let tag = match (gzipped, send_gzip) {
        (true, true) => etag(bytes, "-gz"),
        _ => etag(bytes, ""),
    };
    // Every file is checked again on each use (an unchanged one answers 304 by its
    // ETag): after an upgrade, the page and its code are never of two versions. Fonts
    // never change under their name: kept for a year.
    let cache = if name.starts_with("/fonts/") && name.ends_with(".woff2") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let fresh = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    let mut headers = HeaderMap::new();
    let mut put = |k: header::HeaderName, v: &str| {
        if let Ok(v) = HeaderValue::from_str(v) {
            headers.insert(k, v);
        }
    };
    put(header::CONTENT_TYPE, content_type(name));
    put(header::CACHE_CONTROL, cache);
    put(header::ETAG, &tag);
    put(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    put(header::CONTENT_SECURITY_POLICY, CSP);
    put(header::REFERRER_POLICY, "no-referrer");
    if gzipped {
        put(header::VARY, "Accept-Encoding");
    }
    if send_gzip {
        put(header::CONTENT_ENCODING, "gzip");
    }
    if fresh {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }
    if gzipped && !send_gzip {
        let raw = assets::INFLATED[n].get_or_init(|| gz::gunzip(bytes));
        return (headers, raw.as_slice()).into_response();
    }
    (headers, bytes).into_response()
}

/// Whether the request's `Accept-Encoding` takes gzip: named (or `*`) without `q=0`.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let mut gzip = None;
    let mut any = None;
    for v in headers.get_all(header::ACCEPT_ENCODING) {
        for part in v.to_str().unwrap_or("").split(',') {
            let mut it = part.split(';');
            let coding = it.next().unwrap_or("").trim().to_ascii_lowercase();
            let refused = it.any(|p| {
                p.split_once('=').is_some_and(|(k, q)| {
                    k.trim().eq_ignore_ascii_case("q")
                        && q.trim().parse::<f32>().is_ok_and(|q| q <= 0.0)
                })
            });
            match coding.as_str() {
                "gzip" | "x-gzip" => gzip = Some(!refused),
                "*" => any = Some(!refused),
                _ => {}
            }
        }
    }
    gzip.or(any).unwrap_or(false)
}

/// A file's ETag: a hash of its bytes (FNV-1a) and their length, then `suffix`, quoted.
fn etag(bytes: &[u8], suffix: &str) -> String {
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("\"{h:016x}-{}{suffix}\"", bytes.len())
}

#[cfg(test)]
mod tests;
