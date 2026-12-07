//! The frame around the perspectives: the top bar, the navigator, the item inspector, the
//! palette (Ctrl+K), help (?), the activity feed and toasts, and the keys.

use std::collections::HashSet;

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::wire::Source;
use wasm_bindgen::JsCast;

use crate::api;
use crate::md;
use crate::state::{Index, Persp, Row, natural, store};
use crate::views;

/// Names items for the Markdown renderer.
pub struct Names<'a>(pub &'a Index);

impl md::Resolve for Names<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.0.find(target).map(|r| (r.name(), r.title()))
    }
}

/// Render Markdown with the project's items as links.
pub fn markdown(text: &str, skip_title: bool) -> String {
    store()
        .index
        .with_untracked(|i| md::render(text, &Names(i), skip_title))
}

/// A click in rendered Markdown on a reference focuses its item.
pub fn follow_refs(ev: web_sys::MouseEvent) {
    let Some(t) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    if let Ok(Some(a)) = t.closest("[data-item]")
        && let Some(item) = a.get_attribute("data-item")
    {
        ev.prevent_default();
        store().focus(&item);
    }
}

pub fn copy(text: &str, what: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
        store().toast(format!("Copied {what}: {text}"), false);
    }
}

/// The item's marks: ✗ an error, ! a warning or gap, ● changed by someone else since you
/// looked.
pub fn marks(id: &str) -> AnyView {
    let s = store();
    let id = id.to_string();
    let id2 = id.clone();
    view! {
        {move || {
            let (e, w) = s.diags.with(|d| {
                let mine = d.iter().filter(|x| x.item_id().as_deref() == Some(&id));
                let mut e = false;
                let mut w = false;
                for x in mine {
                    if x.severity == "error" { e = true } else { w = true }
                }
                (e, w)
            });
            view! {
                {e.then(|| view! { <span class="mark err" title="has an error">"✗"</span> })}
                {(!e && w).then(|| view! { <span class="mark warn" title="has a warning">"!"</span> })}
            }
        }}
        {move || s.fresh.with(|f| f.contains(&id2)).then(|| view! {
            <span class="mark fresh" title="changed outside this window since you looked">"●"</span>
        })}
    }
    .into_any()
}

/// A key chip that focuses its item.
pub fn item_chip(name: String, title: String) -> AnyView {
    let s = store();
    let n = name.clone();
    view! {
        <a class="chip" href="#" title=title on:click=move |ev| { ev.prevent_default(); s.focus(&n); }>{name}</a>
    }
    .into_any()
}

#[component]
pub fn App() -> impl IntoView {
    let s = store();
    Effect::new(move |_| s.apply_theme());
    // Load again when the project changes.
    Effect::new(move |prev: Option<String>| {
        let p = s.route.with(|r| r.project.clone());
        if prev.as_ref() != Some(&p) && s.hello.with(Option::is_some) {
            s.reload();
        }
        p
    });
    keys();
    // Only whether the app can start, not every change of hello (revisions), rebuilds it.
    let state = Memo::new(move |_| (s.fatal.get(), s.hello.with(Option::is_some)));
    view! {
        {move || match state.get() {
            (Some(e), _) => view! { <div class="fatal"><h1>"tyr"</h1><p>{e}</p></div> }.into_any(),
            (None, false) => view! { <div class="fatal"><p class="muted">"Loading…"</p></div> }.into_any(),
            (None, true) => view! {
                <div class="app">
                    <TopBar/>
                    <div class="body">
                        <Navigator/>
                        <main class="main" id="main">{views::perspective}</main>
                        <Inspector/>
                    </div>
                    <Palette/>
                    <Help/>
                    <Feed/>
                    <Requests/>
                    <Toasts/>
                </div>
            }.into_any(),
        }}
    }
}

fn keys() {
    let s = store();
    let h = window_event_listener(leptos::ev::keydown, move |e: web_sys::KeyboardEvent| {
        let typing = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| {
                matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                    || el.closest("[contenteditable]").ok().flatten().is_some()
            });
        let k = e.key();
        if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("k") {
            e.prevent_default();
            s.palette.update(|p| *p = !*p);
            return;
        }
        if k == "Escape" {
            s.palette.set(false);
            s.help.set(false);
            s.feed.set(false);
            return;
        }
        if typing || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        let served = s.served();
        match k.as_str() {
            "/" => {
                e.prevent_default();
                s.palette.set(true);
            }
            "?" => s.help.update(|h| *h = !*h),
            "1" | "2" | "3" | "4" | "5" | "6" | "7" => {
                let p = Persp::ALL[k.parse::<usize>().unwrap_or(1) - 1];
                if views::available(p, served.as_ref()) {
                    s.persp(p);
                }
            }
            "j" | "ArrowDown" | "k" | "ArrowUp" => {
                let down = k == "j" || k == "ArrowDown";
                let order = views::ORDER.with(|o| o.borrow().clone());
                if order.is_empty() {
                    return;
                }
                e.prevent_default();
                let cur = s.route.with_untracked(|r| r.item.clone());
                let at = cur.and_then(|c| {
                    let id = s.index.with_untracked(|i| i.find(&c).map(|r| r.id.clone()));
                    order.iter().position(|o| Some(o) == id.as_ref() || *o == c)
                });
                let next = match at {
                    Some(a) if down => (a + 1).min(order.len() - 1),
                    Some(a) => a.saturating_sub(1),
                    None => 0,
                };
                let name = s
                    .index
                    .with_untracked(|i| i.find(&order[next]).map(Row::name));
                if let Some(n) = name {
                    s.focus(&n);
                    scroll_to_focus();
                }
            }
            "y" | "Y" => {
                if let Some(r) = s
                    .route
                    .with_untracked(|r| r.item.clone())
                    .and_then(|i| s.index.with_untracked(|x| x.find(&i).cloned()))
                {
                    if k == "y" {
                        copy(&r.name(), "key");
                    } else {
                        copy(&r.id, "id");
                    }
                }
            }
            "r" => {
                s.reload();
                s.toast("Read the project again", false);
            }
            "a" => s.feed.update(|f| *f = !*f),
            "R" | "e" => {
                let id = if k == "R" {
                    "mark-reviewed"
                } else {
                    "edit-text"
                };
                if let Some(b) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id(id))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    e.prevent_default();
                    b.click();
                }
            }
            "f" => {
                if let Some(el) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("filter"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    e.prevent_default();
                    let _ = el.focus();
                }
            }
            _ => {}
        }
    });
    std::mem::forget(h);
}

