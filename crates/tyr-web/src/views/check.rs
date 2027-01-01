//! Check: the problems of the project in groups, the coverage and the results of a run.

use super::*;
use crate::state::{COVERAGE, RESULTS};
use crate::state::{KnownGaps, known_count};
use tyr_core::api::check::shown;
use tyr_core::api::coverage::{Doubts, to_review_line};
use tyr_core::api::known_gaps;
use tyr_core::diagnostic::{BROKEN_LINKS, Code};

pub(super) fn check() -> AnyView {
    let s = store();
    // Not the route: a row chosen does not draw the list again.
    let wait = crate::effects::memo(move || s.check_wait());
    // In the address, so that a reload stays there and a link can lead there.
    let view = |name: &'static str| {
        crate::effects::memo(move || s.route.with(|r| r.view.as_deref() == Some(name)))
    };
    let (on_results, on_coverage) = (view(RESULTS), view(COVERAGE));
    // Only for a target whose model says what a run's events are: the served flags, not
    // `Store::model`, which can still be the project left.
    let has_events = crate::effects::memo(move || s.served().is_some_and(|p| p.events));
    let results = crate::effects::memo(move || on_results.get() && has_events.get());
    crate::effects::effect(move || {
        // An address on Results for a project whose model has no events opens Problems.
        if on_results.get() && !has_events.get() {
            let mut r = s.route.get_untracked();
            r.view = None;
            s.go_replace(r);
        }
    });
    crate::effects::effect(move || {
        // Check left for another perspective comes back to them.
        if s.route.with(|r| r.persp == Persp::Check) {
            let on = results.get().then(|| s.project());
            s.left_results.set_value(on);
        }
    });
    let show = move |view: Option<&str>| {
        let mut r = s.route.get_untracked();
        r.view = view.map(str::to_string);
        s.go(r);
    };
    // The project whose known gaps, and whose findings of the strict check, are all drawn.
    let all_known = RwSignal::new(None::<String>);
    let all_strict = RwSignal::new(None::<String>);
    let broken = crate::effects::memo(move || s.broken().is_some());
    // Only the problems in an item (by id) or a file, as an agent pointed at them.
    let only = RwSignal::new(None::<(Option<String>, Option<String>, String)>);
    crate::effects::effect(move || {
        if let Some(Pick::Problems { item, file, label }) = s.pick.get() {
            s.pick.set(None);
            only.set(Some((item, file, label)));
        }
    });
    let coverage = crate::effects::resource(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = s.rev.get();
        let on = on_coverage.get();
        async move {
            if on {
                Some(api::read(&p, "coverage", json!({})).await)
            } else {
                None
            }
        }
    });
    // A memo, read where it is drawn: read here, every change of the project would draw all of
    // Check again, and the results would lose their selected row and their place.
    let can_write = crate::effects::memo(crate::edit::writable);
    let problems = move || !on_coverage.get() && !results.get();
    view! {
        <div class="pad check-view" class:with-results=move || results.get()>
            <div class="toolbar">
                <div class="seg" role="group" aria-label="Check">
                    <button class:active=problems aria-pressed=move || problems().to_string() on:click=move |_| show(None)>{icon(Icon::Warning)}"Problems"</button>
                    <button class:active=move || on_coverage.get() aria-pressed=move || on_coverage.get().to_string() on:click=move |_| show(Some(COVERAGE))>{icon(Icon::Table)}"Coverage"</button>
                    {part(move || has_events.get().then(|| view! {
                        <button class:active=move || results.get() aria-pressed=move || results.get().to_string() on:click=move |_| show(Some(RESULTS))
                            title="What the files of a test run leave open, and why: tyr events">{icon(Icon::Run)}"Results"</button>
                    }))}
                </div>
                {part(move || (!can_write.get()).then(crate::edit::read_only_badge))}
                {part(move || can_write.get().then(|| {
                    let busy = RwSignal::new(false);
                    view! {
                        <button aria-disabled=move || busy.get().to_string() aria-busy=move || busy.get().to_string()
                            on:click=move |_| { if busy.get_untracked() { return; } busy.set(true); crate::edit::write("assign_ids", json!({}), "Fixed what tyr can fix", move |_| { busy.try_set(false); }) }
                            title="Write the text tyr keeps (references, lists, queries, tables): tyr check --fix">
                            {part(move || if busy.get() { crate::icons::spinner().into_any() } else { icon(Icon::Tick).into_any() })}"Fix what tyr can"</button>
                    }
                }))}
            </div>
            // Not of the project left, while this one's check is read.
            {part(move || matches!(wait.get(), Wait::Done).then(|| s.beside.get().iter().map(|x| view! { <p class="alert alert-warning cut-off" role="status">{crate::shell::said(x)}</p> }).collect_view()))}
            {part(move || only.get().filter(|_| problems()).map(|(_, _, label)| view! {
                <div class="toolbar"><button class="chip-btn filter-chip" on:click=move |_| only.set(None)
                    title="Show every problem" aria-label=format!("Only the problems in {label}: show every problem")>
                    {format!("In {label}")}{icon(Icon::X)}</button></div>
            }))}
            {part(move || if results.get() {
                super::results::results()
            } else if on_coverage.get() {
                match coverage.get() {
                    Some(Some(Ok(v))) => coverage_view(v),
                    Some(Some(Err(e))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    _ => crate::shell::loading_block("Loading…"),
                }
            } else {
                if let Some(n) = crate::shell::check_note(&wait.get()) {
                    return view! { <p class="muted">{crate::shell::note_view(n)}</p> }.into_any();
                }
                let (mut d, mut only_strict) = (s.diags.get(), s.only_strict.get());
                let mut known = s.known_gaps.get();
                let at = only.get();
                if let Some((item, file, _)) = &at {
                    let there = |x: &crate::state::Diag| match (item, file) {
                        // By id, or by key for a project whose index is not at hand.
                        (Some(i), _) => x.item_name().as_deref() == Some(i.as_str()) || x.item.as_ref().is_some_and(|o| o["key"] == i.as_str()),
                        (None, Some(f)) => x.file == *f,
                        (None, None) => true,
                    };
                    d.retain(there);
                    only_strict.retain(there);
                    known.retain_mut(|g| g.retain(|m| match (item, file) {
                        (Some(i), _) => m["id"] == i.as_str() || m["key"] == i.as_str(),
                        (None, Some(f)) => m["project"].is_null() && m["file"] == f.as_str(),
                        (None, None) => true,
                    }));
                }
                let of_known = known_count(&known);
                let none = d.is_empty().then(|| {
                    let (i, what, hint) = match at {
                        Some((_, _, label)) => (Icon::Ok, "No problems there now", format!("The check finds nothing in {label}.")),
                        None if broken.get() => (Icon::Warning, "Not checked as it is now", "No problems were found before the model could not be read any more.".into()),
                        None => (Icon::Ok, "No problems", "The check finds nothing to fix.".into()),
                    };
                    // A known gap is still a gap: no ✓, and never without the number.
                    let (i, hint) = match (of_known, i) {
                        (1.., Icon::Ok) => (Icon::Trace, format!("{}.", known_gaps::counted(of_known))),
                        _ => (i, hint),
                    };
                    empty_state(i, what, hint)
                });
                // Said of a project without a problem, else what the group is.
                let about = match (none.is_some(), only_strict.len()) {
                    (_, 0) => None,
                    (true, n) => Some(format!("{}.", shown::no_problems_but(n))),
                    (false, _) => Some(shown::ABOUT.to_string()),
                };
                let mut groups: Vec<(&'static str, Vec<crate::state::Diag>)> = ["Errors", "Gaps", BROKEN_LINKS, "Warnings"]
                    .map(|label| (label, Vec::new())).into();
                for x in d {
                    let label = group(&x);
                    if let Some((_, of)) = groups.iter_mut().find(|(l, _)| *l == label) {
                        of.push(x);
                    }
                }
                let groups = groups.into_iter().map(|(label, list)| section(label, list.len(), list, None, None)).collect_view();
                // An old project given wording rules has thousands: drawn when asked for.
                let n = only_strict.len();
                if all_strict.get().as_deref() != Some(s.project().as_str()) {
                    only_strict.truncate(STRICT_DRAWN);
                }
                let more = (n > only_strict.len()).then(|| show_all(all_strict, n));
                // So has one that was given a coverage rule.
                if all_known.get().as_deref() != Some(s.project().as_str()) {
                    first(&mut known, STRICT_DRAWN);
                }
                let more_known = (of_known > known_count(&known)).then(|| show_all(all_known, of_known));
                let known = known_section(of_known, known, more_known);
                view! { {none}{groups}{known}{section(shown::HEADING, n, only_strict, about, more)} }.into_any()
            })}
        </div>
    }
    .into_any()
}

/// The button for all `n` of a group, which `all` then says of the project.
fn show_all(all: RwSignal<Option<String>>, n: usize) -> AnyView {
    view! {
        <button class="mini" on:click=move |_| {
            all.set(Some(store().project()));
            // This button goes: the keyboard stays in Check.
            crate::keyboard::after(&["#main"]);
        }>{format!("Show all {n}")}</button>
    }
    .into_any()
}

/// How many findings of the strict check, and known gaps, are drawn before the rest is asked
/// for: Check opens as fast with thousands.
const STRICT_DRAWN: usize = 200;

/// The problems `list`, of `n`, under their heading, with nothing where there are none. `about`: they
/// are what only the strict check finds, no problems, and it says so. `more`: the button for
/// those not in `list`, before the rows, each of which Tab stops at.
fn section(
    label: &'static str,
    n: usize,
    list: Vec<crate::state::Diag>,
    about: Option<String>,
    more: Option<AnyView>,
) -> AnyView {
    let s = store();
    let only_strict = about.is_some();
    (!list.is_empty()).then(|| view! {
        <section class:only-strict=only_strict>
            <h2>{label}<span class="count">{n}</span>{of_gaps(label, &list).map(|t| view! { <span class="of-gaps">{t}</span> })}</h2>
            {about.map(|t| view! { <p class="muted">{crate::shell::said(&t)}</p> })}
            {more}
            <ul class="diags">{list.into_iter().map(|x| {
                let item = x.item_name().and_then(|id| s.index.with_untracked(|i| i.find(&id).cloned()));
                let target = item.as_ref().map(|r| r.name()).or_else(|| x.of_another());
                let (file, line) = (x.file.clone(), x.line);
                let at = format!("{}:{}", x.file, x.line);
                // A link to review: Review at its item, the link's source.
                // By id while the item is not in the index yet (just created).
                let shown = target.clone().or_else(|| x.item.as_ref().and_then(|o| o["key"].as_str()).map(str::to_string));
                let review = target.clone().or_else(|| x.item_name()).filter(|_| to_review(&x.code)).map(|n| {
                    let title = format!("Open {} in Review (5)", shown.unwrap_or_else(|| n.clone()));
                    view! {
                        <button class="mini to-review" title=title on:click=move |ev| {
                            ev.stop_propagation();
                            s.go(review_at(&s.project(), n.clone()));
                        }>{icon(Icon::Review)}"Review"</button>
                    }
                });
                let severity = if only_strict { "" } else { x.severity.as_str() };
                let class = format!("diag {severity}{}", if review.is_some() { " reviews" } else { "" });
                // The row goes to its item, else to its file.
                view! {
                    <li class=class on:click=move |_| {
                        if !selecting() { return; }
                        match &target {
                            Some(n) => s.focus_row(n),
                            None => super::document::open_at_line(file.clone(), line),
                        }
                    }>
                        <span class="sev">{(!only_strict).then(|| icon(if x.severity == "error" { Icon::Error } else { Icon::Warning }))}</span>
                        <span class="msg">{target.clone().map(|n| item_chip(n, item.map(|r| r.title()).unwrap_or_default()))}{crate::shell::said(&x.message)}</span>
                        {review}
                        <span class="where" title=format!("{at} [{}]", x.code)><bdi>{at.clone()}</bdi><span class="code">{x.code.clone()}</span></span>
                    </li>
                }
            }).collect_view()}</ul>
        </section>
    }).into_any()
}

/// The heading a problem is listed under, as in the terminal UI: a missing link is a gap
/// whatever its severity, which its icon shows.
pub(super) fn group(d: &crate::state::Diag) -> &'static str {
    match d.severity.as_str() {
        _ if tyr_core::diagnostic::is_gap(&d.code) => "Gaps",
        "error" => "Errors",
        _ if d.code == Code::BrokenLink.as_str() => BROKEN_LINKS,
        _ => "Warnings",
    }
}

