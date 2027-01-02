//! What Review's list is narrowed to (**Show only…**, `f`): the links written in items of a
//! type, in a folder or in a document, as the core offers them, or in those a query finds.

use tyr_core::api::review::narrow as core;

use super::*;
use crate::choice::{Choice, Combo, combobox, filtered};

/// What the list shows, and the words for it (`in tests/pump/`).
#[derive(Clone, Debug, PartialEq)]
pub struct Only {
    pub query: String,
    pub words: String,
    /// The links it finds, each a [`link_id`].
    pub links: Vec<String>,
}

const BUTTON: &str = "#review-only .choice-btn";
const HEADS: [core::By; 3] = [core::By::Type, core::By::Folder, core::By::Document];

/// The query the list is narrowed by, followed.
pub fn query() -> Option<String> {
    let only = store().in_review.only;
    only.with(|o| o.as_ref().map(|o| o.query.clone()))
}

/// The same, not followed.
pub fn query_now() -> Option<String> {
    untrack(query)
}

/// The server's answer `v` to `query`; `words`: of the choice it was.
pub fn only_of(query: String, words: Option<String>, v: &Value) -> Only {
    Only {
        words: words.unwrap_or_else(|| v["words"].as_str().unwrap_or("").to_string()),
        links: (v["links"].as_array().into_iter().flatten())
            .map(link_id)
            .collect(),
        query,
    }
}

/// The rows for what is `typed`: the choices it matches, then what is typed as a query.
pub fn rows(choices: &Value, typed: &str) -> Vec<Choice> {
    let all: Vec<Choice> = (choices["choices"].as_array().into_iter().flatten())
        .map(|c| {
            let of = |n: &str| c[n].as_str().unwrap_or("").to_string();
            Choice {
                value: of("query"),
                shown: format!("{} ({})", of("name"), c["links"]),
                written: None,
                group: HEADS
                    .map(core::By::word)
                    .into_iter()
                    .find(|w| *w == of("by")),
                project: None,
            }
        })
        .collect();
    let mut rows: Vec<Choice> = (filtered(typed, &all).into_iter())
        .map(|i| all[i].clone())
        .collect();
    let typed = typed.trim();
    if !typed.is_empty() && !rows.iter().any(|r| r.value == typed) {
        rows.push(Choice {
            value: typed.to_string(),
            shown: format!("Items the query finds: {typed}"),
            written: None,
            group: None,
            project: None,
        });
    }
    rows
}

/// What the list is narrowed to after the server's answer `v` to `query`, asked again: `None`
/// where that is what it `was`, or the list is narrowed by another query since.
pub fn found_again(was: &Only, query: String, v: &Value) -> Option<Only> {
    if was.query != query {
        return None;
    }
    let now = only_of(query, Some(was.words.clone()), v);
    (now != *was).then_some(now)
}

/// The links that the narrowed list shows are found again with every change of the project.
pub(super) fn follow() {
    let s = store();
    let st = s.in_review;
    let query = crate::effects::memo(query);
    let asks = crate::latest::Latest::of_view();
    crate::effects::effect(move || {
        s.rev.track();
        let Some(q) = query.get() else {
            return asks.forget();
        };
        asks.read(0, "narrow", Some(json!({"query": q})), move |r| match r {
            Ok(v) => {
                let was = st.only.get_untracked();
                if let Some(now) = was.and_then(|was| found_again(&was, q, &v)) {
                    st.only.set(Some(now));
                }
            }
            // Another model, without a type or field the query names.
            Err(e) if e.kind == tyr_core::ErrorKind::InvalidInput.name() => {
                st.only.set(None);
                s.toast(e.message, true);
            }
            Err(_) => {}
        });
    });
}

