//! The Model perspective's Summary: a contents row, the traceability matrix, the coverage
//! rules in words with their counts, then the item and link types. One function per
//! section; links are `href`s, followed by one delegated click on the Summary.

use crate::prelude::*;
use serde_json::Value;
use tyr_core::model::describe::events::EventWords;
use tyr_core::model::split_qualified;
use tyr_core::model::trace::{Part, Schema};
use wasm_bindgen::JsCast;

use tyr_core::api::wire::ModelEntry;

use super::{rows, rows::or_list};
use crate::api::ApiError;
use crate::state::{Persp, store};

type Read = crate::effects::Answer<Result<Value, ApiError>>;
/// `info`, read only while the Summary is shown.
type Counts = crate::effects::Answer<Option<Result<Value, ApiError>>>;

/// The Summary of the model `structured` reads, with the coverage counts `info` reads.
/// `to_entry` opens the Source, at an entry of it, `to_line` at a line of `raw`, the file.
pub(super) fn summary(
    structured: Read,
    info: Counts,
    raw: Read,
    to_entry: Callback<Option<ModelEntry>>,
    to_line: Callback<usize>,
) -> AnyView {
    view! {
        <div class="mt-summary" on:click=move |ev| follow(ev, to_entry)>
            {part(move || match structured.get() {
                None => crate::shell::loading_block("Loading…"),
                Some(Err(e)) => broken(e, raw, to_line),
                Some(Ok(m)) => sections(m, info),
            })}
        </div>
    }
    .into_any()
}

/// A model that does not load: why, and the way to the Source to repair it, at the lines the
/// error is about.
fn broken(e: ApiError, raw: Read, to_line: Callback<usize>) -> AnyView {
    let s = store();
    let mut to = s.route.get_untracked();
    to.view = Some("source".into());
    // A project it needs is missing: there is nothing to repair in it.
    let open = match e.kind == "unavailable" {
        true => "Open the source",
        false => "Open the source to repair it",
    };
    view! {
        {part(move || {
            let text = raw.with(|r| match r {
                Some(Ok(v)) => v["text"].as_str().map(str::to_string),
                _ => None,
            });
            super::place::error(e.message.clone(), text, to_line)
        })}
        <p><a href=to.url() data-view="source">{open}</a></p>
    }
    .into_any()
}

fn sections(m: Value, info: Counts) -> AnyView {
    let id = m["id"].as_str().unwrap_or("(no id)").to_string();
    let vcs = m["vcs"].as_str().unwrap_or("none").to_string();
    let mut about = format!(
        "{} · {id} · version control: {vcs}",
        m["name"].as_str().unwrap_or("")
    );
    // How names and values read, where the model sets it (ADR 0037).
    if m.get("display").is_some() {
        let d = tyr_core::display::ModelDisplay::from_model_json(&m).display;
        about.push_str(&format!(
            " · names {}, values {}",
            d.names.name(),
            d.values.name()
        ));
        if !d.words.is_empty() {
            about.push_str(&format!(", words {}", d.words.join(", ")));
        }
    }
    let toc = rows::contents(&m);
    view! {
        <p class="muted">{about}</p>
        <nav class="mt-toc" aria-label="Model contents">
            {toc.into_iter().map(|(at, label, mono)| view! {
                <a href=format!("#{at}") class:mono=mono>{label}</a>
            }).collect_view()}
        </nav>
        {trace(&m, info)}
        {coverage(&m, info)}
        {types(&m, info)}
    }
    .into_any()
}

/// An item type's name: a link to its row, or another project's type with the project
/// muted.
fn type_name(t: &str) -> AnyView {
    match split_qualified(t) {
        Some((p, n)) => view! {
            <span class="mt-type ext" title=format!("{t}: an item type of the external project {p}")>
                <span class="mt-ext">{format!("{p}:")}</span>{n.to_string()}
            </span>
        }
        .into_any(),
        None => view! { <a class="mt-type" href=format!("#type-{t}")>{t.to_string()}</a> }.into_any(),
    }
}

fn types_or_any(ts: &[String]) -> String {
    if ts.is_empty() {
        "any type".into()
    } else {
        or_list(ts)
    }
}

/// Where the choice of Diagram or Matrix is kept.
const TRACE_KEY: &str = "tyr-model-trace";

/// The diagram at first from 760 px, else the matrix; then as chosen.
fn diagram_first() -> bool {
    match crate::state::saved(TRACE_KEY).as_deref() {
        Some("diagram") => true,
        Some("matrix") => false,
        _ => web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w >= f64::from(crate::panes::STACKED)),
    }
}

