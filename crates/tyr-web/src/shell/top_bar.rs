//! The top bar: the project, the perspectives, what the check found, and the banner under it
//! when a project can't be read.

use super::*;

/// The project selector's tooltip for project `p` chosen, of the opened project `home` (its
/// name), served by a server started with `--readonly` or not: whose project it is, and
/// what a change there does.
pub fn project_title(
    p: &tyr_core::api::wire::ServedProject,
    home: &str,
    server_readonly: bool,
) -> String {
    let ro = if server_readonly {
        "; read-only (started with --readonly)"
    } else {
        ""
    };
    if p.home {
        return format!("{}: the opened project{ro}", p.name);
    }
    let of = format!("{} ({}): an external project of {home}", p.name, p.id);
    match (&p.unavailable, &p.maintained_in) {
        (Some(why), _) => format!("{of}, not available: {why}"),
        (None, _) if server_readonly => format!("{of}, with its own model{ro}"),
        (None, Some(dir)) => format!(
            "{of}, read-only here: this project's model marks it readonly: true; it is changed in {dir}"
        ),
        (None, None) if p.readonly => {
            format!("{of}, read-only here: this project's model no longer lists it")
        }
        (None, None) => {
            format!("{of}, with its own model; changes here are written to its files")
        }
    }
}

/// When something was seen, `seconds` since 1970, on the user's clock: the time, with the
/// date when it was not `now`'s day. Both as `YYYY-MM-DD` and `HH:MM` ([`local`]).
pub fn seen_at(at: (&str, &str), today: &str) -> String {
    match at.0 == today {
        true => at.1.to_string(),
        false => format!("{} {}", at.0, at.1),
    }
}

/// The user's date and time at `ms` since 1970.
fn local(ms: f64) -> (String, String) {
    let d = js_sys::Date::new(&ms.into());
    (
        format!(
            "{:04}-{:02}-{:02}",
            d.get_full_year(),
            d.get_month() + 1,
            d.get_date()
        ),
        format!("{:02}:{:02}", d.get_hours(), d.get_minutes()),
    )
}

/// The time `since`, in seconds since 1970, from which a project can't be read, for the banners and
/// the check chip.
fn clock(since: u64) -> String {
    let (day, time) = local(since as f64 * 1000.0);
    seen_at((&day, &time), &local(js_sys::Date::now()).0)
}

/// How long a model stays unreadable before the frame says so: one being edited is often
/// invalid for a moment, and the page would move with each save. The check chip says it at
/// once.
const BROKEN_AFTER: u64 = 2000;

/// Over every perspective, that what is shown is old: while the model of the project shown
/// can't be read, why, and the way to the file; while the server no longer knows this
/// window, how to go on. The first sentence is an alert whose frame is always there, so
/// that a screen reader says it once, and not each other error after it.
#[component]
pub(super) fn OldBar() -> impl IntoView {
    let s = store();
    let broken = crate::effects::memo(move || s.broken());
    let shown = RwSignal::new(None::<tyr_core::api::wire::Broken>);
    crate::effects::effect(move || {
        let b = broken.get();
        if b.is_none() || shown.with_untracked(Option::is_some) {
            shown.set(b);
            return;
        }
        set_timeout(
            move || {
                if let Some(b) = broken.try_get_untracked() {
                    shown.try_set(b);
                }
            },
            std::time::Duration::from_millis(BROKEN_AFTER),
        );
    });
    let headline = crate::effects::memo(move || {
        if s.signed_out.get() {
            return Some((
                "Signed out.",
                " What you see is from before: tyr webui was started again.".to_string(),
            ));
        }
        shown.with(|b| {
            b.as_ref().map(|b| {
                (
                    b.gone.map_or("The model can't be read.", |g| g.headline()),
                    format!(" What you see is from before {}.", clock(b.since)),
                )
            })
        })
    });
    let why = move || {
        if s.signed_out.get() {
            return view! {
                <p>{said("Open the address `tyr webui` printed, in this browser: this page then goes on, with what you typed kept.")}</p>
            }
            .into_any();
        }
        match shown.get() {
            Some(b) => view! { <p class="old-why">{said(&b.message)}</p> }.into_any(),
            None => ().into_any(),
        }
    };
    let to_model = crate::effects::memo(move || {
        shown.with(|b| b.as_ref().is_some_and(|b| b.gone.is_none()))
            && !s.signed_out.get()
            && s.route
                .with(|r| r.persp != Persp::Model || r.view.as_deref() != Some("source"))
    });
    let gone = crate::effects::memo(move || shown.with(Option::is_some));
    view! {
        // One row of the page, whatever it holds.
        <div>
        <div class="old-bar" class:on=move || headline.with(Option::is_some)>
            {icon(Icon::Error)}
            <div class="old-text">
                <p role="alert">{part(move || headline.get().map(|(what, then)| view! { <strong>{what}</strong>{then} }))}</p>
                {part(why)}
            </div>
            {part(move || to_model.get().then(|| view! {
                <button class="sm" on:click=move |_| crate::model::show_view(true)
                    title="tyr-model.yaml as it is on disk, to repair it">"Open the model"</button>
            }))}
        </div>
        {kept_bar(gone)}
        </div>
    }
}