/// Scroll the focused rows into view after the next render.
pub fn scroll_to_focus() {
    let cb = wasm_bindgen::closure::Closure::once_into_js(|| {
        if let Some(d) = web_sys::window().and_then(|w| w.document())
            && let Ok(list) = d.query_selector_all(".focused")
        {
            for i in 0..list.length() {
                if let Some(el) = list
                    .item(i)
                    .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
                {
                    let o = web_sys::ScrollIntoViewOptions::new();
                    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    el.scroll_into_view_with_scroll_into_view_options(&o);
                }
            }
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}

#[component]
fn TopBar() -> impl IntoView {
    let s = store();
    let projects = move || {
        s.hello
            .with(|h| h.as_ref().map(|h| h.projects.clone()).unwrap_or_default())
    };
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
                        let c = s.counts.get();
                        (c.errors + c.warnings > 0).then(|| format!(" ({})", c.errors + c.warnings))
                    }
                    Persp::Review => {
                        let n = s.review_count.get();
                        (n > 0).then(|| format!(" ({n})"))
                    }
                    _ => None,
                };
                view! {
                    <button class="tab" class:active=cur == p aria-current=move || (cur == p).then_some("page")
                        on:click=move |_| s.persp(p) title=format!("{} ({})", p.name(), n + 1)>
                        <span class="tab-key">{n + 1}</span>{p.name()}{count}
                    </button>
                }
            })
            .collect_view()
    };
    let theme_label = move || match s.theme.get().as_str() {
        "light" => "Light",
        "dark" => "Dark",
        _ => "Auto",
    };
    view! {
        <header class="top">
            <a class="brand" href="/" title="tyr: Type Your Requirements">"tyr"</a>
            <select class="project" aria-label="Project" on:change=move |ev| {
                let id = event_target_value(&ev);
                s.go(crate::state::Route { project: id, persp: Persp::Browse, item: None, file: None });
            }>
                {move || {
                    let cur = s.route.with(|r| r.project.clone());
                    projects().into_iter().map(|p| {
                        let label = format!(
                            "{}{}{}{}",
                            if p.home { "" } else { "↗ " },
                            p.name,
                            if p.readonly { " · read-only" } else { "" },
                            if p.unavailable.is_some() { " · unavailable" } else { "" },
                        );
                        view! { <option value=p.id.clone() selected=p.id == cur>{label}</option> }
                    }).collect_view()
                }}
            </select>
            <nav class="tabs" aria-label="Perspectives">{tabs}</nav>
            <div class="spacer"></div>
            <button class="search" on:click=move |_| s.palette.set(true) title="Search items and commands (Ctrl+K or /)">
                <span>"Search…"</span><kbd>"Ctrl K"</kbd>
            </button>
            <button class="check-chip" on:click=move |_| s.persp(Persp::Check) title="The check's result: errors and warnings">
                {move || {
                    let c = s.counts.get();
                    if c.errors + c.warnings == 0 {
                        view! { <span class="ok">"✓ check"</span> }.into_any()
                    } else {
                        view! {
                            <span>
                                {(c.errors > 0).then(|| view! { <span class="err">{format!("✗ {}", c.errors)}</span> })}
                                " "
                                {(c.warnings > 0).then(|| view! { <span class="warn">{format!("! {}", c.warnings)}</span> })}
                            </span>
                        }.into_any()
                    }
                }}
            </button>
            {move || {
                let n = s.requests.with(Vec::len);
                (n > 0).then(|| view! {
                    <button class="req-btn" on:click=move |_| s.requests_open.update(|o| *o = !*o) title="Requests from agents to show you something">
                        {format!("⚑ {n}")}
                    </button>
                })
            }}
            <button class="feed-btn" on:click=move |_| s.feed.update(|f| *f = !*f) title="Activity: changes by you, agents and on disk (a)">
                <span class=move || if s.live.get() { "dot live" } else { "dot" }></span>
                {move || if s.live.get() { "Live" } else { "Offline" }}
                {move || {
                    let n = s.fresh.with(HashSet::len);
                    (n > 0).then(|| view! { <span class="badge">{n}</span> })
                }}
            </button>
            <button class="theme" title="Theme: light, dark or as the system (Auto)" on:click=move |_| {
                s.theme.update(|t| *t = match t.as_str() { "auto" => "light".into(), "light" => "dark".into(), _ => "auto".into() });
            }>{theme_label}</button>
            <button class="icon" title="Keys and help (?)" on:click=move |_| s.help.update(|h| *h = !*h)>"?"</button>
        </header>
    }
}