/// What the gaps are in the words of `tyr check` and of the first page, which count each as an
/// error or a warning: `1 error, 2 warnings`.
pub(super) fn of_gaps(label: &str, list: &[crate::state::Diag]) -> Option<String> {
    let errors = list.iter().filter(|d| d.severity == "error").count();
    let n = |n: usize, one: &str| {
        let s = if n == 1 { "" } else { "s" };
        (n > 0).then(|| format!("{n} {one}{s}"))
    };
    let said = [n(errors, "error"), n(list.len() - errors, "warning")];
    (label == "Gaps").then(|| said.into_iter().flatten().collect::<Vec<_>>().join(", "))
}

/// Whether a problem of this code is a link waiting for review, which its row offers to
/// review.
pub(super) fn to_review(code: &str) -> bool {
    matches!(code, "suspect-link" | "unreviewed-link")
}

/// The items of a coverage rule without the link that nobody accepted: the known ones stand
/// under their reason.
pub(super) fn not_known(rule: &Value) -> Vec<Value> {
    let of = |v: &Value| format!("{}:{}", v["project"], v["id"]);
    let known: std::collections::HashSet<String> =
        (rule["known_gaps"].as_array().into_iter().flatten())
            .flat_map(|g| g["items"].as_array().into_iter().flatten().map(of))
            .collect();
    (rule["uncovered"].as_array().into_iter().flatten())
        .filter(|m| !known.contains(&of(m)))
        .cloned()
        .collect()
}

