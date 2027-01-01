//! Requests from assistants to point the user at places (`tyr point`; ADR 0023): checked
//! against the project, kept while the server runs, offered to every window (also those
//! opened later, through Hello), answered by the user, asked about by the assistant, and
//! marked as their places change. Nothing here waits for the user.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tyr_core::api::point::{
    self, Answer, KEPT, Mark, Place, PlaceStatus, PointRequest, Status, Target,
};
use tyr_core::api::wire::{Event, Source};

use crate::hub::Hub;
use crate::{App, Principal, auth, refused, status_of};

/// A request and what the server knows of it besides what the windows get.
struct Kept {
    req: PointRequest,
    /// The ids other UIs know it by: the same places pointed at in each UI (ADR 0023)
    /// that this one held under an id of its own.
    also: Vec<String>,
    answered: Option<u64>,
    windows_shown: usize,
    /// Per target: the items it names, by id, with their hash when it was asked.
    hashes: Vec<Vec<(String, String)>>,
    /// Per target: a link that was waiting for review when it was asked.
    suspect: Vec<bool>,
}

/// The requests a server keeps: at most [`KEPT`], the oldest answered ones dropped first.
#[derive(Default)]
pub struct Points {
    list: Mutex<Vec<Kept>>,
}

impl Points {
    /// The requests to offer a window that opens now, counting it as shown there.
    pub fn for_new_window(&self) -> Vec<PointRequest> {
        let mut l = self.list.lock().unwrap_or_else(|e| e.into_inner());
        l.iter_mut()
            .map(|k| {
                if k.req.answer.waiting() {
                    k.windows_shown += 1;
                }
                k.req.clone()
            })
            .collect()
    }

    /// Every request kept, as a window gets it.
    pub fn all(&self) -> Vec<PointRequest> {
        let l = self.list.lock().unwrap_or_else(|e| e.into_inner());
        l.iter().map(|k| k.req.clone()).collect()
    }

    /// Run `f` on the request named `id`, by its own id or one other UIs know it by.
    fn with<R>(&self, id: &str, f: impl FnOnce(&mut Kept) -> R) -> Option<R> {
        let mut l = self.list.lock().unwrap_or_else(|e| e.into_inner());
        l.iter_mut().find(|k| k.is(id)).map(f)
    }
}