/// A row of the navigator.
#[derive(Clone, PartialEq)]
struct NavRow {
    id: String,
    depth: usize,
    kind: NavKind,
    dim: bool,
}

#[derive(Clone, PartialEq)]
enum NavKind {
    Item { has_children: bool, open: bool },
    File(String),
}

/// The height of a row of the tree in pixels (`.tree .row` in tyr.css), and the rows built
/// beyond those in view on either side.
const ROW_H: usize = 26;
const OVERSCAN: usize = 30;

/// The rows of `n` to build when the tree is scrolled to `top` and `height` pixels high:
/// those in view and `OVERSCAN` on either side, a first and an end index.
fn in_view(n: usize, top: usize, height: usize) -> (usize, usize) {
    // Scrolled past the end (the filter left fewer rows): the last rows.
    let first = (top / ROW_H).min(n.saturating_sub(1)).saturating_sub(OVERSCAN);
    let last = (first + height.max(800) / ROW_H + 2 * OVERSCAN).min(n);
    (first, last)
}

#[component]
fn Navigator() -> impl IntoView {
    let s = store();
    let closed = RwSignal::new(HashSet::<String>::new());
    let query_ids: RwSignal<Option<HashSet<String>>> = RwSignal::new(None);
    let query_error: RwSignal<Option<String>> = RwSignal::new(None);
    // A filter that looks like CEL is run as `tyr list --query`; other text matches keys
    // and titles.
    Effect::new(move |_| {
        let f = s.filter.get();
        let _ = s.rev.get();
        let cel = f.contains(|c| "=<>(\"!&|.".contains(c));
        if !cel || f.trim().is_empty() {
            query_ids.set(None);
            query_error.set(None);
            return;
        }
        let p = s.project();
        spawn_local(async move {
            let r = api::read(&p, "list", json!({"query": f, "obsolete": true})).await;
            // A late answer to a filter since changed is dropped.
            if s.filter.get_untracked() != f {
                return;
            }
            match r {
                Ok(v) => {
                    let ids = v["items"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|i| i["id"].as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    query_ids.set(Some(ids));
                    query_error.set(None);
                }
                Err(e) => query_error.set(Some(e.message)),
            }
        });
    });
    let rows = Memo::new(move |_| {
        let files = s.nav_files.get();
        let f = s.filter.get().to_lowercase();
        let obsolete = s.show_obsolete.get();
        let q = query_ids.get();
        let closed = closed.get();
        s.index.with(|idx| {
            let matches = |r: &Row| -> bool {
                if let Some(q) = &q {
                    return q.contains(&r.id);
                }
                f.trim().is_empty()
                    || r.name().to_lowercase().contains(f.trim())
                    || r.title().to_lowercase().contains(f.trim())
            };
            let visible = |r: &Row| obsolete || !r.obsolete;
            let mut out = Vec::new();
            if files {
                let mut by_file: Vec<(&str, Vec<usize>)> = Vec::new();
                let mut order: Vec<usize> = (0..idx.rows.len()).collect();
                order.sort_by(|a, b| {
                    (idx.rows[*a].file.as_str(), idx.rows[*a].line)
                        .cmp(&(idx.rows[*b].file.as_str(), idx.rows[*b].line))
                });
                for i in order {
                    let r = &idx.rows[i];
                    if !visible(r) || !matches(r) {
                        continue;
                    }
                    match by_file.last_mut() {
                        Some((f, v)) if *f == r.file => v.push(i),
                        _ => by_file.push((&r.file, vec![i])),
                    }
                }
                for (file, items) in by_file {
                    let open = !closed.contains(file);
                    out.push(NavRow {
                        id: file.to_string(),
                        depth: 0,
                        kind: NavKind::File(file.to_string()),
                        dim: false,
                    });
                    if open {
                        for i in items {
                            out.push(NavRow {
                                id: idx.rows[i].id.clone(),
                                depth: 1,
                                kind: NavKind::Item {
                                    has_children: false,
                                    open: false,
                                },
                                dim: false,
                            });
                        }
                    }
                }
                return out;
            }
            let children = idx.children();
            let has_up: Vec<bool> = idx.rows.iter().map(|r| !idx.up(r).is_empty()).collect();
            // Which items match or have a match below them (cycles cut).
            let n = idx.rows.len();
            let mut keep = vec![None::<bool>; n];
            fn walk(
                i: usize,
                idx: &Index,
                ch: &[Vec<usize>],
                m: &dyn Fn(&Row) -> bool,
                keep: &mut Vec<Option<bool>>,
                stack: &mut Vec<usize>,
            ) -> bool {
                if let Some(k) = keep[i] {
                    return k;
                }
                if stack.contains(&i) {
                    return false;
                }
                stack.push(i);
                let mut k = m(&idx.rows[i]);
                for &c in &ch[i] {
                    k |= walk(c, idx, ch, m, keep, stack);
                }
                stack.pop();
                keep[i] = Some(k);
                k
            }
            let m = |r: &Row| visible(r) && matches(r);
            let mut roots: Vec<usize> = (0..n).filter(|&i| !has_up[i]).collect();
            roots.sort_by(|a, b| natural(&idx.rows[*a].name(), &idx.rows[*b].name()));
            let mut stack = Vec::new();
            for &r in &roots {
                walk(r, idx, &children, &m, &mut keep, &mut stack);
            }
            fn emit(
                i: usize,
                depth: usize,
                idx: &Index,
                ch: &[Vec<usize>],
                keep: &[Option<bool>],
                m: &dyn Fn(&Row) -> bool,
                closed: &HashSet<String>,
                path: &mut Vec<usize>,
                out: &mut Vec<NavRow>,
            ) {
                if keep[i] != Some(true) || path.contains(&i) {
                    return;
                }
                let r = &idx.rows[i];
                let kids: Vec<usize> = ch[i]
                    .iter()
                    .copied()
                    .filter(|c| keep[*c] == Some(true))
                    .collect();
                let open = !closed.contains(&r.id) && depth < 12;
                out.push(NavRow {
                    id: r.id.clone(),
                    depth,
                    kind: NavKind::Item {
                        has_children: !kids.is_empty(),
                        open,
                    },
                    dim: !m(r),
                });
                if open {
                    path.push(i);
                    for c in kids {
                        emit(c, depth + 1, idx, ch, keep, m, closed, path, out);
                    }
                    path.pop();
                }
            }
            let mut path = Vec::new();
            for r in roots {
                emit(
                    r, 0, idx, &children, &keep, &m, &closed, &mut path, &mut out,
                );
            }
            out
        })
    });
    Effect::new(move |_| {
        let order: Vec<String> = rows.with(|r| {
            r.iter()
                .filter(|x| matches!(x.kind, NavKind::Item { .. }))
                .map(|x| x.id.clone())
                .collect()
        });
        views::ORDER.with(|o| *o.borrow_mut() = order);
    });
    let focused = move || {
        s.route
            .with(|r| r.item.clone())
            .and_then(|i| s.index.with(|x| x.find(&i).map(|r| r.id.clone())))
    };
    let quick = move |q: &'static str| move |_| s.filter.set(q.to_string());
    // The tree's scroll position and height, for the rows in view.
    let tree: NodeRef<leptos::html::Div> = NodeRef::new();
    let scroll = RwSignal::new((0usize, 0usize));
    let measure = move || {
        if let Some(t) = tree.get_untracked() {
            scroll.set((
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            ));
        }
    };
    let h = window_event_listener(leptos::ev::resize, move |_| measure());
    std::mem::forget(h);
    // A focused item outside the rows built (chosen by key or search) is scrolled to.
    Effect::new(move |_| {
        let Some(id) = focused() else { return };
        let Some(t) = tree.get() else { return };
        let pos = rows.with_untracked(|r| {
            r.iter()
                .position(|x| x.id == id && matches!(x.kind, NavKind::Item { .. }))
        });
        if let Some(pos) = pos {
            let (y, h) = (pos * ROW_H, t.client_height().max(0) as usize);
            let top = t.scroll_top().max(0) as usize;
            if y < top || y + ROW_H > top + h {
                t.set_scroll_top((y + ROW_H / 2).saturating_sub(h / 2) as i32);
            }
        }
        measure();
    });
    view! {
        <aside class="nav" aria-label="Items">
            <div class="nav-head">
                <div class="seg" role="group" aria-label="Tree">
                    <button class:active=move || !s.nav_files.get() on:click=move |_| { s.nav_files.set(false); crate::state::save("tyr-nav", "trace"); }>"By trace"</button>
                    <button class:active=move || s.nav_files.get() on:click=move |_| { s.nav_files.set(true); crate::state::save("tyr-nav", "files"); }>"By files"</button>
                </div>
                <input id="filter" class="filter" type="search" placeholder="Filter: text or a query (f)"
                    aria-label="Filter the tree: text, or a query as in tyr list"
                    prop:value=move || s.filter.get()
                    on:input=move |ev| s.filter.set(event_target_value(&ev))/>
                <div class="quick">
                    <button on:click=quick("") title="Remove the filter">"All"</button>
                    <button on:click=move |_| {
                        let ids: Vec<String> = s.diags.with_untracked(|d| d.iter().filter_map(|x| x.item_id()).collect());
                        let names: Vec<String> = s.index.with_untracked(|i| ids.iter().filter_map(|id| i.find(id)).map(|r| format!("\"{}\"", r.id)).collect());
                        if names.is_empty() { s.toast("No item has a problem", false); } else { s.filter.set(format!("id in [{}]", names.join(", "))); }
                    } title="Items with a problem">"Problems"</button>
                    <button on:click=move |_| {
                        let names: Vec<String> = s.fresh.with_untracked(|f| f.iter().map(|id| format!("\"{id}\"")).collect());
                        if names.is_empty() { s.toast("Nothing changed outside this window since you looked", false); } else { s.filter.set(format!("id in [{}]", names.join(", "))); }
                    } title="Items changed by agents or on disk since you looked">"Changed"</button>
                    <label class="check"><input type="checkbox" prop:checked=move || s.show_obsolete.get() on:change=move |ev| s.show_obsolete.set(event_target_checked(&ev))/>"obsolete"</label>
                </div>
                {move || query_error.get().map(|e| view! { <div class="filter-error">{e}</div> })}
            </div>
            <div class="tree" role="tree" node_ref=tree
                on:scroll=move |ev| {
                    if let Some(t) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                        scroll.set((t.scroll_top().max(0) as usize, t.client_height().max(0) as usize));
                    }
                }>
                {move || {
                    let f = focused();
                    let cur_file = s.route.with(|r| (r.persp == Persp::Document).then(|| r.file.clone()).flatten());
                    // Only the rows in view (and some around them) are built: a project of
                    // thousands of items would otherwise rebuild them all on every change.
                    let (top, height) = scroll.get();
                    let all = rows.get();
                    let n = all.len();
                    let (first, last) = in_view(n, top, height);
                    let above = first * ROW_H;
                    let below = (n - last) * ROW_H;
                    let shown: Vec<(usize, NavRow)> = all.into_iter().enumerate().skip(first).take(last - first).collect();
                    let body = shown.into_iter().map(|(pos, row)| {
                        let pad = format!("padding-left:{}px", 8 + row.depth * 14);
                        match row.kind {
                            NavKind::File(file) => {
                                let open = !closed.with_untracked(|c| c.contains(&file));
                                let f1 = file.clone();
                                let f2 = file.clone();
                                let active = cur_file.as_deref() == Some(file.as_str());
                                view! {
                                    <div class="row file" class:focused=active role="treeitem" style=pad
                                        aria-setsize=n.to_string() aria-posinset=(pos + 1).to_string()>
                                        <button class="twisty" aria-label="fold" on:click=move |_| closed.update(|c| { if !c.remove(&f1) { c.insert(f1.clone()); } })>{if open { "▾" } else { "▸" }}</button>
                                        <a href="#" on:click=move |ev| { ev.prevent_default(); let mut r = s.route.get_untracked(); r.persp = Persp::Document; r.file = Some(f2.clone()); s.go(r); }>{file}</a>
                                    </div>
                                }.into_any()
                            }
                            NavKind::Item { has_children, open } => {
                                let Some(r) = s.index.with_untracked(|i| i.find(&row.id).cloned()) else { return ().into_any() };
                                let is_focus = f.as_deref() == Some(r.id.as_str());
                                let id = r.id.clone();
                                let name = r.name();
                                let n2 = name.clone();
                                view! {
                                    <div class="row" class:focused=is_focus class:dim=row.dim class:obsolete=r.obsolete role="treeitem" aria-selected=is_focus.to_string() style=pad
                                        aria-setsize=n.to_string() aria-posinset=(pos + 1).to_string()
                                        on:click=move |_| s.focus(&n2)>
                                        {if has_children {
                                            let id = id.clone();
                                            view! { <button class="twisty" aria-label="fold" on:click=move |ev| { ev.stop_propagation(); closed.update(|c| { if !c.remove(&id) { c.insert(id.clone()); } }); }>{if open { "▾" } else { "▸" }}</button> }.into_any()
                                        } else { view! { <span class="twisty"></span> }.into_any() }}
                                        <span class="key">{name}</span>
                                        <span class="title">{r.title()}</span>
                                        {marks(&r.id)}
                                    </div>
                                }.into_any()
                            }
                        }
                    }).collect_view();
                    view! {
                        <div aria-hidden="true" style=format!("height:{above}px")></div>
                        {body}
                        <div aria-hidden="true" style=format!("height:{below}px")></div>
                    }
                }}
                {move || rows.with(Vec::is_empty).then(|| view! { <p class="muted pad">{move || if s.filter.with(|f| f.is_empty()) { "No items yet." } else { "Nothing matches the filter." }}</p> })}
            </div>
        </aside>
    }
}