/// Where the items kept of `project` are saved from; the browser names the file by the last part.
pub fn kept_url(project: &str, day: &str) -> String {
    let name = crate::state::encode(&project.replace('/', "-"));
    let project = crate::state::encode(project);
    format!("/api/v1/projects/{project}/kept/tyr-kept-{name}-{day}.md")
}

/// Let the items go of `project` that the user has `seen`.
async fn let_go(project: String, seen: Value) {
    match api::op(&project, "let_go", seen).await {
        Ok(_) => crate::keyboard::after(&[]),
        Err(e) => store().toast(e.message, true),
    }
}

/// Under it, while the server has items of the project shown that went with its folder: all of
/// them to save as a file, or, once the project is back, those that it lacks, until the user lets
/// them go. `gone` says so first where the project can't be read.
fn kept_bar(gone: Memo<bool>) -> AnyView {
    let s = store();
    let kept = crate::effects::memo(move || {
        let served = s.served().filter(|_| !s.signed_out.get())?;
        let kept = (served.kept).filter(|k| gone.get() || !k.lacks.is_empty())?;
        // With its project: two can have the same to say.
        Some((served.id, kept))
    });
    let bar = move || {
        let (project, k) = kept.get()?;
        let back = !k.lacks.is_empty();
        let url = kept_url(&project, &local(js_sys::Date::now()).0);
        let (first, said, items) = match back {
            true => (
                format!("The project is back {}. ", k.lacks),
                k.text(&clock(k.since)),
                "Save them as a file…",
            ),
            false => (String::new(), k.held(), "Save the items as a file…"),
        };
        let seen = json!({"since": k.since, "items": k.items});
        let let_go = move |_| leptos::task::spawn_local(let_go(project.clone(), seen.clone()));
        Some(view! {
            <div class="old-bar kept-bar on">
                {icon(Icon::Archive)}
                <p class="old-text"><strong>{first}</strong>{said}</p>
                <a href=url download="">{items}</a>
                <button class="sm" hidden=!back on:click=let_go title="tyr forgets them, in every window">"Let them go"</button>
            </div>
        })
    };
    view! { <div role="status">{part(bar)}</div> }.into_any()
}

/// The brand's turn (`.yaw.busy`): one cycle of the mark and the name, the part of it
/// that turns (the last letter ends at 66.265 %), and the delay before it shows, in ms
/// (`--spin-name`, `tyr-yaw-3`, `--spin-delay` in tyr.css).
pub(super) const NAME_CYCLE: f64 = 2075.0;
pub(super) const NAME_TURNING: f64 = 1375.0;
pub(super) const SPIN_DELAY: f64 = 200.0;

