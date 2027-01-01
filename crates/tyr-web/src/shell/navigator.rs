//! The tree: its filter, its rows (only those in sight are built) and its keys.

use tyr_core::query::{QueryMode, check_syntax, classify};

use super::*;

/// Whether the tree's filter `f` is a query, run as `tyr list --query`, rather than text
/// matched against keys and titles: as Search tells them apart ([`classify`]), and also a
/// comparison without spaces (`risk>3`) when it is a query by its grammar.
pub fn is_query(f: &str) -> bool {
    match classify(f) {
        QueryMode::Empty => false,
        QueryMode::Cel => true,
        QueryMode::Text => f.contains(['<', '>']) && check_syntax(f).is_ok(),
    }
}

/// What the empty tree says: that it is reading, that it failed, or that there is
/// nothing (to match), never "No items yet." before the items are read, nor "Nothing
/// matches" while a query is `asked` and not answered.
pub fn tree_note(filtered: bool, asked: bool, w: &Wait) -> Note {
    match (filtered, w) {
        (true, _) if asked => Note::Loading("Reading…"),
        (true, _) => Note::Said("Nothing matches the filter."),
        (false, Wait::Reading) => Note::Loading("Reading items…"),
        (false, Wait::Failed(e)) => Note::Failed(e.clone()),
        (false, Wait::Done) => Note::Said("No items yet."),
    }
}

/// A row of the navigator.
/// The height of a row of the tree in pixels (`.tree .row` in tyr.css), and the rows built
/// beyond those in view on either side.
pub(super) const ROW_H: usize = 26;
pub(super) const OVERSCAN: usize = 30;
/// `.tree`'s top padding in pixels.
const TREE_PAD: usize = 4;

/// The rows of `n` to build when the tree is scrolled to `top` and `height` pixels high:
/// those in view and `OVERSCAN` on either side, a first and an end index.
pub(super) fn in_view(n: usize, top: usize, height: usize) -> (usize, usize) {
    // Scrolled past the end (the filter left fewer rows): the last rows.
    let first = (top / ROW_H)
        .min(n.saturating_sub(1))
        .saturating_sub(OVERSCAN);
    let last = (first + height.max(800) / ROW_H + 2 * OVERSCAN).min(n);
    (first, last)
}

/// Whether the tree's rows are others than before: compared by pointer, as a rebuild
/// always makes new ones.
fn other_rows(
    old: Option<&std::sync::Arc<Vec<NavRow>>>,
    new: Option<&std::sync::Arc<Vec<NavRow>>>,
) -> bool {
    !matches!((old, new), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b))
}

/// "Fold all" (around the focused item) or "Unfold all", in the tree's present layout.
fn fold_tree(folds: RwSignal<[Folds; 2]>, fold: bool) {
    let s = store();
    let files = s.nav_files.get_untracked();
    let obsolete = s.show_obsolete.get_untracked();
    let focus = s.route.with_untracked(|r| r.item.clone());
    let filtering = s.filter.with_untracked(|f| !f.trim().is_empty())
        || s.tree_set.with_untracked(Option::is_some);
    s.index.with_untracked(|idx| {
        // Around the focus's row kept (an item may be under several parents), else its
        // first place.
        let rows = views::ORDER.with(|o| o.borrow().clone());
        let kept = KEPT.with(|k| k.borrow().clone()).filter(|k| {
            k.last().map(|(_, id)| id.as_str())
                == focus
                    .as_deref()
                    .and_then(|i| idx.find(i))
                    .map(|r| idx.found_by(r))
                && crate::tree::keeps(&rows, k)
        });
        let path = kept
            .or_else(|| focus.as_deref().map(|i| path_to(idx, files, obsolete, i)))
            .unwrap_or_default();
        folds.update(|fs| {
            let f = &mut fs[usize::from(files)];
            if fold {
                f.fold_all(&path, filtering, files);
            } else {
                f.unfold_all();
            }
        });
    });
}

