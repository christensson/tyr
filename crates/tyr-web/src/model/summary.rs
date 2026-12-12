//! The Model perspective's Summary: a contents row, the traceability matrix, the coverage
//! rules in words with their counts, then the item and link types. One function per
//! section; links are `href`s, followed by one delegated click on the Summary.

use leptos::prelude::*;
use serde_json::Value;
use tyr_core::model::split_qualified;
use tyr_core::model::trace::{Part, Schema};
use wasm_bindgen::JsCast;

use super::{autolink_rows, rows, rows::or_list};
use crate::api::ApiError;
use crate::state::{Persp, store};

type Read = LocalResource<Result<Value, ApiError>>;
/// `info`, read only while the Summary is shown.
type Counts = LocalResource<Option<Result<Value, ApiError>>>;

/// The Summary of the model `structured` reads, with the coverage counts `info` reads.
pub(super) fn summary(structured: Read, info: Counts) -> AnyView {
    view! {
        <div class="mt-summary" on:click=follow>
            {move || match structured.get() {
                None => crate::shell::loading_block("Loading…"),
                Some(Err(e)) => broken(e.message),
                Some(Ok(m)) => sections(m, info),
            }}
        </div>
    }
    .into_any()
}

/// A model that does not load: why, and the way to the Source to repair it.
fn broken(message: String) -> AnyView {
    let s = store();
    let mut to = s.route.get_untracked();
    to.view = Some("source".into());
    view! {
        <pre class="verdict error-text">{message}</pre>
        <p><a href=to.url() data-view="source">"Open the source to repair it"</a></p>
    }
    .into_any()
}

fn sections(m: Value, info: Counts) -> AnyView {
    let id = m["id"].as_str().unwrap_or("(no id)").to_string();
    let vcs = m["vcs"].as_str().unwrap_or("none").to_string();
    let about = format!(
        "{} · {id} · version control: {vcs}",
        m["name"].as_str().unwrap_or("")
    );
    let toc = rows::contents(&m);
    view! {
        <p class="muted">{about}</p>
        <nav class="mt-toc" aria-label="Model contents">
            {toc.into_iter().map(|(at, label, mono)| view! {
                <a href=format!("#{at}") class:mono=mono>{label}</a>
            }).collect_view()}
        </nav>
        {trace(&m)}
        {coverage(&m, info)}
        {types(&m)}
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

fn trace(m: &Value) -> AnyView {
    let s: Schema = rows::schema(m);
    let (sources, targets) = (s.sources(), s.targets());
    let open = rows::open_rules(m);
    let untraced: Vec<String> = s.untraced().into_iter().map(str::to_string).collect();
    let table = (!sources.is_empty()).then(|| {
        let head: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
        let body: Vec<(String, Vec<Vec<rows::CellLink>>)> = sources
            .iter()
            .map(|f| (f.to_string(), targets.iter().map(|t| rows::cell(&s, f, t)).collect()))
            .collect();
        view! {
            <div class="mt-scroll">
                <table class="mt-matrix">
                    <thead><tr>
                        <th scope="col" class="corner"><span class="muted">"from ↓ to →"</span></th>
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
    });
    view! {
        <section id="trace">
            <h3>"Traceability"</h3>
            {if table.is_some() {
                view! { <p class="muted mt-lead">"Which item types may link to which: rows link to columns, the most upstream first."</p> }.into_any()
            } else {
                view! { <p class="muted">"No link rule names the types at both its ends: there is no trace to show."</p> }.into_any()
            }}
            {table}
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
    view! {
        <section id="coverage">
            <h3>"Coverage and review"</h3>
            {move || match info.get() {
                None | Some(None) => crate::shell::loading_block("Counting…"),
                Some(Some(Err(e))) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                Some(Some(Ok(v))) => rules(v["coverage"].as_array().cloned().unwrap_or_default()),
            }}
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
                // No percent: nothing of the rule could be checked.
                let pct = row["percent"].as_f64();
                let missing = total - covered.min(total);
                let to = o.uncovered_query().map(|q| {
                    let mut r = here.clone();
                    r.persp = Persp::Search;
                    r.file = None;
                    r.view = None;
                    r.q = Some(q.clone());
                    (r.url(), q)
                });
                let unchecked = super::not_checked(&row);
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
                                None => view! { <span class="mt-num warn">"not checked"</span> }.into_any(),
                                Some(_) if total == 0 => view! { <span class="muted">"none written yet"</span> }.into_any(),
                                Some(pct) => view! {
                                    <span class="mt-num">{format!("{covered}/{total}")}</span>
                                    <div class="bar" title=format!("{pct:.0} %")><div class="fill" class:full={pct >= 100.0} style=format!("width:{pct}%")></div></div>
                                }.into_any(),
                            }}
                            {(missing > 0).then(|| match to {
                                Some((href, q)) => view! { <a href=href data-q=q.clone() title=q>{format!("{missing} not covered")}</a> }.into_any(),
                                None => view! { <span>{format!("{missing} not covered")}</span> }.into_any(),
                            })}
                            {unchecked.map(|t| view! { <span class="muted">{t}</span> })}
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// The item types, link types and autolinks as tables.
fn types(m: &Value) -> AnyView {
    let (types, links) = super::rows(m);
    let autolinks = autolink_rows(m);
    view! {
        <h3 id="types">"Item types"</h3>
        <table class="grid">
            <thead><tr><th scope="col">"Type"</th><th scope="col">"Written in"</th><th scope="col">"Fields"</th></tr></thead>
            <tbody>
                {types.into_iter().map(|t| { let at = format!("type-{}", t.name); view! {
                    <tr id=at>
                        <th scope="row"><code>{t.name}</code></th>
                        <td>{t.place}</td>
                        <td><ul class="plain">{t.fields.into_iter().map(|f| view! { <li>{f}</li> }).collect_view()}</ul></td>
                    </tr>
                }}).collect_view()}
            </tbody>
        </table>
        <h3 id="links">"Link types"</h3>
        <table class="grid">
            <thead><tr><th scope="col">"Link"</th><th scope="col">"From"</th><th scope="col">"To"</th><th scope="col">"Rules"</th></tr></thead>
            <tbody>
                {links.into_iter().map(|l| view! {
                    <tr>
                        <th scope="row"><code>{l.name}</code></th>
                        <td>{l.from}</td>
                        <td>{l.to}</td>
                        <td>{l.rules.join("; ")}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        {(!autolinks.is_empty()).then(|| view! {
            <h3 id="autolinks" title="Mentions of other tools' items shown as links where text is read">"Autolinks"</h3>
            <table class="grid">
                <thead><tr><th scope="col">"Autolink"</th><th scope="col">"Matches"</th><th scope="col">"Links to"</th><th scope="col">"Shows"</th></tr></thead>
                <tbody>
                    {autolinks.into_iter().map(|[name, m, url, text]| view! {
                        <tr>
                            <th scope="row"><code>{name}</code></th>
                            <td><code>{m}</code></td>
                            <td><code>{url}</code></td>
                            <td>{text}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        })}
    }
    .into_any()
}

/// A click in the Summary: an anchor of its own (`#…`) scrolls the pane to it below the
/// contents row, a rule's "not covered" opens Search with its query, and "Open the source"
/// the Source; with Ctrl, Shift or Meta the browser opens the link.
fn follow(ev: web_sys::MouseEvent) {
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
        super::show_view(true);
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
