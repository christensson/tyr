use super::*;

pub(super) fn check() -> AnyView {
    let s = store();
    // Not the route: a row chosen does not draw the list again.
    let wait = crate::effects::memo(move || s.check_wait());
    let tab = RwSignal::new(false);
    let broken = crate::effects::memo(move || s.broken().is_some());
    // Only the problems in an item (by id) or a file, as an agent pointed at them.
    let only = RwSignal::new(None::<(Option<String>, Option<String>, String)>);
    crate::effects::effect(move || {
        if let Some(Pick::Problems { item, file, label }) = s.pick.get() {
            s.pick.set(None);
            tab.set(false);
            only.set(Some((item, file, label)));
        }
    });
    let coverage = crate::effects::resource(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = s.rev.get();
        let on = tab.get();
        async move {
            if on {
                Some(api::read(&p, "coverage", json!({})).await)
            } else {
                None
            }
        }
    });
    view! {
        <div class="pad check-view">
            <div class="toolbar">
                <div class="seg" role="group" aria-label="Check">
                    <button class:active=move || !tab.get() aria-pressed=move || (!tab.get()).to_string() on:click=move |_| tab.set(false)>{icon(Icon::Warning)}"Problems"</button>
                    <button class:active=move || tab.get() aria-pressed=move || tab.get().to_string() on:click=move |_| tab.set(true)>{icon(Icon::Table)}"Coverage"</button>
                </div>
                {move || (!crate::edit::writable()).then(crate::edit::read_only_badge)}
                {crate::edit::writable().then(|| {
                    let busy = RwSignal::new(false);
                    view! {
                        <button aria-disabled=move || busy.get().to_string() aria-busy=move || busy.get().to_string()
                            on:click=move |_| { if busy.get_untracked() { return; } busy.set(true); crate::edit::write("assign_ids", json!({}), "Fixed what tyr can fix", move |_| { busy.try_set(false); }) }
                            title="Write the text tyr keeps (references, lists, queries, tables): tyr check --fix">
                            {move || if busy.get() { crate::icons::spinner().into_any() } else { icon(Icon::Tick).into_any() }}"Fix what tyr can"</button>
                    }
                })}
            </div>
            {move || only.get().filter(|_| !tab.get()).map(|(_, _, label)| view! {
                <div class="toolbar"><button class="chip-btn filter-chip" on:click=move |_| only.set(None)
                    title="Show every problem" aria-label=format!("Only the problems in {label}: show every problem")>
                    {format!("In {label}")}{icon(Icon::X)}</button></div>
            })}
            {move || if tab.get() {
                match coverage.get() {
                    Some(Some(Ok(v))) => coverage_view(v),
                    Some(Some(Err(e))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                    _ => crate::shell::loading_block("Loading…"),
                }
            } else {
                if let Some(n) = crate::shell::check_note(&wait.get()) {
                    return view! { <p class="muted">{crate::shell::note_view(n)}</p> }.into_any();
                }
                let mut d = s.diags.get();
                if let Some((item, file, label)) = only.get() {
                    d.retain(|x| match (&item, &file) {
                        // By id, or by key for a project whose index is not at hand.
                        (Some(i), _) => x.item_name().as_deref() == Some(i.as_str()) || x.item.as_ref().is_some_and(|o| o["key"] == i.as_str()),
                        (None, Some(f)) => x.file == *f,
                        (None, None) => true,
                    });
                    if d.is_empty() {
                        return empty_state(Icon::Ok, "No problems there now", format!("The check finds nothing in {label}.")).into_any();
                    }
                }
                if d.is_empty() && broken.get() {
                    return empty_state(Icon::Warning, "Not checked as it is now", "No problems were found before the model could not be read any more.").into_any();
                }
                if d.is_empty() {
                    return empty_state(Icon::Ok, "No problems", "The check finds nothing to fix.").into_any();
                }
                ["Errors", "Gaps", "Warnings"].into_iter().map(|label| {
                    let list: Vec<_> = d.iter().filter(|x| group(x) == label).cloned().collect();
                    (!list.is_empty()).then(|| view! {
                        <section>
                            <h2>{label}<span class="count">{list.len()}</span></h2>
                            <ul class="diags">{list.into_iter().map(|x| {
                                let item = x.item_name().and_then(|id| s.index.with_untracked(|i| i.find(&id).cloned()));
                                let target = item.as_ref().map(|r| r.name());
                                let file = x.file.clone();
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
                                let class = format!("diag {}{}", x.severity, if review.is_some() { " reviews" } else { "" });
                                // The row goes to its item, else to its file.
                                view! {
                                    <li class=class on:click=move |_| {
                                        if !selecting() { return; }
                                        match &target {
                                            Some(n) => s.focus_row(n),
                                            None => { let mut r = s.route.get_untracked(); r.persp = Persp::Document; r.file = Some(file.clone()); r.item = None; s.go(r); }
                                        }
                                    }>
                                        <span class="sev">{icon(if x.severity == "error" { Icon::Error } else { Icon::Warning })}</span>
                                        <span class="msg">{item.map(|r| item_chip(r.name(), r.title()))}{crate::shell::said(&x.message)}</span>
                                        {review}
                                        <span class="where" title=format!("{at} [{}]", x.code)><bdi>{at.clone()}</bdi><span class="code">{x.code.clone()}</span></span>
                                    </li>
                                }
                            }).collect_view()}</ul>
                        </section>
                    })
                }).collect_view().into_any()
            }}
        </div>
    }
    .into_any()
}

