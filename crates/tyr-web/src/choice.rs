//! A small combobox for choosing a field or a fixed value (ADR 0037): each choice shows
//! its text in plain words with the text as written faint beside it where the two read
//! apart, hidden from screen readers; typing filters on either text; the answer is always
//! the value as written. Native `<select>`s cannot show the faint part, and their type-ahead
//! matches only the start of the visible text.
//!
//! One non-generic view, [`combobox`], for fixed choices ([`choice_box`]) and for items
//! the server finds (`finder::target_box`), whose callers pass a [`Callback`]: each closure
//! type would copy the whole view into the wasm (this crate's AGENTS.md).

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::prelude::*;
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
    /// The project it is in, when another than the one shown: faint after `shown`, and read
    /// out with it.
    pub project: Option<String>,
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
            project: None,
        }
    }
}

/// How well `needle` (lower case) matches `c`, by its text shown or as written; `None`
/// when it matches neither. Scored as the palette scores: one of the two typed whole first.
pub fn choice_matches(needle: &str, c: &Choice) -> Option<i32> {
    let hay = format!("{} {}", c.shown, c.value).to_lowercase();
    let whole = tyr_core::fuzzy::is_one_of(needle, &[&c.shown, &c.value]);
    let first = if whole { crate::shell::WHOLE } else { 0 };
    Some(crate::shell::fuzzy(needle, &hay)? + first)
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
/// (`empty`, muted, when none is; the value itself when the choices lack it), as
/// [`combobox`] draws it: typing filters the choices.
pub fn choice_box(
    label: String,
    choices: Vec<Choice>,
    current: Signal<String>,
    empty: Option<&'static str>,
    data_k: Option<String>,
    on_pick: Callback<String>,
) -> AnyView {
    let choices = StoredValue::new(choices);
    let needle = RwSignal::new(String::new());
    let rows = crate::effects::memo(move || {
        needle.with(|t| {
            choices.with_value(|c| {
                (filtered(t, c).into_iter().map(|i| c[i].clone())).collect::<Vec<_>>()
            })
        })
    });
    let face = crate::effects::memo(move || {
        let v = current.get();
        choices.with_value(|c| c.iter().find(|x| x.value == v).cloned())
    });
    let notes = crate::effects::memo(move || match rows.with(Vec::is_empty) {
        true => vec!["Nothing matches".to_string()],
        false => Vec::new(),
    });
    combobox(Combo {
        label,
        rows: rows.into(),
        current,
        face: face.into(),
        empty,
        data_k,
        needle,
        open: RwSignal::new(false),
        notes: notes.into(),
        waiting: Signal::stored(false),
        placeholder: "Type to filter",
        on_pick: Callback::new(move |c: Choice| on_pick.run(c.value)),
    })
}

/// What a [`combobox`] shows and does.
pub struct Combo {
    pub label: String,
    /// The choices listed for what is typed, best first.
    pub rows: Signal<Vec<Choice>>,
    /// The value chosen, empty for none.
    pub current: Signal<String>,
    /// The choice it is, where that is known.
    pub face: Signal<Option<Choice>>,
    /// What the closed box shows, muted, when nothing is chosen.
    pub empty: Option<&'static str>,
    /// Names the button for a panel that gives the keys back after drawing again (the
    /// builder).
    pub data_k: Option<String>,
    /// What is typed; whether the list is open: both for the one that fills `rows`.
    pub needle: RwSignal<String>,
    pub open: RwSignal<bool>,
    /// Lines under the choices, which can't be chosen: nothing matches, there are more.
    pub notes: Signal<Vec<String>>,
    /// `rows` are not yet those of what is typed: Enter waits for them.
    pub waiting: Signal<bool>,
    pub placeholder: &'static str,
    pub on_pick: Callback<Choice>,
}

/// Closed, a button named "label: choice": a click, ↓ ↑, Enter or Space opens it, a letter
/// opens it with the letter typed. Open, a combobox filter over the list: ↑ ↓ Home End
/// move, Enter picks, Esc closes it and gives the button the keys back (the form or panel
/// around it stays open), Tab or a click outside closes it unchanged.
pub fn combobox(b: Combo) -> AnyView {
    let Combo {
        label,
        rows,
        current,
        face,
        empty,
        data_k,
        needle,
        open,
        notes,
        waiting,
        placeholder,
        on_pick,
    } = b;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let list_id = format!("cb{n}");
    // Where the open list is drawn: fixed to the window, so that no pane that scrolls cuts it.
    let pos = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    // The value of the row that is active, which it stays on when other rows come: the
    // current choice at first, then one the arrows went to. Empty while typing: the best.
    let held = StoredValue::new(String::new());
    // Enter came before the choices of what is typed did: it picks once they are there.
    let entered = RwSignal::new(false);
    let button = NodeRef::<leptos::html::Button>::new();
    let wrap = NodeRef::<leptos::html::Span>::new();
    let close = move |focus: bool| {
        // After the view is gone (a panel drawn again, a form closed), there is nothing
        // to close.
        if open.try_set(false).is_some() {
            return;
        }
        entered.try_set(false);
        needle.try_set(String::new());
        if focus && let Some(Some(b)) = button.try_get_untracked() {
            crate::keyboard::give(&b);
        }
    };
    let start = move |typed: String| {
        // Open already: what is typed goes on, it does not begin again.
        if open.get_untracked() {
            if !typed.is_empty() {
                entered.set(false);
                held.set_value(String::new());
                needle.update(|n| n.push_str(&typed));
                active.set(0);
            }
            return crate::keyboard::within(wrap.get_untracked().map(Into::into), ".choice-filter");
        }
        // The current choice active, unless a letter starts a filter.
        let at = match typed.is_empty() {
            true => current.with_untracked(|v| {
                rows.with_untracked(|c| c.iter().position(|x| x.value == *v).unwrap_or(0))
            }),
            false => 0,
        };
        held.set_value(match typed.is_empty() {
            true => current.get_untracked(),
            false => String::new(),
        });
        needle.set(typed);
        active.set(at);
        // Not seen until it is placed, but able to take the next letter (what is hidden isn't).
        pos.set("opacity: 0".into());
        open.set(true);
        crate::keyboard::within(wrap.get_untracked().map(Into::into), ".choice-filter");
        place(button, wrap, pos, open);
        scroll_active(wrap);
    };
    let pick = move |i: usize| {
        let c = rows.with_untracked(|c| c.get(i).cloned());
        close(true);
        if let Some(c) = c {
            on_pick.run(c);
        }
    };
    crate::effects::effect(move || {
        let at = rows.with(|r| held.with_value(|h| row_of(r, h)));
        if active.get_untracked() != at {
            active.set(at);
        }
        if entered.get() && !waiting.get() {
            entered.set(false);
            if open.get_untracked() && rows.with_untracked(|r| !r.is_empty()) {
                pick(active.get_untracked());
            }
        }
    });
    let label2 = StoredValue::new(label.clone());
    let list_id2 = list_id.clone();
    let lid = StoredValue::new(list_id.clone());
    let opt_id = move |i: usize| lid.with_value(|l| format!("{l}-{i}"));
    // The text the closed box shows, for its name: "Status: In review".
    let face_text = move || {
        let v = current.get();
        face.with(|c| c.as_ref().map(said))
            .or_else(|| empty.filter(|_| v.is_empty()).map(str::to_string))
            .unwrap_or(v)
    };
    let face = move || {
        let v = current.get();
        match (face.get(), empty) {
            (Some(c), _) => view! {
                <span class="choice-text">{c.shown}</span>{written_view(c.written)}{project_view(c.project)}
            }
            .into_any(),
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
                {part(face)}
                {icon(Icon::ChevronDown)}
            </button>
            {part(move || open.get().then(|| {
                let list_id = list_id2.clone();
                view! {
                    <div class="choice-pop" style=move || pos.get()>
                        <input type="text" class="choice-filter" role="combobox"
                            aria-label=label2.get_value() aria-autocomplete="list" aria-expanded="true"
                            aria-controls=list_id.clone() autocomplete="off" spellcheck="false"
                            placeholder=placeholder
                            aria-activedescendant=move || rows.with(|s| (!s.is_empty()).then(|| opt_id(active.get().min(s.len() - 1))))
                            prop:value=move || needle.get()
                            on:input=move |ev| { entered.set(false); held.set_value(String::new()); needle.set(event_target_value(&ev)); active.set(0); }
                            on:keydown=move |ev: web_sys::KeyboardEvent| {
                                let k = ev.key();
                                let len = rows.with_untracked(Vec::len);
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
                                    // This row is meant now, not the best of what comes.
                                    entered.set(false);
                                    let on = rows.with_untracked(|r| r.get(to).map(|c| c.value.clone()));
                                    held.set_value(on.unwrap_or_default());
                                    active.set(to);
                                    scroll_active(wrap);
                                } else if k == "Enter" {
                                    // Not the form's submit: the choice.
                                    ev.prevent_default();
                                    ev.stop_propagation();
                                    // A row the arrows went to is taken as it is shown;
                                    // without one, the best for the words typed once it is
                                    // known. With nothing typed nothing unseen is taken.
                                    if !waiting.get_untracked() || !held.with_value(String::is_empty) {
                                        if len > 0 {
                                            pick(at);
                                        }
                                    } else if needle.with_untracked(|n| !n.trim().is_empty()) {
                                        entered.set(true);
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
                            {part(move || {
                                let headed = needle.with(|t| t.trim().is_empty());
                                let cur = current.get();
                                let at = active.get();
                                let mut last: Option<&'static str> = None;
                                rows.with(|s| {
                                    let mut out = Vec::with_capacity(s.len());
                                    for (k, c) in s.iter().enumerate() {
                                        if headed && c.group.is_some() && c.group != last {
                                            last = c.group;
                                            out.push(view! { <li class="choice-group" role="presentation">{c.group}</li> }.into_any());
                                        }
                                        let sel = c.value == cur;
                                        out.push(view! {
                                            <li role="option" id=opt_id(k) class="choice-opt" class:active=k == at.min(s.len() - 1)
                                                aria-selected=sel.to_string() title=tip(c)
                                                on:mousedown=|ev| ev.prevent_default()
                                                on:click=move |_| pick(k)>
                                                <span class="choice-text">{c.shown.clone()}</span>
                                                {written_view(c.written.clone())}{project_view(c.project.clone())}
                                            </li>
                                        }.into_any());
                                    }
                                    out
                                })
                            })}
                        </ul>
                        <div class="choice-notes muted" role="status">
                            {part(move || notes.get().into_iter().map(|n| view! { <p class="choice-none">{n}</p> }).collect_view())}
                        </div>
                    </div>
                }
            }))}
        </span>
    }
    .into_any()
}

/// The row of the choice `held`, or the first when it is not (or no more) among `rows`.
fn row_of(rows: &[Choice], held: &str) -> usize {
    (rows
        .iter()
        .position(|c| !held.is_empty() && c.value == held))
    .unwrap_or(0)
}

/// The project of an item in another one, after its text.
fn project_view(project: Option<String>) -> Option<AnyView> {
    project.map(|p| view! { <span class="written">{p}</span> }.into_any())
}

/// A choice's tooltip: its text as written, or a whole item where the row cuts it.
fn tip(c: &Choice) -> Option<String> {
    c.written
        .clone()
        .or_else(|| c.project.is_some().then(|| said(c)))
}

/// A choice in words: its text, and its project.
fn said(c: &Choice) -> String {
    match &c.project {
        Some(p) => format!("{} ({p})", c.shown),
        None => c.shown.clone(),
    }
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
        // What the filter, the notes and the frame take besides the list.
        let height = |sel: &str| {
            (w0.query_selector(sel).ok().flatten())
                .map_or(0.0, |e| e.get_bounding_client_rect().height())
        };
        let around = height(".choice-pop") - height(".choice-list");
        let (below, above) = (vh - r.bottom() - 8.0, r.top() - 8.0);
        let up = below < 200.0 && above > below;
        let list = ((if up { above } else { below }) - around).clamp(80.0, 260.0);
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

    /// <tyr-item id="2bd8507a-bf8e-40c5-ae4c-648d6cd576de" type="unittest">
    /// The active choice of an open list stays on its item when the rows of an answer come:
    /// one that moved is found again, one that is gone gives way to the first, and with
    /// words typed the first, best one is active.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_active_choice_is_kept_by_its_item() {
        let rows = |values: &[&str]| -> Vec<Choice> {
            (values.iter())
                .map(|v| Choice {
                    value: v.to_string(),
                    shown: v.to_string(),
                    written: None,
                    group: None,
                    project: None,
                })
                .collect()
        };
        assert_eq!(row_of(&rows(&["a", "b", "c"]), "b"), 1);
        assert_eq!(row_of(&rows(&["x", "a", "b"]), "b"), 2);
        assert_eq!(row_of(&rows(&["x", "y"]), "b"), 0);
        assert_eq!(row_of(&rows(&["", "b"]), ""), 0);
        assert_eq!(row_of(&[], "b"), 0);
    }

    /// <tyr-item id="702b3b83-5a35-45cb-83b3-2a33fbdc5d11" type="unittest">
    /// A choice is found by its text shown or as written, ranked as the palette ranks, one
    /// of the two typed whole first; the written text is kept beside it only where the two read apart.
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
        // Typed whole, as shown or as written, before what only holds it.
        let numbers = [c("10", "10"), c("1", "1")];
        assert_eq!(filtered("1", &numbers), [1, 0]);
        let verdicts = [c("ok_late", "Passed"), c("ok", "pass"), c("no", "not pass")];
        assert_eq!(filtered("Pass", &verdicts), [1, 0, 2]);
        assert_eq!(filtered("OK", &verdicts), [1, 0]);
        // Part of a name: the order they are given in.
        assert_eq!(filtered("pas", &verdicts), [0, 1, 2]);
        assert_eq!(filtered("  ", &all), [0, 1, 2]);
    }
}
