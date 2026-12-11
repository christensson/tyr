//! The perspectives but Model (`model.rs`) and Search (`search.rs`), each a view of one
//! operation's result: Browse (`show` and the links), Document (`doc`), Check (`check`, `coverage`), Review (`review --list`, `diff`),
//! Impact (`impact`, `diff`) and Log (`log`, `diff`).

use std::cell::RefCell;
use std::rc::Rc;

use leptos::prelude::*;
use serde_json::{Value, json};
use tyr_core::api::wire::ServedProject;

use crate::api;
use crate::icons::{Icon, icon};
use crate::panes::{Pane, Splitter};
use crate::shell::{
    Read, empty_state, follow_refs, item_chip, markdown, markdown_read, marks, selecting,
};
use crate::state::{Index, Persp, Pick, Row, Wait, store};

thread_local! {
    /// The navigator's rows, for ↑ ↓.
    pub static ORDER: RefCell<std::sync::Arc<Vec<crate::tree::NavRow>>> = RefCell::new(Default::default());
    /// What steps the chosen row of the list Log, Impact or Review shows (j k ↑ ↓), with
    /// the perspective it belongs to: the one drawn last.
    static LIST_STEP: RefCell<Option<(Persp, ListStep)>> = const { RefCell::new(None) };
}

/// Steps a list's chosen row down (`true`) or up; `false` when it has no row.
type ListStep = Rc<dyn Fn(bool) -> bool>;

/// The row ↓ (`down`) or ↑ chooses in a list of `len` rows with row `at` chosen: the next
/// or the one before, staying at either end; the first when none is chosen; none in an
/// empty list.
pub fn stepped(len: usize, at: Option<usize>, down: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match at.filter(|&a| a < len) {
        Some(a) if down => (a + 1).min(len - 1),
        Some(a) => a.saturating_sub(1),
        None => 0,
    })
}

/// Whether `p` steps its own list with j k ↑ ↓ (as the TUI does there), not the tree's
/// items.
pub fn steps_own_list(p: Persp) -> bool {
    matches!(p, Persp::Log | Persp::Impact | Persp::Review)
}

/// The list `p` draws steps its chosen row with `f`, until the view is gone (then no
/// list steps, as for a perspective that is absent, unless another view took its place).
fn steps_list(p: Persp, f: impl Fn(bool) -> bool + 'static) {
    let f: ListStep = Rc::new(f);
    // Its address: `on_cleanup` takes only what is `Send`.
    let at = Rc::as_ptr(&f).cast::<()>() as usize;
    LIST_STEP.with(|l| *l.borrow_mut() = Some((p, f)));
    on_cleanup(move || {
        LIST_STEP.with(|l| {
            let mut l = l.borrow_mut();
            if l.as_ref()
                .is_some_and(|(_, f)| Rc::as_ptr(f).cast::<()>() as usize == at)
            {
                *l = None;
            }
        });
    });
}

/// Step the chosen row of `p`'s list down or up: whether it has a row to choose.
pub fn step_list(p: Persp, down: bool) -> bool {
    let f = LIST_STEP.with(|l| {
        l.borrow()
            .as_ref()
            .filter(|(q, _)| *q == p)
            .map(|(_, f)| f.clone())
    });
    f.is_some_and(|f| f(down))
}

/// Scroll the chosen row of the list `list` (its element's id) into view, once drawn.
fn scroll_active(list: &'static str) {
    use wasm_bindgen::JsCast;
    let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
        if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| {
            d.query_selector(&format!("#{list} li.active"))
                .ok()
                .flatten()
        }) {
            let o = web_sys::ScrollIntoViewOptions::new();
            o.set_block(web_sys::ScrollLogicalPosition::Nearest);
            el.scroll_into_view_with_scroll_into_view_options(&o);
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}

/// A perspective is shown when its feature is on (Review: a link type with `review:
/// true`; Impact and Log: `vcs:`), as in the TUI.
pub fn available(p: Persp, served: Option<&ServedProject>) -> bool {
    match p {
        Persp::Review => served.is_some_and(|s| s.review),
        Persp::Impact | Persp::Log => served.is_some_and(|s| s.vcs),
        _ => true,
    }
}

pub fn absent_reason(p: Persp) -> &'static str {
    match p {
        Persp::Review => "Review is off: no link type in tyr-model.yaml has `review: true`.",
        _ => "Impact and Log need version control: set `vcs: git` in tyr-model.yaml.",
    }
}

pub fn perspective() -> AnyView {
    let s = store();
    // Built again only when the perspective changes, not on every change of the project:
    // an open editor keeps its state.
    let which = Memo::new(move |_| {
        let p = s.route.with(|r| r.persp);
        (p, available(p, s.served().as_ref()))
    });
    view! {
        {move || {
            let (p, on) = which.get();
            if !on {
                return view! { <div class="pad"><p class="muted">{absent_reason(p)}</p></div> }.into_any();
            }
            match p {
                Persp::Browse => browse(),
                Persp::Document => document(),
                Persp::Search => crate::search::search(),
                Persp::Check => check(),
                Persp::Review => review(),
                Persp::Impact => impact(),
                Persp::Log => log(),
                Persp::Model => crate::model::model(),
            }
        }}
    }
    .into_any()
}

fn name_of(v: &Value) -> String {
    v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .or(v["item"].as_str())
        .unwrap_or("?")
        .to_string()
}

fn card(r: &Row, rel: Option<String>) -> AnyView {
    let s = store();
    let n = r.name();
    let status = r.status.clone();
    view! {
        <button class="card" on:click=move |_| s.focus(&n)>
            <div class="card-head">
                <span class="key">{r.name()}</span>
                {status.map(|st| { let c = format!("status s-{st}"); view! { <span class=c>{st}</span> } })}
                {marks(&r.id)}
                {rel.map(|l| view! { <span class="ltype">{l}</span> })}
            </div>
            <div class="card-title">{r.title()}</div>
        </button>
    }
    .into_any()
}

/// Where a link of `show` goes: an item here (`home`), one of another project served here,
/// one of a project not available, or nowhere. An outgoing link names the other project,
/// an incoming one has it in its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Here,
    Served(String),
    Unavailable(String),
    Missing,
}

pub fn link_place(l: &Value, served: &[String], home: &str) -> Place {
    let found = l["item"]["id"].is_string();
    let project = (l["project"].as_str())
        .or(l["item"]["project"].as_str())
        .filter(|p| *p != home);
    match project {
        None if found => Place::Here,
        None => Place::Missing,
        Some(p) if found && served.iter().any(|s| s == p) => Place::Served(p.to_string()),
        Some(p) => Place::Unavailable(p.to_string()),
    }
}

/// A Browse card of a linked item that is not in this project.
fn other_card(l: &Value, served: &[String]) -> AnyView {
    let s = store();
    let name = name_of(&l["item"]);
    let name = if name == "?" {
        l["target"]
            .as_str()
            .unwrap_or("?")
            .chars()
            .take(8)
            .collect()
    } else {
        name
    };
    let ty = l["type"].as_str().unwrap_or("").to_string();
    match link_place(l, served, &s.project()) {
        Place::Served(p) => {
            let title = l["item"]["title"].as_str().unwrap_or("").to_string();
            let to = crate::shell::other_route(&p, &name);
            view! {
                <button class="card ext" title=format!("In project {p}") on:click=move |_| s.go(to.clone())>
                    <div class="card-head"><span class="key">{name}</span><span class="ltype">{ty}</span>{icon(Icon::External)}</div>
                    <div class="card-title">{title}</div>
                </button>
            }
            .into_any()
        }
        place => {
            let why = match place {
                Place::Unavailable(p) => format!("in {p}, not available"),
                _ => "missing".to_string(),
            };
            let tip = why.clone();
            view! {
                <div class="card ext inert" title=tip>
                    <div class="card-head"><span class="key">{name}</span><span class="ltype">{ty}</span>{icon(Icon::External)}</div>
                    <div class="card-title muted">{why}</div>
                </div>
            }
            .into_any()
        }
    }
}

fn browse() -> AnyView {
    let s = store();
    // An editor on another item than the focused one closes (its draft is kept): it does
    // not open again on its own when that item is focused again. Not while leaving Browse.
    let focused = Memo::new(move |_| {
        let item = s.route.with(|r| r.item.clone());
        item.and_then(|i| s.index.with_untracked(|x| x.find(&i).map(|r| r.id.clone())))
    });
    Effect::new(move |_| {
        let f = focused.get();
        if s.route.with_untracked(|r| r.persp != Persp::Browse) {
            return;
        }
        if s.text_edit.with_untracked(|e| e.is_some() && *e != f) {
            s.text_edit.set(None);
        }
        if s.field_edit
            .with_untracked(|e| e.as_ref().is_some_and(|(i, _)| Some(i) != f.as_ref()))
        {
            s.field_edit.set(None);
        }
    });
    view! {
        {move || {
            let item = s.route.with(|r| r.item.clone());
            let focused_id = item.as_deref().and_then(|i| s.index.with_untracked(|x| x.find(i).map(|r| r.id.clone())));
            // A Markdown field edited with the text editor, as the text is (ADR 0027).
            if let Some((fid, field)) = s.field_edit.get()
                && focused_id.as_deref() == Some(fid.as_str())
                && let Some(row) = s.index.with_untracked(|x| x.find(&fid).cloned())
            {
                return view! {
                    <div class="browse">
                        <article class="item-page">
                            <div class="item-meta"><span class="key">{row.name()}</span><span class="type">{row.ty.clone()}</span><span class="muted">{format!("Editing {field}")}</span></div>
                            {crate::edit::text_editor_read(&row, Some(field.clone()), move || s.field_edit.set(None))}
                        </article>
                    </div>
                }.into_any();
            }
            // The editor is built once: changes to the project reach it through its own
            // signals (the conflict banner), not by building it again.
            if let Some(eid) = s.text_edit.get()
                && item.is_some()
                && let Some(row) = s.index.with_untracked(|x| x.find(&eid).cloned())
                && item.as_deref().and_then(|i| s.index.with_untracked(|x| x.find(i).map(|r| r.id.clone()))) == Some(eid)
            {
                return view! {
                    <div class="browse">
                        <article class="item-page">
                            <div class="item-meta"><span class="key">{row.name()}</span><span class="type">{row.ty.clone()}</span><span class="muted">"Editing the text as written"</span></div>
                            {crate::edit::text_editor_read(&row, None, move || s.text_edit.set(None))}
                        </article>
                    </div>
                }.into_any();
            }
            let Some(row) = item.and_then(|i| s.index.with(|x| x.find(&i).cloned())) else {
                return overview();
            };
            let (up, down) = s.index.with(|idx| {
                let up: Vec<(Row, String)> = row.links.iter().filter(|l| !idx.down_types.contains(&l.ty))
                    .filter_map(|l| idx.find(&l.target).map(|r| (r.clone(), l.ty.clone())))
                    .chain(idx.rows.iter().filter_map(|r| r.links.iter().find(|l| l.target == row.id && idx.down_types.contains(&l.ty)).map(|l| (r.clone(), l.ty.clone()))))
                    .collect();
                let ext: Vec<(String, String)> = row.links.iter().filter(|l| idx.find(&l.target).is_none() && !idx.down_types.contains(&l.ty)).map(|l| {
                    // Named by project and short id until the item pane gives its key.
                    let short = &l.target[..8.min(l.target.len())];
                    (l.project.as_ref().map_or_else(|| short.to_string(), |p| format!("{p}:{short}")), l.ty.clone())
                }).collect();
                let down: Vec<(Row, String)> = idx.rows.iter().filter_map(|r| r.links.iter().find(|l| l.target == row.id && !idx.down_types.contains(&l.ty)).map(|l| (r.clone(), l.ty.clone())))
                    .chain(row.links.iter().filter(|l| idx.down_types.contains(&l.ty)).filter_map(|l| idx.find(&l.target).map(|r| (r.clone(), l.ty.clone()))))
                    .collect();
                ((up, ext), down)
            });
            let ((up, ext), down) = (up, down);
            // Links to items not in this project, as the item pane read them (`show`
            // names their project); until it has, as the links are written. Read in their
            // own closures: the answer redraws the lanes' cards, not the item.
            let id = row.id.clone();
            // None: waiting; Some(None): the item pane could not read it.
            let others = Memo::new(move |_| {
                let served = s.hello.with(|h| h.as_ref().map(|h| h.projects.iter().map(|p| p.id.clone()).collect::<Vec<_>>()).unwrap_or_default());
                let home = s.project();
                s.shown.with(|v| {
                    v.as_ref().filter(|v| v["id"] == id.as_str()).map(|v| {
                        if v.get("error").is_some() {
                            return None;
                        }
                        let all: Vec<Value> = (v["links_out"].as_array().into_iter())
                            .chain(v["links_in"].as_array())
                            .flatten()
                            .filter(|l| link_place(l, &served, &home) != Place::Here)
                            .cloned()
                            .collect();
                        Some(all.into_iter().partition::<Vec<Value>, _>(|l| l["direction"] == "up"))
                    })
                })
            });
            let failed = move || others.with(|o| matches!(o, Some(None)));
            let lane = move |up: bool| {
                move || others.with(|o| o.clone().flatten().map(|(u, d)| if up { u } else { d }))
            };
            let (n_up, n_down) = (up.len(), down.len());
            let (up_none, down_none) = (up.is_empty(), down.is_empty());
            let (ext_up, ext_down) = (lane(true), lane(false));
            let (ext_up2, ext_down2) = (lane(true), lane(false));
            let n_ext = ext.len();
            view! {
                <div class="browse">
                    <section class="lane up" aria-label="Upstream">
                        <h3>{icon(Icon::Up)}"Upstream"<span class="count">{move || n_up + ext_up2().map_or(n_ext, |e| e.len())}</span></h3>
                        {up.iter().map(|(r, l)| card(r, Some(l.clone()))).collect_view()}
                        {move || match ext_up() {
                            Some(e) => {
                                let served = s.served_ids();
                                let none = up_none && e.is_empty();
                                view! {
                                    {e.iter().map(|l| other_card(l, &served)).collect_view()}
                                    {none.then(|| view! { <p class="muted">"Nothing above it."</p> })}
                                }.into_any()
                            }
                            None => {
                                let none = up_none && ext.is_empty();
                                view! {
                                    {ext.iter().map(|(k, l)| {
                                        // Where it is comes with the item pane's answer.
                                        let what = if failed() { "In another project, or missing" } else { "Loading…" };
                                        view! { <div class="card ext inert" title=what><div class="card-head"><span class="key">{k.clone()}</span><span class="ltype">{l.clone()}</span>{icon(Icon::External)}</div><div class="card-title muted">{(!failed()).then(crate::icons::spinner)}{what}</div></div> }
                                    }).collect_view()}
                                    {none.then(|| view! { <p class="muted">"Nothing above it."</p> })}
                                }.into_any()
                            }
                        }}
                    </section>
                    <article class="item-page" class:obsolete=row.obsolete>
                        {{
                            // Edit text at the right end of the item's first line, above
                            // its title and text, whatever fields follow them.
                            let id = row.id.clone();
                            let draft = crate::edit::load_draft(&s.project(), &row.id).is_some();
                            let edit = Some(if crate::edit::writable() { view! {
                                <button id="edit-text" class="sm edit-text" on:click=move |_| crate::edit::open_text_editor(&id) title="Edit the item's text as written (e)">{icon(Icon::Pencil)}{if draft { "Edit text (unsaved draft)" } else { "Edit text" }}</button>
                            }.into_any() } else { crate::edit::read_only_badge() });
                            item_body(&row, edit)
                        }}
                    </article>
                    <section class="lane down" aria-label="Downstream">
                        <h3>{icon(Icon::Down)}"Downstream"<span class="count">{move || n_down + ext_down2().map_or(0, |e| e.len())}</span></h3>
                        {down.iter().map(|(r, l)| card(r, Some(l.clone()))).collect_view()}
                        {move || {
                            let e = ext_down().unwrap_or_default();
                            let served = s.served_ids();
                            let none = down_none && e.is_empty();
                            view! {
                                {e.iter().map(|l| other_card(l, &served)).collect_view()}
                                {none.then(|| view! { <p class="muted">"Nothing below it."</p> })}
                            }
                        }}
                    </section>
                </div>
            }.into_any()
        }}
    }
    .into_any()
}

/// An item as Browse shows it, and Review's card: its key, type, status and fields, its
/// title and its text. The fields and the text come once read ([`Store::detail`]).
/// `action` ends the first line (Browse's Edit text).
fn item_body(row: &Row, action: Option<AnyView>) -> AnyView {
    let s = store();
    let id = row.id.clone();
    let (id2, id3) = (row.id.clone(), row.id.clone());
    let detail = Memo::new(move |_| s.detail(&id));
    let specs = crate::edit::type_fields(&row.ty);
    let long: Vec<(String, String)> = (specs.iter())
        .filter(|f| f.long())
        .map(|f| (f.name.clone(), f.ty.clone()))
        .collect();
    let long2 = long.clone();
    view! {
        <div class="item-meta">
            <span class="key">{row.name()}</span>
            <span class="type">{row.ty.clone()}</span>
            {row.status.clone().map(|st| { let c = format!("status s-{st}"); view! { <span class=c>{st}</span> } })}
            {row.obsolete.then(|| view! { <span class="status s-obsolete">"obsolete"</span> })}
            {move || detail.with(|d| d.as_ref().map(|d| {
                (d.fields.iter())
                    .filter(|(k, v)| *k != "key" && !(*k == "status" && v.is_string()))
                    .filter(|(k, _)| !long.iter().any(|(n, _)| n == *k))
                    .map(|(k, v)| view! { <span class="field"><span class="muted">{k.clone()}</span>{crate::edit::field_view(v)}</span> })
                    .collect_view()
            }))}
            {action}
        </div>
        <h1 class="item-title">{row.title()}</h1>
        {move || match detail.with(|d| d.as_ref().map(|d| markdown_read(&d.data, true, Read::Item(&id3)))) {
            Some(html) => view! { <div class="md" on:click=follow_refs inner_html=html></div> }.into_any(),
            None => crate::shell::loading_block("Loading…"),
        }}
        {move || detail.with(|d| d.as_ref().map(|d| {
            let values: Vec<(String, Value, Option<String>)> = (long2.iter())
                .filter_map(|(n, k)| Some((n.clone(), d.fields.get(n)?.clone(), Some(k.clone()))))
                .collect();
            field_blocks(&values, &id2)
        }))}
    }
    .into_any()
}

/// Values of several lines below an item's text, each under its name: Markdown drawn as the
/// text is, plain text with its line breaks, and an Edit for Markdown (ADR 0027).
pub(crate) fn field_blocks(values: &[(String, Value, Option<String>)], id: &str) -> AnyView {
    values
        .iter()
        .filter_map(|(n, v, k)| Some((n, v, k.as_deref()?)))
        .map(|(n, v, kind)| {
            let edit = (kind == "markdown")
                .then(|| crate::edit::edit_field_button(id, n))
                .flatten();
            let text = crate::edit::value_text(v);
            let body = if kind == "markdown" {
                let html = markdown_read(&text, false, Read::Field(id, n));
                view! { <div class="md" inner_html=html></div> }.into_any()
            } else {
                view! { <div class="plain" inner_html=crate::shell::plain_read(&text, id, n)></div> }.into_any()
            };
            view! {
                <section class="field-block">
                    <h4 class="laid-name">{n.clone()}{edit}</h4>
                    {body}
                </section>
            }
        })
        .collect_view()
        .into_any()
}

fn overview() -> AnyView {
    let s = store();
    let info = LocalResource::new(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = s.rev.get();
        async move { api::read(&p, "info", json!({})).await }
    });
    view! {
        <div class="pad overview">
            <h1>{move || s.served().map(|p| p.name).unwrap_or_default()}</h1>
            <p class="muted lead">"Choose an item in the tree, go to one with Ctrl K, or find several in Search (3). Changes by agents (MCP), on disk or here show up live, and the items changed since you looked are marked."</p>
            {move || info.get().and_then(Result::ok).map(|v| {
                let n = |k: &str| v[k].as_u64().unwrap_or(0);
                let types: Vec<(String, u64)> = v["items_by_type"].as_object()
                    .map(|o| o.iter().map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0))).collect())
                    .unwrap_or_default();
                let totals = [
                    (n("items"), "items"),
                    (n("links"), "links"),
                    (v["documents"]["with_items"].as_u64().unwrap_or(0), "documents with items"),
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
            })}
        </div>
    }
    .into_any()
}