/// The heading a problem is listed under, as in the terminal UI: a missing link is a gap
/// whatever its severity, which its icon shows.
pub(super) fn group(d: &crate::state::Diag) -> &'static str {
    match d.severity.as_str() {
        _ if tyr_core::diagnostic::is_gap(&d.code) => "Gaps",
        "error" => "Errors",
        _ => "Warnings",
    }
}

/// Whether a problem of this code is a link waiting for review, which its row offers to
/// review.
pub(super) fn to_review(code: &str) -> bool {
    matches!(code, "suspect-link" | "unreviewed-link")
}

fn coverage_view(v: Value) -> AnyView {
    let rules = v["rules"].as_array().cloned().unwrap_or_default();
    view! {
        <table class="coverage">
            <thead><tr><th>"Rule"</th><th>"Covered"</th><th></th><th>"Not covered"</th></tr></thead>
            <tbody>{rules.into_iter().map(|r| {
                // No percent: no items, or nothing of the rule could be checked.
                let pct = r["percent"].as_f64();
                let missing = r["uncovered"].as_array().cloned().unwrap_or_default();
                let unchecked = crate::model::not_checked(&r);
                let unneeded = crate::model::not_needed(&r);
                let none = if unneeded.is_empty() { "none written yet" } else { "no item needs it" };
                view! {
                    <tr>
                        <td>{r["rule"].as_str().unwrap_or("").to_string()}</td>
                        {match pct {
                            Some(pct) => view! {
                                <td class="num">{format!("{}/{}", r["covered"], r["total"])}</td>
                                <td><div class="bar" title=format!("{pct:.0} %")><div class="fill" class:full={pct >= 100.0} style=format!("width:{pct}%")></div></div></td>
                            }.into_any(),
                            None if unchecked.is_none() => view! { <td class="num muted">{none}</td><td></td> }.into_any(),
                            None => view! { <td class="num warn">"not checked"</td><td></td> }.into_any(),
                        }}
                        <td>
                            {missing.iter().map(|m| item_chip(name_of(m), m["title"].as_str().unwrap_or("").to_string())).collect_view()}
                            {unchecked.map(|t| view! { <span class="muted">{t}</span> })}
                            {crate::model::covered_from(&r).map(|t| view! { <div class="muted">{t}</div> })}
                            {crate::model::may_be_in(&r).map(|t| view! { <div class="warn">{t}</div> })}
                            {crate::model::summary::not_needed_view(unneeded)}
                        </td>
                    </tr>
                }
            }).collect_view()}</tbody>
        </table>
    }
    .into_any()
}
