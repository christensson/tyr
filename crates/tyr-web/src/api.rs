//! Talking to the server: operations over `POST /api/v1/projects/{p}/ops/{name}`, `hello`,
//! and the event WebSocket.

use serde_json::Value;
use tyr_core::api::wire::{Event, Hello, OpAnswer};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// An operation's error as the server gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub kind: String,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn err(kind: &str, message: impl Into<String>) -> ApiError {
    ApiError {
        kind: kind.into(),
        message: message.into(),
    }
}

thread_local! {
    /// The requests on their way. Reference-counted, so no owner disposes of it.
    static IN_FLIGHT: leptos::prelude::ArcRwSignal<u32> = leptos::prelude::ArcRwSignal::new(0);
}

/// How many requests to the server are on their way (tracked): the top bar's brand turns
/// while there are any.
pub fn in_flight() -> u32 {
    use leptos::prelude::Get;
    IN_FLIGHT.with(|n| n.get())
}

/// Counts a request from when it is sent until it is answered, fails or is dropped.
struct InFlight;

impl InFlight {
    fn start() -> InFlight {
        use leptos::prelude::Update;
        IN_FLIGHT.with(|n| n.update(|n| *n += 1));
        InFlight
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        use leptos::prelude::Update;
        let _ = IN_FLIGHT.try_with(|n| n.update(|n| *n = n.saturating_sub(1)));
    }
}

/// Ends its request when it is dropped: a read that nobody waits for any more (another one
/// replaced it, its view is gone), which the server then stops. After the answer it does
/// nothing. Whoever sends a write waits for its answer, so that it is never ended.
struct EndsWithIt(web_sys::AbortController);

impl Drop for EndsWithIt {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn fetch(method: &str, url: &str, body: Option<String>) -> Result<(u16, String), ApiError> {
    let _counted = InFlight::start();
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    let ends = (web_sys::AbortController::new().ok()).map(|c| {
        init.set_signal(Some(&c.signal()));
        EndsWithIt(c)
    });
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    if let Some(b) = body {
        init.set_body(&JsValue::from_str(&b));
        let h = web_sys::Headers::new().map_err(|_| err("io", "headers"))?;
        let _ = h.set("Content-Type", "application/json");
        init.set_headers(&h);
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init)
        .map_err(|_| err("io", "cannot make the request"))?;
    let window = web_sys::window().ok_or_else(|| err("io", "no window"))?;
    let resp = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| {
            err(
                "io",
                "the server does not answer: is `tyr webui` still running?",
            )
        })?;
    let resp: web_sys::Response = resp.dyn_into().map_err(|_| err("io", "bad answer"))?;
    let text = JsFuture::from(resp.text().map_err(|_| err("io", "bad answer"))?)
        .await
        .map_err(|_| err("io", "bad answer"))?
        .as_string()
        .unwrap_or_default();
    drop(ends);
    Ok((resp.status(), text))
}

/// Post operation `name`: the answer's status and text, when it was asked and when it
/// came. Not generic, so that [`op_as`] does not copy it for each type it reads.
async fn post(project: &str, name: &str, args: Value) -> Result<(u16, String, f64, f64), ApiError> {
    let url = format!(
        "/api/v1/projects/{}/ops/{name}",
        js_sys::encode_uri_component(project)
    );
    let t0 = perf::now();
    let (status, text) = fetch("POST", &url, Some(args.to_string())).await?;
    if status == 401 {
        return Err(err("unauthorized", text));
    }
    Ok((status, text, t0, perf::now()))
}

/// The timings of an answer read, for `?perf`.
fn timed(name: &str, text: &str, t0: f64, t1: f64) {
    perf::log(&format!(
        "{name}: {} kB, fetched in {:.0} ms, read in {:.0} ms",
        text.len() / 1000,
        t1 - t0,
        perf::now() - t1
    ));
}

/// Run an operation; its JSON result and the revision it was computed at.
pub async fn op(project: &str, name: &str, args: Value) -> Result<(Value, u64), ApiError> {
    let (status, text, t0, t1) = post(project, name, args).await?;
    let a: OpAnswer = serde_json::from_str(&text)
        .map_err(|_| err("io", format!("unexpected answer ({status}): {text}")))?;
    timed(name, &text, t0, t1);
    match (a.result, a.error) {
        (Some(r), None) => Ok((r, a.revision)),
        (_, Some(e)) => Err(ApiError {
            kind: e.kind,
            message: e.message,
        }),
        _ => Err(err("io", "empty answer")),
    }
}

/// An answer whose result is read straight into `T`: no [`Value`] tree in between, which
/// for the project's items is most of the time spent.
#[derive(serde::Deserialize)]
struct Answer<T> {
    result: Option<T>,
    error: Option<tyr_core::api::wire::ErrorBody>,
    #[serde(default)]
    revision: u64,
}

/// Run an operation, its result read as `T`; with the revision it was computed at.
pub async fn op_as<T: serde::de::DeserializeOwned>(
    project: &str,
    name: &str,
    args: Value,
) -> Result<(T, u64), ApiError> {
    let (status, text, t0, t1) = post(project, name, args).await?;
    let a: Answer<T> = serde_json::from_str(&text)
        .map_err(|e| err("io", format!("unexpected answer ({status}): {e}")))?;
    timed(name, &text, t0, t1);
    match (a.result, a.error) {
        (Some(r), None) => Ok((r, a.revision)),
        (_, Some(e)) => Err(ApiError {
            kind: e.kind,
            message: e.message,
        }),
        _ => Err(err("io", "empty answer")),
    }
}