/// The item inspector: what `tyr show` gives, read as the TUI reads it.
#[component]
fn Inspector() -> impl IntoView {
    let s = store();
    // Fetched again when the item or an item linking to it changed, not on every change
    // of the project: an open form keeps what the user typed.
    let signature = Memo::new(move |_| {
        let item = s.route.with(|r| r.item.clone())?;
        s.index.with(|i| {
            let row = i.find(&item)?;
            let mut sig = row.hash.clone();
            for r in &i.rows {
                if r.links.iter().any(|l| l.target == row.id) {
                    sig.push_str(&r.hash);
                }
            }
            Some(sig)
        })
    });
    let shown = LocalResource::new(move || {
        let item = s.route.with(|r| r.item.clone());
        let p = s.route.with(|r| r.project.clone());
        let _ = signature.get();
        async move {
            match item {
                Some(i) => Some(api::read(&p, "show", json!({"item": i})).await),
                None => None,
            }
        }
    });
    view! {
        <aside class="inspector" aria-label="Item">
            {move || match shown.get() {
                None => view! { <p class="muted pad">"Loading…"</p> }.into_any(),
                Some(None) => view! { <div class="pad muted"><p>"Choose an item in the tree, or search with Ctrl+K."</p></div> }.into_any(),
                Some(Some(Err(e))) => view! { <div class="pad"><p class="error-text">{e.message}</p></div> }.into_any(),
                Some(Some(Ok(v))) => inspector_body(v),
            }}
        </aside>
    }
}

