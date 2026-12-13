//! A small combobox for choosing a field or a fixed value (ADR 0037): each choice shows
//! its text in plain words with the text as written faint beside it where the two read
//! apart, hidden from screen readers; typing filters on either text; the answer is always
//! the value as written. Native `<select>`s cannot show the faint part, and their type-ahead
//! matches only the start of the visible text.
//!
//! One non-generic entry point, [`choice_box`], whose callers pass a [`Callback`]: each
//! closure type would copy the whole view into the wasm (AGENTS.md).

use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::icons::{Icon, icon};

/// One choice: the value answered, as written, and how it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// As written: what is answered, written to the file or put in a query.
    pub value: String,
    /// The text shown.
    pub shown: String,
    /// The text as written, shown faint beside `shown` where the two read apart.
    pub written: Option<String>,
    /// The heading of the section it is in, shown over its first choice while nothing is
    /// typed.
    pub group: Option<&'static str>,
}

impl Choice {
    /// `value` read as `shown`, the written text beside it where they read apart.
    pub fn new(value: &str, shown: String) -> Choice {
        let written = tyr_core::display::reads_apart(value, &shown).then(|| value.to_string());
        Choice {
            value: value.to_string(),
            shown,
            written,
            group: None,
        }
    }
}

/// How well `needle` (lower case) matches `c`, by its text shown or as written; `None`
/// when it matches neither. Scored as the palette scores.
pub fn choice_matches(needle: &str, c: &Choice) -> Option<i32> {
    let hay = format!("{} {}", c.shown, c.value).to_lowercase();
    crate::shell::fuzzy(needle, &hay)
}