impl Kept {
    fn is(&self, id: &str) -> bool {
        self.req.request == id || self.also.iter().any(|a| a == id)
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Run a read operation, its error as the refusal to answer. The server's own read for the
/// windows (checking and marking places), run as the local user whoever asked.
async fn read(hub: &Arc<Hub>, project: &str, op: &str, args: Value) -> Result<Value, Response> {
    let local = Principal::local();
    let (out, _) = hub.run(project, op, args, Source::Web, &local).await;
    out.map_err(|e| refused(status_of(e.kind), e.kind.name(), e.message))
}

fn name_of(v: &Value) -> String {
    v["key"]
        .as_str()
        .or(v["id"].as_str())
        .unwrap_or_default()
        .to_string()
}

/// The links waiting for review: (item id, type, target id); `None` when they cannot be
/// read now (the project unavailable, no reviewed link type). Read from a snapshot: a
/// listing takes no write lock and publishes nothing.
async fn suspects(hub: &Arc<Hub>, project: &str) -> Option<Vec<(String, String, String)>> {
    let (mut ws, _) = hub.project(project).ok()?.workspace().ok()?;
    let args = tyr_core::api::review::ReviewArgs {
        list: true,
        // Which links wait, not the versions they were reviewed against.
        reviewed_version: false,
        ..Default::default()
    };
    let r = tokio::task::spawn_blocking(move || tyr_core::api::review::run(&mut ws, &args))
        .await
        .ok()?
        .ok()?;
    let v = serde_json::to_value(&r).ok()?;
    Some(
        v["links"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                (
                    l["item"]["id"].as_str().unwrap_or_default().to_string(),
                    l["type"].as_str().unwrap_or_default().to_string(),
                    l["target"]["id"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect(),
    )
}

/// Check `t` against the project and name its items by key, as `show` names them; the
/// items' ids and hashes, and whether a link waits for review.
async fn check_target(
    hub: &Arc<Hub>,
    project: &str,
    vcs: bool,
    t: &mut Target,
) -> Result<(Vec<(String, String)>, bool), Response> {
    let show = |i: String| async move { read(hub, project, "show", json!({"item": i})).await };
    let mut hashes = Vec::new();
    let mut seen = |v: &Value| {
        hashes.push((
            v["id"].as_str().unwrap_or_default().to_string(),
            v["hash"].as_str().unwrap_or_default().to_string(),
        ));
        // An item of another project keeps its project, or its key would be looked for here.
        match v["project"].as_str() {
            Some(p) => format!("{p}:{}", name_of(v)),
            None => name_of(v),
        }
    };
    let mut suspect = false;
    match &mut t.place {
        Place::Item { item, .. } => *item = seen(&show(item.clone()).await?),
        Place::Change { item, .. } => {
            if !vcs {
                return Err(refused(
                    StatusCode::BAD_REQUEST,
                    "invalid-input",
                    "a change is shown against the history, and this project has no version control (`vcs: git` in tyr-model.yaml); point at the item instead".into(),
                ));
            }
            *item = seen(&show(item.clone()).await?);
        }
        Place::Problems { item, file } => {
            if let Some(f) = file {
                read(hub, project, "doc", json!({"file": f})).await?;
            }
            if let Some(i) = item {
                *i = seen(&show(i.clone()).await?);
            }
        }
        Place::Document { file: f, .. } => {
            read(hub, project, "doc", json!({"file": f})).await?;
        }
        Place::Link {
            item,
            link_type,
            target,
        } => {
            let from = show(item.clone()).await?;
            let to = show(target.clone()).await?;
            let to_id = to["id"].as_str().unwrap_or_default().to_string();
            let written = from["links_out"].as_array().into_iter().flatten();
            let to_target: Vec<&str> = written
                .clone()
                .filter(|l| l["item"]["id"].as_str() == Some(to_id.as_str()))
                .filter_map(|l| l["type"].as_str())
                .collect();
            if link_type.is_empty() {
                match to_target.as_slice() {
                    [one] => *link_type = one.to_string(),
                    several => {
                        let (from, to) = (name_of(&from), name_of(&to));
                        return Err(match several {
                            [] => refused(
                                StatusCode::NOT_FOUND,
                                "not-found",
                                tyr_core::hint!(
                                    "{from} has no link to {to} (see `tyr show {}`)",
                                    tyr_core::api::name_word(&from)
                                ),
                            ),
                            _ => refused(
                                StatusCode::BAD_REQUEST,
                                "invalid-input",
                                format!(
                                    "{from} has several links to {to}: give `link_type`, one of {}",
                                    several.join(", ")
                                ),
                            ),
                        });
                    }
                }
            }
            if !to_target.contains(&link_type.as_str()) {
                let has = if to_target.is_empty() {
                    "none".to_string()
                } else {
                    to_target.join(", ")
                };
                return Err(refused(
                    StatusCode::NOT_FOUND,
                    "not-found",
                    tyr_core::hint!(
                        "{} has no {link_type} link to {}: its links to it: {has} (see `tyr show {}`)",
                        name_of(&from),
                        name_of(&to),
                        tyr_core::api::name_word(&name_of(&from))
                    ),
                ));
            }
            let from_id = from["id"].as_str().unwrap_or_default().to_string();
            suspect = suspects(hub, project)
                .await
                .is_some_and(|l| l.contains(&(from_id, link_type.clone(), to_id)));
            *item = seen(&from);
            *target = seen(&to);
        }
        Place::Perspective { .. } | Place::Unknown => {}
    }
    Ok((hashes, suspect))
}

/// `POST /api/v1/point`: point the user at places (`tyr point`), or with `status` say what
/// became of a request, or with `withdraw` take one back. The requests are the server's,
/// shown to every window whoever asked: a filter by principal goes in [`Hub::subscribe`]
/// and [`Points::for_new_window`] (ADR 0020).
pub(crate) async fn point(
    State(app): State<App>,
    Extension(_who): Extension<Principal>,
    body: axum::body::Bytes,
) -> Response {
    let args: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return refused(
                StatusCode::BAD_REQUEST,
                "invalid-input",
                format!("the body is not a request: {e}"),
            );
        }
    };
    let hub = &app.hub;
    let asks = ["item", "file", "line", "perspective", "targets", "message"]
        .iter()
        .any(|k| !args[*k].is_null());
    if (!args["status"].is_null() || !args["withdraw"].is_null()) && asks {
        return refused(
            StatusCode::BAD_REQUEST,
            "invalid-input",
            "`status` and `withdraw` name a request already made: give them without places or a message".into(),
        );
    }
    if let Some(id) = args["status"].as_str() {
        return match hub.points.with(id, |k| status_of_kept(k)) {
            Some(s) => {
                let text = s.text(now());
                axum::Json(json!({"status": s, "text": text})).into_response()
            }
            None => gone(id),
        };
    }
    if let Some(id) = args["withdraw"].as_str() {
        let r = hub.points.with(id, |k| {
            if k.req.answer.waiting() {
                k.req.answer = Answer::Withdrawn;
                k.answered = Some(now());
            }
            k.req.clone()
        });
        return match r {
            Some(r) => {
                let answer = r.answer;
                hub.emit(Event::Point(r));
                axum::Json(json!({"request": id, "answer": answer})).into_response()
            }
            None => gone(id),
        };
    }
    let project = match hub.project(args["project"].as_str().unwrap_or("_")) {
        Ok(p) => p,
        Err(e) => return refused(status_of(e.kind), e.kind.name(), e.message),
    };
    let vcs = project.served().vcs;
    let project = project.id.clone();
    let (mut targets, message) = match point::targets_of(&args) {
        Ok(t) => t,
        Err(e) => return refused(status_of(e.kind), e.kind.name(), e.message),
    };
    let mut hashes = Vec::new();
    let mut suspect = Vec::new();
    for t in &mut targets {
        match check_target(hub, &project, vcs, t).await {
            Ok((h, s)) => {
                hashes.push(h);
                suspect.push(s);
            }
            Err(r) => return r,
        }
    }
    let from: String = args["from"]
        .as_str()
        .unwrap_or("an agent")
        .chars()
        .take(point::MAX_NAME)
        .collect();
    // The id the first UI asked made, given to the others (ADR 0023).
    let given = match args["request"].as_str() {
        None => None,
        Some(id) if is_request_id(id) => Some(id.to_string()),
        Some(id) => {
            return refused(
                StatusCode::BAD_REQUEST,
                "invalid-input",
                format!("'{id}' is not a request id: 12 hexadecimal digits"),
            );
        }
    };
    let windows = hub.windows();
    let mut list = hub.points.list.lock().unwrap_or_else(|e| e.into_inner());
    // The request with the given id, or the same places from the same asker, not answered
    // yet: the request is replaced.
    let same = match given.as_deref().and_then(|id| {
        list.iter()
            .position(|k| k.is(id) && k.req.project == project)
    }) {
        Some(k) => list.get_mut(k),
        None => list.iter_mut().find(|k| {
            k.req.answer.waiting()
                && k.req.from == from
                && k.req.project == project
                && k.req.targets == targets
        }),
    };
    let (req, replaced) = if let Some(k) = same {
        // Known by another id in other UIs: answers from there name it so.
        if let Some(id) = &given
            && !k.is(id)
        {
            k.also.push(id.clone());
        }
        k.req.from = from;
        k.req.targets = targets;
        // Asked again: the places are to be seen again, compared with how they are now.
        k.req.message = message;
        k.req.asked = now();
        k.req.answer = Answer::Open;
        k.req.marks = vec![Mark::default(); k.req.targets.len()];
        k.hashes = hashes;
        k.suspect = suspect;
        k.windows_shown = k.windows_shown.max(windows);
        (k.req.clone(), true)
    } else {
        let marks = vec![Mark::default(); targets.len()];
        let req = PointRequest {
            request: given.unwrap_or_else(|| auth::secret()[..12].to_string()),
            project,
            from,
            asked: now(),
            message,
            targets,
            marks,
            answer: Answer::Open,
        };
        list.push(Kept {
            req: req.clone(),
            also: Vec::new(),
            answered: None,
            windows_shown: windows,
            hashes,
            suspect,
        });
        // Keep the newest: answered ones go first.
        while list.len() > KEPT {
            let k = list
                .iter()
                .position(|k| !k.req.answer.waiting())
                .unwrap_or(0);
            list.remove(k);
        }
        (req, false)
    };
    drop(list);
    let id = req.request.clone();
    hub.emit(Event::Point(req));
    axum::Json(json!({"request": id, "windows": windows, "replaced": replaced})).into_response()
}

/// A request id as servers make them: 12 lowercase hexadecimal digits.
fn is_request_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn gone(id: &str) -> Response {
    refused(
        StatusCode::NOT_FOUND,
        "not-found",
        format!(
            "no request {id}: the UI was restarted since, or it was among the oldest; the user may not have seen it"
        ),
    )
}

fn status_of_kept(k: &Kept) -> Status {
    Status {
        request: k.req.request.clone(),
        answer: k.req.answer,
        asked: k.req.asked,
        answered: k.answered,
        windows_shown: k.windows_shown,
        places: k
            .req
            .targets
            .iter()
            .zip(&k.req.marks)
            .map(|(t, m)| PlaceStatus {
                label: t.place.label(),
                mark: m.clone(),
            })
            .collect(),
    }
}

/// `POST /api/v1/point/answer {request, seen?, answer?}`: a window went to place `seen`,
/// or answered `later`, `dismissed` or `done`. Every window gets the request again,
/// whoever answered.
pub(crate) async fn answer(
    State(app): State<App>,
    Extension(_who): Extension<Principal>,
    body: axum::body::Bytes,
) -> Response {
    let a = serde_json::from_slice::<Value>(&body).unwrap_or_default();
    match answer_to(&app.hub, &a) {
        Ok(()) => axum::Json(json!({})).into_response(),
        Err(e) => refused(status_of(e.kind), e.kind.name(), e.message),
    }
}

/// Apply a window's answer `{request, seen?, answer?}` (the web UI's, or the terminal
/// UI's own) and send the request to every window again. An answer given here goes on
/// to the other UIs through the hub's relay, with `also` (the ids they may know it by)
/// and marked `relayed: true`: one relayed here is not passed on again.
pub fn answer_to(hub: &Hub, a: &Value) -> tyr_core::Result<()> {
    let Some(asked) = a["request"].as_str() else {
        return Err(tyr_core::err!(
            InvalidInput,
            "give `request`, and `seen` or `answer`"
        ));
    };
    // A relayed answer names the request by every id it has elsewhere.
    let ids: Vec<&str> = std::iter::once(asked)
        .chain(
            a["also"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        )
        .collect();
    let id = {
        let l = hub.points.list.lock().unwrap_or_else(|e| e.into_inner());
        ids.iter()
            .find(|i| l.iter().any(|k| k.is(i)))
            .copied()
            .unwrap_or(asked)
    };
    let answer = match a["answer"].as_str() {
        None => None,
        Some("later") => Some(Answer::Later),
        Some("dismissed") => Some(Answer::Dismissed),
        Some("done") => Some(Answer::Done),
        Some(other) => {
            return Err(tyr_core::err!(
                InvalidInput,
                "unknown answer '{other}': later, dismissed or done"
            ));
        }
    };
    let seen = a["seen"].as_u64().map(|k| k as usize);
    let r = hub.points.with(id, |k| {
        if let Some(s) = seen {
            let n = k.req.marks.len();
            let Some(m) = k.req.marks.get_mut(s) else {
                return Err(tyr_core::err!(
                    InvalidInput,
                    "request {id} has {n} places: `seen` counts them from 0"
                ));
            };
            m.seen = true;
        }
        if let Some(ans) = answer
            && k.req.answer.waiting()
        {
            k.req.answer = ans;
            if ans != Answer::Later {
                k.answered = Some(now());
            }
        }
        Ok(k.req.clone())
    });
    match r {
        Some(r) => {
            let r = r?;
            if a["relayed"] != true
                && let Some(relay) = &hub.relay
            {
                let also = hub.points.with(id, |k| k.also.clone()).unwrap_or_default();
                let mut out = json!({
                    "request": r.request,
                    "also": also,
                    "relayed": true,
                });
                for k in ["seen", "answer"] {
                    if !a[k].is_null() {
                        out[k] = a[k].clone();
                    }
                }
                relay(&out);
            }
            hub.emit(Event::Point(r));
            Ok(())
        }
        None => Err(tyr_core::err!(
            NotFound,
            "no request {id}: the UI was restarted since, or it was among the oldest"
        )),
    }
}

/// Mark the places of the requests still waiting when their project changes: "changed
/// since" for an item changed after the request, "already reviewed" or "no longer there"
/// for a link; a request whose every place is settled goes stale.
pub(crate) fn watch(hub: Arc<Hub>) {
    // The server's own watch, for the requests of every window.
    let mut events = hub.subscribe(&Principal::local());
    tokio::spawn(async move {
        loop {
            let project = match events.recv().await {
                Ok(Event::Changed { project, .. }) => project,
                Ok(_) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            for r in remark(&hub, &project).await {
                hub.emit(Event::Point(r));
            }
        }
    });
}

/// A waiting request as `remark` reads it: id, the hashes and suspect links per place,
/// the places.
type Waiting = (String, Vec<Vec<(String, String)>>, Vec<bool>, Vec<Target>);

/// The requests of `project` whose marks changed.
async fn remark(hub: &Arc<Hub>, project: &str) -> Vec<PointRequest> {
    let waiting: Vec<Waiting> = {
        let l = hub.points.list.lock().unwrap_or_else(|e| e.into_inner());
        l.iter()
            // Stale ones too: a place settled while a file failed to read may come back.
            .filter(|k| {
                k.req.project == project
                    && (k.req.answer.waiting() || k.req.answer == Answer::Stale)
            })
            .map(|k| {
                (
                    k.req.request.clone(),
                    k.hashes.clone(),
                    k.suspect.clone(),
                    k.req.targets.clone(),
                )
            })
            .collect()
    };
    if waiting.is_empty() {
        return Vec::new();
    }
    // Nothing is judged while the project cannot be read (an invalid model, say).
    if hub.project(project).and_then(|p| p.workspace()).is_err() {
        return Vec::new();
    }
    let open = suspects(hub, project).await;
    let mut hash_now: HashMap<String, Option<String>> = HashMap::new();
    let mut out = Vec::new();
    for (id, hashes, suspect, targets) in waiting {
        let mut marks = Vec::new();
        for (k, t) in targets.iter().enumerate() {
            let mut since = None;
            let mut settled = false;
            for (item, hash) in &hashes[k] {
                if !hash_now.contains_key(item) {
                    // The server's own read, as `read`'s.
                    let local = Principal::local();
                    let args = json!({"item": item});
                    let (out, _) = hub.run(project, "show", args, Source::Web, &local).await;
                    let h = match out {
                        Ok(v) => v["hash"].as_str().map(str::to_string),
                        Err(e) if e.kind == tyr_core::ErrorKind::NotFound => None,
                        // Not known now (a file that does not parse): judged next time.
                        Err(_) => return Vec::new(),
                    };
                    hash_now.insert(item.clone(), h);
                }
                match &hash_now[item] {
                    None => {
                        since = Some("no longer there".to_string());
                        settled = true;
                    }
                    Some(h) if h != hash && since.is_none() => {
                        since = Some("changed since".into());
                    }
                    _ => {}
                }
            }
            if let Place::Link { link_type, .. } = &t.place
                && suspect[k]
                && !settled
                && let Some(open) = &open
                && let [(from, _), (to, _)] = hashes[k].as_slice()
                && !open.contains(&(from.clone(), link_type.clone(), to.clone()))
            {
                since = Some("already reviewed".into());
                settled = true;
            }
            marks.push((since, settled));
        }
        let changed = hub.points.with(&id, |kp| {
            let mut changed = false;
            for (m, (since, settled)) in kp.req.marks.iter_mut().zip(&marks) {
                if m.since != *since || m.settled != *settled {
                    m.since = since.clone();
                    m.settled = *settled;
                    changed = true;
                }
            }
            // Stale: every place settled before the user saw any (the user who reviewed a
            // link they went to still answers the request).
            let stale =
                kp.req.marks.iter().all(|m| m.settled) && !kp.req.marks.iter().any(|m| m.seen);
            if kp.req.answer.waiting() && stale {
                kp.req.answer = Answer::Stale;
                kp.answered = Some(now());
                changed = true;
            } else if kp.req.answer == Answer::Stale && !stale {
                kp.req.answer = Answer::Open;
                kp.answered = None;
                changed = true;
            }
            changed.then(|| kp.req.clone())
        });
        if let Some(Some(r)) = changed {
            out.push(r);
        }
    }
    out
}
