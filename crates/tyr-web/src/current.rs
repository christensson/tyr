//! The navigator's section "Current": the trace of the focused item, as `tyr trace` gives
//! it, between the pinned items and the tree; its rows are the core's
//! (`tyr_core::api::current`), as the terminal UI's layout "current" shows them.
//!
//! The section follows the focus when it moves from elsewhere (the tree, a link, the
//! palette, Document, a request); a row chosen inside it focuses its item and leaves the
//! section as it is, and `.` (or the crosshair in its head) traces from the focused item.
//! The trace is read with `trace` (all of upstream, two levels of downstream), one read at
//! a time, the latest asked for winning, and kept per item and revision.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use tyr_core::api::ItemSummary;
use tyr_core::api::current::{
    Build, Built, DOWN_DEPTH, Folds, Kind, Node, Part, Read, nodes, parent, project_name, root_row,
    step,
};
use tyr_core::api::list::TraceResult;
use tyr_core::api::wire::{Hello, ServedProject};
use wasm_bindgen::JsCast;

use crate::icons::{Icon, icon};
use crate::panes::{Pane, Share};
use crate::state::{saved, store};

/// The height of a row in pixels (`.cur-list .row` in tyr.css), and the rows built beyond
/// those in view on either side.
const ROW_H: usize = 26;
const OVERSCAN: usize = 20;

/// Who the section is traced from: an item of a project, as the address names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Root {
    pub project: String,
    pub item: String,
}

/// What a trace is read at: the revision of the project shown, and of the opened one when
/// that is another ([`at`]).
type At = (u64, u64);

/// What the section shows: the trace read for `root` at `rev`, or why not.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    root: Root,
    rev: At,
    read: Result<Arc<Read>, String>,
}

/// Traces kept, newest last.
const KEPT: usize = 24;

/// The section's state, for the keys and the palette.
#[derive(Clone, Copy)]
struct State {
    root: RwSignal<Option<Root>>,
    open: RwSignal<bool>,
    /// The focus that the next move goes to, which the trace does not follow.
    inside: StoredValue<Option<(String, Option<String>)>>,
    /// The root only has another name: the trace is the same.
    renamed: StoredValue<bool>,
}

thread_local! {
    static STATE: std::cell::Cell<Option<State>> = const { std::cell::Cell::new(None) };
}

/// Whether the section is unfolded: kept in `tyr-open-current`.
const OPEN_KEY: &str = "tyr-open-current";

/// `.`, "Trace from here": trace from the focused item (unfolding the section).
pub fn trace_here() {
    let s = store();
    let Some(st) = STATE.with(std::cell::Cell::get) else {
        return;
    };
    let Some(item) = s.route.with_untracked(|r| r.item.clone()) else {
        s.toast("Nothing to trace: focus an item", false);
        return;
    };
    st.root.set(Some(Root {
        project: s.project(),
        item,
    }));
    if !st.open.get_untracked() {
        st.open.set(true);
        crate::state::save(OPEN_KEY, "1");
    }
    // The trace shows in the navigator: open it (a drawer in a narrow window).
    let shown = untrack(|| crate::panes::is_open(Pane::Nav) || crate::panes::is_drawer(Pane::Nav));
    if !shown {
        crate::panes::toggle(Pane::Nav);
    }
}

/// Items of `project` have other names (`now` gives an item's): the trace keeps its root,
/// its folds and the keyboard's row.
pub fn renamed(project: &str, now: &dyn Fn(&str) -> Option<String>) {
    let Some(st) = STATE.with(std::cell::Cell::get) else {
        return;
    };
    let (shown, item) = (store().route).with_untracked(|r| (r.project.clone(), r.item.clone()));
    if shown == project
        && let Some(k) = item.and_then(|i| now(&i))
    {
        st.inside.set_value(Some((shown, Some(k))));
    }
    let root = st.root.get_untracked().filter(|r| r.project == project);
    if let Some(item) = root.and_then(|r| now(&r.item)) {
        st.renamed.set_value(true);
        let project = project.to_string();
        st.root.set(Some(Root { project, item }));
    }
}

/// The opened project: the one that knows its links to its externals' items, in which
/// the trace is read and whose items are named without a project.
fn home() -> Option<String> {
    store().hello.with_untracked(|h| {
        (h.as_ref()?.projects.iter())
            .find(|p| p.home)
            .map(|p| p.id.clone())
    })
}