fn document() -> AnyView {
    let s = store();
    let items_only = RwSignal::new(false);
    let ed = DocEdit {
        editing: RwSignal::new(None),
        referring: RwSignal::new(false),
        draft: RwSignal::new(String::new()),
    };
    // The document shown: another item focused in it reads nothing again and keeps an
    // editor open.
    let place = Memo::new(move |_| s.route.with(|r| (r.project.clone(), r.file.clone())));
    // Raised when a change concerns the document (its file, or items it lists): read
    // again then, not on every change of the project.
    let version = Memo::new(move |_| {
        let (p, f) = place.get();
        let key = crate::state::doc_key(&p, f.as_deref().unwrap_or(""));
        s.doc_versions.with(|v| v.get(&key).copied().unwrap_or(0))
    });
    // While the user edits prose or builds a reference, the document is not read again:
    // a redraw would take the editor away. Changes made meanwhile show when they finish;
    // a save based on stale text is refused (`expected`).
    let shown_rev = Memo::new(move |prev: Option<&u64>| match prev {
        Some(p) if ed.busy() => *p,
        _ => version.get(),
    });
    // Another document, or another project: nothing stays open.
    Effect::new(move |_| {
        place.track();
        // Leaving for another perspective (an editor opened in Browse) closes nothing.
        if store().route.with_untracked(|r| r.persp != Persp::Document) {
            return;
        }
        ed.editing.set(None);
        store().text_edit.set(None);
        store().field_edit.set(None);
        ed.referring.set(false);
    });
    // Whether the project may be written, and whether its model declares fields for
    // documents: known once the server's hello and the model have come, which may be after
    // the document. Read below, so that the body is built again then; Memos, so that only
    // a change of them does that, not every revision.
    let can_write = Memo::new(move |_| crate::edit::writable());
    let doc_declared = Memo::new(move |_| {
        s.model
            .with(|m| !crate::edit::type_fields_in(m, crate::edit::DOC_TYPE).is_empty())
    });
    // A document shown before and not changed since is not read again.
    let doc = LocalResource::new(move || {
        let (p, file) = place.get();
        let asked = shown_rev.get();
        async move {
            let f = file?;
            if let Some(v) = s.doc_cached(&p, &f) {
                return Some(Ok(v));
            }
            let r = api::op(&p, "doc", json!({"file": f, "item_text": true})).await;
            // Kept unless a change came meanwhile (it is read again for that). One the
            // read missed, followed before its answer came, is read again too.
            if let Ok((v, rev)) = &r
                && version.get_untracked() == asked
            {
                if *rev >= s.rev.get_untracked() {
                    s.doc_keep(&p, &f, v.clone(), *rev);
                } else {
                    s.doc_versions
                        .update(|d| *d.entry(crate::state::doc_key(&p, &f)).or_default() += 1);
                }
            }
            Some(r.map(|(v, _)| v))
        }
    });
    // Scroll to the focused item once the document is shown, when the file or the focused
    // item changes; never for the same document read again (a change on disk or by an
    // agent): the view stays where the reader is. The first document shown after the
    // page opened at a line (`#l12`) goes to that line instead.
    let scrolled: StoredValue<Option<DocPlace>> = StoredValue::new(None);
    Effect::new(move |_| {
        let shown = doc.get();
        // By its id, as the document marks it focused: known once the items are read, and
        // nothing is scrolled to before.
        let named = s.route.with(|r| r.item.clone());
        let (item, unread) = s.index.with(|x| {
            let id = named.as_ref().and_then(|i| x.find(i).map(|r| r.id.clone()));
            (id, x.rows.is_empty())
        });
        let Some(Some(Ok(v))) = shown else {
            return;
        };
        if named.is_some() && item.is_none() && unread {
            return;
        }
        let now = DocPlace {
            project: place.get_untracked().0,
            file: v["file"].as_str().unwrap_or("").to_string(),
            // One the items read do not hold (another project's): by its name.
            item: item.or(named),
        };
        if !should_scroll(scrolled.get_value().as_ref(), &now) {
            return;
        }
        scrolled.set_value(Some(now));
        if hash_pending() {
            let outline = Rc::new(doc_outline(&v));
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                scroll_to_hash(outline, items_only);
            });
            if let Some(w) = web_sys::window() {
                use wasm_bindgen::JsCast;
                let _ = w.request_animation_frame(cb.unchecked_ref());
            }
            return;
        }
        crate::shell::scroll_to_focus();
    });
    view! {
        <div class="document">
            {move || match doc.get() {
                None => view! { <p class="muted pad">{crate::shell::loading("Loading…")}</p> }.into_any(),
                Some(None) => {
                    let files: Vec<String> = s.index.with(|i| i.files());
                    view! {
                        <div class="pad">
                            <h2>"Documents"</h2>
                            <ul class="files">{files.into_iter().map(|f| {
                                let f2 = f.clone();
                                let mut r = s.route.get_untracked();
                                r.file = Some(f2);
                                let href = r.url();
                                view! { <li><a href=href on:click=move |ev| {
                                    if ev.ctrl_key() || ev.meta_key() || ev.shift_key() { return; }
                                    ev.prevent_default();
                                    s.go(r.clone());
                                }>{icon(Icon::File)}<span>{f}</span></a></li> }
                            }).collect_view()}</ul>
                        </div>
                    }.into_any()
                }
                Some(Some(Err(e))) => view! { <p class="pad error-text">{e.message}</p> }.into_any(),
                Some(Some(Ok(v))) => {
                    let t0 = api::perf::now();
                    // Built untracked: only a document read again, or the project becoming
                    // writable or its model coming, builds it again. Its parts read what
                    // they show in their own closures; a signal read here, such as the
                    // project's revision behind `writable`, would take an open editor away
                    // on every change.
                    let (writable, declared) = (can_write.get(), doc_declared.get());
                    let body = untrack(|| doc_body(v, items_only, ed, version, shown_rev, writable, declared));
                    api::perf::painted("document built and drawn", t0);
                    body
                }
            }}
        </div>
    }
    .into_any()
}

/// An item's values where the document's layout places them (`doc`'s `placed`), each with
/// its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Laid {
    pub left: Vec<(String, Value)>,
    pub right: Vec<(String, Value)>,
    /// With the kind of a value of several lines (`text`, `markdown`): a block.
    pub before: Vec<(String, Value, Option<String>)>,
    pub after: Vec<(String, Value, Option<String>)>,
}

impl From<&Value> for Laid {
    fn from(v: &Value) -> Self {
        let place = |p: &str| -> Vec<(String, Value)> {
            v[p].as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            (
                                x["name"].as_str().unwrap_or("").to_string(),
                                x["value"].clone(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let blocks = |p: &str| -> Vec<(String, Value, Option<String>)> {
            (v[p].as_array().into_iter().flatten())
                .map(|x| {
                    (
                        x["name"].as_str().unwrap_or("").to_string(),
                        x["value"].clone(),
                        x["kind"].as_str().map(str::to_string),
                    )
                })
                .collect()
        };
        Laid {
            left: place("left"),
            right: place("right"),
            before: blocks("before"),
            after: blocks("after"),
        }
    }
}

/// A value at an item's right edge: a status as its pill, a web link as its title, anything
/// else as text.
fn laid_value(name: &str, v: &Value) -> AnyView {
    match v.as_str() {
        Some(st) if name == "status" => {
            let c = format!("status s-{st}");
            view! { <span class=c title=format!("status {st}")>{st.to_string()}</span> }.into_any()
        }
        _ => view! { <span class="laid-value" title=name.to_string()>{crate::edit::field_view(v)}</span> }.into_any(),
    }
}

/// A line of values by name before or after an item's text: `asil D · latency_ms 10`;
/// values of several lines below it, as blocks ([`field_blocks`]). `place` is its class:
/// `before` or `after`; `id` the item's, for the blocks' Edit.
pub(crate) fn laid_line(
    values: &[(String, Value, Option<String>)],
    place: &'static str,
    id: &str,
) -> Option<AnyView> {
    let (blocks, line): (Vec<_>, Vec<_>) =
        values.iter().cloned().partition(|(_, _, k)| k.is_some());
    (!values.is_empty()).then(|| {
        view! {
            {(!line.is_empty()).then(|| view! {
                <div class=format!("laid-line {place}")>
                    {line.iter().map(|(n, v, _)| view! {
                        <span class="laid-pair"><span class="laid-name">{n.clone()}</span>" "{crate::edit::field_view(v)}</span>
                    }).collect_view()}
                </div>
            })}
            {(!blocks.is_empty()).then(|| view! {
                <div class=format!("laid-blocks {place}")>{field_blocks(&blocks, id)}</div>
            })}
        }
        .into_any()
    })
}

/// An item's body in a document (and in Search): the values placed at its right edge, its
/// text and the line of values after it.
pub(crate) fn laid_body(html: String, laid: &Laid, obsolete: bool, id: &str) -> AnyView {
    let right = (!laid.right.is_empty() || obsolete).then(|| {
        view! {
            <div class="laid-right">
                {laid.right.iter().map(|(n, v)| laid_value(n, v)).collect_view()}
                {obsolete.then(|| view! { <span class="laid-value">"obsolete"</span> })}
            </div>
        }
    });
    view! {
        <div class="doc-item-body">
            {right}
            {if html.trim().is_empty() {
                view! { <p class="muted">"(no text)"</p> }.into_any()
            } else {
                view! { <div class="md" inner_html=html></div> }.into_any()
            }}
            {laid_line(&laid.after, "after", id)}
        </div>
    }
    .into_any()
}

/// The document's own id, layout and fields, below its bar: the fields editable as an
/// item's when the model declares fields for documents. Nothing when it has none of them.
/// The document's id, layout and fields; `declared`: the model declares fields for
/// documents.
fn doc_fields(v: &Value, file: &str, declared: bool) -> AnyView {
    let id = v["id"].as_str().map(str::to_string);
    let layout = v["layout"].as_str().map(str::to_string);
    // Fields the model does not declare are reported by check, not shown here.
    if !declared && id.is_none() && layout.is_none() {
        return ().into_any();
    }
    let me = json!({"id": file, "type": crate::edit::DOC_TYPE, "fields": v["fields"]});
    view! {
        <div class="doc-about">
            {(id.is_some() || layout.is_some()).then(|| view! {
                <dl class="fields">
                    {id.map(|i| view! { <dt>"id"</dt><dd><code>{i}</code></dd> })}
                    {layout.map(|l| view! { <dt>"tyr-layout"</dt><dd>{l}</dd> })}
                </dl>
            })}
            {declared.then(|| crate::edit::fields_editor(&me))}
        </div>
    }
    .into_any()
}

/// What is open in the Document perspective; it outlives a redraw of the document.
#[derive(Clone, Copy)]
struct DocEdit {
    /// The prose part being edited, by its line.
    editing: RwSignal<Option<u64>>,
    /// The builder is open.
    referring: RwSignal<bool>,
    /// What is typed in the prose editor.
    draft: RwSignal<String>,
}

impl DocEdit {
    fn busy(&self) -> bool {
        self.editing.with(Option::is_some)
            || self.referring.get()
            || store().text_edit.with(Option::is_some)
            || store().field_edit.with(Option::is_some)
    }
}

/// The document shown and the item focused in it, by id (`None` until the items are
/// read): the view is scrolled to the item when this changes, not when the document is
/// read again.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DocPlace {
    pub project: String,
    pub file: String,
    pub item: Option<String>,
}

/// Whether Document scrolls to the focused item: another file or item than the one
/// scrolled to last (`was`), never the same one read again.
pub(crate) fn should_scroll(was: Option<&DocPlace>, now: &DocPlace) -> bool {
    was != Some(now)
}

/// Where the selected item is, seen from the document's reading band (below its bar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    /// Not in this document, or nothing selected.
    Absent,
    InView,
    Above,
    Below,
}

/// Where an item drawn from `top` to `bottom` is, for a reading band from `band.0` to
/// `band.1` (window coordinates): in view while a line of it (24 px, or all of a shorter
/// one) shows there.
pub(crate) fn spot_of(item: Option<(f64, f64)>, band: (f64, f64)) -> Spot {
    let Some((top, bottom)) = item else {
        return Spot::Absent;
    };
    let shown = bottom.min(band.1) - top.max(band.0);
    if shown >= 24f64.min(bottom - top) && shown > 0.0 {
        Spot::InView
    } else if top < band.0 {
        Spot::Above
    } else {
        Spot::Below
    }
}

/// How far to scroll for an item drawn from `top` to `bottom` to stand a third down the
/// reading band `band`, with what is above it in view; one taller than two thirds of the
/// band, its top 12 px below the bar.
pub(crate) fn landing(item: (f64, f64), band: (f64, f64)) -> f64 {
    let (top, bottom) = item;
    let room = band.1 - band.0;
    let to = if bottom - top <= room * 2.0 / 3.0 {
        band.0 + room / 3.0
    } else {
        band.0 + 12.0
    };
    top - to
}

/// The selected item drawn in the document shown, at its first place.
fn focused_in_doc(d: &web_sys::Document) -> Vec<web_sys::Element> {
    use wasm_bindgen::JsCast;
    let Ok(list) = d.query_selector_all(".doc .doc-item.focused") else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| {
            list.item(i)
                .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
        })
        .collect()
}

/// Where the selected item is now ([`spot_of`]); in view if any place of it is.
fn spot_now() -> Spot {
    let Some(d) = web_sys::window().and_then(|w| w.document()) else {
        return Spot::Absent;
    };
    let band = reading_band(&d);
    let spots: Vec<Spot> = (focused_in_doc(&d).iter())
        .map(|e| {
            let r = e.get_bounding_client_rect();
            spot_of(Some((r.top(), r.bottom())), band)
        })
        .collect();
    if spots.contains(&Spot::InView) {
        Spot::InView
    } else {
        spots.first().copied().unwrap_or(Spot::Absent)
    }
}

/// `L`, the document bar's button: scroll the selected item into view, a third down
/// ([`landing`]), leaving the selection and the address as they are. Whether the item is
/// in the document shown.
pub fn show_selected() -> bool {
    let Some(w) = web_sys::window() else {
        return false;
    };
    let Some(d) = w.document() else {
        return false;
    };
    let Some(el) = focused_in_doc(&d).into_iter().next() else {
        return false;
    };
    let r = el.get_bounding_client_rect();
    // `#main` scrolls; under 760 px the page does, and the bar may be lower than where it
    // sticks (at the window's top) until the page has scrolled to it: the band is measured
    // from where it will stand.
    let main = d.get_element_by_id("main");
    let window_h = (w.inner_height().ok().and_then(|h| h.as_f64())).unwrap_or(0.0);
    let bar_h = (d.query_selector(".doc-bar").ok().flatten())
        .map_or(0.0, |b| b.get_bounding_client_rect().height());
    let band = match &main {
        Some(m) if m.scroll_height() > m.client_height() + 1 => {
            let mr = m.get_bounding_client_rect();
            (mr.top() + bar_h, mr.bottom().min(window_h))
        }
        _ => (bar_h, window_h),
    };
    let by = landing((r.top(), r.bottom()), band).round();
    let before = main.as_ref().map_or(0, web_sys::Element::scroll_top);
    if let Some(m) = &main {
        m.set_scroll_top(before + by as i32);
    }
    if main.as_ref().map_or(0, web_sys::Element::scroll_top) == before {
        w.scroll_by_with_x_and_y(0.0, by);
    }
    true
}

/// A heading of the Document outline (levels 1–3), as `tyr_core::markdown::headings`
/// reads the document's prose: underlined headings too, never a line in a code block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutlineEntry {
    pub level: usize,
    /// As written.
    pub text: String,
    /// Its line in the file.
    pub line: usize,
    /// The line of the prose part it stands in (the part's element is `l{part}`)…
    pub part: usize,
    /// …and its place among that part's headings, of any level (`.md-h` as drawn).
    pub nth: usize,
    /// The line of the first part after it that Items only leaves shown (an item or a
    /// table): where it goes while prose is hidden.
    pub after: Option<usize>,
}

/// The outline of `doc`'s parts: the headings of its prose, levels 1–3. None for a file
/// of code: its prose is code.
pub(crate) fn outline_of(parts: &[Value], markdown: bool) -> Vec<OutlineEntry> {
    if !markdown {
        return Vec::new();
    }
    let line_of = |p: &Value| p["line"].as_u64().unwrap_or(0) as usize;
    let mut out = Vec::new();
    for p in parts {
        let Some(t) = p["text"].as_str() else {
            continue;
        };
        let part = line_of(p);
        for (nth, (k, level, text)) in tyr_core::markdown::headings(t).into_iter().enumerate() {
            if level > 3 {
                continue;
            }
            let line = part + k;
            let after = (parts.iter())
                .find(|q| q.get("text").is_none() && line_of(q) > line)
                .map(line_of);
            out.push(OutlineEntry {
                level,
                text,
                line,
                part,
                nth,
                after,
            });
        }
    }
    out
}

/// The outline of document `v` as `doc` gives it.
fn doc_outline(v: &Value) -> Vec<OutlineEntry> {
    let file = v["file"].as_str().unwrap_or("");
    let parts = v["parts"].as_array().map_or(&[][..], Vec::as_slice);
    outline_of(parts, file.ends_with(".md") || file.ends_with(".markdown"))
}

/// Whether a heading drawn as `rendered` (its text content) is the one written as
/// `written`: their letters and digits alike, the written one's Markdown (emphasis, code,
/// a link's address after its label) left aside.
pub(crate) fn heading_matches(rendered: &str, written: &str) -> bool {
    let alnum = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).collect() };
    let r = alnum(rendered);
    !r.is_empty() && alnum(written).starts_with(&r)
}

/// The element of outline heading `e` in the document drawn: its part's `nth` heading,
/// else the part's heading with its text, else the part.
fn heading_element(d: &web_sys::Document, e: &OutlineEntry) -> Option<web_sys::Element> {
    use wasm_bindgen::JsCast;
    let part = d.get_element_by_id(&format!("l{}", e.part))?;
    let md = if part.class_list().contains("md") {
        Some(part.clone())
    } else {
        part.query_selector(":scope > .md").ok().flatten()
    };
    let Some(hs) = md.and_then(|m| m.query_selector_all(":scope > .md-h").ok()) else {
        return Some(part);
    };
    let get = |i: u32| {
        hs.item(i)
            .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
    };
    let text = |h: &web_sys::Element| h.text_content().unwrap_or_default();
    let nth = get(e.nth as u32);
    (nth.clone().filter(|h| heading_matches(&text(h), &e.text)))
        .or_else(|| {
            (0..hs.length())
                .filter_map(get)
                .find(|h| heading_matches(&text(h), &e.text))
        })
        .or(nth)
        .or(Some(part))
}

/// Where outline heading `e` goes: its heading, or with Items only the first part shown
/// after it.
fn heading_target(
    d: &web_sys::Document,
    e: &OutlineEntry,
    items_only: bool,
) -> Option<web_sys::Element> {
    if items_only {
        e.after.and_then(|l| d.get_element_by_id(&format!("l{l}")))
    } else {
        heading_element(d, e)
    }
}

/// The band of the window the document is read in: from the document bar's bottom edge
/// to the bottom of the window (or of `#main`, when it ends higher).
fn reading_band(d: &web_sys::Document) -> (f64, f64) {
    let top = (d.query_selector(".doc-bar").ok().flatten())
        .map_or(0.0, |b| b.get_bounding_client_rect().bottom());
    let window = web_sys::window()
        .and_then(|w| w.inner_height().ok())
        .and_then(|h| h.as_f64())
        .unwrap_or(0.0);
    let main =
        (d.get_element_by_id("main")).map_or(window, |m| m.get_bounding_client_rect().bottom());
    (top, window.min(main))
}

/// Whether element `el` shows in the reading band.
fn in_band(d: &web_sys::Document, el: &web_sys::Element) -> bool {
    let (top, bottom) = reading_band(d);
    let r = el.get_bounding_client_rect();
    r.bottom() > top && r.top() < bottom
}

thread_local! {
    /// The listener [`on_doc_scroll`] added last, with its number.
    static DOC_SCROLL: RefCell<Option<(u64, js_sys::Function)>> = const { RefCell::new(None) };
    static DOC_SCROLL_N: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run `f` once a frame while anything scrolls (the document in `#main`, or the page
/// under 760 px) or the window's size changes, until its owner is gone. One at a time:
/// the document drawn again takes the place of the one before.
fn on_doc_scroll(f: impl Fn() + 'static) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else {
        return;
    };
    let pending = Rc::new(std::cell::Cell::new(false));
    let f = Rc::new(f);
    let cb: js_sys::Function = Closure::<dyn FnMut()>::new(move || {
        if pending.replace(true) {
            return;
        }
        let (p, f) = (pending.clone(), f.clone());
        let frame = Closure::once_into_js(move || {
            p.set(false);
            f();
        });
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(frame.unchecked_ref());
        }
    })
    .into_js_value()
    .unchecked_into();
    let _ = w.add_event_listener_with_callback_and_bool("scroll", &cb, true);
    let _ = w.add_event_listener_with_callback("resize", &cb);
    let remove = |cb: &js_sys::Function| {
        if let Some(w) = web_sys::window() {
            let _ = w.remove_event_listener_with_callback_and_bool("scroll", cb, true);
            let _ = w.remove_event_listener_with_callback("resize", cb);
        }
    };
    let n = DOC_SCROLL_N.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    if let Some((_, old)) = DOC_SCROLL.with(|d| d.borrow_mut().replace((n, cb))) {
        remove(&old);
    }
    on_cleanup(move || {
        let mine = DOC_SCROLL.with(|d| {
            let mut d = d.borrow_mut();
            if d.as_ref().is_some_and(|(m, _)| *m == n) {
                d.take()
            } else {
                None
            }
        });
        if let Some((_, cb)) = mine {
            remove(&cb);
        }
    });
}

/// Scroll the document to outline heading `e`: the heading at the top, below the document
/// bar (its `scroll-margin-top`); with Items only, the first part shown after it. The
/// selection and the address stay. Whether there was a place to go to.
fn scroll_to_heading(e: &OutlineEntry, items_only: bool) -> bool {
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| heading_target(&d, e, items_only))
    else {
        return false;
    };
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    el.scroll_into_view_with_scroll_into_view_options(&o);
    true
}

/// The line an address's fragment names (`#l12`), if any.
pub(crate) fn line_of_hash(hash: &str) -> Option<usize> {
    hash.strip_prefix("#l")?.parse().ok()
}

thread_local! {
    /// The address's `#lN` was scrolled to (once, when the page opened on it).
    static HASH_DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The address names a line (`#l12`) not scrolled to yet.
fn hash_pending() -> bool {
    !HASH_DONE.with(std::cell::Cell::get)
        && web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .and_then(|h| line_of_hash(&h))
            .is_some()
}

/// Scroll to line `line` (an outline heading's, else the part starting there); whether
/// it is in the document.
fn scroll_to_line(outline: &[OutlineEntry], line: usize, items_only: bool) -> bool {
    if let Some(e) = outline.iter().find(|e| e.line == line) {
        return scroll_to_heading(e, items_only);
    }
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(&format!("l{line}")))
    else {
        return false;
    };
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    el.scroll_into_view_with_scroll_into_view_options(&o);
    true
}

/// Where the reader is: `#main`'s scroll and the page's (under 760 px the page scrolls).
fn scrolled_to() -> (i32, i32) {
    let w = web_sys::window();
    let main = (w.as_ref().and_then(|w| w.document()))
        .and_then(|d| d.get_element_by_id("main"))
        .map_or(0, |m| m.scroll_top());
    let page = (w.as_ref().and_then(|w| w.scroll_y().ok())).unwrap_or(0.0) as i32;
    (main, page)
}

/// Scroll to the line the address names (`#l12`, a copied outline link), the first time
/// a document is shown after the page opened. What is drawn above it may still grow as
/// the project's model and items come in (moving it down without a scroll), so it is
/// scrolled to again for two seconds, until the reader scrolls.
fn scroll_to_hash(outline: Rc<Vec<OutlineEntry>>, items_only: RwSignal<bool>) {
    if HASH_DONE.with(|h| h.replace(true)) {
        return;
    }
    let Some(line) = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .and_then(|h| line_of_hash(&h))
    else {
        return;
    };
    fn again(
        outline: Rc<Vec<OutlineEntry>>,
        items_only: RwSignal<bool>,
        line: usize,
        round: u32,
        was: Option<(i32, i32)>,
    ) {
        if was.is_some_and(|w| w != scrolled_to()) {
            return;
        }
        let only = items_only.try_get_untracked().unwrap_or(false);
        if !scroll_to_line(&outline, line, only) || round >= 8 {
            return;
        }
        let at = scrolled_to();
        set_timeout(
            move || again(outline, items_only, line, round + 1, Some(at)),
            std::time::Duration::from_millis(250),
        );
    }
    again(outline, items_only, line, 0, None);
}

