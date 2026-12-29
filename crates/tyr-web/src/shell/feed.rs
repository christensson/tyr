//! The activity: what changed while the page is open, by whom, and what is new of it.

use super::*;

#[component]
pub(super) fn Feed() -> impl IntoView {
    let s = store();
    // The feed takes the focus when it opens, so that Esc and screen readers are in it.
    let feed_box: NodeRef<leptos::html::Div> = NodeRef::new();
    crate::effects::effect(move || {
        if let Some(d) = feed_box.get() {
            crate::keyboard::give(&d);
        }
    });
    let new = crate::effects::memo(move || {
        let p = s.route.with(|r| r.project.clone());
        s.activity.with(|f| f.new_count(&p))
    });
    // The rows' ages go on while the feed is open.
    let tick = RwSignal::new(0u32);
    if let Ok(h) = set_interval_with_handle(
        move || {
            if s.feed.get_untracked() {
                tick.update(|t| *t = t.wrapping_add(1));
            }
        },
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || h.clear());
    }
    let nothing_to_mark =
        crate::effects::memo(move || new.get() == 0 && s.activity.with(|f| f.fresh.is_empty()));
    // Cleared by the user, rather than empty since the page opened.
    let cleared = RwSignal::new(false);
    let close: NodeRef<leptos::html::Button> = NodeRef::new();
    let clear = move |_| {
        s.activity.update(|f| {
            f.clear();
        });
        cleared.set(true);
        // The button goes with the rows it cleared: the focus stays in the feed.
        if let Some(b) = close.get_untracked() {
            crate::keyboard::give(&b);
        }
    };
    view! {
        <Show when=move || s.feed.get()>
            <div class="feed" role="dialog" aria-label="Activity" tabindex="-1" node_ref=feed_box>
                <div class="feed-head">
                    <h2>"Activity"{part(move || (new.get() > 0).then(|| view! { " " <span class="feed-new">{format!("{} new", new.get())}</span> }))}</h2>
                    <button class="sm ghost" on:click=move |_| s.mark_all_seen()
                        disabled=move || nothing_to_mark.get()
                        title="Mark every change seen: the rows and the items' marks">{icon(Icon::Eye)}"Mark all seen"</button>
                    <button class="sm ghost" on:click=clear disabled=move || s.activity.with(|f| f.rows.is_empty())
                        title="Empty the list (the ● marks stay)">{icon(Icon::ListX)}"Clear"</button>
                    <button class="icon sm feed-close" node_ref=close on:click=move |_| s.feed.set(false) aria-label="Close" title="Close (Esc)">{icon(Icon::X)}</button>
                </div>
                <Show when=move || !s.activity.with(|f| f.rows.is_empty()) fallback=move || if cleared.get() {
                    let still = match s.activity.with(|f| f.fresh.len()) {
                        0 => String::new(),
                        1 => " 1 item is still marked ●: the filter New since you looked lists it.".to_string(),
                        n => format!(" {n} items are still marked ●: the filter New since you looked lists them."),
                    };
                    empty_state(Icon::ListX, "Cleared", format!("New changes show here.{still}")).into_any()
                } else {
                    empty_state(Icon::Activity, "Nothing yet", "Changes by agents (MCP), on disk and here are listed as they happen.").into_any()
                }>
                    // Rows by their number: a row opened or a new change leaves the others
                    // (and the keyboard's focus) in place.
                    <ul class="activity"><For each=move || s.activity.with(|f| f.rows.clone()) key=|a| a.n children=move |a| activity_row(a, tick)/></ul>
                    <p class="feed-foot">{format!("The last {ACTIVITY_KEPT} changes since this page opened")}</p>
                </Show>
            </div>
        </Show>
    }
}

/// A row of the activity: new (bold, a leading ●) while by others and not opened yet.
fn activity_row(a: crate::state::Activity, tick: RwSignal<u32>) -> AnyView {
    let s = store();
    let src = a.by.word();
    let i = match a.by {
        By::Agent => Icon::Bot,
        By::Disk => Icon::Disk,
        By::You => Icon::User,
    };
    let n = a.n;
    let inert = a.items.is_empty();
    let at = a.at;
    // Counted again when the feed opens or changes, and every 30 s while it is open.
    let time = move || {
        s.activity.track();
        tick.track();
        crate::state::ago(at, (js_sys::Date::now() / 1000.0) as u64)
    };
    let is_new = crate::effects::memo(move || {
        let p = s.route.with(|r| r.project.clone());
        s.activity.with(|f| {
            (f.rows.iter())
                .find(|x| x.n == n)
                .is_some_and(|x| f.is_new(x, &p))
        })
    });
    let a = StoredValue::new(a);
    let summary = move || {
        let shown = s.route.with(|r| r.project.clone());
        s.index.with(|i| {
            a.with_value(|a| match a.project == shown {
                true => a.summary(|id| i.find(id).map(Row::name)),
                false => a.summary_elsewhere(&s.name_of(&a.project)),
            })
        })
    };
    // Where it says how many: which.
    let in_full = move || {
        let shown = s.route.with(|r| r.project.clone());
        a.with_value(|a| {
            (a.project == shown)
                .then(|| s.index.with(|i| a.in_full(|id| i.find(id).map(Row::name))))
        })
    };
    // The whole row goes to the (first) item it changed, and is seen.
    view! {
        <li class:inert=inert class:new=move || is_new.get() on:click=move |_| if selecting() { s.open_activity(n); }>
            {part(move || if is_new.get() {
                view! { <span class="mark fresh" title="New: not opened yet">{icon(Icon::Changed)}</span> }.into_any()
            } else {
                view! { <span class="mark"></span> }.into_any()
            })}
            <span class=format!("src {src}") title=format!("Changed by {src}")>{icon(i)}{src}</span>
            <a class="summary" href="#" on:click=|ev| ev.prevent_default() title=in_full
                aria-label=move || if is_new.get() { format!("New: {}", summary()) } else { summary() }>{part(summary)}</a>
            <span class="time">{part(time)}</span>
        </li>
    }
    .into_any()
}
