//! The perspectives but Model (`model.rs`) and Search (`search.rs`), each a view of one
//! operation's result: Browse (`show` and the links), Document (`doc`), Check (`check`, `coverage`), Review (`review --list`, `diff`),
//! Impact (`impact`, `diff`) and Log (`log`, `diff`).

use std::cell::RefCell;
use std::rc::Rc;

use crate::prelude::*;
use serde_json::{Value, json};
use tyr_core::api::wire::ServedProject;

use crate::api;
use crate::icons::{Icon, icon};
use crate::panes::{Pane, Splitter};
use crate::pictures::Source;
use crate::shell::{Read, empty_state, follow_refs, item_chip, markdown_read, marks, selecting};
use crate::state::{Index, OwnId, Persp, Pick, Row, TypeOf, Wait, store};

mod browse;
mod check;
mod diff;
mod document;
mod impact;
mod log;
mod overview;
pub mod results;
pub(crate) mod review;

pub use diff::*;
pub use document::*;
pub use review::*;

use browse::*;
use check::*;
pub(crate) use impact::whole_name;
use impact::*;
use log::*;
use overview::*;
// The perspective, not leptos' `document()`.
use document::document;

thread_local! {
    /// The navigator's rows, for ↑ ↓.
    pub static ORDER: RefCell<std::sync::Arc<Vec<crate::tree::NavRow>>> = RefCell::new(Default::default());
    /// What steps the chosen row of the list Log, Impact, Review or Check's results show (j k ↑ ↓), with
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
    let which = crate::effects::memo(move || {
        let p = s.route.with(|r| r.persp);
        (p, available(p, s.served().as_ref()))
    });
    view! {
        {part(move || {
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
        })}
    }
    .into_any()
}

/// The name of `row` as it is now, its last one once it is deleted: for what is not drawn
/// again when the key changes.
pub(crate) fn name_now(row: &Row) -> Memo<String> {
    let (id, was, s) = (row.id.clone(), row.name(), store());
    Memo::new(move |prev: Option<&String>| {
        (s.index.with(|x| x.find(&id).map(Row::name)))
            .unwrap_or_else(|| prev.unwrap_or(&was).clone())
    })
}