/// **Show only…**, and **Show all** while the list is narrowed.
pub(super) fn view() -> AnyView {
    let s = store();
    let st = s.in_review;
    let (needle, open) = (RwSignal::new(String::new()), RwSignal::new(false));
    // The choices, read as it opens; the query that was refused, with why.
    let choices = RwSignal::new(None::<Value>);
    let refused = RwSignal::new(None::<(String, String)>);
    let asks = st.asks.with_value(Clone::clone);
    on_cleanup(move || st.asks.with_value(crate::latest::Latest::forget));
    let offers = crate::latest::Latest::of_view();
    crate::effects::effect(move || {
        if !open.get() {
            // The box gives its button the keyboard, where the list's keys would open it again.
            let to_list = || {
                if crate::keyboard::is_in(BUTTON) {
                    crate::keyboard::now(&["#review-list"]);
                }
            };
            set_timeout(to_list, std::time::Duration::ZERO);
        } else {
            offers.read(0, "narrow", Some(json!({})), move |r| {
                choices.set(Some(r.unwrap_or_default()));
            });
        }
    });
    let shown = crate::effects::memo(move || {
        choices.with(|c| needle.with(|n| rows(c.as_ref().unwrap_or(&Value::Null), n)))
    });
    let notes = crate::effects::memo(move || {
        let why = refused.with(|r| {
            let (q, why) = r.as_ref()?;
            needle.with(|n| n.trim() == q).then(|| why.clone())
        });
        Vec::from_iter(why)
    });
    let pick = Callback::new(move |c: Choice| {
        let words = choices.with_untracked(|v| {
            let all = v.as_ref()?["choices"].as_array()?;
            let c = all.iter().find(|x| x["query"] == c.value.as_str())?;
            c["words"].as_str().map(str::to_string)
        });
        let q = c.value;
        asks.read(
            0,
            "narrow",
            Some(json!({"query": q.clone()})),
            move |r| match r {
                Ok(v) => {
                    refused.set(None);
                    st.narrow(Some(only_of(q, words, &v)));
                }
                // What was typed stands in its field again, with what is wrong.
                Err(e) => {
                    refused.set(Some((q.clone(), e.message.clone())));
                    let free = crate::keyboard::nowhere() || crate::keyboard::is_in("#review-list");
                    match drawn_again(open.get_untracked(), &needle.get_untracked(), free) {
                        Again::Typed => needle.set(q),
                        Again::Open => {
                            if let Some(b) = crate::keyboard::drawn_one(BUTTON) {
                                b.click();
                            }
                            needle.set(q);
                        }
                        Again::Said => s.toast(format!("{q}: {}", e.message), true),
                    }
                }
            },
        );
    });
    let face = crate::effects::memo(move || {
        st.only.with(|o| {
            let o = o.as_ref()?;
            Some(Choice::new(&o.words, o.words.clone()))
        })
    });
    let combo = combobox(Combo {
        label: "Show only".into(),
        rows: shown.into(),
        current: Signal::derive(move || query().unwrap_or_default()),
        face: face.into(),
        empty: Some("Show only… (f)"),
        data_k: None,
        needle,
        open,
        notes: notes.into(),
        waiting: Signal::derive(move || choices.with(Option::is_none)),
        placeholder: "Filter, or write a query",
        on_pick: pick,
    });
    let all = crate::effects::part(move || {
        st.only.with(Option::is_some).then(|| {
            view! { <button class="sm" id="review-all" on:click=move |_| show_all()>"Show all (F)"</button> }.into_any()
        })
    });
    view! { <div class="row-tools" id="review-only">{combo}{all}</div> }.into_any()
}

/// Where a refused query is shown.
#[derive(Debug, PartialEq)]
pub enum Again {
    /// In the box, which is open.
    Typed,
    /// In the box, opened for it.
    Open,
    /// In a notice: the user types something else meanwhile.
    Said,
}

/// Whether the box is `open`, with what is `typed` in it, and the keyboard is `free`.
pub fn drawn_again(open: bool, typed: &str, free: bool) -> Again {
    match (open, typed.trim().is_empty(), free) {
        (true, true, _) => Again::Typed,
        (false, _, true) => Again::Open,
        _ => Again::Said,
    }
}

/// `f` in Review.
pub fn open() {
    if let Some(b) = crate::keyboard::drawn_one(BUTTON) {
        b.click();
    }
}

/// `F` in Review.
pub fn show_all() {
    let s = store();
    let narrowed = s.in_review.only.with_untracked(Option::is_some);
    s.in_review.narrow(None);
    match narrowed {
        true => {
            crate::keyboard::after(&["#review-list"]);
        }
        false => s.toast("All links are shown: f narrows the list", false),
    }
}