/// The state the traces are of. They are read in the opened project ([`read_trace`]): a
/// link written in another project shown is in them only once the opened one has read the
/// file too, a moment later, as a revision of its own.
fn at() -> At {
    let s = store();
    let shown = s.route.with(|r| r.project.clone());
    let served = |h: &Option<Hello>| h.as_ref().map_or(0, |h| opened_rev(&shown, &h.projects));
    (s.rev.get(), s.hello.with(served))
}

/// The revision of the opened project while another one, `shown`, is: 0 when it is shown
/// itself, whose own revision counts then, so that nothing is read twice.
fn opened_rev(shown: &str, projects: &[ServedProject]) -> u64 {
    (projects.iter().find(|p| p.home))
        .filter(|p| p.id != shown)
        .map_or(0, |p| p.revision)
}

/// Fold or unfold the section (the palette).
pub fn toggle_open() {
    if let Some(st) = STATE.with(std::cell::Cell::get) {
        st.open.update(|o| *o = !*o);
        crate::state::save(OPEN_KEY, if st.open.get_untracked() { "1" } else { "0" });
    }
}

/// Read the trace of `root`: all of upstream and the first levels of downstream, both at
/// once.
async fn read_trace(root: &Root) -> Result<Read, String> {
    // Read in the opened project, which knows its links to its externals' items: an
    // external project knows them only when it lists this one.
    let (project, item) = match home() {
        Some(h) if h != root.project => (h, format!("{}:{}", root.project, root.item)),
        _ => (root.project.clone(), root.item.clone()),
    };
    let (up, down) = crate::api::join(
        crate::api::op_as::<TraceResult>(&project, "trace", json!({"item": item, "up": true})),
        crate::api::op_as::<TraceResult>(
            &project,
            "trace",
            json!({"item": item, "down": true, "depth": DOWN_DEPTH}),
        ),
    )
    .await;
    match (up, down) {
        (Ok((u, _)), Ok((d, _))) => Ok(Read::new(project, u, d)),
        (Err(e), _) | (_, Err(e)) => Err(e.message),
    }
}