/// How much longer the brand turns once the reads have ended, `ms` after it began: to the
/// end of the turn in progress, so that it stops at rest and never jumps back mid-turn;
/// nothing while it has not shown yet or rests. `SLACK` covers the frame or two the
/// animation starts after the class: a turn just begun is still at rest, one about to
/// end is let end.
pub fn brand_finish_in(ms: f64) -> f64 {
    const SLACK: f64 = 50.0;
    if ms <= SPIN_DELAY {
        return 0.0;
    }
    let at = (ms - SPIN_DELAY) % NAME_CYCLE;
    if (SLACK..NAME_TURNING + SLACK).contains(&at) {
        NAME_TURNING + SLACK - at
    } else {
        0.0
    }
}

/// Whether the brand turns: while a request is on its way ([`api::in_flight`]), after the
/// loading icon's delay (CSS), and on to the end of its turn ([`brand_finish_in`]).
fn brand_turning() -> RwSignal<bool> {
    let turning = RwSignal::new(false);
    let since = StoredValue::new(0.0);
    let stop = StoredValue::new(None::<TimeoutHandle>);
    crate::effects::effect(move || {
        let reading = api::in_flight() > 0;
        if let Some(h) = stop.get_value() {
            h.clear();
            stop.set_value(None);
        }
        if reading {
            if !turning.get_untracked() {
                since.set_value(js_sys::Date::now());
                turning.set(true);
            }
        } else if turning.get_untracked() {
            stop_at_rest(turning, since, stop);
        }
    });
    turning
}

/// Stop the brand once its turn in progress has ended: now if it rests, else look again
/// then (a busy main thread may fire the timer late, in the next turn).
fn stop_at_rest(
    turning: RwSignal<bool>,
    since: StoredValue<f64>,
    stop: StoredValue<Option<TimeoutHandle>>,
) {
    let Some(start) = since.try_get_value() else {
        return;
    };
    let left = brand_finish_in(js_sys::Date::now() - start);
    if left <= 0.0 {
        turning.try_set(false);
        return;
    }
    let h = set_timeout_with_handle(
        move || {
            stop.try_set_value(None);
            stop_at_rest(turning, since, stop);
        },
        std::time::Duration::from_millis(left as u64),
    );
    stop.try_set_value(h.ok());
}

