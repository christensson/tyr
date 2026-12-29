//! The requests of agents to look at places (ADR 0023), and the notices with them in the
//! corner.

use super::*;

/// Requests from agents (`tyr point`) to look at places: offered, never followed on their
/// own. A card per request waiting (those put off only while the ⚑ list is open); the one
/// being gone through folds to a bar.
#[component]
pub(super) fn Requests() -> impl IntoView {
    let s = store();
    view! {
        <div class="requests" role="region" aria-label="Pointed out by agents" aria-live="polite">
            {part(move || {
                let open = s.requests_open.get();
                let touring = s.touring.get();
                let now = (js_sys::Date::now() / 1000.0) as u64;
                s.requests.get().into_iter()
                    .filter(|r| open || (r.answer.waiting() && (r.answer == Answer::Open || touring.as_deref() == Some(&r.request))))
                    .map(|r| if touring.as_deref() == Some(&r.request) && !open {
                        tour_bar(r).into_any()
                    } else {
                        request_card(r, now).into_any()
                    })
                    .collect_view()
            })}
        </div>
    }
}

/// The icon of a kind of place: the perspective it opens.
fn place_icon(p: &tyr_core::api::point::Place) -> Icon {
    use tyr_core::api::point::Place;
    match p {
        Place::Item { .. } => Icon::Browse,
        Place::Document { .. } => Icon::Document,
        Place::Perspective { .. } => Icon::Eye,
        Place::Link { .. } => Icon::Review,
        Place::Change { .. } => Icon::Impact,
        Place::Problems { .. } => Icon::Check,
        Place::Unknown => Icon::Help,
    }
}

/// The places' order and state: how many seen, the next to see.
fn progress(r: &PointRequest) -> (usize, usize, Option<usize>) {
    let seen = r.marks.iter().filter(|m| m.seen || m.settled).count();
    (seen, r.targets.len(), r.next())
}

/// "Pin these": a request's items and documents pinned in its order.
fn pin_these(project: String, refs: Vec<String>) -> Option<AnyView> {
    (!refs.is_empty()).then(|| {
        view! {
        <button class="sm ghost" title="Pin every item and document these places name"
            on:click=move |_| crate::pins::pin_all(project.clone(), refs.clone())>{icon(Icon::Pin)}"Pin these"</button>
    }
        .into_any()
    })
}

fn request_card(r: PointRequest, now: u64) -> AnyView {
    let s = store();
    let (seen, n, next) = progress(&r);
    let id = r.request.clone();
    // A message may come before the items it names.
    let html = (r.message.clone()).map(|m| move || markdown_read(&m, false, Read::Other, None));
    let places = r.targets.iter().enumerate().map(|(k, t)| {
        let m = r.marks.get(k).cloned().unwrap_or_default();
        let r2 = r.clone();
        // A pin for a place that names an item or a document.
        let pin = t.place.pin_ref().map(|reference| {
            let project = r.project.clone();
            let label = format!("Pin {reference}");
            view! {
                <button class="icon xs ghost req-pin" title=label.clone() aria-label=label
                    on:click=move |ev| { ev.stop_propagation(); crate::pins::pin_all(project.clone(), vec![reference.clone()]); }>
                    {icon(Icon::Pin)}
                </button>
            }
        });
        let tick = if m.seen { icon(Icon::Tick).into_any() } else { view! { <span>{k + 1}</span> }.into_any() };
        view! {
            <li class:seen=m.seen class:settled=m.settled class:next=next == Some(k)
                on:click=move |_| if selecting() { s.go_place(&r2, k) }
                title="Go there">
                <span class="req-tick" aria-label=if m.seen { "seen" } else { "not seen" }>{tick}</span>
                <span class="req-place">
                    <span class="req-kind" title=t.place.kind()>{icon(place_icon(&t.place))}</span>
                    <span class="req-label">{t.place.label()}</span>
                    {m.since.clone().map(|x| view! { <span class="req-since">{x}</span> })}
                    {t.note.clone().map(|x| view! { <span class="req-note">{x}</span> })}
                </span>
                {pin}
            </li>
        }
    }).collect_view();
    let (r1, id1, id2, id3) = (r.clone(), id.clone(), id.clone(), id);
    // Every place that names an item or a document, in the request's order.
    let refs: Vec<String> = (r.targets.iter())
        .filter_map(|t| t.place.pin_ref())
        .collect();
    let (refs2, pin_project, pin_project2) = (refs.clone(), r.project.clone(), r.project.clone());
    let go_label = match (n, seen) {
        (1, _) => "Go there",
        (_, 0) => "Start",
        _ => "Next",
    };
    view! {
        <div class="request">
            <div class="req-from">{icon(Icon::Flag)}{format!("{} · {}", r.from, crate::state::ago(r.asked, now))}
                {(r.answer != Answer::Open).then(|| view! { <span class="req-state">{r.answer.name()}</span> })}
            </div>
            {html.map(|h| view! { <div class="md req-msg" on:click=follow_refs inner_html=h></div> })}
            <ol class="req-places" aria-label=format!("{}, {seen} seen", counted(n, "place", "places"))>{places}</ol>
            {(!r.answer.waiting()).then(|| view! { <div class="form-actions">{pin_these(pin_project, refs)}</div> })}
            {r.answer.waiting().then(|| view! { <div class="form-actions">
                {match next {
                    Some(k) => view! {
                        <button class="sm primary" on:click=move |_| s.go_place(&r1, k)>{go_label}</button>
                        <button class="sm" on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                    }.into_any(),
                    None => view! {
                        <button class="sm primary" on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                    }.into_any(),
                }}
                {(r.answer != Answer::Later).then(|| view! {
                    <button class="sm" on:click=move |_| s.answer(&id2, "later") title="Keep it behind the ⚑ in the header">"Later"</button>
                })}
                <button class="sm ghost" on:click=move |_| s.answer(&id3, "dismissed")>"Dismiss"</button>
                {pin_these(pin_project2, refs2)}
            </div> })}
        </div>
    }
    .into_any()
}