/// The chip of an item with a known gap, which may be another project's.
fn known_chip(m: &Value) -> AnyView {
    let (name, title) = (name_of(m), m["title"].as_str().unwrap_or("").to_string());
    match other_place(m) {
        None => item_chip(name, title),
        Some(Some(to)) => crate::shell::route_chip(name, title, to),
        // Nowhere to go: named, not a link.
        Some(None) => view! { <span class="chip inert" title=title>{name}</span> }.into_any(),
    }
}

/// Where an item of another project is shown, if that is served; `None` for one of this.
fn other_place(m: &Value) -> Option<Option<crate::state::Route>> {
    let p = m["project"].as_str()?;
    let served = store().served_ids().iter().any(|s| s == p);
    Some(served.then(|| crate::shell::other_route(p, &name_of(m))))
}

/// The known gaps, by entry of the project's list with its reason, muted: no problems. `more`:
/// the button for those not in `list`, of `n`, as in [`section`].
fn known_section(n: usize, list: Vec<KnownGaps>, more: Option<AnyView>) -> AnyView {
    let s = store();
    (n > 0).then(|| view! {
        <section class="only-strict known-gaps">
            <h2>{shown::KNOWN_HEADING}<span class="count">{n}</span></h2>
            <p class="muted">{crate::shell::said(shown::KNOWN_ABOUT)}</p>
            {more}
            {list.into_iter().map(|g| view! {
                <h3>{g.said()}<span class="count">{g.count}</span></h3>
                <ul class="diags">{g.items.into_iter().map(|m| {
                    let at = format!("{}:{}", m["file"].as_str().unwrap_or(""), m["line"]);
                    let chip = known_chip(&m);
                    let title = m["title"].as_str().unwrap_or("").to_string();
                    view! {
                        <li class="diag" on:click=move |_| {
                            if !selecting() { return; }
                            match other_place(&m) {
                                None => s.focus_row(&name_of(&m)),
                                Some(Some(to)) => s.go(to),
                                Some(None) => {}
                            }
                        }>
                            <span class="sev"></span>
                            <span class="msg">{chip}{title}</span>
                            <span class="where" title=at.clone()><bdi>{at.clone()}</bdi></span>
                        </li>
                    }
                }).collect_view()}</ul>
            }).collect_view()}
        </section>
    }).into_any()
}