fn link_row(this: &Value, l: &Value) -> AnyView {
    let item = &l["item"];
    let name = item["key"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| item["short_id"].as_str().unwrap_or("?").to_string());
    let title = item["title"].as_str().unwrap_or("").to_string();
    let ty = l["type"].as_str().unwrap_or("").to_string();
    let review = l["review"].as_str().map(str::to_string);
    let project = l["project"].as_str().map(|p| format!("[{p}] "));
    view! {
        <li class="link">
            <span class="ltype">{ty}</span>
            {project.map(|p| view! { <span class="muted">{p}</span> })}
            {item_chip(name, title.clone())}
            <span class="ltitle">{title}</span>
            {review.map(|r| view! { <span class=format!("state {r}")>{format!("({r})")}</span> })}
            {crate::edit::unlink_button(this, l)}
        </li>
    }
    .into_any()
}

fn inspector_body(v: Value) -> AnyView {
    let s = store();
    let name = v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .unwrap_or("")
        .to_string();
    let id = v["id"].as_str().unwrap_or("").to_string();
    let title = v["title"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let file = v["file"].as_str().unwrap_or("").to_string();
    let line = v["line"].as_u64().unwrap_or(0);
    let all: Vec<Value> = v["links_out"]
        .as_array()
        .into_iter()
        .chain(v["links_in"].as_array())
        .flatten()
        .cloned()
        .collect();
    let up: Vec<Value> = all
        .iter()
        .filter(|l| l["direction"] == "up")
        .cloned()
        .collect();
    let down: Vec<Value> = all
        .iter()
        .filter(|l| l["direction"] != "up")
        .cloned()
        .collect();
    let refs = v["refs"].as_array().cloned().unwrap_or_default();
    let by = v["referenced_by"].as_array().cloned().unwrap_or_default();
    let listed = v["listed_by"].as_array().cloned().unwrap_or_default();
    let id_d = id.clone();
    let diags = move || -> Vec<crate::state::Diag> {
        s.diags.with(|d| {
            d.iter()
                .filter(|x| x.item_id().as_deref() == Some(&id_d))
                .cloned()
                .collect()
        })
    };
    let (n1, id1) = (name.clone(), id.clone());
    let where_ = format!("{file}:{line}");
    let file2 = file.clone();
    view! {
        <div class="insp">
            <div class="insp-head">
                <div class="insp-key">
                    <span class="key">{name.clone()}</span>
                    <span class="type">{ty}</span>
                    {marks(&id)}
                </div>
                <h2 class="insp-title">{title}</h2>
                <a class="where" href="#" title="Show it in its document" on:click=move |ev| {
                    ev.prevent_default();
                    let mut r = s.route.get_untracked();
                    r.persp = Persp::Document;
                    r.file = Some(file2.clone());
                    s.go(r);
                }>{where_}</a>
            </div>
            <div class="actions">
                <button on:click=move |_| copy(&n1, "key") title="Copy the key (y)">"Copy key"</button>
                <button on:click=move |_| copy(&id1, "id") title="Copy the id (Y)">"Copy id"</button>
            </div>
            {move || { let diags = diags(); (!diags.is_empty()).then(|| view! {
                <section><h3>"Problems"</h3><ul class="diags">
                    {diags.into_iter().map(|d| view! {
                        <li class=format!("diag {}", d.severity)><span class="sev">{if d.severity == "error" { "✗" } else { "!" }}</span>" "{d.message}<span class="code">{format!(" [{}]", d.code)}</span></li>
                    }).collect_view()}
                </ul></section>
            })}}
            {crate::edit::fields_editor(&v)}
            <section>
                <h3>{format!("← Upstream ({})", up.len())}</h3>
                <ul class="links">{up.iter().map(|l| link_row(&v, l)).collect_view()}</ul>
                {crate::edit::add_link(&v)}
            </section>
            <section>
                <h3>{format!("Downstream ({}) →", down.len())}</h3>
                <ul class="links">{down.iter().map(|l| link_row(&v, l)).collect_view()}</ul>
            </section>
            <section><h3>"Actions"</h3>{crate::edit::item_actions(&v)}</section>
            {(!refs.is_empty() || !by.is_empty() || !listed.is_empty()).then(|| view! {
                <section>
                    <h3>"References"</h3>
                    <ul class="links">
                        {refs.iter().map(|r| {
                            let n = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).unwrap_or("?").to_string();
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            view! { <li class="link"><span class="ltype">"ref →"</span>{item_chip(n, t.clone())}<span class="ltitle">{t}</span></li> }
                        }).collect_view()}
                        {by.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let item = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).map(str::to_string);
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            view! { <li class="link"><span class="ltype">"ref ←"</span>{item.map(|n| item_chip(n, t))}<span class="ltitle muted">{at}</span></li> }
                        }).collect_view()}
                        {listed.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let q = r["q"].as_str().map(|q| format!(" {q}")).unwrap_or_default();
                            view! { <li class="link"><span class="ltype">{if q.is_empty() { "list ←" } else { "query ←" }}</span><span class="ltitle muted">{at}<code>{q}</code></span></li> }
                        }).collect_view()}
                    </ul>
                </section>
            })}
        </div>
    }
    .into_any()
}