/// The section: absent never (it says what to do with nothing focused); its header folds
/// it (kept) and traces from the focused item; its rows go where the tree's go.
#[component]
pub fn CurrentSection() -> impl IntoView {
    let s = store();
    let root = RwSignal::new(None::<Root>);
    let open = RwSignal::new(saved(OPEN_KEY).as_deref() != Some("0"));
    let inside = StoredValue::new(None::<(String, Option<String>)>);
    let renamed = StoredValue::new(false);
    STATE.with(|c| {
        c.set(Some(State {
            root,
            open,
            inside,
            renamed,
        }))
    });
    let shown = RwSignal::new(None::<Shown>);
    // The 200 ms after the root changed: the rows before stay, then the loading icon, at
    // once rather than after its own delay.
    let slow = RwSignal::new(false);
    let folds = RwSignal::new(Folds::default());
    let grafts: RwSignal<HashMap<String, (At, Vec<Node>)>> = RwSignal::new(HashMap::new());
    let asked = StoredValue::new(HashSet::<String>::new());
    let cache = StoredValue::new(Vec::<(Root, At, Arc<Read>)>::new());
    let busy = StoredValue::new(false);
    // The keyboard's row, by its place: kept on its row when a change moves the rows.
    let cursor = RwSignal::new(None::<String>);
    let list: NodeRef<leptos::html::Div> = NodeRef::new();
    let scroll = RwSignal::new((0usize, 0usize));
    let now = crate::effects::memo(at);
    let visible = crate::effects::memo(move || {
        open.get() && (crate::panes::is_open(Pane::Nav) || crate::panes::is_drawer(Pane::Nav))
    });
    // The focus, as the address names it.
    let focus = crate::effects::memo(move || s.route.with(|r| (r.project.clone(), r.item.clone())));
    // Follow the focus when it moves from elsewhere.
    crate::effects::effect(move || {
        let (project, item) = focus.get();
        if inside.with_value(|i| i.as_ref() == Some(&(project.clone(), item.clone()))) {
            inside.set_value(None);
            return;
        }
        inside.set_value(None);
        let to = item.map(|item| Root { project, item });
        if root.with_untracked(|r| *r != to) {
            root.set(to);
        }
    });
    // A new root: its own folds, and the rows before kept 200 ms at most.
    Effect::new(move |was: Option<Option<Root>>| {
        let now = root.get();
        let same = renamed.get_value();
        renamed.set_value(false);
        if !same && was.as_ref().is_some_and(|w| *w != now) {
            folds.set(Folds::default());
            grafts.set(HashMap::new());
            asked.set_value(HashSet::new());
            cursor.set(None);
        }
        slow.set(false);
        let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
            if root.try_with_untracked(|r| *r == now) == Some(true) {
                slow.try_set(true);
            }
        });
        if let Some(w) = web_sys::window() {
            let _ =
                w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 200);
        }
        root.get_untracked()
    });
    // Read what is wanted: one read at a time, the latest root and revision winning, each
    // trace kept per revision.
    fn pump(
        root: RwSignal<Option<Root>>,
        shown: RwSignal<Option<Shown>>,
        cache: StoredValue<Vec<(Root, At, Arc<Read>)>>,
        busy: StoredValue<bool>,
        visible: Memo<bool>,
        now: Memo<At>,
    ) {
        if visible.try_get_untracked() != Some(true) {
            return;
        }
        let Some(want) = root.get_untracked() else {
            shown.set(None);
            return;
        };
        let Some(rev) = now.try_get_untracked() else {
            return;
        };
        if shown.with_untracked(|x| x.as_ref().is_some_and(|x| x.root == want && x.rev == rev)) {
            return;
        }
        let hit = cache.with_value(|c| {
            (c.iter().rev())
                .find(|(r, v, _)| *r == want && *v == rev)
                .map(|(.., t)| t.clone())
        });
        if let Some(read) = hit {
            shown.set(Some(Shown {
                root: want,
                rev,
                read: Ok(read),
            }));
            return;
        }
        if busy.get_value() {
            return;
        }
        busy.set_value(true);
        spawn_local(async move {
            let t0 = crate::api::perf::now();
            let got = read_trace(&want).await;
            crate::api::perf::since("current: trace read", t0);
            if busy.try_set_value(false).is_some() {
                return;
            }
            let read = got.map(Arc::new);
            if let Ok(r) = &read {
                cache.update_value(|c| {
                    c.retain(|(x, v, _)| !(*x == want && *v == rev));
                    c.push((want.clone(), rev, r.clone()));
                    if c.len() > KEPT {
                        c.remove(0);
                    }
                });
            }
            if root.try_with_untracked(|r| r.as_ref() == Some(&want)) == Some(true) {
                shown.set(Some(Shown {
                    root: want,
                    rev,
                    read,
                }));
            }
            pump(root, shown, cache, busy, visible, now);
        });
    }
    crate::effects::effect(move || {
        let _ = (root.track(), now.track(), visible.get());
        pump(root, shown, cache, busy, visible, now);
    });
    // The rows, of the trace shown (another root's for 200 ms after a move).
    let built: Memo<Built> = crate::effects::memo(move || {
        let project = s.route.with(|r| r.project.clone());
        shown.with(|x| {
            let Some(Shown { read: Ok(read), .. }) = x else {
                return Built::default();
            };
            // Only this revision's: an older one is read again (`wanted`).
            let rev = now.get();
            let served = s.served_ids();
            let g: HashMap<String, Vec<Node>> = grafts.with(|g| {
                (g.iter())
                    .filter(|(_, (v, _))| *v == rev)
                    .map(|(k, (_, v))| (k.clone(), v.clone()))
                    .collect()
            });
            s.index.with(|idx| {
                let here = idx.revision > 0;
                // This project's item read below the depth read: whether the index knows
                // items below it; another project's may have.
                let may_have = |it: &ItemSummary, p: &str| {
                    if p != project || !here {
                        return true;
                    }
                    (idx.by_id.get(&it.id)).is_none_or(|&i| !idx.children()[i].is_empty())
                };
                folds.with(|f| {
                    Build {
                        read,
                        folds: f,
                        grafts: &g,
                        // Named as the project read in names them: a click on another
                        // project's row moves the route, not the names.
                        shown: &read.project,
                        projects: &served,
                        may_have: &may_have,
                    }
                    .rows()
                })
            })
        })
    });
    // Groups unfolded below what was read: read them, a revision's each once.
    crate::effects::effect(move || {
        let wanted = built.with(|b| b.wanted.clone());
        let rev = now.get();
        // The project the trace was read in: the items wanted are named as it names them.
        let Some(project) = shown.with_untracked(|x| {
            x.as_ref()
                .and_then(|x| x.read.as_ref().ok())
                .map(|r| r.project.clone())
        }) else {
            return;
        };
        let at_root = root.get_untracked();
        for (place, item) in wanted {
            let fresh = grafts.with_untracked(|g| g.get(&place).is_some_and(|(v, _)| *v == rev));
            if fresh || asked.with_value(|a| a.contains(&place)) {
                continue;
            }
            asked.update_value(|a| {
                a.insert(place.clone());
            });
            let project = project.clone();
            let at_root = at_root.clone();
            spawn_local(async move {
                let got = crate::api::op_as::<TraceResult>(
                    &project,
                    "trace",
                    json!({"item": item, "down": true, "depth": DOWN_DEPTH}),
                )
                .await;
                if root.try_with_untracked(|r| *r != at_root) != Some(false) {
                    return;
                }
                asked.update_value(|a| {
                    a.remove(&place);
                });
                let kids = match got {
                    Ok((t, _)) => nodes(t.downstream.unwrap_or_default(), DOWN_DEPTH),
                    Err(e) => {
                        store().toast(e.message, true);
                        Vec::new()
                    }
                };
                grafts.update(|g| {
                    g.insert(place, (rev, kids));
                });
            });
        }
    });
    // The focused item, by project and id: its rows are marked.
    let focused = crate::effects::memo(move || {
        let (project, item) = focus.get();
        let item = item?;
        let own = s.index.with(|x| x.find(&item).map(|r| r.id.clone()));
        let other = || crate::shell::of_another(&item).map(|[p, _, id]| (p, id));
        own.map(|id| (project, id)).or_else(other)
    });
    let measure = move || {
        if let Some(t) = list.get_untracked() {
            scroll.set((
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            ));
        }
    };
    // Resized (the navigator shorter, the window narrower): the item's row stays in view.
    let resized = move || {
        if let Some(t) = list.get_untracked() {
            let (top, h) = (
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            );
            if let Some(at) = built.try_with_untracked(|b| root_row(&b.rows)).flatten() {
                let y = at * ROW_H;
                if y < top || y + ROW_H > top + h {
                    t.set_scroll_top((y + ROW_H).saturating_sub(h.max(ROW_H) * 2 / 3) as i32);
                }
            }
        }
        measure();
    };
    crate::effects::effect(move || {
        let Some(t) = list.get() else { return };
        measure();
        if let Ok(cb) = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(resized)
            .into_js_value()
            .dyn_into::<js_sys::Function>()
            && let Ok(o) = web_sys::ResizeObserver::new(&cb)
        {
            o.observe(&t);
            std::mem::forget(o);
        }
    });
    // A new trace shown: its item's row in view, a third down, with what is above it.
    Effect::new(move |was: Option<Option<Root>>| {
        let now = shown.with(|x| x.as_ref().map(|x| x.root.clone()));
        let _ = open.get();
        if was.as_ref() != Some(&now) {
            let at = built.with_untracked(|b| root_row(&b.rows)).unwrap_or(0);
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                if let Some(t) = list.get_untracked() {
                    let h = t.client_height().max(0) as usize;
                    t.set_scroll_top((at * ROW_H).saturating_sub(h / 3) as i32);
                }
                measure();
            });
            if let Some(w) = web_sys::window() {
                let _ = w.request_animation_frame(cb.unchecked_ref());
            }
        }
        now
    });
    // The cursor's row now, and putting it on row `at`.
    let cur_at = crate::effects::memo(move || {
        cursor.with(|c| {
            (c.as_ref()).and_then(|p| built.with(|b| b.rows.iter().position(|r| &r.place == p)))
        })
    });
    let set_cursor = move |at: Option<usize>| {
        cursor
            .set(at.and_then(|a| built.with_untracked(|b| b.rows.get(a).map(|r| r.place.clone()))));
    };
    // Keep row `at` in view.
    let reveal = move |at: usize| {
        if let Some(t) = list.get_untracked() {
            let (top, h) = (
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            );
            let y = at * ROW_H;
            if y < top {
                t.set_scroll_top(y as i32);
            } else if y + ROW_H > top + h {
                t.set_scroll_top((y + ROW_H).saturating_sub(h) as i32);
            }
        }
    };
    // Choose row `at`: its item focused where it is, the section left as it is.
    let choose = move |at: usize| {
        let Some(row) = built.with_untracked(|b| b.rows.get(at).cloned()) else {
            return;
        };
        set_cursor(Some(at));
        match row.kind {
            Kind::More { group, .. } => {
                folds.update(|f| {
                    f.whole.insert(group);
                });
                // On the first row shown in its stead.
                set_cursor(Some(at));
            }
            Kind::Item(e) => {
                let Some((project, _)) = &e.at else {
                    s.toast(format!("{}: {}", e.name, e.title), false);
                    return;
                };
                let to = if *project == s.project() {
                    s.focus_route(&e.item)
                } else if s.served_ids().contains(project) {
                    crate::shell::other_route(project, &e.item)
                } else {
                    s.toast(format!("{}: its project is not served here", e.name), false);
                    return;
                };
                if s.route.with_untracked(|r| *r == to) {
                    return;
                }
                inside.set_value(Some((to.project.clone(), to.item.clone())));
                if *project == s.project() {
                    s.focus(&e.item);
                } else {
                    s.go(to);
                }
                crate::shell::scroll_to_focus();
            }
            _ => {}
        }
    };
    // Trace from row `at`'s item.
    let trace_from = move |at: usize| {
        let Some(Kind::Item(e)) = built.with_untracked(|b| b.rows.get(at).map(|r| r.kind.clone()))
        else {
            return;
        };
        let Some((project, _)) = e.at.clone() else {
            return;
        };
        choose(at);
        root.set(Some(Root {
            project,
            item: e.item.clone(),
        }));
    };
    let toggle = move |at: usize| {
        if let Some((place, Some(o))) = built.with_untracked(|b| {
            b.rows
                .get(at)
                .and_then(|r| r.entry().map(|e| (r.place.clone(), e.open)))
        }) {
            folds.update(|f| f.toggle(&place, o));
        }
    };
    let fold = move |_| {
        open.update(|o| *o = !*o);
        crate::state::save(OPEN_KEY, if open.get_untracked() { "1" } else { "0" });
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let rows = built.with_untracked(|b| b.rows.clone());
        let at = cur_at
            .get_untracked()
            .or_else(|| {
                focused.with_untracked(|f| {
                    rows.iter()
                        .position(|r| r.entry().and_then(|e| e.at.as_ref()) == f.as_ref())
                })
            })
            .or_else(|| root_row(&rows));
        let go = move |to: Option<usize>| {
            if let Some(t) = to {
                set_cursor(Some(t));
                reveal(t);
            }
        };
        match ev.key().as_str() {
            "ArrowDown" | "j" => go(step(&rows, at, true)),
            "ArrowUp" | "k" => go(step(&rows, at, false)),
            "Home" => go(step(&rows, None, true)),
            "End" => go(
                (rows.iter()).rposition(|r| matches!(r.kind, Kind::Item(_) | Kind::More { .. }))
            ),
            "ArrowRight" => {
                match at.and_then(|a| rows.get(a).and_then(|r| r.entry()).map(|e| (a, e.open))) {
                    Some((a, Some(false))) => toggle(a),
                    Some((a, Some(true))) => go(step(&rows, Some(a), true)),
                    _ => {}
                }
            }
            "ArrowLeft" => {
                match at.and_then(|a| rows.get(a).and_then(|r| r.entry()).map(|e| (a, e.open))) {
                    Some((a, Some(true))) => toggle(a),
                    Some((a, _)) => go(parent(&rows, a)),
                    None => {}
                }
            }
            "Enter" | " " => {
                if let Some(a) = at {
                    choose(a);
                }
            }
            "." => {
                if let Some(a) = at {
                    trace_from(a);
                }
            }
            _ => return,
        }
        ev.prevent_default();
        ev.stop_propagation();
    };
    let head_name = move || {
        let project = home().unwrap_or_else(|| s.route.with(|r| r.project.clone()));
        root.with(|r| {
            r.as_ref().map(|r| {
                let n = s
                    .index
                    .with(|i| i.find(&r.item).map(crate::state::Row::name));
                match (r.project == project, n) {
                    (true, Some(n)) => n,
                    // Another project's, by its key, also when another item is focused since.
                    (true, None) => {
                        let traced = shown.with(|x| {
                            let x = x.as_ref().filter(|x| x.root == *r)?;
                            x.read.as_ref().ok()?.item.key.clone()
                        });
                        traced.unwrap_or_else(|| r.item.clone())
                    }
                    (false, _) => format!("{}:{}", r.project, r.item),
                }
            })
        })
    };
    // The focused item when the section is traced from another one: it can trace from it.
    let elsewhere = move || {
        let (project, item) = focus.get();
        let item = item?;
        let named = root.with(|r| {
            r.as_ref()
                .is_some_and(|r| r.project == project && r.item == item)
        });
        // Named otherwise (by id, say): the item read.
        let read = shown.with(|x| {
            (x.as_ref())
                .filter(|x| root.with(|r| r.as_ref() == Some(&x.root)))
                .and_then(|x| x.read.as_ref().ok())
                .map(|r| (r.project.clone(), r.item.id.clone()))
        });
        let same = named || (read.is_some() && read == focused.get());
        (!same).then(|| {
            s.index
                .with(|i| i.find(&item).map(crate::state::Row::name))
                .unwrap_or_else(|| crate::shell::called(item))
        })
    };
    let body = move || {
        let wanted = root.get();
        let x = shown.get();
        let waiting = x.as_ref().map(|x| &x.root) != wanted.as_ref();
        if wanted.is_none() {
            return view! { <p class="muted pad cur-note">"Choose an item: its trace shows here"</p> }.into_any();
        }
        // Read only while waiting: a trace shown before the 200 ms is not drawn again.
        if waiting {
            let slow = slow.get();
            if slow || x.is_none() {
                // After the 200 ms the rows were kept, the icon shows at once (`.waited`).
                return view! { <p class="muted pad cur-note" class:waited=slow>{crate::shell::loading("Reading the trace…")}</p> }.into_any();
            }
        }
        if let Some(Shown { read: Err(e), .. }) = &x {
            return view! { <p class="muted pad cur-note">{e.clone()}</p> }.into_any();
        }
        let (top, height) = scroll.get();
        let (all, n) = built.with(|b| (b.rows.clone(), b.rows.len()));
        let first = (top / ROW_H)
            .min(n.saturating_sub(1))
            .saturating_sub(OVERSCAN);
        let last = (first + height.max(400) / ROW_H + 2 * OVERSCAN).min(n);
        let f = focused.get();
        let cur = cur_at.get();
        let here = s.route.with(|r| r.project.clone());
        let served = s.served_ids();
        let rows = (all.into_iter().enumerate().skip(first).take(last - first)).map(|(i, row)| {
            let style = format!("top:{}px;padding-left:{}px", i * ROW_H, 8 + row.depth * 14);
            let level = (row.depth + 1).to_string();
            let id = format!("cur-{i}");
            let is_cursor = cur == Some(i);
            match row.kind {
                Kind::Item(e) => {
                    let is_focus = e.at.is_some() && e.at == f;
                    let root_row = row.part == Part::Root;
                    let tip = std::iter::once(format!("{}: {}", e.name, e.title))
                        .chain(e.about.iter().cloned())
                        .collect::<Vec<_>>()
                        .join("\n");
                    // The tree's marks, for the project shown's items.
                    let marks = (e.at.as_ref()).filter(|(p, _)| *p == here).map(|(_, id)| crate::shell::marks(id));
                    // Another project's item: its name muted, giving way before its key, the
                    // project's whole id in its tooltip.
                    let (proj, own) = match e.at.as_ref() {
                        Some((p, _)) => {
                            let short = format!("{}:", project_name(p, &served));
                            match e.name.strip_prefix(&short) {
                                Some(own) => (Some((short, p.clone())), own.to_string()),
                                None => (None, e.name.clone()),
                            }
                        }
                        _ => (None, e.name.clone()),
                    };
                    view! {
                        <div class="row" id=id role="treeitem" style=style
                            class:focused=is_focus class:cursor=is_cursor class:root=root_row
                            class:obsolete=e.obsolete class:gone=e.at.is_none()
                            aria-selected=is_focus.to_string()
                            aria-expanded=e.open.map(|o| o.to_string())
                            {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", level)}
                            title=tip
                            on:click=move |_| { if crate::shell::selecting() { choose(i) } }>
                            {match e.open {
                                Some(o) => view! {
                                    <button class="twisty" tabindex="-1" aria-label=if o { "Fold" } else { "Unfold" } title=if o { "Fold" } else { "Unfold" }
                                        on:click=move |ev| { ev.stop_propagation(); toggle(i); }>
                                        {icon(if o { Icon::ChevronDown } else { Icon::ChevronRight })}
                                    </button>
                                }.into_any(),
                                None => view! { <span class="twisty"></span> }.into_any(),
                            }}
                            {root_row.then(|| view! { <span class="cur-at" title="Traced from this item">{icon(Icon::Crosshair)}</span> })}
                            {e.link.clone().map(|l| view! { <span class="ltype">{l}</span> })}
                            {proj.map(|(p, id)| view! { <span class="cur-proj" title=id>{p}</span> })}
                            <span class="key">{own}</span>
                            <span class="title">{e.title.clone()}</span>
                            {e.cycle.then(|| view! { <span class="cur-tag">"cycle"</span> })}
                            {e.review.clone().map(|r| view! { <span class=format!("state {r}")>{r.clone()}</span> })}
                            {marks}
                        </div>
                    }
                    .into_any()
                }
                Kind::More { n, .. } => view! {
                    <div class="row more" id=id role="treeitem" style={style}
                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", level)}
                        class:cursor=is_cursor
                        title="Show the other rows" on:click=move |_| choose(i)>
                        <span class="twisty"></span>
                        <span class="title">{format!("{n} more")}</span>
                    </div>
                }
                .into_any(),
                // Inside a `role="tree"` every row is a treeitem: these two can't be chosen.
                Kind::Reading => view! {
                    <div class="row more" id=id role="treeitem" aria-disabled="true" aria-busy="true" style=style>
                        <span class="twisty"></span>
                        {crate::shell::loading("Reading…")}
                    </div>
                }
                .into_any(),
                Kind::NoLinks => view! {
                    <div class="row more" id=id role="treeitem" aria-disabled="true" style=style>
                        <span class="twisty"></span>
                        <span class="title">"No links to or from it"</span>
                    </div>
                }
                .into_any(),
            }
        });
        view! { <div class="cur-rows" style=format!("height:{}px", n * ROW_H)>{rows.collect_view()}</div> }.into_any()
    };
    view! {
        // With nothing to trace it is one line: the tree below moves once, when the first
        // item is chosen, never again with the focus.
        <section class="current" id="current" aria-label="Current: the focused item's trace" class:folded=move || !open.get()
            class:untraced=move || root.with(Option::is_none)>
            <div class="cur-head">
                <button class="cur-toggle" aria-expanded=move || open.get().to_string() aria-controls="current-list"
                    title=move || if open.get() { "Fold the current trace" } else { "Unfold the current trace" }
                    on:click=fold>
                    {part(move || icon(if open.get() { Icon::ChevronDown } else { Icon::ChevronRight }))}
                    <span>"Current"</span>
                    <span class="cur-root">{part(head_name)}</span>
                </button>
                {part(move || elsewhere().map(|n| {
                    let label = format!("Trace from {n} (.)");
                    view! {
                        <button class="icon sm ghost" title=label.clone() aria-label=label on:click=move |_| trace_here()>
                            {icon(Icon::Crosshair)}
                        </button>
                    }
                }))}
            </div>
            <Show when=move || open.get()>
                <div class="cur-list" id="current-list" role="tree" tabindex="0" node_ref=list
                    aria-label="The focused item's trace: upstream, the item, downstream"
                    aria-activedescendant=move || cur_at.get().map(|c| format!("cur-{c}"))
                    on:keydown=on_key
                    on:focus=move |_| {
                        // Tabbed into: the cursor on the focused item's row, else the item's.
                        if cur_at.get_untracked().is_none() {
                            let f = focused.get_untracked();
                            let at = built.with_untracked(|b| {
                                let at = |r: &tyr_core::api::current::CurRow| r.entry().and_then(|e| e.at.clone());
                                (b.rows.iter().position(|r| f.is_some() && at(r) == f))
                                    .or_else(|| b.rows.iter().position(|r| r.part == Part::Root))
                            });
                            set_cursor(at);
                        }
                    }
                    on:scroll=move |ev| {
                        if let Some(t) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                            scroll.set((t.scroll_top().max(0) as usize, t.client_height().max(0) as usize));
                        }
                    }>
                    {part(body)}
                </div>
            </Show>
        </section>
        {part(move || open.get().then(|| view! { <crate::panes::ShareSplitter which=Share::Current/> }))}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="3f4ed9c4-ffa8-4df6-a04c-e65d15157a8f" type="unittest">
    /// Current keeps its root for a row chosen inside it: the focus moved there is
    /// remembered as the section's own (`inside`), and the section follows only a move
    /// from elsewhere; `.` and the head's crosshair trace from the focused item, and the
    /// navigator shows the section between the pinned items and the tree, with a
    /// separator of its own (10–40 %, 25 % at first, `tyr-h-current`).
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn current_keeps_its_root_for_a_click() {
        let code = include_str!("current.rs");
        // A row chosen: the route it goes to is the section's own move.
        let choose = &code[code.find("let choose = move |at: usize|").unwrap()..];
        let set = choose
            .find("inside.set_value(Some((to.project.clone(), to.item.clone())))")
            .unwrap();
        let go = choose.find("s.focus(&e.item)").unwrap();
        assert!(set < go);
        // The focus followed unless it is that move.
        let follow = &code[code
            .find("// Follow the focus when it moves from elsewhere.")
            .unwrap()..];
        assert!(follow.find("inside.with_value(").unwrap() < follow.find("root.set(to)").unwrap());
        // `.` (shell's keys) and the palette.
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("\".\" => crate::current::trace_here(),"));
        assert!(shell.contains("\"trace-here\" => crate::current::trace_here(),"));
        // Between the pins and the tree.
        let pins = shell.find("<crate::pins::PinnedSection/>").unwrap();
        let cur = shell.find("<crate::current::CurrentSection/>").unwrap();
        let tree = shell.find("<div class=\"tree\" role=\"tree\"").unwrap();
        assert!(pins < cur && cur < tree);
        assert_eq!(Share::Current.spec(), ("tyr-h-current", 25, 10, 40));
        assert!(!Share::Current.across());
        assert!(code.contains("<crate::panes::ShareSplitter which=Share::Current/>"));
    }

    /// <tyr-item id="df24156a-c3dc-43b4-aa65-2ba3ae9e648b" type="unittest">
    /// Current reads its trace again when the opened project, in which it is read, moves on
    /// while another one is shown: a link made in that one is known there a moment later.
    /// With the opened project shown its own revision alone counts.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_trace_is_of_both_projects_states() {
        let served = |id: &str, home: bool, revision: u64| -> ServedProject {
            serde_json::from_value(json!({
                "id": id, "name": id, "home": home, "readonly": false,
                "revision": revision, "vcs": false, "review": false, "events": false
            }))
            .unwrap()
        };
        let at = |opened| {
            [
                served("demo/pump", true, opened),
                served("demo/cust-a", false, 7),
            ]
        };
        assert_eq!(opened_rev("demo/cust-a", &at(3)), 3);
        assert_eq!(opened_rev("demo/cust-a", &at(4)), 4);
        assert_eq!(opened_rev("demo/pump", &at(4)), 0);
        assert_eq!(opened_rev("demo/pump", &[]), 0);
        let code = include_str!("current.rs");
        let code = &code[..code.find("mod tests").unwrap()];
        assert!(!code.contains("rev = s.rev"), "every read at `at`");
    }

    /// <tyr-item id="65b8926f-65c5-40be-b7cd-068492ac6723" type="unittest">
    /// Current's cursor is kept by its row's place, not its index, so that a link added
    /// above it leaves it on its row (a place gone, it falls back to the focused item's
    /// row); and its rows that cannot be chosen, "Reading…" and "No links", are tree items
    /// marked disabled, as a tree's rows must all be.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn current_keeps_its_cursor_by_place() {
        let code = include_str!("current.rs");
        assert!(code.contains("let cursor = RwSignal::new(None::<String>);"));
        assert!(code.contains("b.rows.iter().position(|r| &r.place == p)"));
        let keys = &code[code.find("let on_key = move").unwrap()..];
        let at = &keys[..keys.find("let go = ").unwrap()];
        assert!(at.contains("cur_at") && at.contains("focused.with_untracked"));
        for kind in ["Kind::Reading => view!", "Kind::NoLinks => view!"] {
            let row = &code[code.find(kind).unwrap()..];
            let row = &row[row.find("<div").unwrap()..];
            let row = &row[..row.find('>').unwrap()];
            assert!(
                row.contains(r#"role="treeitem" aria-disabled="true""#),
                "{kind}"
            );
        }
    }
}