/// Keep the first `n` items of the entries.
pub(super) fn first(list: &mut Vec<KnownGaps>, mut n: usize) {
    for g in list.iter_mut() {
        g.items.truncate(n);
        n -= g.items.len();
    }
    list.retain(|g| !g.items.is_empty());
}

/// A rule's sentence, whose type names may break after each `_`.
fn breakable(sentence: &str) -> AnyView {
    let parts = sentence.split_inclusive('_');
    parts
        .map(|t| view! { {t.to_string()}<wbr/> })
        .collect_view()
        .into_any()
}

/// The numbers first: what follows them wraps, and never pushes them out of view.
fn coverage_view(v: Value) -> AnyView {
    let rules = v["rules"].as_array().cloned().unwrap_or_default();
    view! {
        <table class="coverage">
            <thead><tr><th>"Linked"</th><th>"Rule"</th><th>"Not linked"</th></tr></thead>
            <tbody>{rules.into_iter().map(|r| {
                // No percent: no items, or nothing of the rule could be checked.
                let pct = r["percent"].as_f64();
                let known = crate::model::known_count(&r);
                let missing = not_known(&r);
                let unchecked = crate::model::not_checked(&r);
                let unneeded = crate::model::not_needed(&r);
                let none = if unneeded.is_empty() { "none written yet" } else { "no item needs it" };
                view! {
                    <tr>
                        {match pct {
                            Some(pct) => view! {
                                <td class="num">
                                    {format!("{}/{}", r["covered"], r["total"])}
                                    {crate::model::bar(&r, pct)}
                                    {(known > 0).then(|| view! { <div class="muted">{known_gaps::counted(known)}</div> })}
                                </td>
                            }.into_any(),
                            None if unchecked.is_none() => view! { <td class="num muted">{none}</td> }.into_any(),
                            None => view! { <td class="num warn">"not checked"</td> }.into_any(),
                        }}
                        <td class="rule">{breakable(r["sentence"].as_str().unwrap_or(""))}</td>
                        <td>
                            <div class="known-chips">{missing.iter().map(|m| item_chip(whole_name(m), m["title"].as_str().unwrap_or("").to_string())).collect_view()}</div>
                            {unchecked.map(|t| view! { <span class="muted">{t}</span> })}
                            {crate::model::covered_from(&r).map(|t| view! { <div class="muted">{t}</div> })}
                            {crate::model::doubts(&r).into_iter().map(|t| view! { <div class="warn">{t}</div> }).collect_view()}
                            {crate::model::known_gaps(&r).into_iter().zip(r["known_gaps"].as_array().into_iter().flatten()).map(|(why, g)| view! {
                                <div class="mt-except">{why}</div>
                                <div class="known-chips">{g["items"].as_array().into_iter().flatten().map(known_chip).collect_view()}</div>
                            }).collect_view()}
                            {crate::model::summary::not_needed_view(unneeded)}
                        </td>
                    </tr>
                }
            }).collect_view()}</tbody>
        </table>
        {to_review_line(v["to_review"].as_u64().unwrap_or(0) as usize).map(|t| view! { <p class="warn">{crate::shell::said(&t)}</p> })}
        {Doubts::read(&v["doubts"]).lines().into_iter().map(|t| view! { <p class="warn">{crate::shell::said(&t)}</p> }).collect_view()}
    }
    .into_any()
}