fn doc_body(
    v: Value,
    items_only: RwSignal<bool>,
    ed: DocEdit,
    version: Memo<u64>,
    shown_rev: Memo<u64>,
    can_write: bool,
    declared: bool,
) -> AnyView {
    let s = store();
    let file = v["file"].as_str().unwrap_or("").to_string();
    let parts = v["parts"].as_array().cloned().unwrap_or_default();
    let outline = doc_outline(&v);
    let focus = move || {
        s.route
            .with(|r| r.item.clone())
            .and_then(|i| s.index.with(|x| x.find(&i).map(|r| r.id.clone())))
    };
    let code_file = !file.ends_with(".md") && !file.ends_with(".markdown");
    let editable = !code_file && can_write;
    let DocEdit {
        editing,
        referring,
        draft,
    } = ed;
    let file2 = file.clone();
    // The headings a new list or table may end the section of.
    let headings: Vec<String> = outline.iter().map(|e| e.text.clone()).collect();
    let written = written_by_line(&parts);
    // The outline's heading scrolled to last, `aria-current` until it is out of view.
    let at_heading = RwSignal::new(None::<usize>);
    // Where the selected item is: the bar offers to show it while it is out of view.
    let spot = RwSignal::new(Spot::Absent);
    let measure = move || {
        let now = spot_now();
        if spot.try_get_untracked().is_some_and(|was| was != now) {
            spot.try_set(now);
        }
    };
    Effect::new(move |_| {
        let _ = focus();
        let _ = items_only.get();
        request_animation_frame(measure);
    });
    {
        let outline = outline.clone();
        on_doc_scroll(move || {
            measure();
            let Some(Some(line)) = at_heading.try_get_untracked() else {
                return;
            };
            let Some(d) = web_sys::window().and_then(|w| w.document()) else {
                return;
            };
            let items_only = items_only.try_get_untracked().unwrap_or(false);
            let shown = (outline.iter().find(|e| e.line == line))
                .and_then(|e| heading_target(&d, e, items_only))
                .is_some_and(|h| in_band(&d, &h));
            if !shown {
                at_heading.try_set(None);
            }
        });
    }
    view! {
        <div class="doc-wrap">
            <div class="doc-bar">
                <span class="path" title=file.clone()>{icon(Icon::File)}<bdi>{file.clone()}</bdi></span>
                <label class="check"><input type="checkbox" prop:checked=move || items_only.get() on:change=move |ev| items_only.set(event_target_checked(&ev))/>"Items only"</label>
                {move || (ed.busy() && version.get() != shown_rev.get()).then(|| view! {
                    <span class="notice" role="status">"Changed meanwhile: shown when you finish"</span>
                })}
                {(editable).then(|| view! {
                    <button class="sm" on:click=move |_| referring.update(|o| *o = !*o) aria-expanded=move || referring.get().to_string()
                        title="Write a reference, a list kept by a query, or a table into the document (tyr ref FILE)">{icon(Icon::Reference)}"Insert reference…"</button>
                })}
                {move || {
                    // Shown only while the selected item is out of view; hidden, it keeps
                    // the bar's layout and is out of the tab order.
                    let sp = spot.get();
                    let away = matches!(sp, Spot::Above | Spot::Below);
                    let name = focus().and_then(|id| s.index.with(|x| x.find(&id).map(Row::name))).unwrap_or_default();
                    let (arrow, side) = if sp == Spot::Above { ("↑", "above") } else { ("↓", "below") };
                    let label = format!("Show the selected item {name}, {side} (L)");
                    view! {
                        <button class="sm ghost to-focus" style:visibility=if away { "visible" } else { "hidden" }
                            title=label.clone() aria-label=label on:click=move |_| { show_selected(); }>
                            {icon(Icon::LocateFixed)}<bdi class="to-focus-name">{name}</bdi><span class="to-focus-dir" aria-hidden="true">{arrow}</span>
                        </button>
                    }
                }}
            </div>
            {doc_fields(&v, &file, declared)}
            {move || referring.get().then(|| { let f = file2.clone(); view! { <div class="pad">{crate::build::refer_form(f.clone(), format!("Write into {f}"), None, crate::build::Kind::Reference, headings.clone(), move || referring.set(false))}</div> } })}
            <div class="doc-grid" style=crate::panes::style(&[Pane::Outline])>
                <nav class="outline" id="outline" aria-label="Outline" class:closed=move || !crate::panes::is_open(Pane::Outline)
                    class:drawer=move || crate::panes::is_drawer(Pane::Outline)>
                    {crate::panes::rail(Pane::Outline)}
                    <div class="outline-head"><span>"Outline"</span>{crate::panes::close_button(Pane::Outline)}</div>
                    // A heading scrolls the document to it and changes nothing else: not
                    // the selection, the address or the history. Its address (`#lN`) is
                    // for a new tab or a copied link, which scrolls there when opened.
                    {outline.into_iter().map(|e| {
                        let (line, after, text) = (e.line, e.after, e.text.clone());
                        let tip = text.clone();
                        let hidden = move || items_only.get() && after.is_none();
                        view! {
                            <a href=format!("#l{line}") class=format!("o{}", e.level)
                                class:dim=hidden
                                title=move || if hidden() { format!("{tip} (hidden by Items only)") } else { tip.clone() }
                                aria-current=move || (at_heading.get() == Some(line)).then_some("location")
                                on:click=move |ev| {
                                    if ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.button() != 0 { return; }
                                    ev.prevent_default();
                                    if scroll_to_heading(&e, items_only.get_untracked()) {
                                        at_heading.set(Some(line));
                                    }
                                }>{text}</a>
                        }
                    }).collect_view()}
                </nav>
                <Splitter pane=Pane::Outline/>
                <div class="doc" on:click=follow_refs>
                    {parts.into_iter().map(|p| {
                        let line = p["line"].as_u64().unwrap_or(0);
                        if let Some(t) = p["text"].as_str() {
                            let html = if code_file { format!("<pre class=\"code\"><code>{}</code></pre>", crate::md::escape(t)) } else { markdown_read(t, false, Read::Prose) };
                            if !editable {
                                return view! { <div class="prose md" id=format!("l{line}") class:hidden=move || items_only.get() inner_html=html></div> }.into_any();
                            }
                            let (f, t, hash) = (file.clone(), t.to_string(), p["hash"].as_str().map(str::to_string));
                            return view! {
                                <div class="prose editable" id=format!("l{line}") class:hidden=move || items_only.get()>
                                    {move || if editing.get() == Some(line) {
                                        crate::build::prose_editor(f.clone(), line, hash.clone(), t.clone(), draft, move || editing.set(None))
                                    } else {
                                        let (html, t) = (html.clone(), t.clone());
                                        view! {
                                            <button class="sm ghost edit-prose" title="Edit this text (tyr doc FILE --replace)"
                                                on:click=move |_| { draft.set(t.clone()); editing.set(Some(line)); }>{icon(Icon::Pencil)}"Edit"</button>
                                            <div class="md" inner_html=html></div>
                                        }.into_any()
                                    }}
                                </div>
                            }.into_any();
                        }
                        if let Some(t) = p.get("table") {
                            // A `<tyr-table>`: its rows as they are now, as the TUI shows them;
                            // a row a reference names can be taken out alone (Unlist).
                            let named = named_rows(t);
                            let remove = editable.then(|| remove_block(file.clone(), line, "table", t["written"].as_u64().unwrap_or(0) as usize));
                            let unlist = (editable && named.iter().any(|(id, _)| !id.is_empty())).then(|| {
                                let rows = named.iter().filter(|(id, _)| !id.is_empty()).map(|(id, name)| view! {
                                    <span class="named-row"><bdi>{name.clone()}</bdi>{remove_entry(file.clone(), line, id.clone(), name.clone())}</span>
                                }).collect_view();
                                view! { <div class="named-rows" title="Rows a reference names: take one out of the table alone">{rows}</div> }
                            });
                            return view! { <div class="doc-table" id=format!("l{line}")>
                                {remove}
                                <div class="md" inner_html=table_html(t)></div>
                                {unlist}
                            </div> }.into_any();
                        }
                        let it = &p["item"];
                        let name = it["item"].as_str().unwrap_or("").to_string();
                        let ty = it["type"].as_str().unwrap_or("").to_string();
                        let obsolete = it["obsolete"].as_bool().unwrap_or(false);
                        let listed = p["listed"].as_bool().unwrap_or(false);
                        // The text with its own heading, at its level, as the TUI shows it.
                        // Its id as `doc` gives it, so that its buttons do not wait for the
                        // index; none for another project's item.
                        let id = doc_item_id(it);
                        let what = if id.is_empty() { Read::Other } else { Read::Item(&id) };
                        let html = markdown_read(it["text"].as_str().unwrap_or(""), false, what);
                        // The values the document's layout places, as `doc` gives them.
                        // The margin is empty, as in the TUI, when the layout places the id
                        // elsewhere and nothing on the left; the key when `doc` gives none.
                        let laid = Laid::from(&it["placed"]);
                        let label = if it.get("placed").is_some() {
                            laid.left.iter().map(|(_, v)| crate::edit::value_text(v)).collect::<Vec<_>>().join(" · ")
                        } else {
                            name.clone()
                        };
                        let tip = format!("{name} · {ty}");
                        // A row of its own above the margin and the text, so that the key
                        // stands beside the item's first line, as in the TUI.
                        let before = laid.before.clone();
                        let id2 = id.clone();
                        let n2 = name.clone();
                        // Its text, or a field, edited in place (ADR 0027): only its own body
                        // is built again when an editor opens or closes.
                        let ed_here = crate::edit::InPlace::new(&id, !listed);
                        let id7 = id.clone();
                        // The text is edited in place, as in Browse (`text_editor`); the
                        // fields and links beside it, in the inspector. An item listed here
                        // (also written elsewhere) is edited where it is written.
                        let writable = can_write && !id.is_empty() && !listed;
                        // A listed item: out of this list (`tyr ref FILE ITEM --remove --line N`), or,
                        // found by its query, the list whole (`--remove --line N`).
                        let unlist = (editable && listed && !id.is_empty()).then(|| {
                            if p["found"].as_bool() == Some(true) {
                                remove_block(file.clone(), line, "list", written.get(&line).copied().unwrap_or(0))
                            } else {
                                remove_entry(file.clone(), line, id.clone(), name.clone())
                            }
                        });
                        let edit_button = writable.then(|| {
                            let id6 = id.clone();
                            ed_here.button(name.clone(), Signal::derive(move || focus().as_deref() == Some(id6.as_str())))
                        });
                        let body = move || ed_here.editor().unwrap_or_else(|| laid_body(html.clone(), &laid, obsolete, &id7));
                        // Anywhere on the item selects it; references in its text follow
                        // their target instead (`follow_refs` above).
                        view! {
                            <div class="doc-item" class:focused=move || focus().as_deref() == Some(id2.as_str()) class:listed=listed id=format!("l{line}")
                                class:obsolete=obsolete
                                on:click=move |ev| {
                                    let on_link = ev.target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                                        .is_some_and(|e| e.closest("a, button, [data-item], .doc-item-body.editing").ok().flatten().is_some());
                                    if !on_link && selecting() { crate::shell::focus_in_place(&n2) }
                                }>
                                {laid_line(&before, "before", &id)}
                                <div class="margin">
                                    <span class="key" title=tip>{label}</span>
                                    {(!id.is_empty()).then(|| marks(&id))}
                                    {edit_button}
                                    {unlist}
                                </div>
                                {body}
                            </div>
                        }.into_any()
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
    .into_any()
}

/// A button that removes the list or table on `line` of the document `file`, whole (`tyr
/// ref FILE --remove --line N`), after a second click.
fn remove_block(file: String, line: u64, what: &'static str, written: usize) -> AnyView {
    let armed = RwSignal::new(false);
    let confirm = capitalized(&tyr_core::refs::removal(what, written));
    view! {
        <span class="remove-ref">
            {move || if armed.get() {
                let f = file.clone();
                view! {
                    <button class="sm danger" on:click=move |ev| {
                        ev.stop_propagation();
                        armed.set(false);
                        crate::edit::write("ref", json!({"from": f, "remove": true, "line": line}), "Removed", |_| {});
                    }>{confirm.clone()}</button>
                    <button class="sm" on:click=move |ev| { ev.stop_propagation(); armed.set(false) }>"Keep"</button>
                }.into_any()
            } else {
                view! {
                    <button class="sm ghost" title=format!("Remove this {what} from the document, its rows with it (tyr ref FILE --remove --line {line})")
                        on:click=move |ev| { ev.stop_propagation(); armed.set(true) }>{icon(Icon::Trash)}{format!("Remove {what}…")}</button>
                }.into_any()
            }}
        </span>
    }
    .into_any()
}

/// The words with their first letter in capitals.
fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The rows of a table (as `doc` gives it) that a reference names: each item's id (empty
/// for an item of another project or none) and name.
pub fn named_rows(t: &Value) -> Vec<(String, String)> {
    (t["rows"].as_array().into_iter().flatten())
        .filter(|r| r["named"] == true)
        .map(|r| {
            let it = &r["item"];
            let name = (it["item"].as_str().or(r["text"].as_str())).unwrap_or("");
            (doc_item_id(it), name.to_string())
        })
        .collect()
}

/// For each list's line, how many of its entries a reference names (`listed`, not
/// `found`): the written references removing the list takes along.
pub fn written_by_line(parts: &[Value]) -> std::collections::HashMap<u64, usize> {
    let mut m = std::collections::HashMap::new();
    for p in parts {
        if p["listed"] == true && p["found"] != true && p.get("table").is_none() {
            *m.entry(p["line"].as_u64().unwrap_or(0)).or_insert(0) += 1;
        }
    }
    m
}

/// A button that takes the item `id` out of the document's list on `line` (`tyr ref FILE
/// ITEM --remove --line N`), not out of its other lists or tables; the list goes too when
/// it was its last entry.
fn remove_entry(file: String, line: u64, id: String, name: String) -> AnyView {
    view! {
        <button class="sm ghost edit-item" title=format!("Take {name} out of this list (tyr ref FILE {name} --remove --line {line})")
            on:click=move |ev| {
                ev.stop_propagation();
                crate::edit::write("ref", json!({"from": file, "to": [id], "remove": true, "line": line}), "Removed", |_| {});
            }>{icon(Icon::X)}"Unlist"</button>
    }
    .into_any()
}

/// The id of an item of `doc`'s answer (`item_text` gives it), or empty for an item of
/// another project: this project's operations do not write it.
fn doc_item_id(it: &Value) -> String {
    match (it.get("project"), it["id"].as_str()) {
        (None, Some(id)) => id.to_string(),
        _ => String::new(),
    }
}

fn check() -> AnyView {
    let s = store();
    // Not the route: a row chosen does not draw the list again.
    let wait = Memo::new(move |_| s.check_wait());
    let tab = RwSignal::new(false);
    // Only the problems in an item (by id) or a file, as an agent pointed at them.
    let only = RwSignal::new(None::<(Option<String>, Option<String>, String)>);
    Effect::new(move |_| {
        if let Some(Pick::Problems { item, file, label }) = s.pick.get() {
            s.pick.set(None);
            tab.set(false);
            only.set(Some((item, file, label)));
        }
    });
    let coverage = LocalResource::new(move || {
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
                    Some(Some(Err(e))) => view! { <p class="error-text">{e.message}</p> }.into_any(),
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
                if d.is_empty() {
                    return empty_state(Icon::Ok, "No problems", "The check finds nothing to fix.").into_any();
                }
                let groups = [("error", "Errors"), ("warning", "Warnings")];
                groups.into_iter().map(|(sev, label)| {
                    let list: Vec<_> = d.iter().filter(|x| (x.severity == "error") == (sev == "error")).cloned().collect();
                    (!list.is_empty()).then(|| view! {
                        <section>
                            <h2>{label}<span class="count">{list.len()}</span></h2>
                            <ul class="diags">{list.into_iter().map(|x| {
                                let item = x.item_name().and_then(|id| s.index.with_untracked(|i| i.find(&id).cloned()));
                                let target = item.as_ref().map(|r| r.name());
                                let file = x.file.clone();
                                let at = format!("{}:{}", x.file, x.line);
                                // The row goes to its item, else to its file.
                                view! {
                                    <li class=format!("diag {}", x.severity) on:click=move |_| {
                                        if !selecting() { return; }
                                        match &target {
                                            Some(n) => s.focus_row(n),
                                            None => { let mut r = s.route.get_untracked(); r.persp = Persp::Document; r.file = Some(file.clone()); r.item = None; s.go(r); }
                                        }
                                    }>
                                        <span class="sev">{icon(if x.severity == "error" { Icon::Error } else { Icon::Warning })}</span>
                                        <span class="msg">{item.map(|r| item_chip(r.name(), r.title()))}{x.message.clone()}</span>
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

fn coverage_view(v: Value) -> AnyView {
    let rules = v["rules"].as_array().cloned().unwrap_or_default();
    view! {
        <table class="coverage">
            <thead><tr><th>"Rule"</th><th>"Covered"</th><th></th><th>"Not covered"</th></tr></thead>
            <tbody>{rules.into_iter().map(|r| {
                let pct = r["percent"].as_f64().unwrap_or(100.0);
                let missing = r["uncovered"].as_array().cloned().unwrap_or_default();
                view! {
                    <tr>
                        <td>{r["rule"].as_str().unwrap_or("").to_string()}</td>
                        <td class="num">{format!("{}/{}", r["covered"], r["total"])}</td>
                        <td><div class="bar" title=format!("{pct:.0} %")><div class="fill" class:full={pct >= 100.0} style=format!("width:{pct}%")></div></div></td>
                        <td>{missing.iter().map(|m| item_chip(name_of(m), m["title"].as_str().unwrap_or("").to_string())).collect_view()}</td>
                    </tr>
                }
            }).collect_view()}</tbody>
        </table>
    }
    .into_any()
}

/// The rows of a hunk side by side, by its lines' `op`: an unchanged line on both sides,
/// a run of removed lines beside the run of added lines that follows it, row by row, the
/// longer one's rest beside nothing. Each row: the line on the old side, on the new.
pub fn pair_rows(ops: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let mut k = 0;
    while k < ops.len() {
        match ops[k] {
            "delete" | "insert" => {
                let start = k;
                while k < ops.len() && ops[k] == "delete" {
                    k += 1;
                }
                let dels: Vec<usize> = (start..k).collect();
                let mid = k;
                while k < ops.len() && ops[k] == "insert" {
                    k += 1;
                }
                let ins: Vec<usize> = (mid..k).collect();
                for r in 0..dels.len().max(ins.len()) {
                    rows.push((dels.get(r).copied(), ins.get(r).copied()));
                }
            }
            _ => {
                rows.push((Some(k), Some(k)));
                k += 1;
            }
        }
    }
    rows
}

/// A line of a diff's text as runs of words, each with whether it changed: the line's
/// segments when it changed and has any, else its text as one unchanged run.
fn line_segments(l: &Value) -> Vec<(String, bool)> {
    let op = l["op"].as_str().unwrap_or("equal");
    match l["segments"].as_array() {
        Some(segs) if op != "equal" && !segs.is_empty() => segs
            .iter()
            .map(|sg| {
                (
                    sg["text"].as_str().unwrap_or("").to_string(),
                    sg["changed"].as_bool().unwrap_or(false),
                )
            })
            .collect(),
        _ => vec![(l["text"].as_str().unwrap_or("").to_string(), false)],
    }
}

/// A line of a diff's text: its words, the changed ones marked, in one span beside the
/// sign, so that the marks stay inline and wrap with the text.
fn diff_line(l: &Value) -> AnyView {
    let runs = line_segments(l)
        .into_iter()
        .map(|(t, changed)| {
            if changed {
                view! { <mark>{t}</mark> }.into_any()
            } else {
                view! { <span>{t}</span> }.into_any()
            }
        })
        .collect_view();
    view! { <span class="dt">{runs}</span> }.into_any()
}

/// A hunk of a diff's text: inline, a line under the other, or old beside new.
fn diff_hunk(h: &Value, side: bool) -> AnyView {
    let lines = h["lines"].as_array().cloned().unwrap_or_default();
    let sign = |op: &str| match op {
        "insert" => "+",
        "delete" => "−",
        _ => " ",
    };
    if !side {
        return view! {
            <div class="hunk">{lines.into_iter().map(|l| {
                let op = l["op"].as_str().unwrap_or("equal").to_string();
                view! { <div class=format!("dl {op}")><span class="sign">{sign(&op)}</span>{diff_line(&l)}</div> }
            }).collect_view()}</div>
        }
        .into_any();
    }
    let ops: Vec<&str> = lines
        .iter()
        .map(|l| l["op"].as_str().unwrap_or("equal"))
        .collect();
    let cell = |k: Option<usize>, old: bool| {
        match k {
        Some(k) => {
            let op = ops[k];
            // An unchanged line on both sides; a changed one on its own side.
            let shown = if op == "equal" { "equal" } else { op };
            view! { <div class=format!("dl {shown}")><span class="sign">{sign(op)}</span>{diff_line(&lines[k])}</div> }.into_any()
        }
        None => view! { <div class="dl none" aria-hidden="true" title=if old { "added" } else { "removed" }></div> }.into_any(),
    }
    };
    view! {
        <div class="hunk side">{pair_rows(&ops).into_iter().map(|(a, b)| view! { {cell(a, true)}{cell(b, false)} }).collect_view()}</div>
    }
    .into_any()
}

/// Whether diffs are shown side by side now: as chosen, else when the diff is wide; never
/// in a narrow window.
pub fn diff_side_now() -> bool {
    let s = store();
    !narrow_window()
        && s.diff_side
            .get_untracked()
            .unwrap_or(s.diff_wide.get_untracked())
}

/// The window is narrower than the layout that stacks the panes.
fn narrow_window() -> bool {
    web_sys::window()
        .and_then(|w| w.inner_width().ok())
        .and_then(|w| w.as_f64())
        .is_some_and(|w| w < f64::from(crate::panes::STACKED))
}

/// Show diffs side by side or inline, and keep the choice.
pub fn set_diff_side(side: bool) {
    let s = store();
    s.diff_side.set(Some(side));
    crate::state::save(
        crate::state::DIFF_SIDE_KEY,
        if side { "side" } else { "inline" },
    );
}

/// Show a diff's text as rich text or as Markdown, and keep the choice.
pub fn set_diff_rich(rich: bool) {
    store().diff_rich.set(rich);
    crate::state::save(
        crate::state::DIFF_TEXT_KEY,
        if rich { "rich" } else { "markdown" },
    );
}

/// Unchanged lines around a change of the text that the Markdown view shows, as `tyr diff`.
const CONTEXT: usize = 3;

/// Arguments for `diff` that give each item's whole text: a rich diff compares blocks
/// that 3 lines of context would cut.
pub fn whole_texts(args: &Value) -> Value {
    let mut a = args.clone();
    if let Some(o) = a.as_object_mut() {
        o.insert("context".into(), json!(1_000_000));
    }
    a
}

/// A diff read with [`whole_texts`] made as `tyr diff` gives it: each item's text's
/// hunks with 3 lines of context, computed as the server does, and its whole texts kept
/// in `old` and `new` for the rich text.
pub fn with_texts(mut v: Value) -> Value {
    for d in v["items"].as_array_mut().into_iter().flatten() {
        let Some(lines) = d["text"]["hunks"].as_array().map(|h| {
            h.iter()
                .flat_map(|h| h["lines"].as_array().cloned().unwrap_or_default())
                .collect::<Vec<Value>>()
        }) else {
            continue;
        };
        let side = |keep: &str| {
            (lines.iter())
                .filter(|l| l["op"] == "equal" || l["op"] == keep)
                .map(|l| l["text"].as_str().unwrap_or(""))
                .collect::<Vec<&str>>()
                .join("\n")
        };
        let (old, new) = (side("delete"), side("insert"));
        let opts = tyr_core::diff::Options {
            context: CONTEXT,
            ignore_whitespace: false,
        };
        let hunks = tyr_core::diff::hunks(&old, &new, &opts);
        d["text"]["hunks"] = serde_json::to_value(hunks).unwrap_or_default();
        d["text"]["old"] = old.into();
        d["text"]["new"] = new.into();
    }
    v
}

/// An item's text as rich text: its blocks compared ([`crate::rdiff`]), drawn as HTML in
/// one piece; a note with a way to the Markdown when only the Markdown changed.
fn rich_text(d: &Value, side: bool) -> AnyView {
    let what = match (d["item"]["project"].as_str(), d["item"]["id"].as_str()) {
        (None, Some(id)) => Read::Item(id),
        _ => Read::Other,
    };
    let leaves = |k: &str| crate::shell::markdown_leaves(d["text"][k].as_str().unwrap_or(""), what);
    let hunks = crate::rdiff::compare(&leaves("old"), &leaves("new"), CONTEXT);
    let html: String = hunks
        .iter()
        .map(|h| crate::rdiff::hunk_html(h, side))
        .collect();
    let note = (!crate::rdiff::reads_otherwise(&hunks)).then(|| {
        view! {
            <p class="diff-note">"Only the Markdown changed, not what it shows."
                <button class="sm" on:click=move |_| set_diff_rich(false)>"Markdown"</button></p>
        }
    });
    view! { {note}<div class="diff-text md rdiff" on:click=follow_refs inner_html=html></div> }
        .into_any()
}

/// A diff as `tyr diff` gives it: per item the change, fields, links and the text by
/// words, inline or side by side, as rich text or as Markdown.
pub fn diff_view(v: &Value, side: bool, rich: bool) -> AnyView {
    let items = v["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return view! { <p class="muted">"No changes to items."</p> }.into_any();
    }
    items
        .into_iter()
        .map(|d| {
            let change = d["change"].as_str().unwrap_or("").to_string();
            let fields = d["fields"].as_array().cloned().unwrap_or_default();
            let links = d["links"].as_array().cloned().unwrap_or_default();
            let hunks = d["text"]["hunks"].as_array().cloned().unwrap_or_default();
            let moved = d["moved"]["to"].as_str().map(|t| format!("moved from {} to {t}", d["moved"]["from"].as_str().unwrap_or("")));
            view! {
                <div class="diff-item">
                    <div class="diff-head">
                        <span class=format!("change c-{change}")>{change.clone()}</span>
                        {item_chip(name_of(&d["item"]), d["item"]["title"].as_str().unwrap_or("").to_string())}
                        <span class="ltitle">{d["item"]["title"].as_str().unwrap_or("").to_string()}</span>
                        {moved.map(|m| view! { <span class="muted">{m}</span> })}
                        {d["formatting_only"].as_bool().unwrap_or(false).then(|| view! { <span class="muted">"formatting only"</span> })}
                    </div>
                    {(!fields.is_empty()).then(|| view! {
                        <table class="diff-fields">{fields.into_iter().map(|f| {
                            // A value of any type (a web link too), or the values a list lost and gained.
                            let side = |v: &Value, list: &Value| (!v.is_null()).then(|| crate::edit::value_text(v))
                                .or_else(|| list.as_array().map(|a| a.iter().map(crate::edit::value_text).collect::<Vec<_>>().join(", ")));
                            let old = side(&f["old"], &f["removed"]);
                            let new = side(&f["new"], &f["added"]);
                            view! { <tr><td class="muted">{f["name"].as_str().unwrap_or("").to_string()}</td><td><del>{old}</del></td><td>"→"</td><td><ins>{new}</ins></td></tr> }
                        }).collect_view()}</table>
                    })}
                    {(!links.is_empty()).then(|| view! {
                        <ul class="diff-links">{links.into_iter().map(|l| {
                            let ch = l["change"].as_str().unwrap_or("").to_string();
                            let target = l["item"].as_object().map(|_| name_of(&l["item"])).unwrap_or_else(|| l["target"].as_str().unwrap_or("").chars().take(8).collect());
                            view! { <li class=format!("c-{ch}")>{format!("{ch} link {} → ", l["type"].as_str().unwrap_or(""))}<strong>{target}</strong></li> }
                        }).collect_view()}</ul>
                    })}
                    {(!hunks.is_empty()).then(|| if rich {
                        // Not redrawn when another project changes (`markdown_leaves` follows them).
                        untrack(|| rich_text(&d, side))
                    } else {
                        view! { <div class="diff-text">{hunks.iter().map(|h| diff_hunk(h, side)).collect_view()}</div> }.into_any()
                    })}
                </div>
            }
        })
        .collect_view()
        .into_any()
}

/// Whether a diff shows no change: no item, or items marked unchanged.
pub fn no_change(d: &Value) -> bool {
    d["items"]
        .as_array()
        .is_none_or(|items| items.iter().all(|i| i["change"] == "unchanged"))
}

/// A diff loaded on demand: `args` for the `diff` operation, `None` shows nothing.
fn diff_panel(args: Signal<Option<Value>>) -> AnyView {
    diff_panel_with(args, by_revision(), Signal::stored(false), |_, _| None)
}

/// A diff's key that moves with every change to the project: read again on each.
fn by_revision() -> Signal<String> {
    let s = store();
    Signal::derive(move || s.rev.get().to_string())
}

/// The key of a diff of one item, `target` (`None`: not among the project's items) at
/// revision `rev`: it moves when the item's text, fields, links or file change, and with
/// every revision for an item the index does not hold (another project's).
pub fn diff_key(target: Option<&Row>, rev: u64) -> String {
    match target {
        Some(r) => format!("{} {}", r.hash, r.file),
        None => format!("revision {rev}"),
    }
}

/// What a diff panel shows, from the arguments its answer was read with (`read`: `None`
/// before the first answer, `Some(None)` when no diff was asked) and those `wanted` now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffShown {
    /// The answer: it was read for the arguments wanted.
    Answer,
    /// "Comparing…": the answer is not read yet, or is for other arguments (the row chosen
    /// before), or nothing is chosen while the choice is `waiting`.
    Comparing,
    /// "No change chosen".
    NoneChosen,
}

/// What a diff panel shows (`DiffShown`): never an answer read for other arguments than
/// those wanted, so that a row chosen never shows the diff of the row chosen before.
pub fn diff_shown(
    read: Option<Option<&Value>>,
    wanted: Option<&Value>,
    waiting: bool,
) -> DiffShown {
    match (read, wanted) {
        (Some(Some(a)), Some(w)) if a == w => DiffShown::Answer,
        (_, None) if waiting => DiffShown::Comparing,
        (Some(_), None) => DiffShown::NoneChosen,
        _ => DiffShown::Comparing,
    }
}

/// Whether a diff's part goes back to its top as what it shows goes from `was` (`None`:
/// the panel just drawn) to `now`: another row chosen, or none, or a panel drawn anew in a
/// part that stays (Review's, after a row whose target is shown as it is now); not the
/// same row read again.
pub fn back_to_top(was: Option<Option<&Value>>, now: Option<&Value>) -> bool {
    was != Some(now)
}

/// Scroll the part holding the diff `panel` (Log's and Impact's diff, Review's card) to
/// its top when another row is chosen (`back_to_top`); a rescan keeps where it is. Not
/// generic, unlike `diff_panel_with`: one copy in the app.
fn top_on_another_row(args: Signal<Option<Value>>, panel: NodeRef<leptos::html::Div>) {
    Effect::new(move |was: Option<Option<Value>>| {
        let now = args.get();
        if back_to_top(was.as_ref().map(Option::as_ref), now.as_ref())
            && let Some(part) = panel.get_untracked().and_then(|p| p.parent_element())
        {
            part.set_scroll_top(0);
        }
        now
    });
}

/// A diff, with what `extra` adds for the arguments it was read with and its answer: in
/// place of the diff when that has no change, after it otherwise. Read again when `args`,
/// `keyed` (what the diff shows changed) or the history moves; while the arguments read
/// with are not those wanted (another row chosen), it says it compares (`diff_shown`), as
/// it does while nothing is chosen and the choice `waiting` (for the project's items).
fn diff_panel_with(
    args: Signal<Option<Value>>,
    keyed: Signal<String>,
    waiting: Signal<bool>,
    extra: impl Fn(&Value, &Value) -> Option<AnyView> + Copy + Send + Sync + 'static,
) -> AnyView {
    let s = store();
    // The project, not the whole address: choosing a row also moves the focus.
    let project = Memo::new(move |_| s.route.with(|r| r.project.clone()));
    let d = LocalResource::new(move || {
        let p = project.get();
        let a = args.get();
        // What it shows changed; a commit changes what "uncommitted" or HEAD shows.
        let _ = (keyed.get(), s.vcs_rev.get());
        async move {
            match a {
                Some(a) => {
                    let r = api::read(&p, "diff", whole_texts(&a)).await;
                    Some((a, r.map(with_texts)))
                }
                None => None,
            }
        }
    });
    // Wide enough to show old beside new: measured as drawn and as the window changes.
    let panel = NodeRef::<leptos::html::Div>::new();
    let narrow = RwSignal::new(narrow_window());
    // Tolerant of a panel gone before a frame it asked for: the signals may be disposed.
    let measure = move || {
        let n = narrow_window();
        if narrow.try_get_untracked().is_some_and(|was| was != n) {
            narrow.try_set(n);
        }
        if let Some(el) = panel.try_get_untracked().flatten() {
            let wide = el.client_width() >= 900;
            if s.diff_wide.get_untracked() != wide {
                s.diff_wide.set(wide);
            }
        }
    };
    let h = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || h.remove());
    Effect::new(move |_| {
        if panel.get().is_some() {
            measure();
        }
    });
    top_on_another_row(args, panel);
    // And again, once drawn, as a list's share or a pane beside the perspective moves it.
    Effect::new(move |_| {
        let _ = (
            crate::panes::layout(),
            s.panes.log_share.get(),
            s.panes.impact_share.get(),
            s.panes.review_list_share.get(),
        );
        let cb = wasm_bindgen::closure::Closure::once_into_js(measure);
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(wasm_bindgen::JsCast::unchecked_ref(&cb));
        }
    });
    let side = Memo::new(move |_| !narrow.get() && s.diff_side.get().unwrap_or(s.diff_wide.get()));
    let rich = s.diff_rich;
    // A memo: the diff is drawn again only when what is shown changes, not with every
    // change to the address or the items that `args` and `waiting` follow (it would lose
    // the pane's scroll and what is unfolded).
    let shown = Memo::new(move |_| {
        let w = args.get();
        d.with(|r| {
            let at = r.as_ref().map(|r| r.as_ref().map(|(a, _)| a));
            diff_shown(at, w.as_ref(), waiting.get())
        })
    });
    view! {
        <div class="diff" node_ref=panel>
            {move || {
                match (shown.get(), d.get()) {
                (DiffShown::Answer, Some(Some((a, Ok(v))))) => {
                    let empty = no_change(&v);
                    let text = !empty && v["items"].as_array().is_some_and(|i| i.iter().any(|d| d["text"]["hunks"].as_array().is_some_and(|h| !h.is_empty())));
                    let bar = text.then(|| view! {
                        <div class="diff-bar">
                            <div class="seg" role="group" aria-label="How the text is shown">
                                <button class:active=move || rich.get() aria-pressed=move || rich.get().to_string() title="The text as it reads, the changed words marked (v)"
                                    on:click=move |_| set_diff_rich(true)>"Rich text"</button>
                                <button class:active=move || !rich.get() aria-pressed=move || (!rich.get()).to_string() title="The Markdown as written in the file (v)"
                                    on:click=move |_| set_diff_rich(false)>"Markdown"</button>
                            </div>
                            <div class="seg layout" role="group" aria-label="How the diff is laid out">
                                <button class:active=move || !side.get() aria-pressed=move || (!side.get()).to_string() title="Old and new text, a line under the other (s)"
                                    on:click=move |_| set_diff_side(false)>"Inline"</button>
                                <button class:active=move || side.get() aria-pressed=move || side.get().to_string() title="Old text beside the new (s)"
                                    on:click=move |_| set_diff_side(true)>{icon(Icon::SideBySide)}"Side by side"</button>
                            </div>
                        </div>
                    });
                    match (extra(&a, &v), empty) {
                        (Some(x), true) => x,
                        (x, _) => view! { {bar}{move || diff_view(&v, side.get(), rich.get())}{x} }.into_any(),
                    }
                }
                (DiffShown::Answer, Some(Some((_, Err(e))))) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                (DiffShown::NoneChosen, _) => empty_state(Icon::Review, "No change chosen", "Choose one in the list to see what changed, word by word.").into_any(),
                _ => crate::shell::loading_block("Comparing…"),
            }}}
        </div>
    }
    .into_any()
}

/// Impact's changed items in groups, as the TUI shows them: added, modified, removed, then
/// those whose links' review fingerprints alone changed; each with its heading and count.
pub fn impact_groups(changed: &[Value]) -> Vec<(String, Vec<Value>)> {
    [
        ("added", "Added"),
        ("modified", "Modified"),
        ("removed", "Removed"),
        ("reviewed", "Reviewed"),
    ]
    .into_iter()
    .map(|(g, title)| {
        let list: Vec<Value> = changed
            .iter()
            .filter(|c| c["change"] == g)
            .cloned()
            .collect();
        (format!("{title} ({})", list.len()), list)
    })
    .collect()
}

/// Impact's changed items' ids in the order its list shows them (`impact_groups`).
pub fn impact_order(changed: &[Value]) -> Vec<String> {
    (impact_groups(changed).into_iter())
        .flat_map(|(_, list)| list)
        .map(|c| c["item"]["id"].as_str().unwrap_or("").to_string())
        .collect()
}

/// The focused item, as a list perspective matches it to its rows (by id).
#[derive(Debug, Clone, PartialEq)]
pub enum Focus {
    /// The address names no item.
    None,
    /// The item's id; a name the project's items do not hold, as it is.
    Id(String),
    /// The address's name (a key, an id or a prefix) while the project's items are not
    /// read: only a full id can be matched yet.
    Pending(String),
}

/// The focus the address's `name` gives against `index`, once it holds the project shown
/// (`here`). Before, only a full id can be matched; after the items' read `failed`, the
/// name is taken as it is (no endless wait: the first row is chosen, as for an unknown name).
pub fn focus_of(name: Option<&str>, index: &Index, here: bool, failed: bool) -> Focus {
    let Some(n) = name else {
        return Focus::None;
    };
    match (here, failed) {
        (true, _) => Focus::Id(
            index
                .find(n)
                .map_or_else(|| n.to_string(), |r| r.id.clone()),
        ),
        (false, true) => Focus::Id(n.to_string()),
        (false, false) => Focus::Pending(n.to_string()),
    }
}

/// The row a list perspective chooses, given each row's item (`ids`), the row chosen
/// (when still listed), the focused item and the place of the row chosen last (`prev`):
/// the chosen row while it is the focused item's or the focused item has none; else the
/// focused item's first row; else the row now at `prev` (the next one, after the row
/// chosen left the list: a link marked reviewed), or the last; else the first row; the
/// last two then take the focus (`true`). A focus still pending gets the row of the item
/// it names by id, else keeps the row chosen, else waits: `None`, as for an empty list.
pub fn row_for(
    ids: &[&str],
    chosen: Option<usize>,
    focus: &Focus,
    prev: Option<usize>,
) -> Option<(usize, bool)> {
    if ids.is_empty() {
        return None;
    }
    let chosen = chosen.filter(|&c| c < ids.len());
    let (focus, pending) = match focus {
        Focus::None => (None, false),
        Focus::Id(f) => (Some(f.as_str()), false),
        Focus::Pending(n) => (Some(n.as_str()), true),
    };
    let here = focus.and_then(|f| ids.iter().position(|i| *i == f));
    Some(match (chosen, here) {
        (Some(c), Some(_)) if Some(ids[c]) == focus => (c, false),
        (_, Some(k)) => (k, false),
        (Some(c), None) => (c, false),
        (None, None) if pending => return None,
        (None, None) => (prev.map_or(0, |p| p.min(ids.len() - 1)), true),
    })
}

/// The focused item (the route names it by key, id or prefix): `focus_of`.
fn focus() -> Focus {
    let s = store();
    let name = s.route.with(|r| r.item.clone());
    // This project's read failed (`checked` says whose), not one shown before.
    let failed = s.reading.with(|w| matches!(w, Wait::Failed(_)))
        && s.checked
            .with(|(p, w)| *p == s.project() && matches!(w, Wait::Failed(_)));
    s.index
        .with(|i| focus_of(name.as_deref(), i, s.index_here(), failed))
}

/// An item's id where the project's items are read, else the name as it is (the index
/// may still be another project's).
fn id_here(name: &str) -> String {
    let s = store();
    if !s.index_here() {
        return name.to_string();
    }
    s.index.with_untracked(|i| {
        i.find(name)
            .map_or_else(|| name.to_string(), |r| r.id.clone())
    })
}

/// The row Impact chooses, given each row's item (`ids`), the item of the row chosen
/// (`pointed`, by id where the items are read) and the focus: none while an item an
/// agent pointed at, focused, waits for its list (another base), else `row_for`.
pub fn impact_row(ids: &[&str], pointed: Option<&str>, focus: &Focus) -> Option<(usize, bool)> {
    let at = pointed.and_then(|c| ids.iter().position(|i| *i == c));
    if at.is_none()
        && let Focus::Id(f) | Focus::Pending(f) = focus
        && pointed == Some(f.as_str())
    {
        return None;
    }
    row_for(ids, at, focus, None)
}

/// The links to review (`list`, as `review --list` answers) without `item`'s link of type
/// `ty` to `target` (ids), the one just marked reviewed; `None` when it is not listed.
pub fn without_link(list: &Value, item: &str, ty: &str, target: &str) -> Option<Value> {
    let links = list["links"].as_array()?;
    let same =
        |l: &Value| l["item"]["id"] == item && l["type"] == ty && l["target"]["id"] == target;
    if !links.iter().any(same) {
        return None;
    }
    let mut left = list.clone();
    left["links"] = links.iter().filter(|l| !same(l)).cloned().collect();
    Some(left)
}

/// What waits for review in another project, as `review --list` gives it in `elsewhere`:
/// the line the Review list shows, the command that lists it there (the link's title), and
/// where the link goes, to that project's Review with the first link chosen; none when the
/// project is not served.
#[derive(Debug, Clone, PartialEq)]
pub struct Elsewhere {
    pub text: String,
    pub command: String,
    pub to: Option<(crate::state::Route, Pick)>,
}

/// The lines for `elsewhere` of the list `v`, in its order, each project by its name.
pub fn elsewhere(v: &Value, served: &[ServedProject]) -> Vec<Elsewhere> {
    let entries = v["elsewhere"].as_array().cloned().unwrap_or_default();
    entries
        .iter()
        .map(|e| {
            let id = e["project"].as_str().unwrap_or("");
            let name = e["name"].as_str().unwrap_or(id);
            let n = e["links"].as_array().map_or(0, Vec::len);
            let text = format!("{}.", tyr_core::api::review::waiting(n, name));
            let first = &e["links"][0];
            let to = served
                .iter()
                .any(|p| p.id == id && p.unavailable.is_none())
                .then(|| {
                    let pick = Pick::Link {
                        item: first["item"]["id"].as_str().unwrap_or("").to_string(),
                        link_type: first["type"].as_str().unwrap_or("").to_string(),
                        target: first["target"]["id"].as_str().unwrap_or("").to_string(),
                    };
                    (review_at(id, name_of(&first["item"])), pick)
                });
            Elsewhere {
                text,
                command: e["command"].as_str().unwrap_or("").to_string(),
                to,
            }
        })
        .collect()
}

/// Review in `project` with `item` focused.
fn review_at(project: &str, item: String) -> crate::state::Route {
    crate::state::Route {
        project: project.to_string(),
        persp: Persp::Review,
        item: Some(item),
        file: None,
        q: None,
    }
}

/// Where link `l` of item `this` (both as `show` gives them, the item shown in project
/// `here`) is reviewed, when it has a review state: Review in the project the link is
/// written in, the item it is written in focused and the link chosen. None without a
/// state, or when that project is not served or not available (`served`: the ids of those that are).
pub fn review_place(
    this: &Value,
    l: &Value,
    served: &[String],
    here: &str,
) -> Option<(crate::state::Route, Pick)> {
    l["review"].as_str()?;
    let (project, item, target) = if l["outgoing"] != false {
        (this["project"].as_str(), this, &l["item"])
    } else {
        (l["item"]["project"].as_str(), &l["item"], this)
    };
    let project = project.unwrap_or(here);
    if project != here && !served.iter().any(|p| p == project) {
        return None;
    }
    let pick = Pick::Link {
        item: item["id"].as_str().unwrap_or("").to_string(),
        link_type: l["type"].as_str().unwrap_or("").to_string(),
        target: target["id"].as_str().unwrap_or("").to_string(),
    };
    Some((review_at(project, name_of(item)), pick))
}

/// The Review list's lines for what waits for review in other projects, each with a link
/// to that project's Review.
fn elsewhere_view(v: &Value) -> AnyView {
    let s = store();
    let served = s
        .hello
        .with_untracked(|h| h.as_ref().map(|h| h.projects.clone()).unwrap_or_default());
    elsewhere(v, &served)
        .into_iter()
        .map(|e| {
            let go = e.to.map(|(to, pick)| {
                let href = to.url();
                view! {
                    <a href=href title=e.command.clone() on:click=move |ev| {
                        if crate::shell::opens_elsewhere(&ev) { return; }
                        ev.prevent_default();
                        s.pick.set(Some(pick.clone()));
                        s.go(to.clone());
                    }>"Review there →"</a>
                }
            });
            view! { <p class="review-elsewhere muted">{icon(Icon::External)}<span>{e.text}</span>{go}</p> }
        })
        .collect_view()
        .into_any()
}

/// The Review list's intro: how to mark a link reviewed, with its key only where it can
/// be (a read-only project says why in the card instead).
pub(crate) fn review_intro(writable: bool) -> &'static str {
    if writable {
        "A link becomes suspect when its target changes. Read both items and the change, then mark it reviewed (R). Agents' changes to requirements show up here first."
    } else {
        "A link becomes suspect when its target changes. Read both items and the change, then mark it reviewed. Agents' changes to requirements show up here first."
    }
}

fn review() -> AnyView {
    let s = store();
    // Read with the project, also for the count in the top bar: not again here.
    let list = s.review;
    let chosen = RwSignal::new(None::<Value>);
    // A link an agent pointed at: chosen once the list is read.
    Effect::new(move |_| {
        let Some(Pick::Link {
            item,
            link_type,
            target,
        }) = s.pick.get()
        else {
            return;
        };
        let v = match list.get() {
            Some(Ok(v)) => v,
            // Not to be chosen the next time Review opens.
            Some(Err(_)) => return s.pick.set(None),
            None => return,
        };
        // Read tracked: the list of a change may come before its items, which may hold
        // the names pointed at.
        let id = |n: &str| {
            s.index
                .with(|i| i.find(n).map_or_else(|| n.to_string(), |r| r.id.clone()))
        };
        let (from, to) = (id(&item), id(&target));
        let found = v["links"].as_array().and_then(|ls| {
            ls.iter()
                .find(|l| {
                    l["item"]["id"] == from.as_str()
                        && l["type"] == link_type.as_str()
                        && l["target"]["id"] == to.as_str()
                })
                .cloned()
        });
        // Not found while the items are behind the project: wait for them.
        let behind = s
            .served()
            .is_some_and(|p| s.index.with(|i| i.revision) < p.revision);
        if found.is_none() && behind {
            return;
        }
        s.pick.set(None);
        match found {
            Some(l) => {
                s.focus_row(l["item"]["id"].as_str().unwrap_or(""));
                chosen.set(Some(l));
            }
            None => s.toast(
                format!("{item} {link_type} → {target} no longer waits for review"),
                false,
            ),
        }
    });
    // The row of the focused item, else the one that took the place of the row chosen
    // last (marked reviewed), else the first, chosen (`row_for`). The list is read after
    // the project's items: while they are another project's, so may the list be (Back
    // into another project).
    let last = StoredValue::new(None::<usize>);
    // No row chosen yet as the address's item waits for the project's items.
    let waiting = Signal::derive(move || {
        chosen.with(Option::is_none) && matches!(focus(), Focus::Pending(_))
    });
    Effect::new(move |_| {
        let Some(Ok(v)) = list.get() else { return };
        let focus = focus();
        if !s.index_here() {
            return;
        }
        let links = v["links"].as_array().cloned().unwrap_or_default();
        let ids: Vec<&str> = links
            .iter()
            .map(|l| l["item"]["id"].as_str().unwrap_or(""))
            .collect();
        let at =
            chosen.with_untracked(|c| c.as_ref().and_then(|c| links.iter().position(|l| l == c)));
        if let Some((k, take)) = row_for(&ids, at, &focus, last.get_value()) {
            last.set_value(Some(k));
            if at != Some(k) {
                chosen.set(Some(links[k].clone()));
            }
            if take {
                s.follow_row(ids[k]);
            }
        }
    });
    // Choosing a link focuses the item being reviewed: the item pane shows it.
    let choose = move |l: Value| {
        s.focus_row(l["item"]["id"].as_str().unwrap_or(""));
        chosen.set(Some(l));
    };
    // j k ↑ ↓ choose the next link or the one before, as a click on its row does.
    steps_list(Persp::Review, move |down| {
        // The list may still be another project's, as for `row_for`.
        if !s.index_here() {
            return false;
        }
        let links = list.with_untracked(|v| match v {
            Some(Ok(v)) => v["links"].as_array().cloned().unwrap_or_default(),
            _ => Vec::new(),
        });
        let at = chosen
            .try_with_untracked(|c| c.as_ref().and_then(|c| links.iter().position(|l| l == c)))
            .flatten();
        let Some(k) = stepped(links.len(), at, down) else {
            return false;
        };
        choose(links[k].clone());
        scroll_active("review-list");
        true
    });
    // The target as it is now: in place of a diff with no change, else folded under it.
    // Taken from the arguments the diff was read with, so the two always match.
    let target_shown = move |a: &Value, d: &Value| {
        let body = target_now(a["item"].as_str().unwrap_or("").to_string());
        if no_change(d) {
            Some(view! { <p class="muted">"No change since the review: the item as it is now."</p>{body} }.into_any())
        } else {
            Some(view! { <details class="target-now"><summary>"The item as it is now"</summary>{body}</details> }.into_any())
        }
    };
    // Why no change can be shown, with the target then shown as it is now: the TUI's words
    // (`no_diff_reason`), not a diff's error. The same reason for another target shows it.
    let why = Memo::new(move |_| {
        chosen.with(|c| {
            let l = c.as_ref()?;
            let t = l["target"]["id"].as_str().unwrap_or("").to_string();
            no_diff_why(l).map(|w| (w, t))
        })
    });
    let has_chosen = Memo::new(move |_| chosen.with(Option::is_some));
    // A memo: the same link read again from the list is not compared again.
    let args = Memo::new(move |_| {
        chosen.get().map(|l| {
            let mut a = json!({"item": l["target"]["id"].as_str().unwrap_or("")});
            if let Some(c) = l["reviewed_version"]["id"].as_str() {
                a["base"] = json!(c);
            }
            a
        })
    });
    // The diff shows the target since the review: read again when the target changed
    // (its hash, or its file), not for every change to the project, such as the write
    // marking a link. A target the project's items do not hold follows every change.
    let keyed = Memo::new(move |_| {
        let Some(t) = args.with(|a| {
            a.as_ref()
                .and_then(|a| a["item"].as_str().map(str::to_string))
        }) else {
            return String::new();
        };
        s.index.with(|i| diff_key(i.find(&t), s.rev.get()))
    });
    view! {
        <div class="split" style=crate::panes::Share::ReviewList.style()>
            <div class="pad list-pane" id="review-list" tabindex="0" role="region" aria-label="Links to review">
                {move || match list.get() {
                    None => crate::shell::loading_block("Reading links to review…"),
                    Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                    Some(Ok(v)) => {
                        let links = v["links"].as_array().cloned().unwrap_or_default();
                        let others = elsewhere_view(&v);
                        if links.is_empty() {
                            return view! {
                                {empty_state(Icon::Ok, "No links to review", "A link shows here when the item it points to changes.")}
                                {others}
                            }.into_any();
                        }
                        view! {
                            <h2>{if links.len() == 1 { "1 link to review".to_string() } else { format!("{} links to review", links.len()) }}</h2>
                            <p class="muted">{review_intro(crate::edit::writable())}</p>
                            {others}
                            <ul class="queue">{links.into_iter().map(|l| {
                                let l2 = l.clone();
                                let l3 = l.clone();
                                let state = l["state"].as_str().unwrap_or("").to_string();
                                let active = {
                                    let l = l.clone();
                                    move || chosen.with(|c| c.as_ref() == Some(&l))
                                };
                                view! {
                                    <li class:active=active on:click=move |_| choose(l2.clone())>
                                        // The keys focus their item and choose the link, as the row does.
                                        <span class="keys" on:click=move |_| choose(l3.clone())>
                                            {item_chip(name_of(&l["item"]), l["item"]["title"].as_str().unwrap_or("").to_string())}
                                            <span class="ltype">{l["type"].as_str().unwrap_or("").to_string()}</span>
                                            {item_chip(name_of(&l["target"]), l["target"]["title"].as_str().unwrap_or("").to_string())}
                                        </span>
                                        <span class="ltitle" title=l["target"]["title"].as_str().unwrap_or("").to_string()>{l["target"]["title"].as_str().unwrap_or("").to_string()}</span>
                                        <span class=format!("state {state}")>{state.clone()}</span>
                                    </li>
                                }
                            }).collect_view()}</ul>
                        }.into_any()
                    }
                }}
            </div>
            // Outside the list's closure, as the cards' separator: a drag survives a rescan.
            <crate::panes::ShareSplitter which=crate::panes::Share::ReviewList/>
            // The item and its changed target, one card above the other as in the TUI, each
            // scrolling on its own: the list scrolls without them.
            <div class="review-cards">
                {move || chosen.get().map(|l| {
                    let row = l["item"]["id"].as_str().and_then(|i| s.index.with(|x| x.find(i).cloned()));
                    view! {
                        <section class="rcard item-card" id="review-item-card" aria-label="The item being reviewed"
                            style=move || format!("--share: {}%", s.panes.review_share.get())>
                            <div class="rcard-head">
                                <span class="muted">"Reviewing"</span>
                                {item_chip(name_of(&l["item"]), l["item"]["title"].as_str().unwrap_or("").to_string())}
                                <span class="ltype">{l["type"].as_str().unwrap_or("").to_string()}</span>
                                {item_chip(name_of(&l["target"]), l["target"]["title"].as_str().unwrap_or("").to_string())}
                            </div>
                            <div class="rcard-body" tabindex="0">
                                {match row {
                                    Some(r) => item_body(&r, None),
                                    None => view! { <p class="muted">"The item is not loaded."</p> }.into_any(),
                                }}
                            </div>
                        </section>
                    }
                })}
                // Outside the cards' closure: a drag or the keyboard focus survives another
                // row chosen or a rescan.
                {move || has_chosen.get().then(|| view! { <crate::panes::ShareSplitter/> })}
                <section class="rcard changed-card" aria-label="The linked item">
                    {move || chosen.get().map(|l| {
                        let writable = crate::edit::writable();
                        let (i, t, ty) = (
                            l["item"]["id"].as_str().unwrap_or("").to_string(),
                            l["target"]["id"].as_str().unwrap_or("").to_string(),
                            l["type"].as_str().unwrap_or("").to_string(),
                        );
                        let busy = RwSignal::new(false);
                        view! {
                            <div class="rcard-head">
                                <h3 class="rcard-what">{review_heading(&l)}</h3>
                                {l["reviewed_version"]["summary"].as_str().map(|c| view! { <span class="muted rcard-at" title=format!("Reviewed at: {c}")>{format!("Reviewed at: {c}")}</span> })}
                                {(!writable).then(crate::edit::read_only_badge)}
                                {writable.then(|| view! { <button class="primary sm" id="mark-reviewed" aria-disabled=move || busy.get().to_string() aria-busy=move || busy.get().to_string()
                                    on:click=move |_| {
                                        if busy.get_untracked() { return; }
                                        busy.set(true);
                                        let (i2, t2, ty2) = (i.clone(), t.clone(), ty.clone());
                                        crate::edit::mark_reviewed(&i, &t, &ty, move |marked| {
                                            busy.try_set(false);
                                            if marked { marked_reviewed(&i2, &ty2, &t2) }
                                        })
                                    }
                                    title="The link still holds: tyr review ITEM --to TARGET (R)">{move || busy.get().then(crate::icons::spinner)}"Mark reviewed (R)"</button> })}
                            </div>
                            // Read-only: why, and the command that marks it, in place of the
                            // button; `R` says the same.
                            {(!writable).then(|| {
                                let name = |x: &serde_json::Value| x["key"].as_str().or(x["short_id"].as_str()).unwrap_or("").to_string();
                                // The target with its project, as `review` there names an item
                                // of its externals (a key there may name one of its own).
                                let target = match l["target"]["project"].as_str() {
                                    Some(p) => format!("{p}:{}", name(&l["target"])),
                                    None => name(&l["target"]),
                                };
                                let item = name(&l["item"]);
                                crate::edit::read_only_why(Some((&item, &target))).map(|why| crate::edit::read_only_note(why, "mark-reviewed-note"))
                            })}
                        }
                    })}
                    <div class="rcard-body" tabindex="0">{move || match why.get() {
                        Some((w, t)) => view! {
                            <p class="warn why">{sentence(w)}</p>
                            <p class="muted">"The target as it is now:"</p>
                            {target_now(t)}
                        }.into_any(),
                        None => diff_panel_with(args.into(), keyed.into(), waiting, target_shown),
                    }}</div>
                </section>
            </div>
        </div>
    }
    .into_any()
}

/// Once the write answers that the link is reviewed, it leaves the list at once: the
/// effect choosing Review's row takes the next one, without waiting for the list to be
/// read again (it follows the change, and corrects this when another write came between).
fn marked_reviewed(item: &str, ty: &str, target: &str) {
    let s = store();
    let left = s.review.with_untracked(|l| match l {
        Some(Ok(v)) => without_link(v, item, ty, target),
        _ => None,
    });
    if let Some(v) = left {
        s.review_count
            .set(v["links"].as_array().map_or(0, Vec::len));
        s.review.set(Some(Ok(v)));
    }
}

/// Why the target of link `l` (as `review --list` gives it) is shown as it is now, and
/// not as a change since its review: the core's words, as the TUI says them, from whether
/// the target's history can be read (`history`).
pub fn no_diff_why(l: &Value) -> Option<&'static str> {
    tyr_core::api::review::no_diff_reason(
        l["state"].as_str().unwrap_or(""),
        !l["reviewed_version"].is_null(),
        l["history"].as_bool().unwrap_or(false),
    )
}

/// A phrase as a sentence: its first letter in capitals, a full stop after it.
pub fn sentence(phrase: &str) -> String {
    let mut c = phrase.chars();
    c.next().map_or_else(String::new, |f| {
        format!("{}{}.", f.to_uppercase(), c.as_str())
    })
}

/// Item `id` as it is now: as Browse shows it while the project's items hold it (drawn
/// again as its row changes), else (an item of another project) from `show`.
fn target_now(id: String) -> AnyView {
    let s = store();
    let row = {
        let id = id.clone();
        Memo::new(move |_| s.index.with(|x| x.find(&id).cloned()))
    };
    let held = Memo::new(move |_| row.with(Option::is_some));
    view! {
        {move || if held.get() {
            view! { {move || row.get().map(|r| item_body(&r, None))} }.into_any()
        } else {
            shown_now(id.clone())
        }}
    }
    .into_any()
}

/// Item `id` as `show` gives it now: an item the project's items do not hold.
fn shown_now(id: String) -> AnyView {
    let s = store();
    let shown = LocalResource::new(move || {
        let (p, id) = (s.project(), id.clone());
        let _ = s.rev.get();
        async move { api::read(&p, "show", json!({"item": id})).await }
    });
    let body = move || match shown.get() {
        None => crate::shell::loading_block("Loading…"),
        Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
        Some(Ok(v)) => {
            let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
            let status = v["fields"]["status"].as_str().map(|st| {
                let c = format!("status s-{st}");
                view! { <span class=c>{st.to_string()}</span> }
            });
            let name = v["key"]
                .as_str()
                .map_or_else(|| text("short_id"), str::to_string);
            view! {
                <div class="item-meta">
                    <span class="key">{name}</span>
                    <span class="type">{text("type")}</span>
                    {status}
                    {v["project"].as_str().map(|p| view! { <span class="muted">{p.to_string()}</span> })}
                </div>
                <h1 class="item-title">{text("title")}</h1>
                <div class="md" on:click=follow_refs inner_html=markdown(&text("data"), true)></div>
            }
            .into_any()
        }
    };
    view! { {body} }.into_any()
}

/// The Review card's heading for link `l`, from its state: an unreviewed link's target is
/// not reviewed yet; a suspect one's changed since the review.
pub fn review_heading(l: &Value) -> String {
    let target = name_of(&l["target"]);
    if l["state"] == "unreviewed" {
        format!("{target}, not reviewed yet")
    } else if l["reviewed_version"].is_null() {
        format!("{target}, changed since the review")
    } else {
        format!("{target} since the review")
    }
}

fn impact() -> AnyView {
    let s = store();
    let base = RwSignal::new(String::new());
    let typed = RwSignal::new(String::new());
    let res = LocalResource::new(move || {
        let p = s.route.with(|r| r.project.clone());
        let b = base.get();
        let _ = (s.rev.get(), s.vcs_rev.get());
        async move {
            let args = if b.is_empty() {
                json!({})
            } else {
                json!({"base": b})
            };
            // With its project: the answer kept while another is read may be another's.
            let r = api::read(&p, "impact", args).await;
            (p, r)
        }
    });
    // The answer for the project shown.
    let shown = Memo::new(move |_| s.route.with(|r| r.project.clone()));
    let here = move || {
        (res.get())
            .filter(|(p, _)| shown.with(|s| s == p))
            .map(|(_, r)| r)
    };
    let chosen = RwSignal::new(None::<String>);
    // An item's changes an agent pointed at: that item, since that base.
    Effect::new(move |_| {
        if let Some(Pick::Change { item, base: b }) = s.pick.get() {
            s.pick.set(None);
            let b = b.unwrap_or_default();
            typed.set(b.clone());
            base.set(b);
            s.focus_row(&item);
            // Rows are chosen by id.
            chosen.set(Some(id_here(&item)));
        }
    });
    // The changed item focused, else the first, chosen (`row_for`).
    Effect::new(move |_| {
        let Some(Ok(v)) = here() else { return };
        let changed = v["changed"].as_array().cloned().unwrap_or_default();
        let ids: Vec<String> = changed
            .iter()
            .map(|c| {
                let id = c["item"]["id"].as_str().unwrap_or("");
                s.index
                    .with_untracked(|i| i.find(id).map_or(id.to_string(), |r| r.id.clone()))
            })
            .collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let focus = focus();
        // The row chosen, by id: an agent may have pointed at an item by its name before
        // the project's items were read.
        let pointed = chosen.with_untracked(|c| c.as_deref().map(id_here));
        if let Some((k, take)) = impact_row(&ids, pointed.as_deref(), &focus) {
            if chosen.with_untracked(|c| c.as_deref() != Some(ids[k])) {
                chosen.set(Some(ids[k].to_string()));
            }
            if take {
                s.follow_row(ids[k]);
            }
        }
    });
    // j k ↑ ↓ choose the next changed item or the one before, in the order shown, as a
    // click on its row does.
    steps_list(Persp::Impact, move |down| {
        let ids: Vec<String> = res
            .try_with_untracked(|r| match r {
                Some((p, Ok(v))) if shown.with_untracked(|s| s == p) => {
                    impact_order(v["changed"].as_array().map_or(&[][..], Vec::as_slice))
                }
                _ => Vec::new(),
            })
            .unwrap_or_default();
        // By id: an agent may have pointed at an item by its key before the items were read.
        let at = chosen
            .try_get_untracked()
            .flatten()
            .map(|c| id_here(&c))
            .and_then(|c| ids.iter().position(|i| *i == c));
        let Some(k) = stepped(ids.len(), at, down) else {
            return false;
        };
        s.focus_row(&ids[k]);
        chosen.set(Some(ids[k].clone()));
        scroll_active("impact-list");
        true
    });
    // No row chosen yet as the address's item waits for the project's items.
    let waiting = Signal::derive(move || {
        chosen.with(Option::is_none) && matches!(focus(), Focus::Pending(_))
    });
    let args = Signal::derive(move || {
        chosen.get().map(|id| {
            let b = base.get();
            if b.is_empty() {
                json!({"item": id})
            } else {
                json!({"item": id, "base": b})
            }
        })
    });
    view! {
        <div class="split" style=crate::panes::Share::Impact.style()>
            <div class="pad list-pane" id="impact-list" tabindex="0" role="region" aria-label="Changes">
                <form class="base" on:submit=move |ev| { ev.prevent_default(); base.set(typed.get_untracked().trim().to_string()); }>
                    <label>"Changes since "<input type="text" placeholder="HEAD (a branch, tag or commit)" prop:value=move || typed.get() on:input=move |ev| typed.set(event_target_value(&ev))/></label>
                    <button type="submit" class="sm">"Compare"</button>
                </form>
                {move || match here() {
                    None => crate::shell::loading_block("Loading…"),
                    Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                    Some(Ok(v)) => {
                        let changed = v["changed"].as_array().cloned().unwrap_or_default();
                        let affected = v["affected"].as_array().cloned().unwrap_or_default();
                        let notes = v["notes"].as_array().cloned().unwrap_or_default();
                        view! {
                            <h2>{format!("Impact: changes since {}", v["base"].as_str().unwrap_or("HEAD"))}</h2>
                            {changed.is_empty().then(|| view! { <p class="muted">"No item changed."</p> })}
                            {impact_groups(&changed).into_iter().map(|(title, list)| {
                                (!list.is_empty()).then(|| view! {
                                    <h3>{title}</h3>
                                    <ul class="queue">{list.into_iter().map(|c| {
                                        let id = c["item"]["id"].as_str().unwrap_or("").to_string();
                                        let id2 = id.clone();
                                        view! { <li class:active=move || chosen.get().as_deref() == Some(id2.as_str()) on:click=move |_| { s.focus_row(&id); chosen.set(Some(id.clone())); }>
                                            {item_chip(name_of(&c["item"]), c["item"]["title"].as_str().unwrap_or("").to_string())}
                                            <span class="ltitle">{c["item"]["title"].as_str().unwrap_or("").to_string()}</span>
                                        </li> }
                                    }).collect_view()}</ul>
                                })
                            }).collect_view()}
                            {(!affected.is_empty()).then(|| view! {
                                <h3>{format!("Affected downstream ({})", affected.len())}</h3>
                                <ul class="queue">{affected.into_iter().map(|a| {
                                    let via = format!("via {} ({})", a["via"].as_str().map_or_else(|| name_of(&a["via"]), str::to_string), a["link"].as_str().unwrap_or(""));
                                    let n = name_of(&a["item"]);
                                    view! { <li on:click=move |_| if selecting() { s.focus_row(&n) }>{item_chip(name_of(&a["item"]), a["item"]["title"].as_str().unwrap_or("").to_string())}<span class="ltitle">{a["item"]["title"].as_str().unwrap_or("").to_string()}</span><span class="muted">{via}</span></li> }
                                }).collect_view()}</ul>
                            })}
                            {notes.into_iter().map(|n| view! { <p class="muted">{n.as_str().unwrap_or("").to_string()}</p> }).collect_view()}
                        }.into_any()
                    }
                }}
            </div>
            <crate::panes::ShareSplitter which=crate::panes::Share::Impact/>
            <div class="pad diff-pane" tabindex="0" role="region" aria-label="Diff">{diff_panel_with(args, by_revision(), waiting, |_, _| None)}</div>
        </div>
    }
    .into_any()
}

/// Commits listed, and looked at, a page at most: as the TUI reads them.
const LOG_PAGE: usize = 50;
const LOG_DEPTH: usize = 300;

/// The Log's pages read: the commits, newest first, and where the history goes on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogPages {
    /// Whether the first page was read.
    pub read: bool,
    pub commits: Vec<Value>,
    /// The `next` of the last page: the history goes on.
    pub next: Option<String>,
    /// When the oldest commit looked at was made.
    pub read_to: Option<String>,
}

impl LogPages {
    fn ids(commits: &[Value]) -> Vec<&str> {
        commits.iter().filter_map(|c| c["id"].as_str()).collect()
    }

    /// The first page read (again): the pages read stay when they start with its
    /// commits, a change of files that left the history as it was.
    pub fn first(&self, page: &Value) -> LogPages {
        let commits = page["commits"].as_array().cloned().unwrap_or_default();
        if self.read && Self::ids(&self.commits).starts_with(&Self::ids(&commits)) {
            return self.clone();
        }
        LogPages {
            read: true,
            commits,
            next: page["next"].as_str().map(str::to_string),
            read_to: page["read_to"].as_str().map(str::to_string),
        }
    }

    /// The next page added, when it is the one asked for (`from`, the `next` it was read
    /// with): one read for pages since replaced is dropped.
    pub fn older(&self, from: &str, page: &Value) -> Option<LogPages> {
        if self.next.as_deref() != Some(from) {
            return None;
        }
        let mut p = self.clone();
        p.commits
            .extend(page["commits"].as_array().cloned().unwrap_or_default());
        p.next = page["next"].as_str().map(str::to_string);
        if let Some(d) = page["read_to"].as_str() {
            p.read_to = Some(d.to_string());
        }
        Some(p)
    }

    /// What the note under the list says: how far back the history was read and how many
    /// items the commits listed changed, or that it was read to its beginning.
    pub fn note(&self) -> String {
        if self.next.is_none() {
            return "The beginning of the history.".to_string();
        }
        let mut items: Vec<&str> = (self.commits.iter())
            .filter_map(|c| c["changed"].as_array())
            .flatten()
            .filter_map(|c| c["item"]["id"].as_str())
            .collect();
        items.sort_unstable();
        items.dedup();
        let n = items.len();
        let date = self
            .read_to
            .as_deref()
            .map_or("", |d| &d[..d.len().min(10)]);
        format!(
            "History read back to {date} · {n} changed item{}",
            if n == 1 { "" } else { "s" }
        )
    }
}

fn log() -> AnyView {
    let s = store();
    // The uncommitted changes, read again as files change (depth 0: no commit read).
    let wt = LocalResource::new(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = (s.rev.get(), s.vcs_rev.get());
        async move { api::read(&p, "log", json!({"depth": 0})).await }
    });
    // The history's first page, read again only as the history changes (a commit, a
    // checkout); the pages read stay while it starts with the same commit.
    let res = LocalResource::new(move || {
        let p = s.route.with(|r| r.project.clone());
        let _ = s.vcs_rev.get();
        async move { api::read(&p, "log", json!({"limit": LOG_PAGE, "depth": LOG_DEPTH})).await }
    });
    let pages = RwSignal::new(LogPages::default());
    let reading = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if let Some(Ok(v)) = res.get() {
            pages.update(|p| *p = p.first(&v));
        }
    });
    let show_older = move |_| {
        let Some(from) = pages.with_untracked(|p| p.next.clone()) else {
            return;
        };
        if reading.get_untracked() {
            return;
        }
        reading.set(true);
        failed.set(None);
        let p = s.route.with_untracked(|r| r.project.clone());
        leptos::task::spawn_local(async move {
            let r = api::read(
                &p,
                "log",
                json!({"limit": LOG_PAGE, "depth": LOG_DEPTH, "next": from}),
            )
            .await;
            // The view may be gone: then nothing waits for the answer.
            let _ = reading.try_set(false);
            match r {
                Ok(v) => {
                    let _ = pages.try_update(|p| {
                        if let Some(n) = p.older(&from, &v) {
                            *p = n;
                        }
                    });
                }
                Err(e) => {
                    let _ = failed.try_set(Some(e.message));
                }
            }
        });
    };
    // None: nothing chosen; Some(None): uncommitted changes; Some(Some(id)): a commit.
    let chosen = RwSignal::new(None::<Option<String>>);
    // The uncommitted changes chosen, then committed: nothing chosen.
    Effect::new(move |_| {
        if let Some(Ok(v)) = wt.get()
            && v["working_tree"].as_array().is_none_or(Vec::is_empty)
            && chosen.get_untracked() == Some(None)
        {
            chosen.set(None);
        }
    });
    // Nothing chosen: the first row is, as in the TUI (the uncommitted changes when there
    // are any, else the last commit), once both reads are in.
    Effect::new(move |_| {
        let Some(Ok(w)) = wt.get() else { return };
        let first = pages.with(|p| {
            p.commits
                .first()
                .map(|c| c["id"].as_str().unwrap_or("").to_string())
        });
        if chosen.get_untracked().is_some() || res.with(|r| !matches!(r, Some(Ok(_)))) {
            return;
        }
        if w["working_tree"].as_array().is_some_and(|a| !a.is_empty()) {
            chosen.set(Some(None));
        } else if let Some(id) = first.filter(|i| !i.is_empty()) {
            chosen.set(Some(Some(id)));
        }
    });
    // j k ↑ ↓ choose the next row or the one before, as a click on it does.
    steps_list(Persp::Log, move |down| {
        // The rows drawn: none until the history is read.
        let mut rows: Vec<Option<String>> = Vec::new();
        let listed = res.try_with_untracked(|r| matches!(r, Some(Ok(_)))) == Some(true);
        let uncommitted = listed
            && wt
            .try_with_untracked(|w| {
                matches!(w, Some(Ok(v)) if v["working_tree"].as_array().is_some_and(|a| !a.is_empty()))
            })
            .unwrap_or(false);
        if uncommitted {
            rows.push(None);
        }
        if listed {
            pages.with_untracked(|p| {
                rows.extend(
                    (p.commits.iter()).map(|c| Some(c["id"].as_str().unwrap_or("").to_string())),
                );
            });
        }
        let at = chosen
            .try_get_untracked()
            .flatten()
            .and_then(|c| rows.iter().position(|r| *r == c));
        let Some(k) = stepped(rows.len(), at, down) else {
            return false;
        };
        chosen.set(Some(rows[k].clone()));
        scroll_active("log-list");
        true
    });
    let args = Signal::derive(move || {
        chosen.get().map(|c| match c {
            Some(id) => json!({"commit": id}),
            None => json!({}),
        })
    });
    view! {
        <div class="split" style=crate::panes::Share::Log.style()>
            <div class="pad list-pane" id="log-list" tabindex="0" role="region" aria-label="Commits">
                {move || match res.get() {
                    None => crate::shell::loading_block("Reading history…"),
                    Some(Err(e)) => view! { <p class="error-text">{e.message}</p> }.into_any(),
                    Some(Ok(_)) => {
                        let commits = pages.with(|p| p.commits.clone());
                        view! {
                            <h2>"Log"</h2>
                            <ul class="queue commits">
                                // On its own: a save redraws this row only.
                                {move || {
                                    let wt = wt.get().and_then(Result::ok).map_or(0, |v| {
                                        v["working_tree"].as_array().map_or(0, Vec::len)
                                    });
                                    (wt > 0).then(|| view! {
                                        <li class:active=move || chosen.get() == Some(None) on:click=move |_| chosen.set(Some(None))>
                                            <span class="commit-id">{icon(Icon::Changed)}</span><span class="ltitle">{format!("Uncommitted changes ({})", crate::shell::counted(wt, "item", "items"))}</span>
                                        </li>
                                    })
                                }}
                                {commits.into_iter().map(|c| {
                                    let id = c["id"].as_str().unwrap_or("").to_string();
                                    let id2 = id.clone();
                                    let n = c["changed"].as_array().map_or_else(|| c["changed"].as_u64().unwrap_or(0) as usize, Vec::len);
                                    view! {
                                        <li class:active=move || chosen.get() == Some(Some(id2.clone())) on:click=move |_| chosen.set(Some(Some(id.clone())))>
                                            <span class="commit-id">{c["id"].as_str().unwrap_or("").chars().take(8).collect::<String>()}</span>
                                            <span class="ltitle">{c["summary"].as_str().unwrap_or("").to_string()}</span>
                                            <span class="muted">{format!("{} · {} · {}", c["author"].as_str().unwrap_or(""), c["date"].as_str().unwrap_or("").chars().take(10).collect::<String>(), crate::shell::counted(n, "item", "items"))}</span>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                            <div class="log-more">
                                {move || pages.with(|p| p.next.is_some()).then(|| view! {
                                    <button class="sm" on:click=show_older disabled=move || reading.get() aria-busy=move || reading.get().to_string()>
                                        {move || reading.get().then(crate::icons::spinner)}
                                        {move || if reading.get() { "Reading older history…" } else { "Show older history" }}
                                    </button>
                                })}
                                <span class="muted" aria-live="polite">{move || pages.with(LogPages::note)}</span>
                                {move || failed.get().map(|m| view! { <p class="error-text">{m}</p> })}
                            </div>
                        }.into_any()
                    }
                }}
            </div>
            <crate::panes::ShareSplitter which=crate::panes::Share::Log/>
            <div class="pad diff-pane" tabindex="0" role="region" aria-label="Diff">{diff_panel(args)}</div>
        </div>
    }
    .into_any()
}

/// A document's `<tyr-table>` as HTML, from `doc`'s `table` (its columns and rows): a
/// heading per column, a row per item, its key (or else first) cell a link to the item, a
/// broken reference's row marked; a note where no item matches or the columns are not
/// valid, as in the TUI.
fn table_html(t: &Value) -> String {
    use crate::md::escape;
    let columns: Vec<&str> = t["columns"]
        .as_array()
        .map(|c| c.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let rows = t["rows"].as_array().cloned().unwrap_or_default();
    let note = |n: &str| format!("<p class=\"muted\">{}</p>", escape(n));
    if columns.is_empty() {
        return note("A table without valid columns (see tyr check)");
    }
    if rows.is_empty() {
        return note("No item matches the table");
    }
    let link = columns
        .iter()
        .position(|c| *c == "key")
        .or_else(|| columns.iter().position(|c| *c == "id"))
        .unwrap_or(0);
    let mut out = String::from("<div class=\"table-wrap\"><table><thead><tr>");
    for c in &columns {
        out.push_str(&format!("<th>{}</th>", escape(&tyr_core::refs::heading(c))));
    }
    out.push_str("</tr></thead><tbody>");
    for r in &rows {
        let item = r["item"]["item"].as_str();
        match (item, r["text"].as_str()) {
            (None, Some(target)) => out.push_str(&format!(
                "<tr class=\"broken\" title=\"{}\">",
                escape(&format!("A reference to {target}, which does not exist"))
            )),
            _ if r["item"]["obsolete"].as_bool() == Some(true) => {
                out.push_str("<tr class=\"obsolete\">")
            }
            _ => out.push_str("<tr>"),
        }
        let cells = r["cells"].as_array().cloned().unwrap_or_default();
        for k in 0..columns.len() {
            let c = escape(cells.get(k).and_then(Value::as_str).unwrap_or(""));
            match item {
                Some(i) if k == link && r["item"]["project"].is_null() => out.push_str(&format!(
                    "<td><a class=\"ref\" href=\"?item={}\" data-item=\"{}\">{c}</a></td>",
                    escape(&crate::state::encode(i)),
                    escape(i)
                )),
                _ => out.push_str(&format!("<td>{c}</td>")),
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div>");
    out
}

/// This file's code, for the tests that read it: once it is split, its parts first, then
/// this file, so that what comes before the first `#[cfg(test)]` (here) is all the code.
#[cfg(test)]
pub(crate) const SOURCE: &str = include_str!("views.rs");

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="83779edb-2159-4742-adf9-95a027e1a404" type="unittest">
    /// Check lays out only the problems near the view (`content-visibility: auto`, each
    /// row's height kept once seen), so that a focus move with thousands of problems does
    /// not lay out the whole list again.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn problems_are_laid_out_in_view_only() {
        let css = include_str!("../static/tyr.css");
        let rule = (css.lines())
            .find(|l| l.starts_with(".check-view .diag {"))
            .unwrap_or_default();
        assert!(rule.contains("content-visibility: auto"));
        assert!(rule.contains("contain-intrinsic-size: auto 34px"));
    }

    /// <tyr-item id="f003e9be-3145-453e-b0ea-8f4aed1c6505" type="unittest">
    /// ↑ ↓ (j k) step their own list in Log, Impact and Review, not the tree's items: the
    /// next row or the one before, staying at either end, the first when none is chosen,
    /// none in an empty list; Impact's rows in the order its groups show them.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn keys_step_the_list_shown() {
        for p in [Persp::Log, Persp::Impact, Persp::Review] {
            assert!(steps_own_list(p), "{p:?}");
        }
        for p in [Persp::Browse, Persp::Document, Persp::Check, Persp::Search] {
            assert!(!steps_own_list(p), "{p:?}");
        }
        assert_eq!(stepped(3, Some(0), true), Some(1));
        assert_eq!(stepped(3, Some(2), true), Some(2), "stays at the last");
        assert_eq!(stepped(3, Some(1), false), Some(0));
        assert_eq!(stepped(3, Some(0), false), Some(0), "stays at the first");
        assert_eq!(stepped(3, None, true), Some(0));
        assert_eq!(stepped(3, None, false), Some(0));
        assert_eq!(stepped(3, Some(7), true), Some(0), "a row no longer listed");
        assert_eq!(stepped(0, None, true), None);
        let changed = [
            json!({"change": "reviewed", "item": {"id": "d"}}),
            json!({"change": "modified", "item": {"id": "b"}}),
            json!({"change": "added", "item": {"id": "a"}}),
            json!({"change": "modified", "item": {"id": "c"}}),
        ];
        assert_eq!(impact_order(&changed), ["a", "b", "c", "d"]);
    }

    /// <tyr-item id="8efbbeea-6ac1-496b-a1d9-4f71a70e478b" type="unittest">
    /// Review says, per other project, how many of its links to items here wait for review
    /// there, by the project's name, with a link to its Review choosing the first of them
    /// when it is served, and none when it is not.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_points_at_other_projects() {
        let link = |item: &str| json!({"item": {"id": format!("{item}-id"), "key": item, "project": "a/lib"}, "type": "allocated_to", "target": {"id": "s1", "key": "SYS-1"}, "state": "suspect"});
        let v = json!({"links": [], "elsewhere": [
            {"project": "a/lib", "name": "Library", "command": "tyr --project a/lib review --list", "links": [link("CUS-1"), link("CUS-2")]},
            {"project": "a/gone", "command": "tyr --project a/gone review --list", "links": [link("G-1")]},
        ]});
        let p = |id: &str, unavailable: Option<&str>| ServedProject {
            id: id.into(),
            name: id.into(),
            home: false,
            readonly: false,
            maintained_in: None,
            revision: 1,
            vcs: false,
            review: true,
            unavailable: unavailable.map(str::to_string),
        };
        let lines = elsewhere(&v, &[p("a/lib", None), p("a/gone", Some("missing"))]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "2 links from Library wait for review there.");
        assert_eq!(lines[0].command, "tyr --project a/lib review --list");
        let (to, pick) = lines[0].to.clone().unwrap();
        assert_eq!(to.url(), "/p/a/lib/review?item=CUS-1");
        assert_eq!(
            pick,
            Pick::Link {
                item: "CUS-1-id".into(),
                link_type: "allocated_to".into(),
                target: "s1".into()
            }
        );
        assert_eq!(lines[1].text, "1 link from a/gone waits for review there.");
        assert_eq!(lines[1].to, None);
        assert!(elsewhere(&json!({"links": []}), &[]).is_empty());
    }

    /// <tyr-item id="dc7da50a-b47a-457d-90c1-15d834a7be23" type="unittest">
    /// A link's review state in the item pane goes to its row in Review where the link is
    /// written: here for an outgoing link or one from an item here, in the other project
    /// for one written there when it is served; a link without a state, or written in a
    /// project not served, goes nowhere.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_review_state_goes_to_its_row() {
        let this = json!({"id": "s1", "key": "SYS-1"});
        let served = ["a/home".to_string(), "a/lib".to_string()];
        let at = |l: Value| review_place(&this, &l, &served, "a/home").map(|(r, p)| (r.url(), p));
        let pick = |item: &str, target: &str| Pick::Link {
            item: item.into(),
            link_type: "t".into(),
            target: target.into(),
        };
        let out = json!({"type": "t", "outgoing": true, "item": {"id": "u1", "key": "UP-1"}, "review": "suspect"});
        assert_eq!(
            at(out),
            Some(("/p/a/home/review?item=SYS-1".into(), pick("s1", "u1")))
        );
        let here = json!({"type": "t", "outgoing": false, "item": {"id": "d1", "key": "SW-1"}, "review": "unreviewed"});
        assert_eq!(
            at(here),
            Some(("/p/a/home/review?item=SW-1".into(), pick("d1", "s1")))
        );
        let lib = json!({"type": "t", "outgoing": false, "item": {"id": "c1", "key": "CUS-1", "project": "a/lib"}, "review": "suspect"});
        assert_eq!(
            at(lib),
            Some(("/p/a/lib/review?item=CUS-1".into(), pick("c1", "s1")))
        );
        let gone = json!({"type": "t", "outgoing": false, "item": {"id": "g1", "key": "G-1", "project": "a/gone"}, "review": "suspect"});
        assert_eq!(at(gone), None);
        let current = json!({"type": "t", "outgoing": false, "item": {"id": "d1", "key": "SW-1"}});
        assert_eq!(at(current), None);
    }

    /// <tyr-item id="99d2e30d-d441-4dc4-b055-97891ec01d88" type="unittest">
    /// The Review card's heading says from the link's state whether its target was not
    /// reviewed yet or changed since the review, also when the reviewed version is not
    /// known (a target the history does not hold).
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_heading_from_the_state() {
        let t = json!({"key": "CUS-BRK-2"});
        let l = |state: &str, v: Value| json!({"state": state, "target": t, "reviewed_version": v});
        assert_eq!(
            review_heading(&l("unreviewed", Value::Null)),
            "CUS-BRK-2, not reviewed yet"
        );
        assert_eq!(
            review_heading(&l("suspect", Value::Null)),
            "CUS-BRK-2, changed since the review"
        );
        assert_eq!(
            review_heading(&l("suspect", json!({"id": "abc"}))),
            "CUS-BRK-2 since the review"
        );
    }

    /// <tyr-item id="268cdbda-6c72-46ff-ba64-066f182ce893" type="unittest">
    /// When no change of a link's target can be shown, Review's card gives the TUI's
    /// reason as a sentence instead of reading a diff, from what `review --list` says of
    /// the link: never reviewed; no version control when the target's history cannot be
    /// read (`history` false, also for a target of another project outside any
    /// repository); a version reviewed outside the history; none with the version found.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn why_no_change_is_shown() {
        use tyr_core::api::review::{NEVER, NO_VCS, NOT_IN_HISTORY};
        let home = json!({"key": "SYS-1"});
        let other = json!({"key": "CUS-1", "project": "customer"});
        let l = |state: &str, t: &Value, v: Value, history: bool| json!({"state": state, "target": t, "reviewed_version": v, "history": history});
        let none = || Value::Null;
        for h in [true, false] {
            assert_eq!(no_diff_why(&l("unreviewed", &home, none(), h)), Some(NEVER));
        }
        assert_eq!(
            no_diff_why(&l("suspect", &home, none(), false)),
            Some(NO_VCS)
        );
        assert_eq!(
            no_diff_why(&l("suspect", &home, none(), true)),
            Some(NOT_IN_HISTORY)
        );
        // Another project's target outside any repository: no version control.
        assert_eq!(
            no_diff_why(&l("suspect", &other, none(), false)),
            Some(NO_VCS)
        );
        assert_eq!(
            no_diff_why(&l("suspect", &other, none(), true)),
            Some(NOT_IN_HISTORY)
        );
        let found = json!({"id": "abc"});
        assert_eq!(no_diff_why(&l("suspect", &home, found.clone(), true)), None);
        assert_eq!(no_diff_why(&l("suspect", &other, found, true)), None);
        assert_eq!(
            sentence(NO_VCS),
            "No version control: what changed cannot be shown."
        );
        assert_eq!(sentence(""), "");
    }

    /// <tyr-item id="0a5ecb41-f757-44a2-b6e2-ef5c94398a7d" type="unittest">
    /// A diff panel shows an answer only when it was read for the arguments now wanted:
    /// after another row is chosen it says Comparing… until that row's diff is read, never
    /// the diff of the row chosen before; with nothing chosen it says so, or Comparing…
    /// while the choice waits, and before the first answer it compares.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_diff_only_for_the_row_chosen() {
        let a = json!({"item": "a"});
        let b = json!({"item": "b"});
        let b_since = json!({"item": "b", "base": "v1"});
        assert_eq!(
            diff_shown(Some(Some(&a)), Some(&a), false),
            DiffShown::Answer
        );
        // Another row, or another base: the old answer is not shown.
        assert_eq!(
            diff_shown(Some(Some(&a)), Some(&b), false),
            DiffShown::Comparing
        );
        assert_eq!(
            diff_shown(Some(Some(&b)), Some(&b_since), false),
            DiffShown::Comparing
        );
        assert_eq!(
            diff_shown(Some(None), Some(&b), false),
            DiffShown::Comparing
        );
        assert_eq!(diff_shown(None, Some(&b), false), DiffShown::Comparing);
        // Nothing chosen.
        assert_eq!(diff_shown(Some(None), None, false), DiffShown::NoneChosen);
        assert_eq!(
            diff_shown(Some(Some(&a)), None, false),
            DiffShown::NoneChosen
        );
        assert_eq!(diff_shown(Some(None), None, true), DiffShown::Comparing);
        assert_eq!(diff_shown(None, None, false), DiffShown::Comparing);
    }

    /// <tyr-item id="9a4e89cf-1a30-4cdd-9690-5b06d788bd0b" type="unittest">
    /// A newly chosen row's diff is shown from its top, as is the place left when the
    /// choice goes and a diff drawn anew in a part that stays; the same row read again (a
    /// rescan) keeps the diff where it was; one Effect does it for the Log, Impact and
    /// Review.
    /// <tyr-link type="verifies" target="11e7a6f3-13a7-4b65-bba1-164bbacd179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_row_shows_its_diff_from_the_top() {
        let a = json!({"item": "a"});
        let b = json!({"item": "b"});
        let a_since = json!({"item": "a", "base": "v1"});
        assert!(back_to_top(Some(Some(&a)), Some(&b)));
        assert!(back_to_top(Some(Some(&a)), Some(&a_since)));
        assert!(back_to_top(Some(Some(&a)), None));
        assert!(back_to_top(Some(None), Some(&a)));
        // Drawn anew (Review's card after a row with no diff): from the top too.
        assert!(back_to_top(None, Some(&a)));
        assert!(!back_to_top(Some(Some(&a)), Some(&json!({"item": "a"}))));
        assert!(!back_to_top(Some(None), None));
        // In the one panel all three perspectives draw their diff in, on its own part.
        let views = crate::views::SOURCE;
        let panel = views.find("fn diff_panel_with(").expect("the panel");
        let body = &views[panel..panel + views[panel..].find("\n}\n").expect("its end")];
        assert!(body.contains("top_on_another_row(args, panel);"));
        assert!(views.contains("part.set_scroll_top(0);"));
    }

    /// <tyr-item id="dec51c42-cc0f-403d-812c-d055c220334e" type="unittest">
    /// A table part of `doc` is drawn as a table: a heading per column, each row's cells,
    /// the key cell a link to its item (not for another project's item), a broken
    /// reference's row marked, its text escaped; and a note when no row or no valid column.
    /// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn document_tables_show_their_rows() {
        let t = json!({
            "columns": ["key", "title", "safety_level"],
            "rows": [
                {"item": {"item": "SYS-BRK-1", "type": "sys_req", "title": "Stop"},
                 "cells": ["SYS-BRK-1", "Stop <fast>", "ASIL-D"]},
                {"item": {"item": "CUS-1", "type": "c", "title": "C", "project": "customer"},
                 "cells": ["CUS-1", "C", ""]},
                {"text": "9c3ce621", "cells": ["9c3ce621", "", ""]},
            ]
        });
        let html = table_html(&t);
        assert!(
            html.contains("<th>Key</th><th>Title</th><th>Safety level</th>"),
            "{html}"
        );
        assert!(html.contains("data-item=\"SYS-BRK-1\">SYS-BRK-1</a></td><td>Stop &lt;fast&gt;</td><td>ASIL-D</td>"), "{html}");
        assert!(html.contains("<td>CUS-1</td>"), "{html}");
        assert!(html.contains("<tr class=\"broken\""), "{html}");
        let none = table_html(&json!({"columns": ["key"], "rows": []}));
        assert!(none.contains("No item matches the table"));
        assert!(table_html(&json!({"columns": [], "rows": []})).contains("without valid columns"));
    }

    /// <tyr-item id="0f4bec86-6521-481c-8868-a8bb03060e6a" type="unittest">
    /// The Document view takes an item's id from `doc`'s answer, not from the index that
    /// may not have come yet, and none for an item of another project, which it does not
    /// edit.
    /// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn document_items_are_edited_by_the_id_doc_gives() {
        let id = "8b8e724f-0000-4000-8000-000000000000";
        assert_eq!(doc_item_id(&json!({"item": "SW-1", "id": id})), id);
        let other = json!({"item": "CUS-1", "id": id, "project": "customer"});
        assert_eq!(doc_item_id(&other), "");
        assert_eq!(doc_item_id(&json!({"item": "SW-1"})), "");
    }

    /// <tyr-item id="6168aeae-c294-4570-aeb2-55a20ff10511" type="unittest">
    /// Side by side, an unchanged line stands on both sides and a run of removed lines
    /// beside the run of added lines after it, the longer run's rest beside nothing.
    /// <tyr-link type="verifies" target="ad2e29f1-5c63-4741-b20a-9c0929f9b23a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diffs_pair_old_and_new_lines() {
        let ops = [
            "equal", "delete", "delete", "insert", "equal", "insert", "delete",
        ];
        assert_eq!(
            pair_rows(&ops),
            [
                (Some(0), Some(0)),
                (Some(1), Some(3)),
                (Some(2), None),
                (Some(4), Some(4)),
                (None, Some(5)),
                (Some(6), None),
            ]
        );
        assert!(pair_rows(&[]).is_empty());
    }

    /// <tyr-item id="c4e81f20-3b7a-4d59-a6c2-91f0e8d5b736" type="unittest">
    /// The Document view takes an item's values by place and name from `doc`'s `layout`
    /// (none when it has none), shows the item's heading at its level with no title line
    /// or type of its own, and puts the right values at the right edge of the first line.
    /// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn document_items_follow_the_layout() {
        let l = Laid::from(&json!({
            "left": [{"name": "key", "value": "SW-1"}],
            "right": [{"name": "status", "value": "draft"}, {"name": "type", "value": "req"}],
            "after": [{"name": "asil", "value": "D"}],
        }));
        assert_eq!(l.left, [("key".to_string(), json!("SW-1"))]);
        assert_eq!(l.right.len(), 2);
        assert_eq!(l.after, [("asil".to_string(), json!("D"), None)]);
        // A value of several lines keeps its kind: it is drawn as a block.
        let l = Laid::from(
            &json!({"after": [{"name": "rationale", "value": "a\nb", "kind": "markdown"}]}),
        );
        assert_eq!(l.after[0].2.as_deref(), Some("markdown"));
        assert!(l.before.is_empty());
        assert_eq!(Laid::from(&Value::Null), Laid::default());
        let css = include_str!("../static/tyr.css");
        assert!(
            !css.contains(".doc-item-title"),
            "a title line of its own is back"
        );
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".laid-right").contains("float: right"));
        assert!(rule(".doc-item-body").contains("flow-root"));
    }

    /// <tyr-item id="991b031b-6ddb-4ef0-a7c9-973a929ac354" type="unittest">
    /// A diff line's runs keep the line's order and say which changed: a change at the end
    /// of a long line, several changes in one line, and an unchanged line, or a changed one
    /// without segments, as its text in one run.
    /// <tyr-link type="verifies" target="ad2e29f1-5c63-4741-b20a-9c0929f9b23a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diff_line_runs() {
        let head = "Acceptance: first customer deliveries in the EU on the planned date. \
                    Working assumption until the product board decides: public launch in \
                    November 2029, deliveries from the first quarter of ";
        let line = json!({"op": "insert", "text": format!("{head}2031."), "segments": [
            {"changed": false, "text": head}, {"changed": true, "text": "2031."}]});
        assert_eq!(
            line_segments(&line),
            [(head.to_string(), false), ("2031.".to_string(), true)]
        );
        let line = json!({"op": "delete", "text": "a b c d e", "segments": [
            {"changed": true, "text": "a"}, {"changed": false, "text": " b "},
            {"changed": true, "text": "c"}, {"changed": false, "text": " d "},
            {"changed": true, "text": "e"}]});
        let runs = line_segments(&line);
        assert_eq!(
            runs.iter().map(|r| r.0.as_str()).collect::<String>(),
            "a b c d e"
        );
        assert_eq!(
            runs.iter().map(|r| r.1).collect::<Vec<_>>(),
            [true, false, true, false, true]
        );
        // An unchanged line, even with segments, is its text as one unchanged run.
        let line =
            json!({"op": "equal", "text": "same", "segments": [{"changed": true, "text": "x"}]});
        assert_eq!(line_segments(&line), [("same".to_string(), false)]);
        assert_eq!(line_segments(&json!({})), [(String::new(), false)]);
        // A changed line without segments keeps its text.
        let line = json!({"op": "insert", "text": "x", "segments": []});
        assert_eq!(line_segments(&line), [("x".to_string(), false)]);
    }

    /// <tyr-item id="204faf18-6607-47bc-96c7-125152497bfd" type="unittest">
    /// A diff line's text is one flex item beside the sign that may shrink and wrap, and no
    /// rule lays a changed word's mark out as a box of its own.
    /// <tyr-link type="verifies" target="ad2e29f1-5c63-4741-b20a-9c0929f9b23a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diff_marks_stay_in_the_text() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        let dt = rule(".dl > .dt");
        assert!(dt.contains("min-width: 0"), "{dt}");
        assert!(dt.contains("flex: 1"), "{dt}");
        // Nothing makes the text span's children boxes of their own.
        for l in css.lines() {
            if l.starts_with(".dt ") || l.starts_with(".dl > .dt >") {
                assert!(!l.contains("display:"), "{l}");
            }
        }
        // A rule whose selector ends in the element `mark` (not the class `.mark`).
        for l in css.lines() {
            let Some((sel, body)) = l.split_once('{') else {
                continue;
            };
            let marks = sel.split(',').any(|s| {
                s.split_whitespace().last().is_some_and(|w| {
                    w == "mark" || w.starts_with("mark:") || w.starts_with("mark.")
                })
            });
            if marks {
                for p in ["display", "float", "flex"] {
                    assert!(!body.contains(&format!("{p}:")), "mark gets {p}: {l}");
                }
            }
        }
    }

    /// <tyr-item id="a3f9c2d8-6b1e-4c75-9e04-d8b2a7f1c364" type="unittest">
    /// Review's target card shows the target as it is now when its diff has no change: no
    /// item, or items marked unchanged.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_diff_without_change() {
        assert!(no_change(&json!({"items": []})));
        assert!(no_change(&json!({})));
        assert!(no_change(&json!({"items": [{"change": "unchanged"}]})));
        assert!(!no_change(
            &json!({"items": [{"change": "unchanged"}, {"change": "modified"}]})
        ));
    }

    /// <tyr-item id="5d2b9e71-c3a8-4f06-8b4d-e1a7f6c90b23" type="unittest">
    /// A link goes to an item here, to one of another served project (named by an outgoing
    /// link, or in an incoming link's item), or nowhere: a project not available, or a
    /// target missing.
    /// <tyr-link type="verifies" target="4c47dec7-15d8-4789-8108-12d9561ce6c3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_go_to_other_projects() {
        let served = ["home".to_string(), "lib".to_string()];
        let item = json!({"id": "1234", "key": "X-1"});
        assert_eq!(
            link_place(&json!({"item": item}), &served, "home"),
            Place::Here
        );
        assert_eq!(
            link_place(&json!({"target": "1234"}), &served, "home"),
            Place::Missing
        );
        assert_eq!(
            link_place(&json!({"item": item, "project": "lib"}), &served, "home"),
            Place::Served("lib".into())
        );
        assert_eq!(
            link_place(&json!({"item": item, "project": "far"}), &served, "home"),
            Place::Unavailable("far".into())
        );
        // An incoming link has the other project in its item; one naming this project is
        // a link here.
        let from_lib = json!({"id": "1234", "key": "X-1", "project": "lib"});
        assert_eq!(
            link_place(&json!({"item": from_lib}), &served, "home"),
            Place::Served("lib".into())
        );
        assert_eq!(
            link_place(&json!({"item": item, "project": "home"}), &served, "home"),
            Place::Here
        );
        // Not found in a served project: not available there either.
        assert_eq!(
            link_place(
                &json!({"target": "1234", "project": "lib"}),
                &served,
                "home"
            ),
            Place::Unavailable("lib".into())
        );
    }

    /// <tyr-item id="d8264947-1ce9-46ad-8feb-113bd800a508" type="unittest">
    /// Impact groups its changed items as the TUI does: added, modified, removed, then
    /// reviewed, each heading with its count.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_groups_follow_the_tui() {
        let changed = [
            json!({"change": "reviewed", "item": {"id": "a"}}),
            json!({"change": "modified", "item": {"id": "b"}}),
            json!({"change": "reviewed", "item": {"id": "c"}}),
        ];
        let groups: Vec<(String, usize)> = impact_groups(&changed)
            .into_iter()
            .map(|(t, l)| (t, l.len()))
            .collect();
        assert_eq!(
            groups,
            [
                ("Added (0)".to_string(), 0),
                ("Modified (1)".to_string(), 1),
                ("Removed (0)".to_string(), 0),
                ("Reviewed (2)".to_string(), 2),
            ]
        );
    }

    /// <tyr-item id="b0ffbce1-2bc4-4867-a8df-ef7095524500" type="unittest">
    /// When the row chosen leaves the list (a link marked reviewed) and the focused item has
    /// no other row, the row now in its place is chosen, or the last row; not the first.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_next_row_after_one_leaves() {
        // "b" was row 1 and is gone; the item it was about is still focused.
        let ids = ["a", "c", "d"];
        assert_eq!(row_for(&ids, None, &id("b"), Some(1)), Some((1, true)));
        // The last row went: the new last one.
        assert_eq!(row_for(&ids, None, &id("e"), Some(3)), Some((2, true)));
        // The focused item has another row: that one.
        assert_eq!(row_for(&ids, None, &id("d"), Some(1)), Some((2, false)));
        // Nothing chosen before: the first.
        assert_eq!(row_for(&ids, None, &id("b"), None), Some((0, true)));
    }

    /// <tyr-item id="73334891-6c71-4480-bc18-0b46f0c71f86" type="unittest">
    /// A link marked reviewed leaves the list as soon as the write answers, only that link
    /// (same item, type and target), and the row then chosen is the next one, or the last
    /// when it was last; a link the list no longer holds leaves it as it is.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_marked_link_leaves_the_list_at_once() {
        let link = |i: &str, ty: &str, t: &str| json!({"item": {"id": i}, "type": ty, "target": {"id": t}, "state": "suspect"});
        let list = json!({"links": [
            link("a", "refines", "x"),
            link("b", "refines", "x"),
            link("b", "verifies", "x"),
            link("b", "refines", "y"),
            link("c", "refines", "x"),
        ], "reviewed": false});
        let ids = |v: &Value| -> Vec<String> {
            (v["links"].as_array().unwrap().iter())
                .map(|l| l["item"]["id"].as_str().unwrap().to_string())
                .collect()
        };
        // Row 1 (b refines x) marked: only it goes, the rest keep their order.
        let left = without_link(&list, "b", "refines", "x").unwrap();
        assert_eq!(left["links"].as_array().unwrap().len(), 4);
        assert_eq!(left["links"][0], link("a", "refines", "x"));
        assert_eq!(left["links"][1], link("b", "verifies", "x"));
        assert_eq!(left["links"][2], link("b", "refines", "y"));
        assert_eq!(left["reviewed"], false);
        // The focused item b has other rows: its first one.
        let v = ids(&left);
        let v: Vec<&str> = v.iter().map(String::as_str).collect();
        assert_eq!(row_for(&v, None, &id("b"), Some(1)), Some((1, false)));
        // a (row 0, no other row) marked: the row now in its place, which takes the focus.
        let left = without_link(&list, "a", "refines", "x").unwrap();
        let v = ids(&left);
        let v: Vec<&str> = v.iter().map(String::as_str).collect();
        assert_eq!(row_for(&v, None, &id("a"), Some(0)), Some((0, true)));
        assert_eq!(v[0], "b");
        // The last row marked: the new last one.
        let left = without_link(&list, "c", "refines", "x").unwrap();
        let v = ids(&left);
        let v: Vec<&str> = v.iter().map(String::as_str).collect();
        assert_eq!(row_for(&v, None, &id("c"), Some(4)), Some((3, true)));
        // Already gone (the list was read again first), or no list: nothing to change.
        assert_eq!(without_link(&left, "c", "refines", "x"), None);
        assert_eq!(without_link(&list, "a", "verifies", "x"), None);
        assert_eq!(without_link(&json!({}), "a", "refines", "x"), None);
    }

    /// <tyr-item id="b4bcb7bb-cf3f-49dc-a522-7c288ef6dd7a" type="unittest">
    /// The key of Review's diff moves only when the target changed (its hash or its file),
    /// not with every revision; for a target the index does not hold, with every one.
    /// <tyr-link type="verifies" target="8633f4ef-283a-49ea-aa8e-af513237c834"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_diff_is_read_again_only_when_its_target_changed() {
        let mut r = Row::test(ID1, "SW-1", "sw.md", 1, &[]);
        r.hash = "00aa".into();
        let k = diff_key(Some(&r), 4);
        // Another item written: the revision moves, the key stays.
        assert_eq!(diff_key(Some(&r), 5), k);
        let mut changed = r.clone();
        changed.hash = "00bb".into();
        assert_ne!(diff_key(Some(&changed), 5), k);
        let mut moved = r.clone();
        moved.file = "other.md".into();
        assert_ne!(diff_key(Some(&moved), 5), k);
        assert_ne!(diff_key(None, 4), diff_key(None, 5));
    }

    /// <tyr-item id="0f31dc04-1c8b-448f-b05f-5c3bfe0971b3" type="unittest">
    /// Removing a table or list says how many written references go with it (a table's
    /// `written`, a list's entries a reference names); a table's rows a reference names can
    /// be taken out alone.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_removal_names_its_written_references() {
        let t = json!({"rows": [
            {"item": {"item": "SW-1", "id": "aaaa"}, "named": true},
            {"item": {"item": "SW-2", "id": "bbbb"}},
            {"text": "GONE-1", "named": true},
        ]});
        let named = named_rows(&t);
        assert_eq!(
            named,
            [
                ("aaaa".to_string(), "SW-1".to_string()),
                (String::new(), "GONE-1".to_string())
            ]
        );
        assert_eq!(
            capitalized(&tyr_core::refs::removal("table", 2)),
            "Remove the table and its 2 written references"
        );
        let parts = [
            json!({"line": 5, "listed": true, "item": {}}),
            json!({"line": 5, "listed": true, "found": true, "item": {}}),
            json!({"line": 9, "listed": true, "item": {}}),
        ];
        let w = written_by_line(&parts);
        assert_eq!((w[&5], w[&9]), (1, 1));
    }

    /// <tyr-item id="e8a51f3c-2d94-4b7a-a6c0-91f4b3d8e215" type="unittest">
    /// A list perspective chooses the focused item's row (the one chosen while it is that
    /// item's), keeps its row when the focused item has none, and otherwise chooses the
    /// first row and focuses its item.
    /// <tyr-link type="verifies" target="b92279e5-0e7c-40f3-87e4-993234475a0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_follow_the_focus() {
        let ids = ["a", "b", "b", "c"];
        assert_eq!(row_for(&[], None, &id("a"), None), None);
        // Entering: the focused item's row, else the first row, which takes the focus.
        assert_eq!(row_for(&ids, None, &id("b"), None), Some((1, false)));
        assert_eq!(row_for(&ids, None, &id("x"), None), Some((0, true)));
        assert_eq!(row_for(&ids, None, &Focus::None, None), Some((0, true)));
        // A row chosen of the focused item stays (an item may have several rows).
        assert_eq!(row_for(&ids, Some(2), &id("b"), None), Some((2, false)));
        // The focus moved to an item with a row: that row; to one without: the row stays.
        assert_eq!(row_for(&ids, Some(0), &id("c"), None), Some((3, false)));
        assert_eq!(row_for(&ids, Some(3), &id("x"), None), Some((3, false)));
        // A row no longer listed is not kept.
        assert_eq!(row_for(&ids, Some(9), &id("x"), None), Some((0, true)));
    }

    const ID1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const ID3: &str = "cccccccc-0000-4000-8000-000000000003";

    /// SW-1..SW-3, the project's items.
    fn three() -> Index {
        let rows = [
            (ID1, "SW-1"),
            ("bbbbbbbb-0000-4000-8000-000000000002", "SW-2"),
            (ID3, "SW-3"),
        ];
        let rows = (rows.iter().enumerate())
            .map(|(n, (i, k))| Row::test(i, k, "sw.md", n + 1, &[]))
            .collect();
        Index::new(rows, Default::default(), 1)
    }

    /// <tyr-item id="25d7c35f-2c6e-4f47-a2fa-b623b531d2ac" type="unittest">
    /// Before the project's items are read, a list perspective chooses the row of an item
    /// the address names by full id, else keeps its row, else waits instead of choosing the
    /// first row; once they are read, or their read failed, it chooses as before.
    /// <tyr-link type="verifies" target="b92279e5-0e7c-40f3-87e4-993234475a0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_wait_for_the_named_item() {
        let idx = three();
        let ids = [ID1, ID3];
        let pending = |n: &str| Focus::Pending(n.into());
        // No name; the items read: the name resolved, or as it is; not read: pending.
        assert_eq!(focus_of(None, &idx, false, false), Focus::None);
        assert_eq!(focus_of(Some("SW-3"), &idx, true, false), id(ID3));
        assert_eq!(focus_of(Some("cccccccc"), &idx, true, false), id(ID3));
        assert_eq!(focus_of(Some("SW-9"), &idx, true, false), id("SW-9"));
        assert_eq!(focus_of(Some("SW-3"), &idx, false, false), pending("SW-3"));
        // Their read failed: the name as it is, so the first row is chosen (no endless wait).
        assert_eq!(focus_of(Some("SW-3"), &idx, false, true), id("SW-3"));
        assert_eq!(row_for(&ids, None, &id("SW-3"), None), Some((0, true)));
        // A key or prefix waits; a full id listed is chosen; a row chosen is kept.
        assert_eq!(row_for(&ids, None, &pending("SW-3"), None), None);
        assert_eq!(row_for(&ids, None, &pending("cccccccc"), None), None);
        assert_eq!(row_for(&ids, None, &pending(ID3), None), Some((1, false)));
        assert_eq!(
            row_for(&ids, Some(0), &pending("SW-3"), None),
            Some((0, false))
        );
        assert_eq!(row_for(&[], None, &pending(ID3), None), None);
    }

    /// What Impact does with the address, the project's items and its list as each comes.
    #[derive(Default)]
    struct Shown {
        address: Option<String>,
        index: Option<Index>,
        /// Whether `index` is the project shown's (`Store::index_here`).
        here: bool,
        failed: bool,
        /// The list's project (the one shown: "here") and its rows' items.
        list: Option<(&'static str, Vec<String>)>,
        /// The row chosen, by its item.
        chosen: Option<String>,
    }

    #[derive(Clone, Copy, Debug)]
    enum Event {
        /// The project's items read (again after a rescan): an id in the address becomes
        /// the key (`read_all`).
        Items,
        ItemsFailed,
        /// The items of the project shown before, still held: SW-3 is another item there.
        OldItems,
        /// Impact's list (again after a rescan).
        List,
        /// The list of the project shown before (a `LocalResource` keeps it while reading).
        OldList,
    }

    impl Shown {
        fn on(&mut self, e: Event) {
            match e {
                Event::Items => {
                    let idx = three();
                    if let Some(a) = &self.address
                        && let Some(&i) = idx.by_id.get(a)
                    {
                        self.address = idx.rows[i].key.clone();
                    }
                    self.index = Some(idx);
                    self.here = true;
                }
                Event::ItemsFailed => self.failed = true,
                Event::OldItems => {
                    let old = Row::test(
                        "eeeeeeee-0000-4000-8000-000000000005",
                        "SW-3",
                        "o.md",
                        1,
                        &[],
                    );
                    self.index = Some(Index::new(vec![old], Default::default(), 1));
                    self.here = false;
                }
                Event::List => {
                    self.list = Some(("here", three().rows.into_iter().map(|r| r.id).collect()));
                }
                Event::OldList => {
                    let old = ["dddddddd-0000-4000-8000-000000000004"];
                    self.list = Some(("old", old.map(str::to_string).to_vec()));
                }
            }
            // Only the list of the project shown is matched (`here` in `impact`).
            let Some(("here", list)) = &self.list else {
                return;
            };
            let ids: Vec<&str> = list.iter().map(String::as_str).collect();
            let none = Index::default();
            let idx = self.index.as_ref().unwrap_or(&none);
            let focus = focus_of(self.address.as_deref(), idx, self.here, self.failed);
            // As `id_here` resolves the row chosen.
            let pointed = (self.chosen.as_deref()).map(|c| match self.here {
                true => idx.find(c).map_or_else(|| c.to_string(), |r| r.id.clone()),
                false => c.to_string(),
            });
            if let Some((k, take)) = impact_row(&ids, pointed.as_deref(), &focus) {
                self.chosen = Some(ids[k].to_string());
                if take {
                    // As `focus_route` writes it: by key where the items are read.
                    let key = idx.find(ids[k]).and_then(|r| r.key.clone());
                    self.address = Some(key.unwrap_or_else(|| ids[k].to_string()));
                }
            }
        }
    }

    /// <tyr-item id="8f5c8c58-1034-4047-8a66-d98299839ae7" type="unittest">
    /// An address naming an item by key, id prefix or id chooses that item's row and keeps
    /// naming it whichever comes first, the list or the project's items, also with each
    /// read again (a rescan) and with the list or the items of the project shown before
    /// still held; an unknown name or none chooses the first row and focuses its item, as
    /// does a key once the items' read failed; an item an agent pointed at by key gets its
    /// row.
    /// <tyr-link type="verifies" target="b92279e5-0e7c-40f3-87e4-993234475a0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_named_row_whichever_comes_first() {
        use Event::*;
        let orders: [&[Event]; 9] = [
            &[Items, List],
            &[List, Items],
            &[List, List, Items],
            &[Items, List, Items],
            &[List, Items, List],
            &[OldList, Items, List],
            &[OldList, List, Items],
            &[OldItems, List, Items],
            &[OldList, OldItems, List, Items],
        ];
        let names = [
            (Some("SW-3"), ID3, "SW-3"),
            (Some("cccccccc"), ID3, "cccccccc"),
            (Some(ID3), ID3, "SW-3"),
            (Some("SW-9"), ID1, "SW-1"),
            (None, ID1, "SW-1"),
        ];
        for (name, row, address) in names {
            for order in orders {
                let mut v = Shown {
                    address: name.map(str::to_string),
                    ..Default::default()
                };
                for e in order {
                    v.on(*e);
                }
                let what = format!("{name:?} after {order:?}");
                assert_eq!(v.chosen.as_deref(), Some(row), "{what}");
                assert_eq!(v.address.as_deref(), Some(address), "{what}");
            }
        }
        // The items' read failed: a key chooses the first row, a full id its own.
        for (name, row) in [("SW-3", ID1), (ID3, ID3)] {
            let mut v = Shown {
                address: Some(name.to_string()),
                ..Default::default()
            };
            v.on(List);
            v.on(ItemsFailed);
            assert_eq!(v.chosen.as_deref(), Some(row), "{name}");
        }
        // An agent pointed at SW-3 by key before the items were read: its row, by id.
        for order in [&[List, Items][..], &[Items, List], &[OldItems, List, Items]] {
            let mut v = Shown {
                address: Some("SW-3".into()),
                chosen: Some("SW-3".into()),
                ..Default::default()
            };
            for e in order {
                v.on(*e);
            }
            assert_eq!(v.chosen.as_deref(), Some(ID3), "{order:?}");
        }
    }

    /// The focus on item `f`, the project's items read.
    fn id(f: &str) -> Focus {
        Focus::Id(f.into())
    }

    fn page(ids: &[&str], next: Option<&str>, read_to: &str) -> Value {
        json!({
            "commits": ids.iter().map(|id| json!({
                "id": id,
                "changed": [{"item": {"id": format!("item-{id}")}}, {"item": {"id": "shared"}}],
            })).collect::<Vec<_>>(),
            "next": next,
            "read_to": read_to,
        })
    }

    /// <tyr-item id="2f6c9e14-8a3d-4b57-91e0-c4d7a5b8e263" type="unittest">
    /// The web UI's Log pages: the next page is added only when it is the one asked for;
    /// the first page read again keeps the pages while they start with its commits, and
    /// replaces them when not; the note says how far back the history was read and
    /// how many items changed, or that it reached the beginning.
    /// <tyr-link type="verifies" target="564fca5a-b875-4ae6-b964-78ac0527c9f2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn log_pages_merge() {
        let p = LogPages::default().first(&page(
            &["c3", "c2"],
            Some("n1"),
            "2026-11-03T10:00:00+01:00",
        ));
        assert_eq!(p.next.as_deref(), Some("n1"));
        assert_eq!(
            p.note(),
            "History read back to 2026-11-03 · 3 changed items"
        );
        // An answer for other pages is dropped.
        assert!(p.older("n0", &page(&["c1"], None, "2026-10-01")).is_none());
        // A page that found nothing moves the date back.
        let q = p.older("n1", &page(&[], Some("n2"), "2026-10-20")).unwrap();
        assert_eq!(q.commits.len(), 2);
        assert_eq!(
            q.note(),
            "History read back to 2026-10-20 · 3 changed items"
        );
        let q = q.older("n2", &page(&["c1"], None, "2026-10-01")).unwrap();
        assert_eq!(q.commits.len(), 3);
        assert_eq!(q.note(), "The beginning of the history.");
        // Read again: the same newest commit keeps the pages; a new one starts over.
        assert_eq!(q.first(&page(&["c3", "c2"], Some("n9"), "2026-11-03")), q);
        let r = q.first(&page(&["c4", "c3"], Some("n9"), "2026-11-04"));
        assert_eq!(r.commits.len(), 2);
        assert_eq!(r.next.as_deref(), Some("n9"));
        // A commit merged in under the newest: the first page differs, read again.
        assert_eq!(
            q.first(&page(&["c3", "cm"], None, "2026-11-03"))
                .commits
                .len(),
            2
        );
    }

    /// <tyr-item id="93873fd9-1b42-4322-9ebf-821f69dc5352" type="unittest">
    /// A diff read with the whole texts gives back each version's text as written, and
    /// the Markdown view's hunks it computes from them are those `tyr diff` gives with 3
    /// lines of context; under 760 px only the layout switch hides, Rich text | Markdown
    /// stays.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn whole_texts_give_the_markdown_hunks() {
        use tyr_core::diff::{Options, hunks};
        let old = (1..=20)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let new = old
            .replace("line 3", "line three")
            .replace("line 17", "line 17 and more");
        let server = |context| {
            let opts = Options {
                context,
                ignore_whitespace: false,
            };
            serde_json::to_value(hunks(&old, &new, &opts)).unwrap()
        };
        assert_eq!(whole_texts(&json!({"item": "a"}))["context"], 1_000_000);
        let v = with_texts(
            json!({"items": [{"text": {"hunks": server(1_000_000)}}, {"change": "added"}]}),
        );
        let t = &v["items"][0]["text"];
        assert_eq!(t["old"], old.as_str());
        assert_eq!(t["new"], new.as_str());
        assert_eq!(t["hunks"], server(3));
        assert_eq!(t["hunks"].as_array().unwrap().len(), 2);
        let css = include_str!("../static/tyr.css");
        assert!(
            css.contains(
                "@media (max-width: 759.98px) { .diff-bar .seg.layout { display: none; } }"
            )
        );
        assert!(!css.contains(".diff-bar { display: none"));
    }

    /// <tyr-item id="35119489-b5ff-46de-ab6d-114b4ef4f068" type="unittest">
    /// Browse's Edit text ends the item's first line, above its title, text and fields,
    /// keeps its size when the line wraps, and is drawn in one place only.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edit_text_tops_the_item() {
        let css = include_str!("../static/tyr.css");
        let rule = css
            .lines()
            .find(|l| l.starts_with(".item-meta .edit-text {"))
            .expect("no rule for Browse's Edit text");
        assert!(rule.contains("margin-left: auto"), "{rule}");
        assert!(rule.contains("flex: none"), "{rule}");
        let src = crate::views::SOURCE;
        assert_eq!(
            src.matches("id=\"edit-text\" class=\"sm edit-text\"")
                .count(),
            1
        );
        // In `item_body` the action ends the first line, before the title, the text and
        // the field blocks.
        let body = &src[src.find("fn item_body(").unwrap()..src.find("fn field_blocks(").unwrap()];
        let at = |s: &str| body.find(s).unwrap_or_else(|| panic!("no {s}"));
        assert!(at("<div class=\"item-meta\">") < at("{action}"));
        assert!(at("{action}") < at("<h1 class=\"item-title\">"));
        assert!(at("{action}") < at("field_blocks(&values"));
    }

    /// The parts of a document as `doc` gives them, for the outline's tests: a heading
    /// opening a part, two after a paragraph in it, an underlined one, a `#` line in code,
    /// a level-4 heading, an item, a table, a section with nothing after it, and lines
    /// above a rule that are no heading.
    fn outline_parts() -> Vec<Value> {
        vec![
            json!({"line": 1, "text": "# Title\n\nIntro text.\n\n## Section **one**\n\nPara.\n\n### Sub `1.1`\n\nMore.\n"}),
            json!({"line": 14, "item": {"item": "MD-1"}}),
            json!({"line": 20, "text": "## Two\n\nSetext title\n------------\n\n```sh\n# not a heading\n```\n\n#### Deep\n\nUnder [it](https://example.com)\n=====\n"}),
            json!({"line": 40, "table": {"columns": [], "rows": []}}),
            json!({"line": 50, "text": "## End\n"}),
            // Underlined: only a paragraph's plain text, all its lines; never a quote, a
            // table row or a list item above a rule.
            json!({"line": 60, "text": "> quote\n---\n\n| 1 | 2 |\n---\n\n- two\n---\n\nFirst line\nsecond line\n===\n"}),
        ]
    }

    /// <tyr-item id="a5ca97b5-2a1c-4505-bf20-268816b18221" type="unittest">
    /// The outline lists the headings of levels 1–3 as the core reads them, underlined
    /// ones too and never a line in code, each with its line, its part and its place among
    /// the part's headings, and the first item or table after it; a file of code has none;
    /// a drawn heading is matched by its words, and an address's `#l12` names line 12.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn outline_points_at_every_heading() {
        let got: Vec<_> = outline_of(&outline_parts(), true)
            .into_iter()
            .map(|e| (e.level, e.text, e.line, e.part, e.nth, e.after))
            .collect();
        let want = [
            (1, "Title", 1, 1, 0, Some(14)),
            (2, "Section **one**", 5, 1, 1, Some(14)),
            (3, "Sub `1.1`", 9, 1, 2, Some(14)),
            (2, "Two", 20, 20, 0, Some(40)),
            (2, "Setext title", 22, 20, 1, Some(40)),
            // `#### Deep` is the part's third heading: not listed, but counted.
            (1, "Under [it](https://example.com)", 31, 20, 3, Some(40)),
            (2, "End", 50, 50, 0, None),
            (1, "First line second line", 69, 60, 0, None),
        ];
        let want: Vec<_> = want
            .into_iter()
            .map(|(l, t, line, p, n, a)| (l, t.to_string(), line, p, n, a))
            .collect();
        assert_eq!(got, want);
        assert!(outline_of(&outline_parts(), false).is_empty());
        assert!(heading_matches("Section one", "Section **one**"));
        assert!(heading_matches(
            "Under it",
            "Under [it](https://example.com)"
        ));
        assert!(!heading_matches("Section two", "Section **one**"));
        assert!(!heading_matches("", "Title"));
        assert_eq!(line_of_hash("#l12"), Some(12));
        assert_eq!(line_of_hash("#outline"), None);
        assert_eq!(line_of_hash(""), None);
    }

    /// <tyr-item id="7341ab9a-6d8b-4cea-b724-48a9e10c882c" type="unittest">
    /// The heading an outline entry counts to (its place among its part's headings) is the
    /// one the web UI's Markdown draws there, with its words: the core's reading of
    /// headings and the drawing agree, underlined headings included.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn outline_nth_matches_rendered_headings() {
        let parts = outline_parts();
        let outline = outline_of(&parts, true);
        for p in &parts {
            let Some(t) = p["text"].as_str() else {
                continue;
            };
            let html = crate::md::render(t, &(), false);
            let drawn: Vec<String> = html
                .split("class=\"md-h\">")
                .skip(1)
                .map(|h| {
                    let h = &h[..h.find("</h").unwrap_or(h.len())];
                    let mut text = String::new();
                    let mut tag = false;
                    for c in h.chars() {
                        match c {
                            '<' => tag = true,
                            '>' => tag = false,
                            c if !tag => text.push(c),
                            _ => {}
                        }
                    }
                    text
                })
                .collect();
            // As many headings drawn as the core reads.
            assert_eq!(
                drawn.len(),
                tyr_core::markdown::headings(t).len(),
                "{t}: {html}"
            );
            let part = p["line"].as_u64().unwrap_or(0) as usize;
            let here: Vec<_> = outline.iter().filter(|e| e.part == part).collect();
            assert!(!here.is_empty());
            for e in here {
                let h = drawn
                    .get(e.nth)
                    .unwrap_or_else(|| panic!("{} not drawn", e.text));
                assert!(heading_matches(h, &e.text), "{h:?} for {:?}", e.text);
            }
        }
    }

    /// <tyr-item id="8a33fd3c-df43-4b6a-abdb-6ede18deb6f5" type="unittest">
    /// A click on an outline heading scrolls to it by itself: it keeps the browser from
    /// following the link and neither focuses an item nor goes anywhere, so the selection,
    /// the address and the history stay; a click with a modifier opens the link as usual.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn outline_click_keeps_route() {
        let views = crate::views::SOURCE;
        let at = views
            .find("{outline.into_iter().map(|e| {")
            .expect("the outline");
        let body = &views[at..at + views[at..].find("</nav>").expect("its end")];
        assert!(body.contains("ev.prevent_default();"));
        assert!(body.contains("scroll_to_heading(&e, items_only.get_untracked())"));
        assert!(body.contains("ev.ctrl_key() || ev.meta_key() || ev.shift_key()"));
        assert!(body.contains("href=format!(\"#l{line}\")"));
        for no in ["s.go", "focus", "push_state", "set_hash"] {
            assert!(!body.contains(no), "{no}");
        }
    }

    /// <tyr-item id="e968d423-b3ac-443f-adfc-7286bcee506a" type="unittest">
    /// What the document scrolls to (an item, a heading, a part of prose or a table)
    /// keeps the same room below the sticky document bar, more than the bar's height,
    /// which the outline sticks below too.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn doc_scroll_margin_clears_the_bar() {
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(
            "--doc-bar-h: 44px; --doc-scroll-margin: calc(var(--doc-bar-h) + var(--s3));"
        ));
        assert!(css.contains(
            ".doc-item, .doc .prose, .doc .doc-table, .doc .md-h { scroll-margin-top: var(--doc-scroll-margin); }"
        ));
        assert_eq!(css.matches("scroll-margin-top").count(), 1);
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".doc-bar").contains("height: var(--doc-bar-h);"));
        assert!(rule(".outline").contains("top: var(--doc-bar-h);"));
    }

    /// <tyr-item id="0dc112f5-7e48-464a-8375-76cd5addb10f" type="unittest">
    /// Document scrolls to the focused item when another file or another item is shown,
    /// once the items are read, and not when the same document is read again after a
    /// change: the view stays where the reader is.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rereading_does_not_scroll_to_the_focus() {
        let at = |file: &str, item: Option<&str>| DocPlace {
            project: "p".into(),
            file: file.into(),
            item: item.map(str::to_string),
        };
        let a1 = at("a.md", Some("A-1"));
        assert!(should_scroll(None, &a1));
        assert!(!should_scroll(Some(&a1), &a1));
        assert!(should_scroll(Some(&a1), &at("a.md", Some("A-2"))));
        assert!(should_scroll(Some(&a1), &at("b.md", Some("A-1"))));
        assert!(should_scroll(Some(&at("a.md", None)), &a1));
        // The effect remembers what it scrolled to, and waits for the items to know the
        // focused one (so that an address's line, `#l12`, is not undone when they come).
        let views = crate::views::SOURCE;
        let at = views
            .find("let scrolled: StoredValue<Option<DocPlace>>")
            .expect("the effect");
        let body = &views[at..at
            + views[at..]
                .find("crate::shell::scroll_to_focus();")
                .expect("its end")];
        assert!(body.contains("if !should_scroll(scrolled.get_value().as_ref(), &now) {"));
        assert!(body.contains("scrolled.set_value(Some(now));"));
        assert!(body.contains("if named.is_some() && item.is_none() && unread {"));
    }

    /// <tyr-item id="bfeeb2cd-a5d5-4e63-a990-62b71d5901b6" type="unittest">
    /// The selected item counts as in view while a line of it (24 px, all of a shorter
    /// one) shows below the document bar, else above or below; shown again, it stands a
    /// third down the view, or one taller than two thirds of it 12 px below the bar.
    /// The bar's button is hidden while the item is in view and names it and its side.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn selected_item_spot_and_landing() {
        let band = (100.0, 700.0);
        assert_eq!(spot_of(None, band), Spot::Absent);
        assert_eq!(spot_of(Some((300.0, 400.0)), band), Spot::InView);
        // A line of it under the bar, or above the window's bottom: in view.
        assert_eq!(spot_of(Some((0.0, 124.0)), band), Spot::InView);
        assert_eq!(spot_of(Some((676.0, 900.0)), band), Spot::InView);
        // Less than a line: out of view, on its side.
        assert_eq!(spot_of(Some((0.0, 120.0)), band), Spot::Above);
        assert_eq!(spot_of(Some((-900.0, -500.0)), band), Spot::Above);
        assert_eq!(spot_of(Some((690.0, 900.0)), band), Spot::Below);
        assert_eq!(spot_of(Some((2000.0, 2100.0)), band), Spot::Below);
        // A short item whole in view; one taller than the band across it.
        assert_eq!(spot_of(Some((650.0, 660.0)), band), Spot::InView);
        assert_eq!(spot_of(Some((0.0, 1000.0)), band), Spot::InView);
        // A third down (100 + 600 / 3 = 300).
        assert_eq!(landing((2000.0, 2100.0), band), 1700.0);
        assert_eq!(landing((-500.0, -400.0), band), -800.0);
        // Taller than two thirds of the band: its top 12 px below the bar.
        assert_eq!(landing((1000.0, 1500.0), band), 888.0);
        // In the code, not this test.
        let views = crate::views::SOURCE;
        let views = &views[..views.find("#[cfg(test)]").expect("the tests")];
        assert!(views.contains(r#"style:visibility=if away { "visible" } else { "hidden" }"#));
        assert!(views.contains(r#"format!("Show the selected item {name}, {side} (L)")"#));
    }

    /// <tyr-item id="49f88b05-c728-4037-83bf-c25522ba080f" type="unittest">
    /// Under 760 px the page and the perspective clip what is too wide instead of hiding it,
    /// so that neither scrolls on its own and the document bar sticks to the window's top
    /// as the page scrolls, a diff's bar whole; the button there shows its icon and arrow,
    /// the key in its name.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn narrow_main_clips_instead_of_scrolling() {
        let css = include_str!("../static/tyr.css");
        let narrow = &css[css
            .find(".app, .main { max-width: 100vw;")
            .expect("the narrow block")..];
        let narrow = &narrow[..narrow.find("\n}").unwrap_or(narrow.len())];
        assert!(
            narrow.starts_with(
                ".app, .main { max-width: 100vw; overflow: visible; overflow-x: clip; }"
            )
        );
        assert!(narrow.contains(".doc-bar .to-focus-name { display: none; }"));
        assert!(narrow.contains(".diff-bar, .rcard-body .diff-bar { top: 0; }"));
        assert!(!narrow.contains("overflow-x: hidden"));
        // The bar sticks to the top of whatever scrolls.
        let bar = css
            .lines()
            .find(|l| l.starts_with(".doc-bar {"))
            .expect("the bar");
        assert!(bar.contains("position: sticky; top: 0;"));
    }
}