/// Fuzzy score of `needle` in `hay` (both lower case): consecutive and word-start
/// matches count more; `None` when not all characters are found in order.
pub fn fuzzy(needle: &str, hay: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let h: Vec<char> = hay.chars().collect();
    let mut score = 0;
    let mut at = 0;
    let mut prev: Option<usize> = None;
    for c in needle.chars() {
        let found = (at..h.len()).find(|&i| h[i] == c)?;
        score += 1;
        if prev == Some(found.wrapping_sub(1)) {
            score += 5;
        }
        if found == 0 || !h[found - 1].is_alphanumeric() {
            score += 3;
        }
        prev = Some(found);
        at = found + 1;
    }
    if hay.contains(needle) {
        score += 20;
    }
    Some(score - (h.len() as i32 / 20))
}

#[derive(Clone, PartialEq)]
enum Choice {
    Item(String, String, String),
    Command(&'static str, &'static str),
}

#[component]
fn Palette() -> impl IntoView {
    let s = store();
    let q = RwSignal::new(String::new());
    let sel = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if s.palette.get() {
            q.set(String::new());
            sel.set(0);
            if let Some(i) = input.get() {
                let _ = i.focus();
            }
        }
    });
    const COMMANDS: [(&str, &str); 12] = [
        ("browse", "Browse: the item and its links (1)"),
        ("doc", "Document: the item's file as a document (2)"),
        ("check", "Check: problems and coverage (3)"),
        ("review", "Review: links to review (4)"),
        ("impact", "Impact: what changed and what it affects (5)"),
        ("log", "Log: commits and their changes (6)"),
        (
            "model",
            "Model: item and link types, and tyr-model.yaml (7)",
        ),
        ("theme", "Theme: light, dark or as the system"),
        ("files", "Tree by files (else by trace)"),
        (
            "activity",
            "Activity: changes by you, agents and on disk (a)",
        ),
        ("reload", "Read the project again (r)"),
        ("help", "Keys and help (?)"),
    ];
    let results = Memo::new(move |_| {
        let needle = q.get().to_lowercase();
        let mut out: Vec<(i32, Choice)> = Vec::new();
        s.index.with(|i| {
            for r in &i.rows {
                let hay = format!("{} {}", r.name(), r.title()).to_lowercase();
                if let Some(sc) = fuzzy(needle.trim(), &hay) {
                    out.push((
                        sc + if r.obsolete { -10 } else { 0 },
                        Choice::Item(r.name(), r.title(), r.ty.clone()),
                    ));
                }
            }
        });
        for (c, label) in COMMANDS {
            if let Some(sc) = fuzzy(needle.trim(), &label.to_lowercase()) {
                out.push((sc - 2, Choice::Command(c, label)));
            }
        }
        if needle.trim().is_empty() {
            out.sort_by(|a, b| match (&a.1, &b.1) {
                (Choice::Command(..), Choice::Item(..)) => std::cmp::Ordering::Less,
                (Choice::Item(..), Choice::Command(..)) => std::cmp::Ordering::Greater,
                (Choice::Item(x, ..), Choice::Item(y, ..)) => natural(x, y),
                _ => std::cmp::Ordering::Equal,
            });
        } else {
            out.sort_by_key(|a| std::cmp::Reverse(a.0));
        }
        out.truncate(60);
        out.into_iter().map(|(_, c)| c).collect::<Vec<_>>()
    });
    let run = move |c: Choice| {
        s.palette.set(false);
        match c {
            Choice::Item(n, ..) => {
                s.focus(&n);
                scroll_to_focus();
            }
            Choice::Command(c, _) => match c {
                "theme" => s.theme.update(|t| {
                    *t = match t.as_str() {
                        "auto" => "light".into(),
                        "light" => "dark".into(),
                        _ => "auto".into(),
                    }
                }),
                "files" => s.nav_files.update(|f| *f = !*f),
                "activity" => s.feed.set(true),
                "reload" => s.reload(),
                "help" => s.help.set(true),
                p => {
                    if let Some(p) = Persp::ALL.into_iter().find(|x| x.slug() == p) {
                        if views::available(p, s.served().as_ref()) {
                            s.persp(p);
                        } else {
                            s.toast(views::absent_reason(p), true);
                        }
                    }
                }
            },
        }
    };
    view! {
        <Show when=move || s.palette.get()>
            <div class="overlay" on:click=move |_| s.palette.set(false)>
                <div class="palette" role="dialog" aria-label="Search" on:click=|ev| ev.stop_propagation()>
                    <input node_ref=input type="text" placeholder="Search all items, or a command…" aria-label="Search"
                        prop:value=move || q.get()
                        on:input=move |ev| { q.set(event_target_value(&ev)); sel.set(0); }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            let n = results.with(Vec::len);
                            match ev.key().as_str() {
                                "ArrowDown" => { ev.prevent_default(); sel.update(|x| *x = (*x + 1).min(n.saturating_sub(1))); }
                                "ArrowUp" => { ev.prevent_default(); sel.update(|x| *x = x.saturating_sub(1)); }
                                "Enter" => { if let Some(c) = results.with(|r| r.get(sel.get_untracked()).cloned()) { run(c); } }
                                _ => {}
                            }
                        }/>
                    <ul class="results" role="listbox">
                        {move || results.get().into_iter().enumerate().map(|(i, c)| {
                            let active = sel.get() == i;
                            let c2 = c.clone();
                            let body = match c {
                                Choice::Item(n, t, ty) => view! { <span class="key">{n}</span><span class="title">{t}</span><span class="type">{ty}</span> }.into_any(),
                                Choice::Command(_, l) => view! { <span class="cmd">"›"</span><span class="title">{l}</span> }.into_any(),
                            };
                            view! { <li role="option" class:active=active aria-selected=active.to_string() on:mousemove=move |_| sel.set(i) on:click=move |_| run(c2.clone())>{body}</li> }
                        }).collect_view()}
                    </ul>
                </div>
            </div>
        </Show>
    }
}