#[component]
pub(super) fn TopBar() -> impl IntoView {
    let s = store();
    // Not the route: focusing an item does not draw the chip again.
    let wait = crate::effects::memo(move || s.check_wait());
    let broken = crate::effects::memo(move || s.broken());
    let only_strict = crate::effects::memo(move || s.only_strict.with(Vec::len));
    let known = crate::effects::memo(move || s.known_gaps.with(|g| crate::state::known_count(g)));
    let chip_title = move || match broken.get() {
        Some(b) => format!(
            "The check is from before {}: {}",
            clock(b.since),
            match b.gone {
                Some(_) => "the project is not in its folder now",
                None => "the model can't be read",
            }
        ),
        None => check_chip_title(&wait.get(), s.counts.get(), known.get(), only_strict.get()),
    };
    let top: NodeRef<leptos::html::Header> = NodeRef::new();
    crate::topbar::watched(top);
    let turning = brand_turning();
    let projects = move || {
        s.hello
            .with(|h| h.as_ref().map(|h| h.projects.clone()).unwrap_or_default())
    };
    // The model's text typed and not saved, wherever the user went meanwhile.
    let unsaved = crate::effects::memo(move || {
        crate::drafts::follow();
        let p = s.route.with(|r| r.project.clone());
        crate::drafts::load(&p, &crate::drafts::Of::Model).is_some()
    });
    let tabs = move || {
        let served = s.served();
        let cur = s.route.with(|r| r.persp);
        Persp::ALL
            .into_iter()
            .enumerate()
            .filter(|(_, p)| views::available(*p, served.as_ref()))
            .map(|(n, p)| {
                let count = move || match p {
                    Persp::Check => {
                        let n = s.counts.get().total();
                        (n > 0).then_some(n)
                    }
                    Persp::Review => {
                        let n = s.review_count.get();
                        (n > 0).then_some(n)
                    }
                    _ => None,
                };
                view! {
                    <button class="tab" class:active=cur == p aria-current=move || (cur == p).then_some("page") aria-label=p.name()
                        on:click=move |_| s.persp(p) title=format!("{} ({})", p.name(), n + 1)>
                        {icon(persp_icon(p))}
                        <span class="tab-label">{p.name()}</span>
                        {part(move || count().map(|c| view! { <span class="count" class:problems=p == Persp::Check>{c}</span> }))}
                        {part(move || (p == Persp::Model && unsaved.get()).then(|| view! { <span class="mt-dot" role="img" aria-label="an edit not saved" title="An edit not saved"></span> }))}
                    </button>
                }
            })
            .collect_view()
    };
    // The theme button shows the theme in use and says what a click turns it to.
    let theme = move || match s.theme.get().as_str() {
        "light" => (Icon::Sun, "Theme: light. Switch to dark"),
        "dark" => (Icon::Moon, "Theme: dark. Switch to the system's"),
        _ => (Icon::SunMoon, "Theme: as the system. Switch to light"),
    };
    view! {
        <header class="top" node_ref=top>
            <a class="brand yaw" class:busy=move || turning.get() href="/" title="tyr: Type Your Requirements" on:click=move |ev| {
                ev.prevent_default();
                let project = s.route.with_untracked(|r| r.project.clone());
                s.go(crate::state::Route { project, persp: Persp::Browse, item: None, file: None, q: None, view: None, sort: None, base: None });
            }>{crate::icons::mark()}<span class="vh">"tyr"</span><span class="word" aria-hidden="true"><span>"t"</span><span>"y"</span><span>"r"</span></span></a>
            <span class="select-wrap">
            <select class="project" aria-label="Project" title=move || {
                // Whose project the chosen one is, and what a change there does.
                let all = projects();
                let cur = s.route.with(|r| r.project.clone());
                let home = all.iter().find(|p| p.home).map(|p| p.name.clone()).unwrap_or_default();
                let server_readonly = all.iter().any(|p| p.home && p.readonly);
                all.iter().find(|p| p.id == cur).map(|p| project_title(p, &home, server_readonly)).unwrap_or_default()
            } on:change=move |ev| {
                let id = event_target_value(&ev);
                let target = projects().into_iter().find(|p| p.id == id);
                let r = s.route.with_untracked(|r| r.switched_to(&id, target.as_ref()));
                s.go(r);
            }>
                {part(move || {
                    let cur = s.route.with(|r| r.project.clone());
                    let all = projects();
                    let server_readonly = all.iter().any(|p| p.home && p.readonly);
                    all.into_iter().map(|p| {
                        let label = format!(
                            "{}{}{}{}",
                            if p.home { "" } else { "↗ " },
                            p.name,
                            // Read-only by the opened project's model; with `--readonly`
                            // every one is, which the tooltip says.
                            if p.readonly && !server_readonly { " · read-only" } else { "" },
                            match (&p.unavailable, &p.broken) {
                                (Some(_), _) => " · unavailable",
                                (None, Some(b)) if b.gone.is_some() => " · gone",
                                (None, Some(_)) => " · can't be read",
                                _ => "",
                            },
                        );
                        view! { <option value=p.id.clone() selected=p.id == cur>{label}</option> }
                    }).collect_view()
                })}
            </select>
            {icon(Icon::ChevronDown)}
            </span>
            <nav class="tabs" aria-label="Perspectives">{part(tabs)}</nav>
            <button class="search" on:click=move |_| s.palette.set(true) title="Go to an item, a document or a command (Ctrl+K or /)" aria-label="Go to">
                {icon(Icon::GoTo)}<span class="search-label">"Go to…"</span><kbd>"Ctrl K"</kbd>
            </button>
            <div class="top-end">
            <button class="chip-btn check-chip" on:click=move |_| s.problems()
                title=chip_title
                aria-label=chip_title>
                {part(move || {
                    if broken.with(Option::is_some) {
                        return view! { <span class="warn">{icon(Icon::Warning)}<span class="chip-label">"Check is old"</span></span> }.into_any();
                    }
                    match wait.get() {
                        Wait::Reading => return view! { <span class="loading">{crate::icons::spinner()}<span class="chip-label">"Checking"</span></span> }.into_any(),
                        Wait::Failed(_) => return view! { <span class="err">{icon(Icon::Error)}<span class="chip-label">"Not checked"</span></span> }.into_any(),
                        Wait::Done => {}
                    }
                    let c = s.counts.get();
                    // Words, not a mark: no problems. The first to go where room is short.
                    let n = only_strict.get();
                    let strict = (n > 0).then(|| view! { <span class="muted chip-note">{tyr_core::api::check::shown::counted(n)}</span> });
                    // The known gaps are no problems either, but only their last word goes.
                    let known = (known.get() > 0).then(|| {
                        let said = tyr_core::api::known_gaps::counted(known.get());
                        let (n, gaps) = said.rsplit_once(' ').unwrap_or((&said, ""));
                        view! { <span class="muted known">{n.to_string()}<span class="chip-label">" "{gaps.to_string()}</span></span> }
                    });
                    if c.total() == 0 && known.is_some() {
                        // Still gaps: neither a ✓ nor green.
                        view! { <span class="chip-label">"Checked"</span>{known}{strict} }.into_any()
                    } else if c.total() == 0 {
                        view! { <span class="ok">{icon(Icon::Ok)}<span class="chip-label">"Checked"</span></span>{strict} }.into_any()
                    } else {
                        view! {
                            {(c.errors > 0).then(|| view! { <span class="err">{icon(Icon::Error)}{c.errors}</span> })}
                            {(c.gaps > 0).then(|| view! { <span class="warn">{icon(Icon::Trace)}{c.gaps}</span> })}
                            {(c.warnings > 0).then(|| view! { <span class="warn">{icon(Icon::Warning)}{c.warnings}</span> })}
                            {known}{strict}
                        }.into_any()
                    }
                })}
            </button>
            {part(move || {
                // Shown while any request is kept: answered ones stay listed behind it.
                let n = s.requests.with(|v| v.iter().filter(|r| r.answer.waiting()).count());
                let any = s.requests.with(|v| !v.is_empty());
                any.then(|| view! {
                    <button class="chip-btn req-btn" on:click=move |_| { s.requests_open.update(|o| *o = !*o); s.touring.set(None); }
                        title="Pointed out by agents: what they ask you to look at" aria-label=requests_label(n)
                        aria-pressed=move || s.requests_open.get().to_string()>
                        {icon(Icon::Flag)}{(n > 0).then_some(n)}
                    </button>
                })
            })}
            <button class="chip-btn feed-btn" class:offline=move || !s.live.get() on:click=move |_| s.feed.update(|f| *f = !*f)
                aria-label=move || if s.live.get() { "Live. Activity" } else { "Offline. Activity" }
                title=move || if s.live.get() {
                    "Live: changes by agents, on disk and here show at once. Activity (A)"
                } else {
                    "Offline: trying to reconnect. Activity (A)"
                }>
                {part(move || if s.live.get() { icon(Icon::Live).into_any() } else { icon(Icon::Offline).into_any() })}
                <span class="chip-label">{part(move || if s.live.get() { "Live" } else { "Offline" })}</span>
                {part(move || {
                    let n = s.activity.with(|f| f.fresh.len());
                    (n > 0).then(|| view! { <span class="badge" title=counted(n, "item changed", "items changed") + " since you looked">{n}</span> })
                })}
            </button>
            <button class="icon" title=move || theme().1 aria-label=move || theme().1 on:click=move |_| {
                s.theme.update(|t| *t = match t.as_str() { "auto" => "light".into(), "light" => "dark".into(), _ => "auto".into() });
            }>{part(move || icon(theme().0))}</button>
            <button class="icon" title="Keys and help (?)" aria-label="Keys and help" on:click=move |_| s.help.update(|h| *h = !*h)>{icon(Icon::Help)}</button>
            </div>
        </header>
    }
}

/// The name of the header's ⚑ button: the requests still waiting, "1 request from an
/// agent", "3 requests from agents"; with none waiting, the answered ones kept behind it.
pub fn requests_label(waiting: usize) -> String {
    match waiting {
        0 => "Requests from agents: none waiting".into(),
        1 => "1 request from an agent".into(),
        n => format!("{n} requests from agents"),
    }
}
