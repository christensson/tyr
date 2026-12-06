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

async fn fetch(method: &str, url: &str, body: Option<String>) -> Result<(u16, String), ApiError> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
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
    Ok((resp.status(), text))
}

/// Run an operation; its JSON result and the revision it was computed at.
pub async fn op(project: &str, name: &str, args: Value) -> Result<(Value, u64), ApiError> {
    let url = format!(
        "/api/v1/projects/{}/ops/{name}",
        js_sys::encode_uri_component(project)
    );
    let (status, text) = fetch("POST", &url, Some(args.to_string())).await?;
    if status == 401 {
        return Err(err("unauthorized", text));
    }
    let a: OpAnswer = serde_json::from_str(&text)
        .map_err(|_| err("io", format!("unexpected answer ({status}): {text}")))?;
    match (a.result, a.error) {
        (Some(r), None) => Ok((r, a.revision)),
        (_, Some(e)) => Err(ApiError {
            kind: e.kind,
            message: e.message,
        }),
        _ => Err(err("io", "empty answer")),
    }
}

/// The result only.
pub async fn read(project: &str, name: &str, args: Value) -> Result<Value, ApiError> {
    op(project, name, args).await.map(|(v, _)| v)
}

/// Tell the server how a navigation request was answered.
pub async fn answer(request: &str, answer: &str) {
    let body = serde_json::json!({"request": request, "answer": answer}).to_string();
    let _ = fetch("POST", "/api/v1/navigate/answer", Some(body)).await;
}

pub async fn hello() -> Result<Hello, ApiError> {
    let (status, text) = fetch("GET", "/api/v1/hello", None).await?;
    if status == 401 {
        return Err(err("unauthorized", text));
    }
    serde_json::from_str(&text).map_err(|e| err("io", e.to_string()))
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
}