/// The app's keys, as the help lists them.
pub const KEYS: &[(&str, &str)] = &[
    ("Ctrl+K, /", "search all items and commands"),
    (
        "1 – 7",
        "Browse, Document, Check, Review, Impact, Log, Model",
    ),
    ("↑ ↓, j k", "the previous or next item in the tree"),
    ("f", "filter the tree (text, or a query as in tyr list)"),
    ("y, Y", "copy the item's key, its id"),
    ("a", "activity: changes by you, agents and on disk"),
    ("e", "edit the item's text (Browse); Ctrl+Enter saves"),
    ("R", "mark the link reviewed (Review)"),
    ("r", "read the project again"),
    ("Alt+← →", "back and forward (the browser's)"),
    ("esc", "close"),
    ("?", "this help"),
];

#[component]
fn Help() -> impl IntoView {
    let s = store();
    view! {
        <Show when=move || s.help.get()>
            <div class="overlay" on:click=move |_| s.help.set(false)>
                <div class="dialog" role="dialog" aria-label="Keys" on:click=|ev| ev.stop_propagation()>
                    <h2>"Keys"</h2>
                    <dl class="keys">{KEYS.iter().chain(crate::wysiwyg::EDITOR_KEYS).map(|(k, d)| view! { <dt><kbd>{*k}</kbd></dt><dd>{*d}</dd> }).collect_view()}</dl>
                    <p class="muted">"Marks: ✗ an error, ! a warning or gap, ● changed by an agent or on disk since you looked. Every view has its own address: copy it to share or bookmark it."</p>
                </div>
            </div>
        </Show>
    }
}