/// The trace matrix of model `m`: rows link to columns.
fn matrix(m: &Value) -> AnyView {
    let s: Schema = rows::schema(m);
    let rules = rows::rules(m);
    let (sources, targets) = (s.sources(), s.targets());
    let head: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
    let body: Vec<(String, Vec<Vec<rows::CellLink>>)> = sources
        .iter()
        .map(|f| {
            (
                f.to_string(),
                targets
                    .iter()
                    .map(|t| rows::cell(&rules, &s, f, t))
                    .collect(),
            )
        })
        .collect();
    view! {
        <div class="mt-scroll">
            <table class="mt-matrix">
                <thead><tr>
                    <th scope="col" class="mt-corner"><span class="muted">"from ↓ to →"</span></th>
                    {head.iter().map(|t| view! { <th scope="col">{type_name(t)}</th> }).collect_view()}
                </tr></thead>
                <tbody>
                    {body.into_iter().map(|(f, cells)| view! {
                        <tr>
                            <th scope="row">{type_name(&f)}</th>
                            {cells.into_iter().map(|links| if links.is_empty() {
                                view! { <td class="off" aria-label="no link"></td> }.into_any()
                            } else {
                                view! { <td>{links.into_iter().map(cell_link).collect_view()}</td> }.into_any()
                            }).collect_view()}
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
    .into_any()
}

fn trace(m: &Value, info: Counts) -> AnyView {
    let s: Schema = rows::schema(m);
    let traced = !s.sources().is_empty();
    let open = rows::open_rules(m);
    let untraced: Vec<String> = s.untraced().into_iter().map(str::to_string).collect();
    let events = EventWords::from_model_json(m);
    let judged = super::cards::judged(&events);
    let diagram = RwSignal::new(diagram_first());
    let choose = move |d: bool| {
        diagram.set(d);
        crate::state::save(TRACE_KEY, if d { "diagram" } else { "matrix" });
    };
    let m = m.clone();
    let shown = move || {
        let judged = (!judged.is_empty())
            .then(|| view! { <div class="mt-types" inner_html=judged.clone()></div> }.into_any());
        if !traced {
            return judged;
        }
        Some(if diagram.get() {
            let counts = info.get().flatten().and_then(Result::ok);
            let count =
                |t: &str| (counts.as_ref()).map(|v| v["items_by_type"][t].as_u64().unwrap_or(0));
            let svg = super::diagram::svg(&rows::schema(&m), &count, &events);
            view! {
                <div class="mt-scroll mt-diagram" inner_html=svg
                    on:pointerover=|e| super::diagram::light(e.into())
                    on:pointerleave=|e| super::diagram::light(e.into())
                    on:pointerdown=|e| super::diagram::light(e.into())
                    on:focusin=|e| super::diagram::light(e.into())
                    on:focusout=|e| super::diagram::light(e.into())></div>
                <p class="mt-legend muted">
                    <span class="mt-key req"></span>"required "
                    <span class="mt-key warn"></span>"wanted "
                    <span class="mt-key plain"></span>"no coverage rule "
                    <span class="mt-key rev"></span>"reviewed"
                    {(!events.is_empty()).then(|| view! {
                        <span class="mt-key judge"></span>"what an event type is about: the rule, not a result"
                    })}
                </p>
                <p class="muted mt-note">"Each box leads to its card. The "
                    <button class="link" on:click=move |_| choose(false)>"Matrix"</button>
                    " gives the same as a table."</p>
            }
            .into_any()
        } else {
            view! { {matrix(&m)}{judged} }.into_any()
        })
    };
    view! {
        <section id="trace">
            <div class="mt-trace-head">
                <h3>"Traceability"</h3>
                {traced.then(|| view! {
                    <div class="seg" role="group" aria-label="Trace shown as">
                        <button class:active=move || diagram.get() aria-pressed=move || diagram.get().to_string() on:click=move |_| choose(true)
                            title="The item types in layers, upstream at the top, with their links">"Diagram"</button>
                        <button class:active=move || !diagram.get() aria-pressed=move || (!diagram.get()).to_string() on:click=move |_| choose(false)
                            title="The same as a table: rows link to columns">"Matrix"</button>
                    </div>
                })}
            </div>
            {if traced {
                view! { <p class="muted mt-lead">"Which item types may link to which, the most upstream first."</p> }.into_any()
            } else {
                view! { <p class="muted">"No link rule names the types at both its ends: there is no trace to show."</p> }.into_any()
            }}
            {part(shown)}
            {open.into_iter().map(|(name, from, to, down)| view! {
                <p class="muted mt-note"><code>{name}</code>{format!(
                    " links {} to {} ({}).",
                    types_or_any(&from),
                    types_or_any(&to),
                    if down { "downstream" } else { "upstream" }
                )}</p>
            }).collect_view()}
            {(!untraced.is_empty()).then(|| view! {
                <p class="muted mt-note">"Not traced: "{untraced.join(", ")}" (no link rule names them at both its ends)."</p>
            })}
        </section>
    }
    .into_any()
}

fn cell_link(l: rows::CellLink) -> AnyView {
    view! {
        <div class="mt-cell" title=l.tip>
            <code>{l.name}</code>
            {l.need.map(|n| view! { <span class=if n == "required" { "mt-pill req" } else { "mt-pill warn" }>{n}</span> })}
            {l.review.then(|| view! { <span class="mt-pill rev">"reviewed"</span> })}
        </div>
    }
    .into_any()
}

fn coverage(m: &Value, info: Counts) -> AnyView {
    let (reviewed, quiet) = rows::reviewed(m);
    let off: Vec<(String, Vec<String>)> = (rows::exceptions_only(m).into_iter())
        .map(|(rule, x)| {
            let lines = x.iter().enumerate().map(|(k, x)| x.line(k)).collect();
            (rule, lines)
        })
        .collect();
    view! {
        <section id="coverage">
            <h3>"Coverage and review"</h3>
            {part(move || match info.get() {
                None | Some(None) => crate::shell::loading_block("Counting…"),
                Some(Some(Err(e))) => view! { <p class="error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                Some(Some(Ok(v))) => rules(v["coverage"].as_array().cloned().unwrap_or_default()),
            })}
            {off.into_iter().map(|(rule, lines)| view! {
                <div class="mt-note">
                    <p class="muted">{rule}": not required (off); "<code>"tyr events"</code>" reads its exceptions."</p>
                    {not_needed_view(lines)}
                </div>
            }).collect_view()}
            {(!reviewed.is_empty()).then(|| view! {
                <p class="mt-review">
                    <span class="mt-pill rev">"reviewed"</span>
                    {reviewed.join(", ")}
                    ": each link records its target as reviewed; a later change to the target makes it suspect until "
                    <code>"tyr review"</code>" confirms it."
                    {(!quiet.is_empty()).then(|| format!(" Changes to {} do not count.", quiet.join(", ")))}
                </p>
            })}
        </section>
    }
    .into_any()
}

/// What a rule's exceptions excuse, a line each, muted.
pub fn not_needed_view(lines: Vec<String>) -> AnyView {
    if lines.is_empty() {
        return ().into_any();
    }
    view! {
        <div class="mt-except">{lines.into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}</div>
    }
    .into_any()
}

/// The coverage rules, one line each: the sentence, required or wanted, the count.
fn rules(list: Vec<Value>) -> AnyView {
    if list.is_empty() {
        return view! {
            <p class="muted">"No coverage rules: "<code>"tyr check"</code>" reports no missing links."</p>
        }
        .into_any();
    }
    let here = store().route.get_untracked();
    view! {
        <ul class="mt-oblig">
            {list.into_iter().map(|row| {
                let o = rows::obligation(&row);
                let (covered, total) = (row["covered"].as_u64().unwrap_or(0), row["total"].as_u64().unwrap_or(0));
                // No percent: no items, or nothing of the rule could be checked.
                let pct = row["percent"].as_f64();
                let missing = total - covered.min(total);
                let q = row["uncovered_query"].as_str().map(str::to_string);
                let to = q.or_else(|| o.uncovered_query()).map(|q| {
                    let mut r = here.clone();
                    r.persp = Persp::Search;
                    r.file = None;
                    r.view = None;
                    r.q = Some(q.clone());
                    (r.url(), q)
                });
                let known = tyr_core::api::known_gaps::of_missing(missing as usize, super::known_count(&row));
                let unchecked = super::not_checked(&row);
                let unneeded = super::not_needed(&row);
                let none = if unneeded.is_empty() { "none written yet" } else { "no item needs it" };
                let required = o.severity_word() == "required";
                view! {
                    <li>
                        <div class="mt-sent">{o.parts().into_iter().map(|p| match p {
                            Part::Text(t) => t.into_any(),
                            Part::Type(t) => type_name(&t),
                            Part::Link(l) => view! { <code>{l}</code> }.into_any(),
                        }).collect_view()}"."</div>
                        <div class="mt-stat">
                            <span class=if required { "mt-pill req" } else { "mt-pill warn" }
                                title=if required { "tyr check reports a missing link as an error" } else { "tyr check warns about a missing link" }>{o.severity_word()}</span>
                            {match pct {
                                None if unchecked.is_none() => view! { <span class="muted">{none}</span> }.into_any(),
                                // Nothing checked: said once, with why.
                                None => view! { <span class="mt-num warn">{unchecked.clone().unwrap_or_default()}</span> }.into_any(),
                                Some(pct) => view! {
                                    <span class="mt-num">{format!("{covered}/{total}")}</span>
                                    {crate::model::bar(&row, pct)}
                                }.into_any(),
                            }}
                            {(missing > 0).then(|| match to {
                                Some((href, q)) => view! { <a href=href data-q=q.clone() title=q>{format!("{missing} not linked")}</a> }.into_any(),
                                None => view! { <span>{format!("{missing} not linked")}</span> }.into_any(),
                            })}
                            {(!known.is_empty()).then(|| view! { <span class="muted">{known.trim_start_matches(", ").to_string()}</span> })}
                            {unchecked.filter(|_| pct.is_some()).map(|t| view! { <span class="muted">{t}</span> })}
                        </div>
                        {super::covered_from(&row).map(|t| view! { <div class="mt-except">{t}</div> })}
                        {super::doubts(&row).into_iter().map(|t| view! { <div class="mt-except warn">{t}</div> }).collect_view()}
                        {not_needed_view(super::known_gaps(&row))}
                        {not_needed_view(unneeded)}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// The item type cards and the tables after them, as HTML text (`cards.rs`), with
/// `info`'s counts once read.
fn types(m: &Value, info: Counts) -> AnyView {
    let m = m.clone();
    let html = move || {
        let counts = info.get().flatten().and_then(Result::ok);
        let here = store().route.get_untracked();
        let search = |q: &str| {
            let mut r = here.clone();
            r.persp = Persp::Search;
            r.file = None;
            r.view = None;
            r.q = Some(q.to_string());
            r.url()
        };
        let mut source = here.clone();
        source.view = Some("source".to_string());
        super::cards::html(&m, counts.as_ref(), &search, &source.url())
    };
    view! { <div class="mt-types" inner_html=html></div> }.into_any()
}

/// A click in the Summary: an anchor of its own (`#…`) scrolls the pane to it below the
/// contents row, a rule's "not linked" opens Search with its query, and "Open the source"
/// or an entry's "Source" the Source there; with Ctrl, Shift or Meta the browser opens the link.
fn follow(ev: web_sys::MouseEvent, to_entry: Callback<Option<ModelEntry>>) {
    if crate::shell::opens_elsewhere(&ev) {
        return;
    }
    let Some(a) = (ev.target())
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|e| e.closest("a").ok().flatten())
    else {
        return;
    };
    let href = a.get_attribute("href").unwrap_or_default();
    if let Some(id) = href.strip_prefix('#') {
        ev.prevent_default();
        scroll_to(id);
    } else if let Some(q) = a.get_attribute("data-q") {
        ev.prevent_default();
        let s = store();
        let mut r = s.route.get_untracked();
        r.persp = Persp::Search;
        r.file = None;
        r.view = None;
        r.q = Some(q);
        s.go(r);
    } else if a.has_attribute("data-view") {
        ev.prevent_default();
        let of = |a_: &str| a.get_attribute(a_);
        to_entry.run(of("data-section").map(|section| ModelEntry {
            section,
            name: of("data-name").unwrap_or_default(),
            nth: of("data-nth").and_then(|n| n.parse().ok()).unwrap_or(0),
        }));
    }
}

/// Scroll the pane to the Summary's element `id`, its top below the contents row where
/// that row stays at the top (wide windows).
fn scroll_to(id: &str) {
    let Some(d) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(el) = d
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let below = (d.query_selector(".mt-toc").ok().flatten())
        .filter(|t| {
            web_sys::window()
                .and_then(|w| w.get_computed_style(t).ok().flatten())
                .and_then(|c| c.get_property_value("position").ok())
                .is_some_and(|p| p == "sticky")
        })
        .map_or(0.0, |t| t.get_bounding_client_rect().height());
    let _ = el
        .style()
        .set_property("scroll-margin-top", &format!("{}px", below + 8.0));
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    el.scroll_into_view_with_scroll_into_view_options(&o);
}