/// Wait for two futures at once: both requests are on their way together.
pub async fn join<A, B>(a: impl Future<Output = A>, b: impl Future<Output = B>) -> (A, B) {
    let (mut a, mut b) = (std::pin::pin!(a), std::pin::pin!(b));
    let (mut ra, mut rb) = (None, None);
    std::future::poll_fn(move |cx| {
        if ra.is_none()
            && let std::task::Poll::Ready(v) = a.as_mut().poll(cx)
        {
            ra = Some(v);
        }
        if rb.is_none()
            && let std::task::Poll::Ready(v) = b.as_mut().poll(cx)
        {
            rb = Some(v);
        }
        if ra.is_some() && rb.is_some() {
            std::task::Poll::Ready((ra.take().unwrap(), rb.take().unwrap()))
        } else {
            std::task::Poll::Pending
        }
    })
    .await
}

/// Timings in the console (`console.debug`), when the address has `?perf` or local
/// storage `tyr-perf` is set: how long reading the project and building views take.
pub mod perf {
    thread_local! {
        static ON: bool = web_sys::window().is_some_and(|w| {
            w.location().search().unwrap_or_default().contains("perf")
                || crate::state::saved("tyr-perf").is_some()
        });
    }

    pub fn on() -> bool {
        ON.with(|o| *o)
    }

    /// Milliseconds, for differences.
    pub fn now() -> f64 {
        js_sys::Date::now()
    }

    pub fn log(what: &str) {
        if on() {
            web_sys::console::debug_1(&format!("tyr perf: {what}").into());
        }
    }

    /// Log how long since `t0` once the browser has drawn what was built meanwhile.
    pub fn painted(what: &'static str, t0: f64) {
        use wasm_bindgen::JsCast;
        if !on() {
            return;
        }
        let Some(w) = web_sys::window() else { return };
        let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
            let later = wasm_bindgen::closure::Closure::once_into_js(move || since(what, t0));
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback(later.unchecked_ref());
            }
        });
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }

    /// Log how long since `t0`.
    pub fn since(what: &str, t0: f64) {
        if on() {
            log(&format!("{what} in {:.0} ms", now() - t0));
        }
    }
}

/// The result only.
pub async fn read(project: &str, name: &str, args: Value) -> Result<Value, ApiError> {
    op(project, name, args).await.map(|(v, _)| v)
}

/// Tell the server what the user did with a request: `{request, seen?, answer?}`.
pub async fn answer(body: serde_json::Value) {
    let _ = fetch("POST", "/api/v1/point/answer", Some(body.to_string())).await;
}

pub async fn hello() -> Result<Hello, ApiError> {
    let (status, text) = fetch("GET", "/api/v1/hello", None).await?;
    if status == 401 {
        return Err(err("unauthorized", text));
    }
    serde_json::from_str(&text).map_err(|e| err("io", e.to_string()))
}

thread_local! {
    /// The event stream, open or being opened.
    static OPEN: std::cell::RefCell<Option<web_sys::WebSocket>> = const { std::cell::RefCell::new(None) };
}

/// A page left may be kept by the browser for going back to it, its stream open: the server
/// would count it as a window. Closed, it comes back by the timer of `onclose`, which runs
/// again with the page.
fn close_when_left() {
    let leave = Closure::<dyn FnMut()>::new(|| {
        OPEN.with(|o| {
            if let Some(ws) = &*o.borrow() {
                let _ = ws.close();
            }
        });
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback("pagehide", leave.as_ref().unchecked_ref());
    }
    leave.forget();
}

/// Connect to the event stream; `on_event` gets each event, `on_state` whether it is
/// connected. Reconnects after a second when the connection drops.
pub fn connect(on_event: std::rc::Rc<dyn Fn(Event)>, on_state: std::rc::Rc<dyn Fn(bool)>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let loc = window.location();
    let proto = if loc.protocol().unwrap_or_default() == "https:" {
        "wss"
    } else {
        "ws"
    };
    let url = format!("{proto}://{}/api/v1/events", loc.host().unwrap_or_default());
    let Ok(ws) = web_sys::WebSocket::new(&url) else {
        return;
    };
    let ev = on_event.clone();
    let onmessage =
        Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
            if let Some(t) = e.data().as_string()
                && let Ok(event) = serde_json::from_str::<Event>(&t)
            {
                ev(event);
            }
        });
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    onmessage.forget();
    let st = on_state.clone();
    let onopen = Closure::<dyn FnMut()>::new(move || st(true));
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    onopen.forget();
    let onclose = Closure::<dyn FnMut()>::new(move || {
        on_state(false);
        let (e, s) = (on_event.clone(), on_state.clone());
        let again = Closure::<dyn FnMut()>::new(move || connect(e.clone(), s.clone()));
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                again.as_ref().unchecked_ref(),
                1500,
            );
        }
        again.forget();
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    onclose.forget();
    // The page's one stream now; the first also has it closed when the page is left.
    if OPEN.with(|o| o.borrow_mut().replace(ws)).is_none() {
        close_when_left();
    }
}