#[component]
fn Feed() -> impl IntoView {
    let s = store();
    view! {
        <Show when=move || s.feed.get()>
            <div class="feed" role="dialog" aria-label="Activity">
                <div class="feed-head">
                    <h2>"Activity"</h2>
                    <button on:click=move |_| s.fresh.set(HashSet::new()) title="Clear the ● marks">"Mark all seen"</button>
                    <button class="icon" on:click=move |_| s.feed.set(false) aria-label="Close">"×"</button>
                </div>
                {move || if s.activity.with(Vec::is_empty) {
                    view! { <p class="muted pad">"No changes since this window opened. Changes by agents (MCP), on disk and here are listed as they happen."</p> }.into_any()
                } else {
                    view! { <ul class="activity">{s.activity.get().into_iter().map(|a| {
                        let src = match a.source { Source::Mcp => "agent", Source::Disk => "disk", Source::Web => "you" };
                        let first = a.items.first().cloned();
                        view! {
                            <li>
                                <span class=format!("src {src}")>{src}</span>
                                <span class="time">{a.time.clone()}</span>
                                <a href="#" on:click=move |ev| { ev.prevent_default(); if let Some(i) = &first { s.focus(i); } }>{move || s.index.with(|i| a.summary(i))}</a>
                            </li>
                        }
                    }).collect_view()}</ul> }.into_any()
                }}
            </div>
        </Show>
    }
}

/// Requests from agents (`tyr navigate`) to show the user something: offered, never
/// followed on their own.
#[component]
fn Requests() -> impl IntoView {
    let s = store();
    view! {
        <div class="requests" role="region" aria-label="Requests to show you something" aria-live="polite">
            {move || {
                let open = s.requests_open.get();
                s.requests.get().into_iter().filter(|(_, later)| open || !later).map(|(r, _)| {
                    let what = r.item.clone().or_else(|| r.file.clone()).or_else(|| r.perspective.clone()).unwrap_or_default();
                    let title = r.item.as_ref().and_then(|i| s.index.with_untracked(|x| x.find(i).map(Row::title)));
                    let (r1, r2, r3) = (r.clone(), r.clone(), r.clone());
                    view! {
                        <div class="request">
                            <div class="req-from">{format!("{} asks you to look at", r.from)}</div>
                            <div class="req-what"><span class="key">{what}</span>" "{title}</div>
                            {r.message.clone().map(|m| view! { <p class="req-msg">{m}</p> })}
                            <div class="form-actions">
                                <button class="primary" on:click=move |_| s.answer(&r1, "go")>"Go there"</button>
                                <button on:click=move |_| s.answer(&r2, "later")>"Later"</button>
                                <button on:click=move |_| s.answer(&r3, "dismissed")>"Dismiss"</button>
                            </div>
                        </div>
                    }
                }).collect_view()
            }}
        </div>
    }
}

#[component]
fn Toasts() -> impl IntoView {
    let s = store();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            {move || s.toasts.get().into_iter().map(|t| view! {
                <div class="toast" class:error=t.error>{t.text}</div>
            }).collect_view()}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="ac04bc32-69a6-4adc-a721-f10135ec4f9c" type="unittest">
    /// The tree builds only the rows in view and some on either side, never past the
    /// ends: a few dozen of 6000 wherever it is scrolled.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_builds_the_rows_in_view() {
        assert_eq!(in_view(6000, 0, 900), (0, 94));
        let (first, last) = in_view(6000, 100 * ROW_H, 900);
        assert_eq!(first, 100 - OVERSCAN);
        assert!(last > 100 + 900 / ROW_H && last - first < 120);
        assert_eq!(in_view(6000, 6000 * ROW_H, 900).1, 6000);
        assert_eq!(in_view(10, 5000, 900), (0, 10));
        assert_eq!(in_view(0, 0, 0), (0, 0));
    }
}