/// The places of the choices that match `needle`, best first (all, in order, for none).
pub fn filtered(needle: &str, choices: &[Choice]) -> Vec<usize> {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return (0..choices.len()).collect();
    }
    let mut scored: Vec<(i32, usize)> = (choices.iter().enumerate())
        .filter_map(|(i, c)| choice_matches(&needle, c).map(|s| (s, i)))
        .collect();
    // Stable: equal scores keep the choices' order.
    crate::sort::by(&mut scored, |a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

/// The text as written beside a choice's: faint, in the mono font, and hidden from screen
/// readers, which read the choice's text alone.
pub fn written_view(written: Option<String>) -> Option<AnyView> {
    written.map(|w| view! { <span class="written" aria-hidden="true">{w}</span> }.into_any())
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A combobox named `label` over `choices`, showing the one whose value is `current`
/// (`empty`, muted, when none is; the value itself when the choices lack it). Closed, it is
/// a button named "label: choice": a click, ↓ ↑, Enter or Space opens it, a letter opens
/// it with the letter typed. Open, a combobox filter over the list: ↑ ↓ Home End move, Enter picks, Esc closes it and gives
/// the button the keys back (the form or panel around it stays open), Tab or a click
/// outside closes it unchanged. `data_k` names the button for a panel that gives the keys
/// back after drawing again (the builder).
pub fn choice_box(
    label: String,
    choices: Vec<Choice>,
    current: Signal<String>,
    empty: Option<&'static str>,
    data_k: Option<String>,
    on_pick: Callback<String>,
) -> AnyView {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let list_id = format!("cb{n}");
    let choices = StoredValue::new(choices);
    let open = RwSignal::new(false);
    // Where the open list is drawn: fixed to the window, so that no pane that scrolls cuts it.
    let pos = RwSignal::new(String::new());
    let needle = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    let shown =
        crate::effects::memo(move || needle.with(|t| choices.with_value(|c| filtered(t, c))));
    let button = NodeRef::<leptos::html::Button>::new();
    let input = NodeRef::<leptos::html::Input>::new();
    let wrap = NodeRef::<leptos::html::Span>::new();
    let close = move |focus: bool| {
        // After the view is gone (a panel drawn again, a form closed), there is nothing
        // to close.
        if open.try_set(false).is_some() {
            return;
        }
        needle.try_set(String::new());
        if focus && let Some(Some(b)) = button.try_get_untracked() {
            let _ = b.focus();
        }
    };
    let start = move |typed: String| {
        // The current choice active, unless a letter starts a filter.
        let at = match typed.is_empty() {
            true => current.with_untracked(|v| {
                choices.with_value(|c| c.iter().position(|x| x.value == *v).unwrap_or(0))
            }),
            false => 0,
        };
        needle.set(typed);
        active.set(at);
        pos.set("visibility: hidden".into());
        open.set(true);
        place(button, wrap, pos, open);
        request_animation_frame(move || {
            if let Some(Some(i)) = input.try_get_untracked() {
                let _ = i.focus();
            }
            scroll_active(wrap);
        });
    };
    let pick = move |i: usize| {
        if let Some(v) = choices.with_value(|c| c.get(i).map(|c| c.value.clone())) {
            on_pick.run(v);
        }
        close(true);
    };
    let label2 = StoredValue::new(label.clone());
    let list_id2 = list_id.clone();
    let lid = StoredValue::new(list_id.clone());
    let opt_id = move |i: usize| lid.with_value(|l| format!("{l}-{i}"));
    // The text the closed box shows, for its name: "Status: In review".
    let face_text = move || {
        let v = current.get();
        choices
            .with_value(|c| c.iter().find(|x| x.value == v).map(|c| c.shown.clone()))
            .or_else(|| empty.filter(|_| v.is_empty()).map(str::to_string))
            .unwrap_or(v)
    };
    let face = move || {
        let v = current.get();
        let hit = choices.with_value(|c| c.iter().find(|x| x.value == v).cloned());
        match (hit, empty) {
            (Some(c), _) => {
                view! { <span class="choice-text">{c.shown}</span>{written_view(c.written)} }
                    .into_any()
            }
            (None, Some(e)) if v.is_empty() => {
                view! { <span class="choice-text muted">{e}</span> }.into_any()
            }
            (None, _) => view! { <span class="choice-text">{v}</span> }.into_any(),
        }
    };
    view! {
        <span class="choice" node_ref=wrap
            on:focusout=move |ev: web_sys::FocusEvent| {
                // Focus leaving the box altogether closes it.
                let inside = ev.related_target()
                    .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                    .zip(wrap.try_get_untracked().flatten())
                    .is_some_and(|(t, w)| w.contains(Some(&t)));
                if !inside && open.try_get_untracked().unwrap_or(false) {
                    close(false);
                }
            }>
            <button type="button" class="choice-btn" node_ref=button
                aria-label=move || format!("{}: {}", label2.get_value(), face_text()) aria-haspopup="listbox"
                aria-expanded=move || open.get().to_string() data-k=data_k
                on:click=move |_| if open.get_untracked() { close(true) } else { start(String::new()) }
                on:keydown=move |ev: web_sys::KeyboardEvent| {
                    let k = ev.key();
                    let plain = !(ev.ctrl_key() || ev.meta_key() || ev.alt_key());
                    if plain && k.chars().count() == 1 && k != " " {
                        // A letter opens the box with it typed; no shortcut of the page.
                        ev.prevent_default();
                        ev.stop_propagation();
                        start(k);
                    } else if k == "ArrowDown" || k == "ArrowUp" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        start(String::new());
                    }
                }>
                {face}
                {icon(Icon::ChevronDown)}
            </button>
            {move || open.get().then(|| {
                let list_id = list_id2.clone();
                view! {
                    <div class="choice-pop" style=move || pos.get()>
                        <input type="text" class="choice-filter" node_ref=input role="combobox"
                            aria-label=label2.get_value() aria-autocomplete="list" aria-expanded="true"
                            aria-controls=list_id.clone() autocomplete="off" spellcheck="false"
                            placeholder="Type to filter"
                            aria-activedescendant=move || shown.with(|s| (!s.is_empty()).then(|| opt_id(s[active.get().min(s.len() - 1)])))
                            prop:value=move || needle.get()
                            on:input=move |ev| { needle.set(event_target_value(&ev)); active.set(0); }
                            on:keydown=move |ev: web_sys::KeyboardEvent| {
                                let k = ev.key();
                                let len = shown.with_untracked(Vec::len);
                                let at = active.get_untracked().min(len.saturating_sub(1));
                                let to = match k.as_str() {
                                    "ArrowDown" => Some((at + 1).min(len.saturating_sub(1))),
                                    "ArrowUp" => Some(at.saturating_sub(1)),
                                    "Home" => Some(0),
                                    "End" => Some(len.saturating_sub(1)),
                                    "PageDown" => Some((at + 8).min(len.saturating_sub(1))),
                                    "PageUp" => Some(at.saturating_sub(8)),
                                    _ => None,
                                };
                                if let Some(to) = to {
                                    ev.prevent_default();
                                    active.set(to);
                                    scroll_active(wrap);
                                } else if k == "Enter" {
                                    // Not the form's submit: the choice.
                                    ev.prevent_default();
                                    ev.stop_propagation();
                                    if let Some(i) = shown.with_untracked(|s| s.get(at).copied()) {
                                        pick(i);
                                    }
                                } else if k == "Escape" {
                                    ev.prevent_default();
                                    ev.stop_propagation();
                                    close(true);
                                } else if k == "Tab" {
                                    close(false);
                                }
                            }/>
                        <ul class="choice-list" role="listbox" id=list_id aria-label=label2.get_value()>
                            {move || {
                                let headed = needle.with(|t| t.trim().is_empty());
                                let cur = current.get();
                                let at = active.get();
                                let mut last: Option<&'static str> = None;
                                choices.with_value(|cs| shown.with(|s| {
                                    let mut out = Vec::with_capacity(s.len());
                                    for (k, &i) in s.iter().enumerate() {
                                        let c = &cs[i];
                                        if headed && c.group.is_some() && c.group != last {
                                            last = c.group;
                                            out.push(view! { <li class="choice-group" role="presentation">{c.group}</li> }.into_any());
                                        }
                                        let sel = c.value == cur;
                                        out.push(view! {
                                            <li role="option" id=opt_id(i) class="choice-opt" class:active=k == at
                                                aria-selected=sel.to_string() title=c.written.clone()
                                                on:mousedown=|ev| ev.prevent_default()
                                                on:click=move |_| pick(i)>
                                                <span class="choice-text">{c.shown.clone()}</span>
                                                {written_view(c.written.clone())}
                                            </li>
                                        }.into_any());
                                    }
                                    if out.is_empty() {
                                        out.push(view! { <li class="choice-none muted" role="presentation">"Nothing matches"</li> }.into_any());
                                    }
                                    out
                                }))
                            }}
                        </ul>
                    </div>
                }
            })}
        </span>
    }
    .into_any()
}

/// Keeps the active choice in view inside the open list.
fn scroll_active(wrap: NodeRef<leptos::html::Span>) {
    request_animation_frame(move || {
        if let Some(el) = wrap
            .try_get_untracked()
            .flatten()
            .and_then(|w| w.query_selector(".choice-opt.active").ok().flatten())
        {
            let o = web_sys::ScrollIntoViewOptions::new();
            o.set_block(web_sys::ScrollLogicalPosition::Nearest);
            el.scroll_into_view_with_scroll_into_view_options(&o);
        }
    });
}

/// While the list is open, keeps it beside the button: below it, or above when there is
/// more room there than below, as tall as that room allows (up to 260 px of choices),
/// within the window's width. Looked at each frame, since a pane around may scroll.
fn place(
    button: NodeRef<leptos::html::Button>,
    wrap: NodeRef<leptos::html::Span>,
    at: RwSignal<String>,
    open: RwSignal<bool>,
) {
    request_animation_frame(move || {
        // Closed, or the view gone: the loop ends.
        if !open.try_get_untracked().unwrap_or(false) {
            return;
        }
        let (Some(Some(b)), Some(Some(w)), Some(win)) = (
            button.try_get_untracked(),
            wrap.try_get_untracked(),
            web_sys::window(),
        ) else {
            return;
        };
        let w0 = w;
        let w = win;
        let Some(pop) = w0.query_selector(".choice-pop").ok().flatten() else {
            // Not drawn yet.
            return place(button, wrap, at, open);
        };
        let num = |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|h| h.as_f64());
        let (vw, vh) = (
            num(w.inner_width()).unwrap_or(1e6),
            num(w.inner_height()).unwrap_or(1e6),
        );
        let r = b.get_bounding_client_rect();
        let width = pop.get_bounding_client_rect().width();
        // The filter and the frame take about 50 px besides the list.
        let (below, above) = (vh - r.bottom() - 8.0, r.top() - 8.0);
        let up = below < 200.0 && above > below;
        let list = ((if up { above } else { below }) - 50.0).clamp(80.0, 260.0);
        let left = r.left().min(vw - width - 8.0).max(4.0);
        let side = if up {
            format!("bottom: {:.0}px", vh - r.top() + 2.0)
        } else {
            format!("top: {:.0}px", r.bottom() + 2.0)
        };
        let style = format!(
            "{side}; left: {left:.0}px; min-width: {:.0}px; --choice-h: {list:.0}px",
            r.width()
        );
        if at.try_get_untracked().is_some_and(|s| s != style) {
            at.try_set(style);
        }
        place(button, wrap, at, open);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(value: &str, shown: &str) -> Choice {
        Choice::new(value, shown.to_string())
    }

    /// <tyr-item id="702b3b83-5a35-45cb-83b3-2a33fbdc5d11" type="unittest">
    /// A choice is found by its text shown or as written, ranked as the palette ranks; the
    /// written text is kept beside it only where the two read apart.
    /// <tyr-link type="verifies" target="163cb664-bd16-4543-9642-3fb7fd9f8c27"></tyr-link>
    /// </tyr-item>
    #[test]
    fn choices_match_either_text() {
        let review = c("in_review", "Under review");
        assert!(choice_matches("under", &review).is_some());
        assert!(choice_matches("in_r", &review).is_some());
        assert!(choice_matches("under in", &review).is_some());
        assert!(choice_matches("approved", &review).is_none());
        assert_eq!(review.written.as_deref(), Some("in_review"));
        assert_eq!(c("draft", "Draft").written, None);
        let all = [
            c("draft", "Draft"),
            review.clone(),
            c("approved", "Approved"),
        ];
        assert_eq!(filtered("", &all), [0, 1, 2]);
        assert_eq!(filtered("in_r", &all), [1]);
        assert_eq!(filtered("  ", &all), [0, 1, 2]);
    }
}
