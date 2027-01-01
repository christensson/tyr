//! The project's first page: how far it is, in the lines of `tyr info` (the core's
//! `api/how_far.rs`), what it holds, and the projects that use it (`using`).

use std::time::Duration;

use tyr_core::api::how_far::{HowFar, Open, Page, Part, Row};

use super::results::{self, UNREADABLE, class_of};
use super::*;
use crate::effects::{memo, part};
use crate::shell::opens_elsewhere;
use crate::state::{COVERAGE, RESULTS, Route};

mod using;

/// Where what a number counts is shown.
fn opens(open: &Open, project: &str) -> Route {
    let (persp, q, view) = match open {
        Open::Search(q) => (Persp::Search, Some(q.clone()), None),
        Open::Problems => (Persp::Check, None, None),
        Open::Coverage => (Persp::Check, None, Some(COVERAGE)),
        Open::Results(c) => {
            let counted = c.as_ref().map(|c| c.line());
            (Persp::Check, counted, Some(RESULTS))
        }
        Open::Review => (Persp::Review, None, None),
    };
    Route {
        project: project.to_string(),
        persp,
        q,
        view: view.map(str::to_string),
        ..Route::default()
    }
}

/// A link of the app, with a real address: `text`, of the class `class`.
fn link(text: String, class: &'static str, to: Route) -> AnyView {
    let href = to.url();
    view! {
        <a class=class href=href on:click=move |ev| {
            if opens_elsewhere(&ev) { return; }
            ev.prevent_default();
            store().go(to.clone());
        }>{text}</a>
    }
    .into_any()
}

/// The parts of `row` with `between` after each but the last, broken only between two of them.
fn parts(row: &Row, project: &str, between: &'static str) -> Vec<AnyView> {
    let last = row.parts.len().saturating_sub(1);
    let one = |(k, p): (usize, &Part)| {
        let said = match &p.open {
            Some(open) => link(p.text.clone(), class_of(p.tone), opens(open, project)),
            None => {
                let text = p.text.clone();
                view! { <span class=class_of(p.tone)>{text}</span> }.into_any()
            }
        };
        let after = if k < last { between } else { "" };
        view! { <span class="part">{said}{after}</span>" " }
    };
    row.parts.iter().enumerate().map(one).collect_view()
}

fn lines_view(lines: &HowFar, project: &str) -> AnyView {
    let line = |l: &tyr_core::api::how_far::Line| {
        let rows = (l.rows.iter())
            .map(|r| view! { <dd>{parts(r, project, ",")}</dd> })
            .collect_view();
        view! { <dt>{l.kind.name()}</dt>{rows} }
    };
    let lines = lines.lines.iter().map(line).collect_view();
    view! { <dl class="how-far" aria-label="How far the project is">{lines}</dl> }.into_any()
}

/// The question asked with the page it was answered with, or why there is none.
type Answer = Result<(Value, Page), String>;

pub(super) fn overview() -> AnyView {
    let s = store();
    // As for the results of a run, which are one of the lines: an answer about another project or
    // other files is not shown, and one to an earlier question has its doubt.
    let now = memo(|| results::asked_now(None));
    let read = crate::effects::resource_for(
        move || now.with(|n| json!(results::about(n)).to_string()),
        move || {
            let asked = now.get();
            let p = asked[0].as_str().unwrap_or_default().to_string();
            async move {
                let r = api::read(&p, "how_far", results::files_asked()).await;
                r.map(|page| json!([asked, page]))
            }
        },
    );
    let answer = memo(move || -> Option<Answer> {
        let a = read.get()?.map_err(|e| e.message).and_then(|v| {
            let page = Page::read(&v[1]).ok_or_else(|| UNREADABLE.to_string())?;
            Ok((v[0].clone(), page))
        });
        match &a {
            Ok((asked, _)) if now.with(|n| results::about(n) != results::about(asked)) => None,
            _ => Some(a),
        }
    });
    let tick = RwSignal::new(0u32);
    let aged = move || {
        tick.try_update(|t| *t = t.wrapping_add(1));
    };
    if let Ok(h) = set_interval_with_handle(aged, Duration::from_secs(30)) {
        on_cleanup(move || h.clear());
    }
    let project = memo(move || s.route.with(|r| r.project.clone()));
    let lines = memo(move || {
        tick.track();
        answer.with(|a| {
            let (asked, page) = a.as_ref()?.as_ref().ok()?;
            let told = s.results_told.with(|t| t.1.clone());
            let doubt =
                now.with(|n| results::doubt(asked, n, told.as_deref(), None, s.live.get()).0);
            let secs = (js_sys::Date::now() / 1000.0) as u64;
            // Before the first answer about a run there is nothing to doubt but that one comes.
            let doubt = doubt.filter(|_| page.at > 0 || !s.live.get());
            Some(page.lines.clone().later(page.at, secs, doubt.as_deref()))
        })
    });
    let info = memo(move || answer.with(|a| Some(a.as_ref()?.as_ref().ok()?.1.info.clone())));
    // The projects are asked for once this page has its own numbers.
    let ready = memo(move || answer.with(|a| matches!(a, Some(Ok(_)))));
    let failed = memo(move || answer.with(|a| a.as_ref()?.as_ref().err().cloned()));
    view! {
        <div class="pad overview">
            <h1>{part(move || s.served().map(|p| p.name).unwrap_or_default())}</h1>
            {part(move || answer.with(Option::is_none).then(|| crate::shell::loading_block("Counting…")))}
            {part(move || failed.get().map(|e| view! { <p class="error-text">{crate::shell::said(&e)}</p> }))}
            // Changed in place: the link that has the keyboard keeps it.
            {part(move || lines.get().map(|l| lines_view(&l, &project.get())))}
            <div class="starts">{crate::itemize::start()}{crate::report::button()}</div>
            <p class="muted lead">"Choose an item in the tree, go to one with Ctrl K, or find several in Search (3). Changes by agents (MCP), on disk or here show up live, and the items changed since you looked are marked."</p>
            {part(move || info.get().map(holds))}
            {using::using(ready.into())}
        </div>
    }
    .into_any()
}

/// What the project holds: its items, links and documents in numbers.
fn holds(v: Value) -> AnyView {
    let s = store();
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    let types: Vec<(String, u64)> = v["items_by_type"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();
    let totals = [
        (n("items"), "items"),
        (n("links"), "links"),
        (
            v["documents"]["with_items"].as_u64().unwrap_or(0),
            "documents with items",
        ),
    ];
    view! {
        <h3>"Project"</h3>
        <div class="stats">
            {totals.into_iter().map(|(n, what)| view! {
                <div class="stat"><div class="n">{n}</div><div class="muted">{what}</div></div>
            }).collect_view()}
        </div>
        <h3>"Items by type"</h3>
        // A type's tile filters the tree to it.
        <div class="stats">
            {types.into_iter().map(|(t, n)| {
                let q = format!("type == \"{t}\"");
                let tip = format!("Show only {t} in the tree");
                view! {
                    <button class="stat" title=tip on:click=move |_| s.filter.set(q.clone())>
                        <span class="n">{n}</span><span class="muted mono">{t}</span>
                    </button>
                }
            }).collect_view()}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests;