/// The request being gone through, folded: where one is, Next and Done.
fn tour_bar(r: PointRequest) -> AnyView {
    let s = store();
    let (seen, n, next) = progress(&r);
    let (r1, id1) = (r.clone(), r.request.clone());
    view! {
        <div class="request tour" aria-label="The request you are going through">
            <div class="req-from">{icon(Icon::Flag)}{format!("{seen} of {n} seen · {}", r.from)}</div>
            <div class="form-actions">
                {next.map(|k| view! { <button class="sm primary" on:click=move |_| s.go_place(&r1, k)>"Next"</button> })}
                <button class="sm" class:primary=next.is_none() on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                <button class="sm ghost" on:click=move |_| s.touring.set(None) title="Show the message and the places">"Show"</button>
            </div>
        </div>
    }
    .into_any()
}

/// The notices (`state::notices`): each by its number, so that one coming or going leaves the
/// others, and the keyboard on one, in place. They are told as they come and never take the
/// keyboard.
#[component]
pub(super) fn Toasts() -> impl IntoView {
    let s = store();
    let shown = move || {
        s.toasts
            .with(|t| t.iter().filter(|x| !x.later).cloned().collect::<Vec<_>>())
    };
    let later =
        crate::effects::memo(move || s.toasts.with(|t| t.iter().filter(|x| x.later).count()));
    view! {
        <div class="toasts">
            <div class="toast-list" role="status" aria-live="polite" aria-atomic="false">
                <For each=shown key=|t| t.n children=toast/>
            </div>
            {part(move || (later.get() > 0).then(|| view! {
                <p class="toasts-later">{format!("{} more to read", later.get())}</p>
            }))}
        </div>
    }
}

fn toast(t: crate::state::Toast) -> AnyView {
    let s = store();
    let n = t.n;
    let i = match (t.error, t.warn) {
        (true, _) => Icon::Error,
        (_, true) => Icon::Warning,
        _ => Icon::Tick,
    };
    let close = move |_| {
        // Closed by a key: to the next one's Close, else to the item shown.
        let had = crate::keyboard::is_in(".toast");
        s.close_toast(n);
        if had {
            crate::keyboard::after(&[".toast .toast-close"]);
        }
    };
    view! {
        <div class="toast" class:error=t.error class:warn=t.warn data-n=n.to_string()>
            {icon(i)}<span class="toast-text">{said(&t.text)}</span>
            // A click leaves the keyboard where the user writes.
            <button class="icon xs ghost toast-close" title="Close" aria-label="Close this notice"
                on:mousedown=|ev| ev.prevent_default() on:click=close>{icon(Icon::X)}</button>
        </div>
    }
    .into_any()
}