/// Row `at` of `rows`, below the deepest one shown, chosen: item `id`, that one's, is
/// focused and Current shows its trace.
fn trace_of(rows: &[NavRow], at: usize, id: &str) {
    let s = store();
    if let Some(n) = s.index.with_untracked(|i| i.find(id).map(Row::name)) {
        keep_row(rows, at - 1);
        s.focus(&n);
        crate::current::trace_here();
    }
}

thread_local! {
    /// The navigator's folds, for the palette's commands.
    static FOLDS: std::cell::Cell<Option<RwSignal<[Folds; 2]>>> = const { std::cell::Cell::new(None) };
}

/// Fold or unfold the whole tree from outside the navigator (the palette).
pub fn fold_whole_tree(fold: bool) {
    if let Some(f) = FOLDS.with(std::cell::Cell::get) {
        fold_tree(f, fold);
    }
}

#[component]
pub(super) fn Navigator() -> impl IntoView {
    let s = store();
    // What is unfolded, by trace and by files (crate::tree).
    let folds = RwSignal::new([Folds::default(), Folds::default()]);
    FOLDS.with(|f| f.set(Some(folds)));
    let query_ids: RwSignal<Option<HashSet<String>>> = RwSignal::new(None);
    let query_error: RwSignal<Option<String>> = RwSignal::new(None);
    // A filter that looks like CEL is run as `tyr list --query`; other text matches keys
    // and titles.
    let asked = crate::latest::Latest::of_view();
    let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
    crate::effects::effect(move || {
        let f = s.filter.get();
        // Asked again of another project and as this one changes.
        let _ = (project.get(), s.rev.get());
        let query = is_query(&f);
        if !query {
            query_ids.set(None);
            query_error.set(None);
        }
        let args = query.then(|| json!({"query": f, "obsolete": true}));
        asked.read(0, "list", args, move |r| match r {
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
        });
    });
    // Text typed in the filter box replaces a ready-made filter (also a type's tile in
    // Browse, which writes a query there); another project starts without one.
    crate::effects::effect(move || {
        if !s.filter.with(|f| f.trim().is_empty()) {
            s.tree_set.set(None);
        }
    });
    Effect::new(move |was: Option<String>| {
        let p = s.project();
        if was.is_some_and(|w| w != p) {
            s.tree_set.set(None);
        }
        p
    });
    // Compared by pointer, not row by row: a rebuild is a change, and comparing tens of
    // thousands of rows costs as much as building them.
    let rows = Memo::new_with_compare(
        move |_| {
            let files = s.nav_files.get();
            let f = s.filter.get().to_lowercase();
            let obsolete = s.show_obsolete.get();
            let q = query_ids.get();
            let set = s.tree_set.get();
            let filtering = set.is_some() || q.is_some() || !f.trim().is_empty();
            let matches = |r: &Row| -> bool {
                if let Some((_, ids)) = &set {
                    return ids.contains(&r.id);
                }
                if let Some(q) = &q {
                    return q.contains(&r.id);
                }
                f.trim().is_empty()
                    || r.name().to_lowercase().contains(f.trim())
                    || r.title().to_lowercase().contains(f.trim())
            };
            let shown = Shown {
                files,
                filtering,
                matches: &matches,
                obsolete,
            };
            std::sync::Arc::new(folds.with(|fs| {
                s.index
                    .with(|idx| nav_rows(idx, &shown, &fs[usize::from(files)]))
            }))
        },
        other_rows,
    );
    // Shared, not copied: tens of thousands of rows by trace.
    crate::effects::effect(move || {
        let order = rows.get();
        views::ORDER.with(|o| *o.borrow_mut() = order);
    });
    let focused = move || {
        s.route.with(|r| r.item.clone()).and_then(|i| {
            s.index
                .with(|x| x.find(&i).map(|r| x.found_by(r).to_string()))
        })
    };
    // The ready-made filters' counts, as the TUI shows them: items, each once.
    let quick_ids = move |which: Quick| -> HashSet<String> {
        match which {
            Quick::Problems => s.problems.with(|p| p.keys().cloned().collect()),
            Quick::New => {
                let named: Vec<String> = s.activity.with(|f| f.fresh.iter().cloned().collect());
                s.index.with(|i| quick_set(i, named))
            }
        }
    };
    let problems = crate::effects::memo(move || s.problems.with(HashMap::len));
    // Problems follows the check, as the TUI's quick filter does at each rescan; New
    // keeps the items it had when chosen, or looking at one would take it out of the tree.
    crate::effects::effect(move || {
        s.problems.track();
        if s.tree_set
            .with_untracked(|t| t.as_ref().is_some_and(|(w, _)| *w == Quick::Problems))
        {
            let ids = untrack(|| quick_ids(Quick::Problems));
            s.tree_set.set(if ids.is_empty() {
                None
            } else {
                Some((Quick::Problems, ids))
            });
        }
    });
    let changed = crate::effects::memo(move || quick_ids(Quick::New).len());
    // The chip's width, for the text typed after it.
    let chip: NodeRef<leptos::html::Span> = NodeRef::new();
    let chip_w = RwSignal::new(None::<i32>);
    crate::effects::effect(move || {
        let on = s.tree_set.with(Option::is_some);
        let w = chip.get().filter(|_| on).map(|c| c.offset_width());
        chip_w.set(w);
    });
    // The ready-made filters' width, kept clear at the box's right end.
    let quick_box: NodeRef<leptos::html::Span> = NodeRef::new();
    let quick_w = RwSignal::new(0i32);
    // Measured whenever its size changes (a count, the navigator opened: closed, it is not
    // laid out).
    crate::effects::effect(move || {
        let Some(q) = quick_box.get() else { return };
        let q2 = q.clone();
        let m = move || {
            quick_w.try_set(q2.offset_width());
        };
        m();
        if let Ok(cb) = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(m)
            .into_js_value()
            .dyn_into::<js_sys::Function>()
            && let Ok(o) = web_sys::ResizeObserver::new(&cb)
        {
            o.observe(&q);
            std::mem::forget(o);
        }
    });
    let pressed = move |which: Quick| {
        s.tree_set
            .with(|t| t.as_ref().is_some_and(|(w, _)| *w == which))
    };
    // A ready-made filter chosen, or let go when chosen again.
    let quick = move |which: Quick| {
        move |_| {
            if pressed(which) {
                s.tree_set.set(None);
                return;
            }
            let ids = untrack(|| quick_ids(which));
            if ids.is_empty() {
                s.toast(
                    match which {
                        Quick::Problems => "No item has a problem",
                        Quick::New => {
                            "Nothing new since you looked: no change by an agent or on disk"
                        }
                    },
                    false,
                );
                return;
            }
            s.filter.set(String::new());
            s.tree_set.set(Some((which, ids)));
        }
    };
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
    // The tree's height: measured when it is built and whenever it changes size.
    crate::effects::effect(move || {
        let Some(t) = tree.get() else { return };
        measure();
        if let Ok(cb) = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(measure)
            .into_js_value()
            .dyn_into::<js_sys::Function>()
            && let Ok(o) = web_sys::ResizeObserver::new(&cb)
        {
            o.observe(&t);
            std::mem::forget(o);
        }
    });
    // The focused item is unfolded to and scrolled to when it moves, and when the tree is
    // laid out anew (by trace or files, a filter started or cleared, obsolete items); not
    // again when the project changes around it, nor when the user scrolls away or folds
    // its group. Another project starts folded.
    let focus_id = crate::effects::memo(focused);
    let loaded = crate::effects::memo(move || s.index.with(|i| !i.rows.is_empty()));
    let doc_file = crate::effects::memo(move || {
        s.route.with(|r| {
            (r.persp == Persp::Document)
                .then(|| r.file.clone())
                .flatten()
        })
    });
    let filtering = crate::effects::memo(move || {
        s.filter.with(|f| !f.trim().is_empty()) || s.tree_set.with(Option::is_some)
    });
    let project = crate::effects::memo(move || s.project());
    Effect::new(move |was: Option<bool>| {
        let now = filtering.get();
        if now && was == Some(false) {
            folds.update(|fs| fs.iter_mut().for_each(Folds::filter_started));
        }
        now
    });
    Effect::new(move |was: Option<String>| {
        let id = focus_id.get();
        let files = s.nav_files.get();
        let obsolete = s.show_obsolete.get();
        let _ = (filtering.get(), loaded.get());
        let doc = doc_file.get();
        let p = project.get();
        // The row clicked or stepped to stays as it is: an item under several parents is
        // not moved to its first place, nor anything unfolded for it.
        let switched = was.as_ref().is_some_and(|w| *w != p);
        // A query sent and not answered: the rows are not known, the place kept stays.
        let asked =
            s.filter.with_untracked(|f| is_query(f)) && query_ids.with_untracked(Option::is_none);
        let shown = !switched
            && id.as_deref().is_some_and(|i| {
                KEPT.with(|k| {
                    k.borrow().as_deref().is_some_and(|k| {
                        k.last().is_some_and(|(_, x)| x == i)
                            && rows.with_untracked(|r| crate::tree::keeps(r, k))
                    })
                })
            });
        let path = (id.as_deref())
            .filter(|_| !shown)
            .map(|i| s.index.with_untracked(|x| path_to(x, files, obsolete, i)))
            .unwrap_or_default();
        if !shown && !asked {
            KEPT.with(|k| *k.borrow_mut() = (!path.is_empty()).then(|| path.clone()));
        }
        // Only a change of the folds builds the rows again: by trace unfolded, that is
        // tens of thousands of rows for each step.
        folds.maybe_update(|fs| {
            let mut changed = false;
            if switched {
                changed = *fs != <[Folds; 2]>::default();
                *fs = Default::default();
            }
            let f = &mut fs[usize::from(files)];
            if !shown {
                changed |= f.reveal(&path);
            }
            // An open document's file is unfolded in the tree by files.
            if files && let Some(d) = &doc {
                for dir in crate::tree::dirs_of(d) {
                    changed |= f.show(dir);
                }
                changed |= f.show(d);
            }
            changed
        });
        let Some(id) = id else { return p };
        // Once the rows are built anew.
        let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
            let Some(t) = tree.get_untracked() else {
                return;
            };
            let pos = rows.with_untracked(|r| kept_row(r, &id));
            if let Some(pos) = pos {
                // The tree's top padding lies above the first row.
                let (y, h) = (TREE_PAD + pos * ROW_H, t.client_height().max(0) as usize);
                let top = t.scroll_top().max(0) as usize;
                if y < top || y + ROW_H > top + h {
                    t.set_scroll_top((y + ROW_H / 2).saturating_sub(h / 2) as i32);
                }
            }
            measure();
        });
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(cb.unchecked_ref());
        }
        p
    });
    // Fold or unfold a group as the user does: with a filter, it is unfolded unless folded.
    let toggle = move |group: &str| {
        let filtering = query_ids.with_untracked(Option::is_some)
            || s.tree_set.with_untracked(Option::is_some)
            || s.filter.with_untracked(|f| !f.trim().is_empty());
        folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].toggle(group, filtering));
    };
    // The row the keyboard is on: a file or "N more" row by its place (`cursor`), else the
    // focused item's row kept; one tab stop for the whole tree, as Current.
    let cursor: RwSignal<Option<String>> = RwSignal::new(None);
    let active = crate::effects::memo(move || {
        let focus = focus_id.get();
        let c = cursor.get();
        rows.with(|r| {
            (c.and_then(|p| r.iter().position(|x| x.place == p)))
                .filter(|&i| {
                    !matches!(r[i].kind, NavKind::Item { .. }) || Some(&r[i].id) == focus.as_ref()
                })
                .or_else(|| focus.as_deref().and_then(|id| kept_row(r, id)))
        })
    });
    // A focus moved (from the keys too, which keep the item's row): the cursor follows it.
    crate::effects::effect(move || {
        focus_id.track();
        cursor.set(None);
    });
    // Keep row `at` in view, scrolling as little as needed.
    let show_row = move |at: usize| {
        if let Some(t) = tree.get_untracked() {
            let (top, h) = (
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            );
            let y = TREE_PAD + at * ROW_H;
            if y < top {
                t.set_scroll_top(y as i32);
            } else if y + ROW_H > top + h {
                t.set_scroll_top((y + ROW_H).saturating_sub(h) as i32);
            }
        }
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let all = rows.get_untracked();
        let page = tree
            .get_untracked()
            .map_or(10, |t| t.client_height().max(0) as usize / ROW_H);
        let key = ev.key();
        let Some(step) = crate::tree::key_step(&all, active.get_untracked(), &key, page) else {
            return;
        };
        ev.prevent_default();
        ev.stop_propagation();
        match step {
            crate::tree::Step::To(at) => {
                let row = &all[at];
                cursor.set(Some(row.place.clone()));
                show_row(at);
                if matches!(row.kind, NavKind::Item { .. }) {
                    keep_row(&all, at);
                    if let Some(n) = s.index.with_untracked(|i| i.find(&row.id).map(Row::name)) {
                        s.focus(&n);
                        scroll_to_focus();
                    }
                }
            }
            crate::tree::Step::Toggle(at) => {
                cursor.set(Some(all[at].place.clone()));
                toggle(&all[at].place);
            }
            crate::tree::Step::Choose(at) => match &all[at].kind {
                NavKind::Item { .. } => {
                    keep_row(&all, at);
                    if let Some(n) = s
                        .index
                        .with_untracked(|i| i.find(&all[at].id).map(Row::name))
                    {
                        s.focus(&n);
                        scroll_to_focus();
                    }
                }
                NavKind::File { file, .. } => {
                    let mut r = s.route.get_untracked();
                    r.persp = Persp::Document;
                    r.file = Some(file.clone());
                    s.go(r);
                }
                NavKind::Dir { path, .. } => toggle(path),
                NavKind::More { group, .. } => {
                    // The cursor stays on the place: the first row shown in its stead.
                    folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].untrim(group));
                    cursor.set(rows.with_untracked(|r| r.get(at).map(|x| x.place.clone())));
                }
                NavKind::Deeper { item } => trace_of(&all, at, item),
            },
        }
    };
    view! {
        <aside class="nav" id="nav" aria-label="Items" class:closed=move || !crate::panes::is_open(Pane::Nav)
            class:drawer=move || crate::panes::is_drawer(Pane::Nav)
            style=move || {
                let (pins, current) = crate::panes::section_shares(s.panes.pins_share.get(), s.panes.current_share.get());
                format!("--pins-share: {pins}%; --current-share: {current}%")
            }>
            {crate::panes::rail(Pane::Nav)}
            {crate::pins::rail_count()}
            // The pane's head: its name and close, at its top as the inspector's.
            <div class="nav-head-row">
                <span class="nav-name">"Tree"</span>
                {crate::panes::close_button(Pane::Nav)}
            </div>
            <crate::pins::PinnedSection/>
            <crate::current::CurrentSection/>
            // The tree's own head: its layout and the buttons that act on it alone.
            <div class="nav-head">
                <div class="nav-top">
                <div class="seg" role="group" aria-label="Tree layout">
                    <button class:active=move || !s.nav_files.get() aria-pressed=move || (!s.nav_files.get()).to_string() title="The tree by trace" on:click=move |_| { s.nav_files.set(false); crate::state::save("tyr-nav", "trace"); }>{icon(Icon::Trace)}<span class="seg-label">"By trace"</span></button>
                    <button class:active=move || s.nav_files.get() aria-pressed=move || s.nav_files.get().to_string() title="The tree by files" on:click=move |_| { s.nav_files.set(true); crate::state::save("tyr-nav", "files"); }>{icon(Icon::Files)}<span class="seg-label">"By files"</span></button>
                </div>
                <span class="nav-tools">
                    <button class="icon sm" title="Unfold the whole tree" aria-label="Unfold the whole tree"
                        on:click=move |_| fold_tree(folds, false)>{icon(Icon::UnfoldAll)}</button>
                    <button class="icon sm" title="Fold the tree around the focused item" aria-label="Fold the tree around the focused item"
                        on:click=move |_| fold_tree(folds, true)>{icon(Icon::FoldAll)}</button>
                    <button class="icon sm toggle" class:active=move || s.show_obsolete.get()
                        aria-pressed=move || s.show_obsolete.get().to_string()
                        title=move || if s.show_obsolete.get() { "Obsolete items are shown: hide them" } else { "Show obsolete items" }
                        aria-label="Show obsolete items"
                        on:click=move |_| s.show_obsolete.update(|o| *o = !*o)>{icon(Icon::Archive)}</button>
                </span>
                </div>
                <label class="field-icon" style=move || format!("--quick-w: {}px", quick_w.get())>
                    {icon(Icon::Filter)}
                    // A ready-made filter shows as a chip in the box: its name and how many
                    // items it keeps; × or Esc removes it, typing replaces it.
                    {part(move || s.tree_set.with(|t| t.as_ref().map(|(w, ids)| (w.name(), ids.len()))).map(|(name, n)| view! {
                        <span class="filter-chip" node_ref=chip title=format!("The tree shows the {n} items of the filter {name}")>
                            <span class="name">{name}</span>
                            {format!(" · {n}")}
                            <button class="x" title="Remove the filter (Esc)" aria-label=format!("Remove the filter {name}")
                                on:click=move |ev| { ev.prevent_default(); ev.stop_propagation(); s.tree_set.set(None); }>{icon(Icon::X)}</button>
                        </span>
                    }))}
                    <input id="filter" class="filter" type="search"
                        placeholder=move || if s.tree_set.with(Option::is_some) { "" } else { "Filter (f)" }
                        title="Filter the tree: text, or a query as in tyr list (f)"
                        aria-label=move || match s.tree_set.with(|t| t.as_ref().map(|(w, ids)| (w.name(), ids.len()))) {
                            Some((name, n)) => format!("Filter the tree: {name}, {n} items; type to filter by text or a query instead"),
                            None => "Filter the tree: text, or a query as in tyr list".to_string(),
                        }
                        style=move || chip_w.get().map(|w| format!("padding-left: min({}px, calc(100% - var(--quick-w, 0px) - 30px))", w + 13)).unwrap_or_default()
                        prop:value=move || s.filter.get()
                        on:keydown=move |ev| {
                            let k = ev.key();
                            if s.tree_set.with_untracked(Option::is_some)
                                && (k == "Escape" || (k == "Backspace" && event_target_value(&ev).is_empty()))
                            {
                                ev.prevent_default();
                                // Not on to the window's Esc, which closes a drawer.
                                ev.stop_propagation();
                                s.tree_set.set(None);
                            }
                        }
                        on:input=move |ev| s.filter.set(event_target_value(&ev))/>
                    // The ready-made filters, at the box's right end: counted toggles; the
                    // chip's × or Esc lets go of one.
                    <span class="quick" node_ref=quick_box>
                        <button on:click=quick(Quick::Problems) aria-pressed=move || pressed(Quick::Problems).to_string() class:active=move || pressed(Quick::Problems)
                            aria-label=move || format!("Problems: {} items", problems.get())
                            title=move || format!("Problems: {} items with a problem", problems.get())>{icon(Icon::Warning)}<span class="n">{part(move || problems.get())}</span></button>
                        <button on:click=quick(Quick::New) aria-pressed=move || pressed(Quick::New).to_string() class:active=move || pressed(Quick::New)
                            aria-label=move || format!("New since you looked: {} items", changed.get())
                            title=move || format!("New since you looked: {} items changed by an agent or on disk", changed.get())>{icon(Icon::Changed)}<span class="n">{part(move || changed.get())}</span></button>
                    </span>
                </label>
                {part(move || query_error.get().map(|e| view! { <div class="filter-error">{said(&e)}</div> }))}
            </div>
            <div class="tree" role="tree" node_ref=tree tabindex="0" aria-label="Tree"
                // Only a row built (in view, or near): the tree builds no other.
                aria-activedescendant=move || {
                    let (top, height) = scroll.get();
                    let (first, last) = in_view(rows.with(|r| r.len()), top, height);
                    active.get().filter(|i| (first..last).contains(i)).map(|i| format!("nav-{i}"))
                }
                on:keydown=on_key
                on:scroll=move |ev| {
                    if let Some(t) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                        scroll.set((t.scroll_top().max(0) as usize, t.client_height().max(0) as usize));
                    }
                }>
                {part(move || {
                    let f = focused();
                    let cur = active.get();
                    let cur_file = s.route.with(|r| (r.persp == Persp::Document).then(|| r.file.clone()).flatten());
                    // Only the rows in view (and some around them) are built: a project of
                    // thousands of items would otherwise rebuild them all on every change.
                    let (top, height) = scroll.get();
                    let all = rows.get();
                    let n = all.len();
                    let (first, last) = in_view(n, top, height);
                    let shown: Vec<(usize, NavRow)> = all.iter().cloned().enumerate().skip(first).take(last - first).collect();
                    let body = shown.into_iter().map(|(i, row)| {
                        // Placed by its index: no spacer above it changes as the tree scrolls.
                        let pad = format!("top:{}px;padding-left:{}px", i * ROW_H, 8 + row.depth * 14);
                        let row_id = format!("nav-{i}");
                        let is_cursor = cur == Some(i);
                        match row.kind {
                            // A directory by files: the whole row folds or unfolds it.
                            NavKind::Dir { path, open } => {
                                let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(&path).to_string();
                                let (p1, p2) = (path.clone(), path.clone());
                                view! {
                                    <div class="row dir" id=row_id class:cursor=is_cursor role="treeitem" style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())} aria-expanded=open.to_string()
                                        title=p2 on:click=move |_| toggle(&p1)>
                                        <span class="twisty">{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</span>
                                        {icon(Icon::Folder)}
                                        <span class="title">{name}</span>
                                    </div>
                                }.into_any()
                            }
                            NavKind::File { file, open, empty } => {
                                let f1 = file.clone();
                                let f2 = file.clone();
                                let f3 = file.clone();
                                let open_doc = cur_file.as_deref() == Some(file.as_str());
                                // The whole row opens the file in the Document perspective.
                                view! {
                                    <div class="row file" id=row_id class:focused=open_doc class:cursor=is_cursor role="treeitem" style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())} aria-expanded=(!empty).then(|| open.to_string())
                                        title=format!("Open {} as a document", f2)
                                        on:click=move |_| { let mut r = s.route.get_untracked(); r.persp = Persp::Document; r.file = Some(f3.clone()); s.go(r); }>
                                        {if empty { view! { <span class="twisty"></span> }.into_any() } else { view! {
                                            <button class="twisty" tabindex="-1" aria-label=if open { "Fold" } else { "Unfold" } title=if open { "Fold" } else { "Unfold" } on:click=move |ev| { ev.stop_propagation(); toggle(&f1); }>{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</button>
                                        }.into_any() }}
                                        {icon(Icon::File)}
                                        // In its directory: the file's name.
                                        <a class="title" href="#" tabindex="-1" on:click=|ev| ev.prevent_default()>{file.rsplit('/').next().unwrap_or(&file).to_string()}</a>
                                    </div>
                                }.into_any()
                            }
                            NavKind::Item { has_children, open } => {
                                let Some(r) = s.index.with_untracked(|i| i.find(&row.id).cloned()) else { return ().into_any() };
                                let is_focus = f.as_deref() == Some(row.id.as_str());
                                // A root though something is above it (by files an item is never at the
                                // top).
                                let note = s.index.with_untracked(|x| match x.by_id.get(&row.id) {
                                    Some(&i) if row.depth == 0 && !x.is_root(i) => {
                                        crate::tree::root_note(x, s.show_obsolete.get_untracked(), i)
                                    }
                                    _ => None,
                                });
                                let name = r.name();
                                let n2 = name.clone();
                                let at = i;
                                view! {
                                    <div class="row" id=row_id class:focused=is_focus class:cursor=is_cursor class:dim=row.dim class:obsolete=r.obsolete role="treeitem" aria-selected=is_focus.to_string() style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())}
                                        aria-expanded=has_children.then(|| open.to_string())
                                        on:click=move |_| { cursor.set(None); rows.with_untracked(|r| keep_row(r, at)); s.focus(&n2) }>
                                        {if has_children {
                                            // Folded in this place alone.
                                            let place = row.place.clone();
                                            view! { <button class="twisty" tabindex="-1" aria-label=if open { "Fold" } else { "Unfold" } title=if open { "Fold" } else { "Unfold" } on:click=move |ev| { ev.stop_propagation(); toggle(&place); }>{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</button> }.into_any()
                                        } else { view! { <span class="twisty"></span> }.into_any() }}
                                        <span class="key" title=note>{name}</span>
                                        <span class="title" title=r.title()>{r.title()}</span>
                                        {marks(&r.id)}
                                    </div>
                                }.into_any()
                            }
                            // After "Fold all" the rows of a group left out; at the deepest level what is
                            // below, in the item's own trace. One view for both, for the wasm's size.
                            kind @ (NavKind::More { .. } | NavKind::Deeper { .. }) => {
                                let (pad, title, text) = match &kind {
                                    NavKind::More { n, .. } => (pad, "Show the other rows".to_string(), format!("{n} more")),
                                    // Less far in where the tree is narrow, so that its words fit.
                                    _ => (
                                        format!("top:{}px;padding-left:min({}px, calc(100% - 200px))", i * ROW_H, 8 + row.depth * 14),
                                        format!("The tree ends at level {}: Current shows what is below this item", crate::tree::MAX_DEPTH + 1),
                                        "More below: show its trace".to_string(),
                                    ),
                                };
                                view! {
                                    <div class="row more" id=row_id class:cursor=is_cursor role="treeitem" style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())}
                                        title=title on:click=move |_| match &kind {
                                            NavKind::More { group, .. } => folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].untrim(group)),
                                            NavKind::Deeper { item } => rows.with_untracked(|r| trace_of(r, i, item)),
                                            _ => {}
                                        }>
                                        <span class="twisty"></span>
                                        <span class="title">{text}</span>
                                    </div>
                                }.into_any()
                            }
                        }
                    }).collect_view();
                    view! { <div class="tree-rows" style=format!("height:{}px", n * ROW_H)>{body}</div> }
                })}
                {part(move || rows.with(|r| r.is_empty()).then(|| view! { <div class="muted pad">{part(move || {
                    let filtered = !s.filter.with(String::is_empty) || s.tree_set.with(Option::is_some);
                    // A query sent and not yet answered: nothing is known to match or not.
                    let asked = s.filter.with(|f| is_query(f)) && query_ids.with(Option::is_none) && query_error.with(Option::is_none);
                    let wait = s.reading.get();
                    // Nothing yet: how to start, which says itself that there is no document.
                    let start = !filtered && matches!(wait, Wait::Done);
                    let documents = s.index.with(|i| !(i.rows.is_empty() && i.docs.is_empty()));
                    view! {
                        {(!start || documents).then(|| note_view(tree_note(filtered, asked, &wait)))}
                        {start.then(crate::itemize::start)}
                    }
                })}</div> }))}
            </div>
        </aside>
    }
}