pub(crate) fn name_of(v: &Value) -> String {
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
                {status.map(|st| crate::words::status_pill(&TypeOf::own(&r.ty), &st))}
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

/// An item as Browse shows it, and Review's card: its key, type, status and fields, its
/// title and its text. The fields and the text come once read ([`Store::detail`]).
/// `action` sits at the head's top right (Browse's Edit text), beside the first line.
fn item_body(row: &Row, action: Option<AnyView>) -> AnyView {
    item_body_of(row, action, false)
}

/// [`item_body`]; `once`: the title, which stands above, not again as the text's first line.
fn item_body_of(row: &Row, action: Option<AnyView>, once: bool) -> AnyView {
    let s = store();
    let id = row.id.clone();
    let (own, id3, id4) = (OwnId::of_row(row), row.id.clone(), row.id.clone());
    let detail = crate::effects::memo(move || s.detail(&id));
    let ty = TypeOf::own(&row.ty);
    let specs = crate::edit::type_fields(&ty);
    let long: Vec<(String, String)> = (specs.iter())
        .filter(|f| f.long())
        .map(|f| (f.name.clone(), f.ty.clone()))
        .collect();
    let long2 = long.clone();
    let (ty2, ty3, title) = (ty.clone(), ty.clone(), row.title());
    // Review reads what changed, not the pictures.
    let from = move |id: &str| Source::of_item(id).filter(|_| !once);
    view! {
        <div class="item-head">
            <div class="item-meta">
                <span class="key">{row.name()}</span>
                <span class="type">{row.ty.clone()}</span>
                {row.status.clone().map(|st| crate::words::status_pill(&ty3, &st))}
                {row.obsolete.then(|| view! { <span class="status s-obsolete">"obsolete"</span> })}
                {part(move || detail.with(|d| d.as_ref().map(|d| {
                    (d.fields.iter())
                        .filter(|(k, v)| *k != "key" && !(crate::state::is_status(k) && v.is_string()))
                        .filter(|(k, _)| !long.iter().any(|(n, _)| n == *k))
                        .map(|(k, v)| view! { <span class="field"><span class="muted">{crate::words::name_view(&ty, k)}</span>{crate::words::value_view(&ty, k, v)}</span> })
                        .collect_view()
                })))}
            </div>
            {action}
        </div>
        <h1 class="item-title">{row.title()}</h1>
        {part(move || match detail.with(|d| d.as_ref().map(|d| {
            let rest = once.then(|| after_title(&d.data, &title)).flatten();
            markdown_read(rest.unwrap_or(&d.data), rest.is_none(), Read::Item(&id3), from(&id3).as_ref())
        })) {
            Some(html) => view! { <div class="md" data-text-of=id4.clone() on:click=follow_refs inner_html=html></div> }.into_any(),
            None => crate::shell::loading_block("Loading…"),
        })}
        {part(move || detail.with(|d| d.as_ref().map(|d| {
            let values: Vec<(String, Value, Option<String>)> = (long2.iter())
                .filter_map(|(n, k)| Some((n.clone(), d.fields.get(n)?.clone(), Some(k.clone()))))
                .collect();
            field_blocks(&values, &ty2, Some(&own), from(own.as_str()).as_ref())
        })))}
    }
    .into_any()
}

/// Values of several lines below an item's text, each under its name: Markdown drawn as the
/// text is, plain text with its line breaks, and an Edit for Markdown (ADR 0027) of an item of
/// the project shown, `own`. `from`: the file they are written in, for their images.
pub(crate) fn field_blocks(
    values: &[(String, Value, Option<String>)],
    ty: &TypeOf,
    own: Option<&OwnId>,
    from: Option<&Source>,
) -> AnyView {
    let id = own.map(OwnId::as_str);
    values
        .iter()
        .filter_map(|(n, v, k)| Some((n, v, k.as_deref()?)))
        .map(|(n, v, kind)| {
            let edit = (kind == "markdown")
                .then(|| crate::edit::edit_field_button(own, n))
                .flatten();
            let markdown = kind == "markdown";
            let class = if markdown { "md" } else { "plain" };
            let html = crate::shell::value_read(v, markdown, id, n, from.cloned());
            view! {
                <section class="field-block">
                    <h4 class="laid-name">{crate::words::name_view(ty, n)}{edit}</h4>
                    <div class=class inner_html=html></div>
                </section>
            }
        })
        .collect_view()
        .into_any()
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
    focus_on(store().route.with(|r| r.item.clone()).as_deref())
}

/// The focus an address naming `name` gives now (tracked).
fn focus_on(name: Option<&str>) -> Focus {
    let s = store();
    // This project's read failed (`checked` says whose), not one shown before.
    let failed = s.reading.with(|w| matches!(w, Wait::Failed(_)))
        && s.checked
            .with(|(p, w)| *p == s.project() && matches!(w, Wait::Failed(_)));
    s.index.with(|i| focus_of(name, i, s.index_here(), failed))
}

/// This file's code, for the tests that read it: once it is split, its parts first, then
/// this file, so that what comes before the first `#[cfg(test)]` (here) is all the code.
#[cfg(test)]
pub(crate) const SOURCE: &str = concat!(
    include_str!("views/browse.rs"),
    include_str!("views/document.rs"),
    include_str!("views/check.rs"),
    include_str!("views/results.rs"),
    include_str!("views/diff.rs"),
    include_str!("views/impact.rs"),
    include_str!("views/review/card.rs"),
    include_str!("views/review/groups.rs"),
    include_str!("views/review/narrow.rs"),
    include_str!("views/review/no.rs"),
    include_str!("views/review/rows.rs"),
    include_str!("views/review.rs"),
    include_str!("views/log.rs"),
    include_str!("views/overview.rs"),
    include_str!("views/overview/using.rs"),
    include_str!("views.rs"),
);

#[cfg(test)]
mod tests;
