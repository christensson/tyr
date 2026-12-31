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
use crate::state::{Index, OwnId, Persp, Pick, Row, Wait, store};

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
                {status.map(|st| crate::words::status_pill(&r.ty, &st))}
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
    let specs = crate::edit::type_fields(&row.ty);
    let long: Vec<(String, String)> = (specs.iter())
        .filter(|f| f.long())
        .map(|f| (f.name.clone(), f.ty.clone()))
        .collect();
    let long2 = long.clone();
    let (ty, ty2, title) = (row.ty.clone(), row.ty.clone(), row.title());
    // Review reads what changed, not the pictures.
    let from = move |id: &str| Source::of_item(id).filter(|_| !once);
    view! {
        <div class="item-head">
            <div class="item-meta">
                <span class="key">{row.name()}</span>
                <span class="type">{row.ty.clone()}</span>
                {row.status.clone().map(|st| crate::words::status_pill(&row.ty, &st))}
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
    ty: &str,
    own: Option<&OwnId>,
    from: Option<&Source>,
) -> AnyView {
    let id = OwnId::or_empty(own);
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
mod tests {
    use super::review::rows::{Line, Rows, Settled, Was, in_sight, scrolled, settle};
    use super::*;

    /// Links `i1` … `i6` to review: the first four in a group, `i3` and `i4` to one item; two
    /// others to `t9`, whose text changed. Which links the server found in the group.
    fn grouped(of: &[usize]) -> (Value, Value) {
        let l = |i: usize, t: usize| {
            json!({"item": {"id": format!("i{i}")}, "type": "verifies", "state": "suspect",
                "target": {"id": format!("t{t}"), "key": format!("R-{t}"), "file": "r.md", "line": t}})
        };
        let all = [l(5, 9), l(1, 1), l(2, 2), l(3, 3), l(4, 3), l(6, 9)];
        let is = |v: &Value| json!({"item": v["item"], "type": v["type"], "target": {"id": v["target"]["id"]}});
        let text = |v: &Value| {
            let mut v = is(v);
            v["changed"] = json!(["text"]);
            v
        };
        let links: Vec<Value> = of.iter().map(|&i| is(&all[i])).collect();
        let found = json!({"groups": [{"group": "g1", "words": "priority: high → essential",
            "links": links}], "alone": [text(&all[0]), text(&all[5])]});
        (json!({"links": all}), found)
    }

    /// <tyr-item id="7348f009-ef98-4ded-8c2e-44380dd20ac9" type="unittest">
    /// Review draws its links in groups, and steps through them in the order drawn: the suspect
    /// ones under their target, the unreviewed last.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_is_drawn_in_groups() {
        let l = |item: &str, target: &str, state: &str| {
            json!({"item": {"id": item}, "type": "refines", "state": state,
                "target": {"id": target, "key": target, "file": "a.md", "line": 3}})
        };
        let v = json!({"links": [
            l("a", "R-1", "unreviewed"), l("b", "R-2", "suspect"),
            l("c", "R-1", "suspect"), l("d", "R-2", "suspect")
        ]});
        use Line::{Head, Link};
        let head = |h: &str, n: usize| Head(h.to_string(), n);
        assert_eq!(
            Rows::of(&v, None, &[], None).rows,
            [
                head("R-2 changed (suspect)", 2),
                Link(1),
                Link(3),
                head("R-1 changed (suspect)", 1),
                Link(2),
                head("Unreviewed", 1),
                Link(0)
            ]
        );
    }

    /// <tyr-item id="6b0ba1f8-1857-4f62-b4d8-408bc94a871d" type="unittest">
    /// Review lists a group of links with the same small change as one row over the others,
    /// each part under its heading, a target's with what changed; open, its links follow it.
    /// One whose links are not all listed says so, one with none is gone, and the last line
    /// says where what is chosen stands. A narrowed list holds what was found alone.
    /// <tyr-link type="verifies" target="341fe634-bb24-4a69-a1a4-34a2e44e5d09"></tyr-link>
    /// <tyr-link type="verifies" target="40b61202-92bd-4e24-a37c-7c5177bd5f03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_group_is_one_row() {
        use Line::{Head, Link, Section, Small};
        use tyr_core::api::review::{ONE_BY_ONE, ONLY_SMALL};
        let (v, found) = grouped(&[1, 2, 3, 4]);
        let l = Rows::of(&v, Some(&found), &[], None);
        let head = Head("R-9 changed (suspect): text".into(), 2);
        assert_eq!(
            l.rows,
            [
                Section(ONLY_SMALL),
                Small(0),
                Section(ONE_BY_ONE),
                head.clone(),
                Link(0),
                Link(5)
            ]
        );
        assert!(l.groups[0].whole && !l.groups[0].open);
        assert_eq!(l.stands(&Small(0)).unwrap(), "1–4 of 6");
        assert_eq!(l.stands(&Link(5)).unwrap(), "6 of 6");
        let open = ["priority: high → essential".to_string()];
        let l = Rows::of(&v, Some(&found), &open, None);
        assert_eq!(l.rows[1..6], [Small(0), Link(1), Link(2), Link(3), Link(4)]);
        assert_eq!(l.stands(&Link(3)).unwrap(), "3 of 6");
        assert_eq!(l.after(0), Some(Link(0)));
        // A link marked: the group as it was found is not whole; its last one: no group.
        let ids: Vec<String> = (l.links.iter()).map(link_id).collect();
        let left = without_links(&v, &ids[1..2]).unwrap();
        let l = Rows::of(&left, Some(&found), &open, None);
        assert!(!l.groups[0].whole);
        let left = without_links(&v, &ids[1..5]).unwrap();
        let l = Rows::of(&left, Some(&found), &open, None);
        assert_eq!(l.rows, [head, Link(0), Link(1)]);
        // Narrowed.
        let only = [ids[0].clone(), ids[2].clone()];
        let l = Rows::of(&v, Some(&found), &[], Some(&only));
        assert_eq!((l.links.len(), l.all, l.groups[0].whole), (2, 6, false));
    }

    /// <tyr-item id="cff2ced9-db24-4e73-9371-30173f5b1eed" type="unittest">
    /// A link the user chose stays chosen when its group is found, the group opened; one that
    /// stood chosen on its own gives way to the closed group. What is gone leaves its place to
    /// the next link of its group, else to what stands there. A group stays chosen as its id
    /// changes, until the user focuses an item that is not in it.
    /// <tyr-link type="verifies" target="341fe634-bb24-4a69-a1a4-34a2e44e5d09"></tyr-link>
    /// <tyr-link type="verifies" target="52ec8eaa-4bcb-48d7-abab-1a6620db741e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_chosen_stays_chosen() {
        use Line::{Link, Small};
        let words = "priority: high → essential".to_string();
        let (v, found) = grouped(&[1, 2, 3, 4]);
        let open = [words.clone()];
        let closed = Rows::of(&v, Some(&found), &[], None);
        let opened = Rows::of(&v, Some(&found), &open, None);
        let to = |line, open, take| Some(Settled { line, open, take });
        let link = |i: usize, at: usize, touched: bool| Was {
            link: Some(link_id(&closed.links[i])),
            within: opened.group_of(i).map(|_| words.clone()),
            at: Some(at),
            touched,
            ..Was::default()
        };
        assert_eq!(
            settle(&closed, &link(3, 3, true), &id("i3"), false),
            to(Link(3), true, false)
        );
        assert_eq!(
            settle(&closed, &link(3, 3, false), &id("i3"), false),
            to(Small(0), false, false)
        );
        assert_eq!(
            settle(&opened, &link(3, 3, false), &id("i3"), false),
            to(Link(3), false, false)
        );
        // Another item focused: its link, else its group while that is closed.
        assert_eq!(
            settle(&closed, &link(3, 3, true), &id("i6"), true),
            to(Link(5), false, false)
        );
        assert_eq!(
            settle(&closed, &link(0, 1, true), &id("i2"), true),
            to(Small(0), false, false)
        );
        // Marked: the next of the group, after its last one its first.
        let without = |i: usize| {
            let left = without_links(&v, &[link_id(&closed.links[i])]).unwrap();
            Rows::of(&left, Some(&found), &open, None)
        };
        let next = settle(&without(2), &link(2, 2, true), &id("i2"), false).unwrap();
        assert_eq!((next.line, next.take), (Link(2), true));
        let next = settle(&without(4), &link(4, 4, true), &id("i4"), false).unwrap();
        assert_eq!((next.line, next.take), (Link(1), true));
        // A group stays; gone, what stands in its place.
        let group = Was {
            group: Some(words.clone()),
            at: Some(0),
            touched: true,
            ..Was::default()
        };
        let at = |l: &Rows, focus, other| settle(l, &group, &id(focus), other);
        assert_eq!(at(&closed, "i6", false), to(Small(0), false, false));
        assert_eq!(at(&closed, "i6", true), to(Link(5), false, false));
        assert_eq!(at(&closed, "i2", true), to(Small(0), false, false));
        let none = Rows::of(&v, None, &[], None);
        assert_eq!(
            at(&none, "i6", false),
            to(none.stops()[0].clone(), false, true)
        );
        // Opened anew: the group that holds the focused item's link, else the first row.
        let new = Was::default();
        assert_eq!(
            settle(&closed, &new, &id("i4"), true),
            to(Small(0), false, false)
        );
        assert_eq!(
            settle(&closed, &new, &Focus::None, true),
            to(Small(0), false, true)
        );
        assert_eq!(
            settle(&closed, &new, &Focus::Pending("X".into()), true),
            None
        );
        assert_eq!(settle(&Rows::default(), &new, &id("i4"), true), None);
    }

    /// <tyr-item id="21f75bb1-cf6a-4384-817a-5d13545f9b0f" type="unittest">
    /// Of a list of thousands of links only the rows in sight and some on either side are
    /// drawn, wherever it is scrolled, of a short one all; each row is as high as the style
    /// sheet makes it. The list is scrolled no further than the chosen row takes to be in sight.
    /// <tyr-link type="verifies" target="341fe634-bb24-4a69-a1a4-34a2e44e5d09"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_rows_in_sight_are_drawn() {
        use review::rows::ROW_H;
        assert_eq!(in_sight(0.0, 800.0, 150), (0, 150));
        for top in [-90.0, 0.0, 31.0, 7000.0, 159_300.0, 900_000.0] {
            let (from, to) = in_sight(top, 800.0, 5000);
            assert!(
                to <= 5000 && from <= to && to - from <= 100,
                "{top}: {from}–{to}"
            );
            let first = (top / ROW_H).max(0.0) as usize;
            let last = ((top + 800.0) / ROW_H) as usize;
            assert!(from <= first && to >= last.min(5000), "{top}");
        }
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(&format!(
            "#review-list .queue > li {{ height: {ROW_H}px; }}"
        )));
        assert_eq!(scrolled(0.0, 800.0, 30.0, 400.0), 0.0);
        assert_eq!(scrolled(0.0, 800.0, 30.0, 1000.0), 262.0);
        assert_eq!(scrolled(900.0, 800.0, 30.0, 400.0), 400.0);
        // As the list is read again it stays where the user scrolled it.
        use review::rows::scrolls;
        assert!(scrolls(true, false, false) && scrolls(false, true, true));
        assert!(!scrolls(false, true, false) && !scrolls(false, false, true));
    }

    /// <tyr-item id="18fcd672-6450-438d-93ce-ae9f1dbeeb15" type="unittest">
    /// A group answers nothing while groups are looked for, nor when one of its links is not
    /// in the list; the second click of a double click answers nothing; what is written names
    /// the group by the id shown and what narrows the list. `R` and the button ask alone, and
    /// both answers of a link and of a group first say what took the place of one gone.
    /// <tyr-link type="verifies" target="52ec8eaa-4bcb-48d7-abab-1a6620db741e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_group_is_asked_about_before_it_is_marked() {
        use review::groups::{single, to_mark_group, waits};
        let (v, found) = grouped(&[1, 2, 3, 4]);
        let l = Rows::of(&v, Some(&found), &[], None);
        let why = Some(tyr_core::api::review::STILL_LOOKING);
        assert_eq!(waits(&l.groups[0], false), None);
        assert_eq!(waits(&l.groups[0], true), why);
        let left = without_links(&v, &[link_id(&l.links[1])]).unwrap();
        assert_eq!(
            waits(&Rows::of(&left, Some(&found), &[], None).groups[0], false),
            why
        );
        // By the keyboard, by one click, by the second of two.
        assert!(single(0) && single(1) && !single(2));
        assert_eq!(to_mark_group("g1", None), json!({"group": "g1"}));
        assert_eq!(
            to_mark_group("g1", Some("type == \"t\"")),
            json!({"group": "g1", "query": "type == \"t\""})
        );
        // What another's write takes away is news, so that the next answer is refused; what was
        // answered here is not, nor what the user's narrowing does.
        use review::rows::{News, news};
        let was = |link: Option<usize>| Was {
            link: link.map(|i| link_id(&l.links[i])),
            group: link
                .is_none()
                .then(|| "priority: high → essential".to_string()),
            ..Was::default()
        };
        let gone = Rows::of(&left, Some(&found), &[], None);
        let id = link_id(&l.links[1]);
        let link = |wrote, own| news(&gone, &was(Some(1)), None, wrote, own, false);
        assert_eq!(link(None, false), News::Gone);
        assert_eq!(link(Some("another"), false), News::Gone);
        assert_eq!(link(Some(&id), false), News::Nothing);
        assert_eq!(link(None, true), News::Nothing);
        assert_eq!(
            news(&l, &was(Some(1)), None, None, false, false),
            News::Nothing
        );
        let group =
            |now: &str, wrote, awaited| news(&l, &was(None), Some(now), wrote, false, awaited);
        assert_eq!(group("g1", None, false), News::Nothing);
        assert_eq!(group("g0", None, false), News::Changed);
        assert_eq!(group("g0", None, true), News::Nothing);
        let none = Rows::of(&v, None, &[], None);
        let group = |wrote| news(&none, &was(None), Some("g1"), wrote, false, true);
        assert_eq!(
            (group(None), group(Some("g1"))),
            (News::Gone, News::Nothing)
        );
        assert!(l.holds("g1") && l.holds(&id) && !gone.holds(&id) && !none.holds("g1"));
        // A refused answer is none: what goes after it went by another's.
        for (file, code) in [
            ("groups", include_str!("views/review/groups.rs")),
            ("no", include_str!("views/review/no.rs")),
            ("review", include_str!("views/review.rs")),
        ] {
            assert_eq!(code.matches(".refused(").count(), 1, "{file}");
        }
        let code = include_str!("views/review/groups.rs");
        let body = |f: &str| {
            let f = &code[code.find(f).unwrap()..];
            &f[..f.find("\n    }\n").unwrap()]
        };
        assert!(!body("fn ask(self").contains("write_boxed("));
        assert_eq!(code.matches("self.mark(").count(), 1);
        assert!(body("fn question(self").contains("if single(ev.detail()) {"));
        let mark = body("fn mark(self");
        assert!(mark.find("g.id != id").unwrap() < mark.find("write_boxed(").unwrap());
        assert!(mark.find("waits(").unwrap() < mark.find("write_boxed(").unwrap());
        // The question has the keyboard, no button of it.
        assert!(
            code.contains("keyboard::to(&[BOX])")
                && code.contains("class=\"no-menu\" tabindex=\"-1\"")
        );
        assert!(body("fn ask(self").contains("self.list.another(key)"));
        assert!(include_str!("views/review/no.rs").contains("self.list.another(\"x\")"));
        assert!(include_str!("views/review.rs").contains("if rows.another(\"R\") { return; }"));
    }

    /// <tyr-item id="2e2ec409-143f-48d7-ad44-bd3ec855ee6b" type="unittest">
    /// Show only… offers the types, folders and documents that what is typed matches, each with
    /// its links, under their headings, then what is typed as a query; the list then holds the
    /// links the server finds, in its words.
    /// <tyr-link type="verifies" target="40b61202-92bd-4e24-a37c-7c5177bd5f03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_list_is_narrowed_to_a_choice_or_a_query() {
        use review::narrow::{only_of, rows};
        let choices = json!({"choices": [
            {"by": "Type", "name": "check", "links": 4, "words": "of type check", "query": "type == \"check\""},
            {"by": "Folder", "name": "tests/pump/", "links": 42, "words": "in tests/pump/", "query": "file.startsWith(\"tests/pump/\")"},
        ]});
        let shown = |typed: &str| -> Vec<(String, Option<&'static str>)> {
            (rows(&choices, typed).into_iter())
                .map(|c| (c.shown, c.group))
                .collect()
        };
        assert_eq!(
            shown(""),
            [
                ("check (4)".to_string(), Some("Type")),
                ("tests/pump/ (42)".to_string(), Some("Folder"))
            ]
        );
        assert_eq!(shown("pump")[0].0, "tests/pump/ (42)");
        let query = "status == 'x'";
        let last = rows(&choices, query).pop().unwrap();
        assert_eq!(last.value, query);
        assert!(rows(&Value::Null, "").is_empty());
        let (v, _) = grouped(&[]);
        let answer = json!({"links": v["links"], "words": "found by status == 'x'"});
        let only = only_of(query.into(), None, &answer);
        assert_eq!(
            (only.links.len(), only.words.as_str()),
            (6, "found by status == 'x'")
        );
        assert_eq!(
            only_of(query.into(), Some("in a/".into()), &answer).words,
            "in a/"
        );
        // A refused query takes no other typing away, nor the keyboard from another form; the
        // box is not part of what is drawn again with the list.
        use review::narrow::{Again, drawn_again};
        assert_eq!(drawn_again(false, "", true), Again::Open);
        assert_eq!(drawn_again(true, "", false), Again::Typed);
        assert_eq!(drawn_again(true, "type", true), Again::Said);
        assert_eq!(drawn_again(false, "", false), Again::Said);
        let code = include_str!("views/review.rs");
        assert!(code.contains("{part(move || many.get().then(narrow::view))}"));
    }

    /// <tyr-item id="b5c53c9b-25a9-4186-a0e7-5e7217cfb804" type="unittest">
    /// An item of another project that Check names, in a problem or as one without the link of a
    /// coverage rule, is focused by its project and key, not opened as a file of this project
    /// nor taken for this project's item of that key.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_names_another_projects_items_whole() {
        let of = |file: &str, item: &str| {
            let d = json!({"file": file, "line": 1, "severity": "warning",
                "code": "missing-incoming-link", "message": "", "item": item});
            (serde_json::from_value::<crate::state::Diag>(d).unwrap()).of_another()
        };
        assert_eq!(of("[a/b] r.md", "a/b:R-1").as_deref(), Some("a/b:R-1"));
        assert_eq!(of("r.md", "R-1"), None);
        assert_eq!(of("[a/b] r.md", "R-1"), None);
        assert_eq!(
            whole_name(&json!({"key": "R-1", "project": "a/b"})),
            "a/b:R-1"
        );
        assert_eq!(whole_name(&json!({"key": "R-1"})), "R-1");
        let check = include_str!("views/check.rs");
        assert!(check.contains(".or_else(|| x.of_another())"));
        assert!(check.contains("missing.iter().map(|m| item_chip(whole_name(m),"));
        // Nor in the item pane's References.
        let pane = include_str!("shell/inspector.rs");
        assert_eq!(pane.matches("views::whole_name(&r[\"item\"])").count(), 2);
    }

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

    /// <tyr-item id="a4d1c7e8-5b36-4f92-8e0d-1c9f6b2a7d53" type="unittest">
    /// What only the strict check finds is Check's last group and the item pane's, in the
    /// core's words, with neither an icon nor a severity's colour, and only the problems are
    /// counted and marked. Of thousands the first are drawn, the count is of all, and a button
    /// shows the rest. What a write cut off left stands above both of Check's views.
    /// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// </tyr-item>
    #[test]
    fn strict_findings_are_a_muted_last_group() {
        let at = |src: &str, s: &str| src.find(s).unwrap_or_else(|| panic!("no {s}"));
        let check = include_str!("views/check.rs");
        at(
            check,
            "{none}{groups}{known}{section(shown::HEADING, n, only_strict, about, more)}",
        );
        at(
            check,
            "let severity = if only_strict { \"\" } else { x.severity.as_str() };",
        );
        at(check, "{(!only_strict).then(|| icon(");
        at(check, "only_strict.truncate(STRICT_DRAWN)");
        // Of the project shown, not of the one left.
        at(
            check,
            "all_strict.get().as_deref() != Some(s.project().as_str())",
        );
        at(
            check,
            "matches!(wait.get(), Wait::Done).then(|| s.beside.get()",
        );
        assert!(at(check, "s.beside.get()") < at(check, "if on_coverage.get()"));
        let pane = include_str!("shell/inspector.rs");
        at(
            pane,
            "[(s.diags, \"Problems\"), (s.only_strict, shown::HEADING)]",
        );
        at(pane, "{(!muted).then(|| icon(");
        // The known gaps of the item stand before what only `--strict` finds.
        at(pane, "let known = muted.then(|| known_gaps_of(v));");
        let state = include_str!("state.rs");
        let read = &state[at(state, "\"shown\", json!({})")..at(state, "s.only_strict.set(")];
        assert!(
            !read.contains("c.only_strict"),
            "counted among the problems"
        );
        let css = include_str!("../static/tyr.css");
        at(css, ".only-strict .msg { color: var(--muted); }");
    }

    /// <tyr-item id="6b1a2e96-4e24-4a0f-be48-f7aba05817ee" type="unittest">
    /// A coverage rule's items without the link stand once each in Check's table: those nobody
    /// accepted, then the known gaps under their reason, in the core's words, with a bar that is
    /// neither full nor green, however few they are among the items. Of thousands in Check's
    /// group the first are drawn, across its entries, each with the number it has. Beside known
    /// gaps "No problems" and "Checked" have neither a ✓ nor green, and the number stays in a
    /// top bar short of room.
    /// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn known_gaps_never_read_as_done() {
        use super::check::{first, not_known};
        use tyr_core::api::{Access, Workspace, check::shown, coverage};
        let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
        let (mut known, mut open) = (0, 0);
        for case in ["known-gaps", "known-gaps-strict", "known-gaps-external"] {
            let ws = Workspace::open(&cases.join(case), Access::ReadOnly).unwrap();
            let r = coverage::run(&ws, &Default::default()).unwrap();
            for rule in &r.rules {
                let v = serde_json::to_value(rule).unwrap();
                let ids: Vec<String> = not_known(&v)
                    .iter()
                    .map(|m| m["id"].as_str().unwrap().to_string())
                    .collect();
                let core: Vec<&str> = rule.unknown().map(|i| i.id.as_str()).collect();
                assert_eq!(ids, core, "{case}");
                assert_eq!(crate::model::known_count(&v), rule.known());
                assert_eq!(crate::model::known_gaps(&v).len(), rule.known_gaps.len());
                known += rule.known();
                open += ids.len();
            }
            let shown = serde_json::to_value(shown::shown(&ws, Vec::new()).unwrap()).unwrap();
            let all: Vec<crate::state::KnownGaps> =
                serde_json::from_value(shown["known_gaps"].clone()).unwrap();
            let n = crate::state::known_count(&all);
            for k in 0..=n + 1 {
                let mut some = all.clone();
                first(&mut some, k);
                assert_eq!(crate::state::known_count(&some), k.min(n));
                let counts = some.iter().map(|g| g.count);
                assert!(counts.eq(all.iter().take(some.len()).map(|g| g.count)));
            }
        }
        assert!(known > 0 && open > 0);
        use crate::model::filled;
        assert_eq!(
            (filled(99.9, 1), filled(40.0, 1)),
            ((95.0, false), (40.0, false))
        );
        assert_eq!(
            (filled(99.9, 0), filled(100.0, 0)),
            ((99.9, false), (100.0, true))
        );
        let at = |src: &str, s: &str| src.find(s).unwrap_or_else(|| panic!("no {s}"));
        let check = include_str!("views/check.rs");
        at(check, "(1.., Icon::Ok) => (Icon::Trace, ");
        let bar = include_str!("shell/top_bar.rs");
        let chip = &bar[at(bar, "if c.total() == 0 && known.is_some() {")..];
        let chip = &chip[..at(chip, "} else if")];
        assert!(chip.contains("{known}") && !chip.contains("\"ok\"") && !chip.contains("Icon::Ok"));
        // The number stands before the label that a bar short of room leaves out.
        at(
            bar,
            "<span class=\"muted known\">{n.to_string()}<span class=\"chip-label\">",
        );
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
        let order: Vec<String> = impact_order(&changed).into_iter().map(|(i, _)| i).collect();
        assert_eq!(order, ["b", "c", "a", "d"]);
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
            events: false,
            unavailable: unavailable.map(str::to_string),
            broken: None,
            kept: None,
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

    /// <tyr-item id="075ebfcc-7849-43e9-9c81-1c1b58deeca6" type="unittest">
    /// A link pointed at that is not among those to review opens its item in Browse, saying
    /// whether it is there still, reviewed, or not any more, a link to another project by that
    /// project and its name too; until it is found no other link of Review is chosen.
    /// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_pointed_link_that_waits_no_more() {
        let link = |ty: &str, target: &str, project: Option<&str>| crate::state::RowLink {
            ty: ty.into(),
            target: target.into(),
            project: project.map(str::to_string),
        };
        let row = Row {
            id: "s1".into(),
            key: None,
            ty: "req".into(),
            title: None,
            file: "a.md".into(),
            line: 1,
            end_line: None,
            status: None,
            status_otherwise: false,
            links: vec![
                link("refines", "t1", None),
                link("satisfies", "t2", Some("a/lib")),
            ],
            hash: String::new(),
            obsolete: false,
            names: Vec::new(),
        };
        for (ty, to, there) in [
            ("refines", "t1", true),
            ("satisfies", "t2", true),
            ("satisfies", "a/lib:CUS-1", true),
            ("satisfies", "a/library:CUS-1", false),
            ("refines", "t2", false),
            ("verifies", "t1", false),
        ] {
            assert_eq!(has_link(&row, ty, to), there, "{ty} {to}");
        }
        let review = include_str!("views/review.rs");
        let pick = &review[review.find("pub(super) fn review()").unwrap()..];
        let gone = &pick[pick.find("None => {\n").unwrap()..];
        assert!(gone.contains("r.persp = Persp::Browse;\n                s.go_replace(r);"));
        assert!(pick.contains("return none();"));
        // Nor while the items or the list are another project's, or behind.
        let wait = pick.find("if !s.index_here() {").unwrap();
        assert!(wait < pick.find("let v = match list.get()").unwrap());
        assert!(pick.contains("s.review_rev.get_value() < at"));
        let settle = include_str!("views/review/rows.rs");
        assert!(settle.contains("matches!(s.pick.get(), Some(Pick::Link { .. }))"));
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

    /// <tyr-item id="0abe9d6c-3c80-4f0c-b48b-7b6e8b5ef972" type="unittest">
    /// The links to review are read without their reviewed versions, and the chosen
    /// link's is looked up alone: only for a suspect link whose target has a history, by
    /// the link (a target of another project named with its project), and the answer
    /// gives the link its version and history, matched by item, type and target; an
    /// answer without the link leaves it as it is.
    /// <tyr-link type="verifies" target="9d7ec1d1-6475-46d8-b595-906c9ec57c09"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_looks_up_the_chosen_links_version() {
        let state = include_str!("state.rs");
        assert!(
            state.contains(r#"json!({"list": true, "reviewed_version": false})"#),
            "the list read"
        );
        let l = |state: &str, history: bool, target: Value| json!({"item": {"id": "i1"}, "type": "refines", "target": target, "state": state, "history": history});
        let home = json!({"id": "t1", "key": "SYS-1"});
        let other = json!({"id": "t2", "key": "CUS-1", "project": "customer"});
        assert_eq!(version_read(&l("unreviewed", true, home.clone())), None);
        assert_eq!(version_read(&l("suspect", false, home.clone())), None);
        assert_eq!(
            version_read(&l("suspect", true, home.clone())),
            Some(json!({"list": true, "items": ["i1"], "to": "t1", "link": "refines"}))
        );
        assert_eq!(
            version_read(&l("suspect", true, other.clone())).unwrap()["to"],
            "customer:t2"
        );
        let link = l("suspect", true, home.clone());
        let v = json!({"id": "abc", "summary": "First"});
        let mut found = link.clone();
        found["reviewed_version"] = v.clone();
        let other_link = l("suspect", true, other);
        let answer = json!({"links": [other_link, found]});
        let shown = with_version(&link, &answer);
        assert_eq!(shown["reviewed_version"], v);
        assert_eq!(shown["history"], true);
        assert_eq!(review_heading(&shown), "SYS-1 since the review");
        assert_eq!(with_version(&link, &json!({"links": []})), link);
    }

    /// <tyr-item id="d55207e6-e9d5-4185-a96e-0a1a4e5b9afc" type="unittest">
    /// Review marks a link with the hash its target was read at: the target is read, with all
    /// that stands beside its change, before that change, the diff is asked for with that hash
    /// among its arguments, so that an answer for another hash is not shown as this one's, and
    /// `diff` itself is not told of it; without a diff the hash is that of the target drawn.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_is_marked_as_it_was_read() {
        let l = json!({"item": {"id": "i1"}, "type": "refines",
            "target": {"id": "t2", "key": "CUS-1", "project": "lib"},
            "reviewed_version": {"id": "abc"}});
        assert_eq!(
            to_mark(&l, "h1"),
            json!({"items": ["i1"], "to": "lib:t2", "link": "refines", "expected": "h1",
                "reviewed_version": false})
        );
        let (was, now) = (diff_args(&l, Some("h1")), diff_args(&l, Some("h2")));
        assert_eq!(
            diff_shown(Some(Some(&was)), Some(&now), false),
            DiffShown::Comparing
        );
        assert_eq!(
            diff_asks(&now, "home"),
            ("home".to_string(), json!({"item": "t2", "base": "abc"}))
        );
        assert!(diff_args(&l, None).get("read").is_none());
        let review = include_str!("views/review.rs");
        // The hash and all that stands beside the diff are of one answer.
        assert_eq!(
            judged_read(&l),
            json!({"item": "i1", "link": "refines", "target": "lib:t2"})
        );
        assert!(review.contains("looks.read(0, \"judged\", a.clone(),"));
        assert!(review.contains("mark_reviewed(to_mark(&l, &hash)"));
        assert!(review.contains("diff_panel_with(args.into(),"));
        // Only a diff that is drawn counts, not one still compared: of this link (another may
        // have the same target, reviewed at another version) and of this text.
        assert!(review.contains("compared.set(Some(a.clone()))"));
        let mut l = l;
        l["history"] = json!(true);
        l["state"] = json!("suspect");
        l["read"] = json!("h1");
        let drawn = |l: &Value, h: &str| hash_to_mark(l, Some(&diff_args(l, Some(h))));
        assert_eq!(drawn(&l, "h1"), Some("h1".into()));
        assert_eq!(drawn(&l, "h0"), None);
        assert_eq!(hash_to_mark(&l, None), None);
        let mut other = l.clone();
        other["reviewed_version"]["id"] = json!("def");
        let of_other = diff_args(&other, Some("h1"));
        assert_eq!(hash_to_mark(&l, Some(&of_other)), None);
        // Without a diff, the target drawn is the one read with the hash; not read, none.
        l["reviewed_version"] = json!(null);
        assert!(no_diff_why(&l).is_some());
        assert_eq!(hash_to_mark(&l, None), Some("h1".into()));
        l["read"] = json!(null);
        assert_eq!(hash_to_mark(&l, None), None);
    }

    /// <tyr-item id="d7e43eb6-bc79-45f8-8e15-04023224c40c" type="unittest">
    /// The web UI's Review shows the target in the core's parts: a field or a text that the
    /// diff shows is not shown again below it, every other one is; the other links follow,
    /// those of the type judged first. Without a comparison the target is whole.
    /// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_shows_the_target_in_parts() {
        use review::card::{changed_in, parts_of};
        use tyr_core::api::review::card::Part;
        let field = |name: &str, counts: bool| {
            json!({"name": name, "label": name, "value": "x", "text": "x", "shown": "x",
                "long": false, "counts": counts, "derived": false, "markdown": false})
        };
        let j = json!({"hash": "h1", "type": "req", "title": "T", "text": "Words.",
            "fields": [field("status", false), field("priority", true), field("acceptance", true)],
            "beside": {"types": ["concerns", "verifies"], "others": [], "code": null}});
        let j = review::card::judged_of(&j).unwrap();
        // Read by hand as the core writes it, every member of it; no other answer passes.
        let mut whole = j.clone();
        whole.beside.others = vec![(
            1,
            tyr_core::api::review::card::Other {
                link_type: "verifies".into(),
                id: "u-2".into(),
                project: Some("demo/c".into()),
                name: "demo/c:T-2".into(),
                title: "Second".into(),
                state: "reviewed".into(),
                recorded: Some("recorded 2026-12-20 in 9aef1fec".into()),
            },
        )];
        whole.beside.code = Some(tyr_core::api::review::card::Code {
            line: 5,
            lines: vec!["fn boil() {".into(), "}".into()],
            more: 12,
        });
        let sent = serde_json::to_value(&whole).unwrap();
        assert_eq!(review::card::judged_of(&sent), Some(whole));
        assert_eq!(review::card::judged_of(&json!({"hash": "h1"})), None);
        let d = json!({"items": [{"text": {"hunks": []}, "fields": [{"name": "acceptance"}]}]});
        let changed = changed_in(&d);
        assert_eq!(changed, Some((true, vec!["acceptance".to_string()])));
        let shown = |changed: Option<&(bool, Vec<String>)>| -> Vec<(bool, Vec<usize>)> {
            (parts_of(&j, "K-7", "verifies", changed).into_iter())
                .map(|p| match p {
                    Part::Changed => (true, vec![]),
                    Part::Now { text, fields, .. } => (text, fields),
                    Part::Others { links, .. } => (false, links),
                })
                .collect()
        };
        assert_eq!(
            shown(changed.as_ref()),
            [(true, vec![]), (false, vec![1, 0]), (false, vec![1, 0])]
        );
        // No comparison: in no version, or the diff could not be read.
        assert_eq!(changed_in(&json!({"items": []})), None);
        assert_eq!(changed_in(&Value::Null), None);
        assert_eq!(shown(None), [(true, vec![1, 2, 0]), (false, vec![1, 0])]);
        // The title is not read twice where a comment starts with it.
        assert_eq!(after_title("Off in time\n", "Off in time"), Some(""));
        assert_eq!(after_title("Off in time", "Off in time"), Some(""));
        assert_eq!(
            after_title("Off in\n  time\n\nAt 1 l.", "Off in time"),
            Some("\nAt 1 l.")
        );
        assert_eq!(after_title("Off in\ntime, or", "Off in time"), None);
        assert_eq!(after_title("Off\n\nin time", "Off in time"), None);
        assert_eq!(after_title("  code", ""), None);
        // A heading that starts it then is the title, and only then.
        assert_eq!(after_title("## Off\nAt 1 l.", "Off"), None);
        assert_eq!(after_title("Off\n## Before\n", "Off"), Some("## Before\n"));
        assert_eq!(
            after_title("Off in time\nAt 1 l.", "Off in time"),
            Some("At 1 l.")
        );
        assert_eq!(after_title("Off in time, at 1 l.", "Off"), None);
    }

    /// <tyr-item id="0301790c-84a9-43c8-bdb4-b95f4a8473f7" type="unittest">
    /// The link chosen in Review stays the one chosen as its items move or are renamed, which
    /// its cards take over only where they show it; another link of the same item is another.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chosen_link_stays_chosen() {
        let l = |to: &str, title: &str, line: u64| {
            json!({"item": {"id": "i1", "title": title, "file": "a.cpp", "line": line},
                "type": "verifies", "target": {"id": to}, "state": "suspect"})
        };
        let was = l("t2", "Off", 3);
        let now = [l("t1", "Off", 9), l("t2", "Off", 9)];
        let laid = |links: &[Value]| Rows::of(&json!({"links": links}), None, &[], None);
        assert_eq!(laid(&now).place(&link_id(&was)), Some(1));
        assert_eq!(laid(&now[..1]).place(&link_id(&was)), None);
        assert_eq!(as_drawn(&was), as_drawn(&now[1]));
        assert_ne!(as_drawn(&was), as_drawn(&l("t2", "On", 3)));
    }

    /// <tyr-item id="62a2edc2-3efd-419f-805b-bb9b9e23dd84" type="unittest">
    /// No… in the web UI offers the core's answers. Read-only, all but going on say why not;
    /// a target of another project is changed where that can be, whatever holds here. A
    /// letter in the menu is no command of the page, and nothing opens while a link is marked.
    /// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_offers_what_can_be_done() {
        use review::no::{blocked, link_words, stands};
        use tyr_core::api::review::card::{ANSWERS, Answer};
        let all = |here: Option<&str>, there: Option<Option<&str>>| {
            ANSWERS.map(|a| blocked(a, here, there))
        };
        let why = |w: &str| Some(w.to_string());
        assert_eq!(all(None, None), [const { None }; 6]);
        assert_eq!(
            all(Some("no"), None),
            [why("no"), why("no"), why("no"), why("no"), why("no"), None]
        );
        assert_eq!(blocked(Answer::Target, Some("no"), Some(None)), None);
        assert_eq!(
            blocked(Answer::Target, None, Some(Some("there"))),
            why("there")
        );
        assert_eq!(blocked(Answer::Text, None, Some(Some("there"))), None);
        let l = json!({"item": {"key": "T-1"}, "type": "verifies", "target": {"key": "K-7"}});
        assert_eq!(link_words(&l), "T-1 verifies → K-7");
        let shell = include_str!("shell.rs");
        assert!(shell.contains(".builder, .no-menu\";"));
        // An answer goes to the link it was asked of, and only while none is being written.
        assert!(stands(Some("a"), Some("a"), None));
        assert!(stands(Some("a"), Some("a"), Some("b")));
        assert!(!stands(Some("a"), Some("b"), None));
        assert!(!stands(Some("a"), Some("a"), Some("a")));
        assert!(!stands(Some("a"), None, None) && !stands(None, None, None));
        let no = include_str!("views/review/no.rs");
        for (f, write) in [
            ("fn answer(self", "blocked("),
            ("fn remove(self", "edit::write("),
        ] {
            let f = &no[no.find(f).unwrap()..];
            assert!(f.find("self.stands()").unwrap() < f.find(write).unwrap());
        }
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
    /// Headings read as the model shows the names: its style, words and labels.
    /// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
    /// <tyr-link type="verifies" target="54bc24c9-040d-4004-b714-ebfa9a32a705"></tyr-link>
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
        let d = tyr_core::display::ModelDisplay::default();
        let html = table_html(&t, &d);
        assert!(
            html.contains("<th>Key</th><th>Title</th><th>Safety level</th>"),
            "{html}"
        );
        assert!(html.contains("data-item=\"SYS-BRK-1\">SYS-BRK-1</a></td><td>Stop &lt;fast&gt;</td><td>ASIL-D</td>"), "{html}");
        assert!(html.contains("<td>CUS-1</td>"), "{html}");
        assert!(html.contains("<tr class=\"broken\""), "{html}");
        // Headings as the model shows the names: its style, words and labels.
        let m = json!({"display": {"words": ["ASIL"]}, "items": [{"name": "req", "fields": [
            {"name": "latencyMs", "type": "float", "label": "Latency (ms)"}]}]});
        let shown = tyr_core::display::ModelDisplay::from_model_json(&m);
        let t2 = json!({"columns": ["key", "latencyMs", "asil_level"],
            "rows": [{"item": {"item": "R-1"}, "cells": ["R-1", "2", "x"]}]});
        let html = table_html(&t2, &shown);
        assert!(
            html.contains("<th>Key</th><th>Latency (ms)</th><th>ASIL level</th>"),
            "{html}"
        );
        let none = table_html(&json!({"columns": ["key"], "rows": []}), &d);
        // Where a query of it fails, the note after it says why.
        assert_eq!(
            table_html(&json!({"columns": ["key"], "rows": [], "fails": true}), &d),
            ""
        );
        assert!(none.contains("No item matches the table"));
        // What its queries ask and find stands above, in place of that note.
        let asks = "where a == \"<b>\" && title.contains(\"a long, long, long, long, long, long, long, long, long, long title\") && c";
        let mut t = json!({"columns": ["key"], "rows": [],
            "caption": {"finds": "nothing found", "asks": asks}});
        let html = table_html(&t, &d);
        assert!(!html.contains("No item") && !html.contains("<b>"), "{html}");
        let whole = crate::md::escape(asks);
        assert!(
            html.contains(&format!(
                "title=\"nothing found · {whole}\">nothing found · where a == "
            )),
            "{html}"
        );
        assert!(html.contains(" &amp;&amp; …</span>"), "{html}");
        t["rows"] = json!([{"item": {"item": "R-1"}, "cells": ["R-1"]}]);
        let html = table_html(&t, &d);
        assert!(html.find("nothing found").unwrap() < html.find("<table").unwrap());
        assert!(
            table_html(&json!({"columns": [], "rows": []}), &d).contains("without valid columns")
        );
    }

    /// <tyr-item id="0f4bec86-6521-481c-8868-a8bb03060e6a" type="unittest">
    /// The Document view takes an item's id from `doc`'s answer, not from the index that
    /// may not have come yet, and none for an item of another project, which it does not
    /// edit; nor does it offer to edit what `doc` says of a query, which is no prose.
    /// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn document_items_are_edited_by_the_id_doc_gives() {
        let id = "8b8e724f-0000-4000-8000-000000000000";
        assert_eq!(doc_item_id(&json!({"item": "SW-1", "id": id})), id);
        let other = json!({"item": "CUS-1", "id": id, "project": "customer"});
        assert_eq!(doc_item_id(&other), "");
        assert_eq!(doc_item_id(&json!({"item": "SW-1"})), "");
        assert!(is_note(
            &json!({"line": 5, "text": "the query fails: x", "listed": true})
        ));
        assert!(!is_note(&json!({"line": 1, "text": "# Prose"})));
        assert!(!is_note(&json!({"line": 9, "listed": true, "item": {}})));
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
    /// Impact groups its changed items as the TUI does: now obsolete, in force again, modified,
    /// added, removed, then reviewed, each heading with its count.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// <tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_groups_follow_the_tui() {
        let changed = [
            json!({"change": "reviewed", "item": {"id": "a"}}),
            json!({"change": "modified", "item": {"id": "b"}}),
            json!({"change": "reviewed", "item": {"id": "c"}}),
            json!({"change": "modified", "became": "in_force", "item": {"id": "d"}}),
            json!({"change": "modified", "became": "now_obsolete", "item": {"id": "e"}}),
        ];
        let groups: Vec<(String, usize)> = impact_groups(&changed)
            .into_iter()
            .map(|(t, l)| (t, l.len()))
            .collect();
        let expected = [
            ("Now obsolete (1)", 1),
            ("In force again (1)", 1),
            ("Modified (1)", 1),
            ("Added (0)", 0),
            ("Removed (0)", 0),
            ("Reviewed (2)", 2),
        ];
        assert_eq!(groups, expected.map(|(t, n)| (t.to_string(), n)));
        let order: Vec<String> = impact_order(&changed).into_iter().map(|(i, _)| i).collect();
        assert_eq!(order, ["e", "d", "b", "a", "c"]);
    }

    /// <tyr-item id="59c02d94-be3f-4b70-98ca-9ff064eb2d77" type="unittest">
    /// A document whose fields changed: its chip goes to Document, in its own project where
    /// that is served and nowhere otherwise, the focus as it was; Impact's row is known by its
    /// path, `./r.md`, with the project for another one's, or by the id its tag gives, and says the new values and the derived fields
    /// of its items, in the terminal's words, as its diff does. The focused item's row is
    /// not taken while the document's is chosen, but as soon as the focus moves.
    /// <tyr-link type="verifies" target="b92279e5-0e7c-40f3-87e4-993234475a0e"></tyr-link>
    /// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_changed_document() {
        use crate::state::Route;
        let derived = json!({"fields": ["key"], "types": ["req"], "items": 2});
        let here = json!({"id": "r.md", "file": "r.md", "type": "tyr-doc", "title": "Reqs"});
        let mut there = here.clone();
        there["project"] = json!("demo/lib");
        let at = Route {
            project: "demo/app".into(),
            persp: Persp::Impact,
            item: Some("R-1".into()),
            base: Some("main".into()),
            ..Default::default()
        };
        let served = ["demo/app".to_string(), "demo/lib".to_string()];
        let to = document_route(&here, &served, &at).unwrap();
        assert_eq!(
            to,
            Route {
                project: "demo/app".into(),
                persp: Persp::Document,
                file: Some("r.md".into()),
                item: Some("R-1".into()),
                ..Default::default()
            }
        );
        let to = document_route(&there, &served, &at).unwrap();
        assert_eq!((to.project.as_str(), to.item), ("demo/lib", None));
        assert_eq!(document_route(&there, &served[..1], &at), None);
        assert_eq!(impact::row_id(&here), "./r.md");
        assert_eq!(impact::row_id(&there), "demo/lib:./r.md");
        there["id"] = json!("cccccccc-0000-4000-8000-000000000001");
        there["short_id"] = json!("cccccccc");
        let id = "demo/lib:cccccccc-0000-4000-8000-000000000001";
        assert_eq!(impact::row_id(&there), id);
        assert_eq!(impact::row_id(&json!({"id": "x", "type": "req"})), "x");

        let c = json!({"change": "modified", "affects": false, "parts": ["fields"],
            "item": here, "derived": derived,
            "fields": [{"name": "state", "old": "draft", "new": "approved"}]});
        assert_eq!(
            impact::what_changed(&c).as_deref(),
            Some("state: draft → approved (changes key of 2 items)")
        );
        assert_eq!(derived_words(&c).as_deref(), Some("changes key of 2 items"));
        assert_eq!(derived_words(&json!({"item": {}})), None);

        let id = |s: &str| Focus::Id(s.into());
        assert_eq!(impact::focus_beside(Some(&id("a")), id("a")), Focus::None);
        assert_eq!(impact::focus_beside(Some(&id("a")), id("b")), id("b"));
        assert_eq!(impact::focus_beside(None, id("a")), id("a"));
    }

    /// <tyr-item id="0f398337-f3fd-41fc-84df-18384005f168" type="unittest">
    /// A diff names a link whose review was removed, and neither calls it unreviewed as if it
    /// had never been, nor reviewed; Impact says it of the item, which is modified.
    /// <tyr-link type="verifies" target="fe646c77-3bc7-48a0-8f27-79fede5f5410"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_removed_review_is_named() {
        assert_eq!(diff::link_change("unreviewed"), "review removed:");
        assert_eq!(diff::link_change("reviewed"), "reviewed link");
        assert_eq!(diff::link_change("added"), "added link");
        let c = json!({"change": "modified", "affects": false, "parts": ["review removed"]});
        assert_eq!(
            impact::what_changed(&c).as_deref(),
            Some("(only a review removed)")
        );
    }

    /// <tyr-item id="af13d3a9-67d2-4df2-a267-bcdcd7f142f4" type="unittest">
    /// Impact says of a modified item what changed in it, and why one that affects nothing
    /// does so; of an added one nothing; of one made obsolete or put in force again what else.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// <tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_says_what_changed() {
        let says = |v: Value| impact::what_changed(&v);
        let both = json!({"change": "modified", "parts": ["fields", "text"]});
        assert_eq!(says(both).as_deref(), Some("(fields, text)"));
        let quiet = json!({"change": "modified", "affects": false, "parts": ["fields"]});
        assert_eq!(
            says(quiet).as_deref(),
            Some("(only fields that need no review)")
        );
        let written = json!({"change": "modified", "affects": false});
        assert_eq!(
            says(written).as_deref(),
            Some("(only the way it is written)")
        );
        assert_eq!(says(json!({"change": "added"})), None);
        // Made obsolete, or in force again: its heading says so. Fields only where others changed.
        let mut c = json!({"change": "modified", "became": "now_obsolete", "affects": false,
            "parts": ["fields"]});
        assert_eq!(says(c.clone()), None);
        c["parts"] = json!(["fields", "file"]);
        c["other_fields"] = json!(true);
        assert_eq!(
            says(c.clone()).as_deref(),
            Some("(fields that need no review and its file)")
        );
        c["became"] = json!("in_force");
        c["affects"] = json!(true);
        assert_eq!(says(c).as_deref(), Some("(fields, file)"));
    }

    /// <tyr-item id="edc6ddb9-3815-4829-a0f0-b429a03b412b" type="unittest">
    /// Impact names what refers to a modified item: an item by its title, a document's text by
    /// its line, each with the items it refers to.
    /// <tyr-link type="verifies" target="b211c339-e551-4fe6-ae7d-703894c432cf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_names_what_refers_to_a_change() {
        let says = |v: Value| impact::refers_words(&v);
        let item =
            json!({"item": {"title": "Hold"}, "file": "a.md", "line": 3, "to": ["R-1", "R-2"]});
        assert_eq!(says(item), ("Hold".into(), "ref → R-1, R-2".into()));
        let line = json!({"file": "a.md", "line": 3, "to": ["R-1"]});
        assert_eq!(says(line), ("a.md:3".into(), "ref → R-1".into()));
    }

    /// <tyr-item id="2cdfb4d0-f294-4413-a9eb-b8c534d7a823" type="unittest">
    /// Impact marks an affected item as suspect, unreviewed or reviewed since, one whose link
    /// is not reviewed not at all, and counts those that changed themselves, in the words of
    /// `tyr impact`.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_marks_what_needs_work() {
        let mark = |v: Value| impact::row_mark(&v);
        assert_eq!(
            mark(json!({"review": "suspect"})).as_deref(),
            Some("suspect")
        );
        assert_eq!(
            mark(json!({"reviewed": true})).as_deref(),
            Some("reviewed since")
        );
        assert_eq!(mark(json!({"link": "refines"})), None);
        let also = |v: Value| impact::themselves(&v);
        assert_eq!(also(json!({"affected": []})), None);
        assert_eq!(
            also(json!({"affected": [], "also_changed": 2})).as_deref(),
            Some("(none but 2 that changed themselves, listed above)")
        );
        assert_eq!(
            also(json!({"affected": [{}], "also_changed": 1})).as_deref(),
            Some("1 more changed itself: listed above")
        );
    }

    /// <tyr-item id="106e45f1-183d-4c0d-ba46-45b1ca6a9429" type="unittest">
    /// Impact names an item of another project with its project and sums up the projects a
    /// change reaches.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn impact_names_the_projects_reached() {
        let v = json!({"reaches": [
            {"project": "demo/cust-a", "items": 2},
            {"project": "demo/cust-b", "items": 1},
        ]});
        assert_eq!(
            impact::reaches(&v).as_deref(),
            Some("Reaches demo/cust-a (2 items), demo/cust-b (1 item)")
        );
        assert_eq!(impact::reaches(&json!({})), None);
        let of = |v: Value| impact::whole_name(&v);
        assert_eq!(
            of(json!({"key": "A-1", "project": "demo/cust-a"})),
            "demo/cust-a:A-1"
        );
        assert_eq!(of(json!({"key": "PRD-1"})), "PRD-1");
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
        let id_of = |i: &str, ty: &str| link_id(&link(i, ty, "x"));
        let ids = |v: &Value| -> Vec<String> {
            (v["links"].as_array().unwrap().iter())
                .map(|l| l["item"]["id"].as_str().unwrap().to_string())
                .collect()
        };
        // Row 1 (b refines x) marked: only it goes, the rest keep their order.
        let left = without_links(&list, &[id_of("b", "refines")]).unwrap();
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
        let left = without_links(&list, &[id_of("a", "refines")]).unwrap();
        let v = ids(&left);
        let v: Vec<&str> = v.iter().map(String::as_str).collect();
        assert_eq!(row_for(&v, None, &id("a"), Some(0)), Some((0, true)));
        assert_eq!(v[0], "b");
        // The last row marked: the new last one.
        let left = without_links(&list, &[id_of("c", "refines")]).unwrap();
        let v = ids(&left);
        let v: Vec<&str> = v.iter().map(String::as_str).collect();
        assert_eq!(row_for(&v, None, &id("c"), Some(4)), Some((3, true)));
        // Already gone (the list was read again first), or no list: nothing to change.
        assert_eq!(without_links(&left, &[id_of("c", "refines")]), None);
        assert_eq!(without_links(&list, &[id_of("a", "verifies")]), None);
        assert_eq!(without_links(&json!({}), &[id_of("a", "refines")]), None);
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
        /// The list of the project shown before (a resource keeps it while reading).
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
            if let Some((k, take)) = impact_row(&ids, pointed.as_deref(), &focus, false) {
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

    /// <tyr-item id="17572dfa-6df7-4691-9ff8-3d6c682a1d74" type="unittest">
    /// An item an agent pointed at waits while the list asked for or the project's items
    /// are read; in neither row of that list, it is missed, the first row is chosen and
    /// takes the focus, and a note says so until the user goes on or the list holds it; in
    /// the list, or with none pointed at, nothing is missed or waited for.
    /// <tyr-link type="verifies" target="b92279e5-0e7c-40f3-87e4-993234475a0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_pointed_at_that_is_not_in_the_list() {
        let two = "bbbbbbbb-0000-4000-8000-000000000002";
        let ids = [ID1, ID3];
        assert!(!impact_missed(&ids, Some(two), &id(two), false));
        assert!(!impact_missed(
            &ids,
            Some("SW-2"),
            &Focus::Pending("SW-2".into()),
            true
        ));
        assert_eq!(impact_row(&ids, Some(two), &id(two), true), None, "waits");
        assert_eq!(
            impact_row(&ids, Some(ID3), &id(ID3), true),
            Some((1, false))
        );
        // None pointed at any more: the row chosen left the list (another base).
        assert_eq!(
            impact_row(&ids, Some(two), &id(two), false),
            Some((0, true))
        );
        assert!(impact_missed(&ids, Some(two), &id(two), true));
        assert!(impact_missed(&[], Some(two), &id(two), true));
        assert_eq!(impact_row(&ids, None, &id(two), false), Some((0, true)));
        // The note stays while the first row is shown for it, and goes when the user
        // focuses another item or the list holds the one pointed at.
        assert!(!missed_stale(&ids, two, Some(ID1), &id(two)));
        assert!(!missed_stale(&ids, two, Some(ID1), &id(ID1)));
        assert!(missed_stale(&ids, two, Some(ID1), &id(ID3)));
        assert!(missed_stale(&[ID1, two], two, Some(ID1), &id(ID1)));
        assert!(!impact_missed(&ids, Some(ID3), &id(ID3), true));
        assert!(!impact_missed(&ids, None, &id(two), true));
        assert_eq!(
            impact_missed_note("SW-2", "main", true),
            "SW-2 is not among the changes since main: the first one is shown"
        );
        assert_eq!(
            impact_missed_note("SW-2", "", false),
            "SW-2 is not among the changes since the last commit: there are none"
        );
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

    /// <tyr-item id="274be528-8a04-418c-a134-9fb1bafc52cf" type="unittest">
    /// What the Log's rows say was changed, as the TUI: `model`, `2 items` or both, also
    /// for the uncommitted changes, which are shown when only the model changed; and a
    /// commit's diff has the lines about the model and the notes, and says that no item
    /// changed only when the model did not change either.
    /// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
    /// <tyr-link type="verifies" target="564fca5a-b875-4ae6-b964-78ac0527c9f2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn log_shows_model_changes() {
        let (one, line) = (json!([{"item": {"id": "a"}}]), json!(["vcs: (none) → git"]));
        assert_eq!(changed_words(&json!({"model": line})), "model");
        assert_eq!(changed_words(&json!({"changed": one})), "1 item");
        assert_eq!(
            changed_words(&json!({"changed": one, "model": line})),
            "model, 1 item"
        );
        let wt = |items: &Value, model: &Value| {
            uncommitted_words(&json!({"working_tree": items, "working_tree_model": model}))
        };
        assert_eq!(uncommitted_words(&json!({"commits": []})), None);
        assert_eq!(wt(&json!([]), &line).as_deref(), Some("model"));
        assert_eq!(wt(&one, &json!([])).as_deref(), Some("1 item"));

        let words = |v: Value| diff_words(&v);
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(words(json!({"items": []})), (vec![], true, vec![]));
        assert_eq!(
            words(json!({"items": [], "model": line, "notes": ["read as it is now"]})),
            (s(&["vcs: (none) → git"]), false, s(&["read as it is now"]))
        );
        assert_eq!(words(json!({"items": one})), (vec![], false, vec![]));
    }

    /// <tyr-item id="96a4a6f5-2771-45ef-8a00-0a3d681e94a6" type="unittest">
    /// A commit of the Log is compared in the project whose repository it is in: asked of
    /// it when it is served, its items then named with it; when it is not, the log's own
    /// lines are shown, with the command that compares it.
    /// <tyr-link type="verifies" target="564fca5a-b875-4ae6-b964-78ac0527c9f2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_is_compared_in_its_project() {
        let served = ["home".to_string(), "lib".to_string()];
        let id = "0123456789abcdef";
        let here = commit_diff(&json!({"id": id}), &served);
        assert_eq!(
            diff_asks(&here, "home"),
            ("home".to_string(), json!({"commit": id}))
        );
        let there = commit_diff(&json!({"id": id, "project": "lib"}), &served);
        assert_eq!(
            diff_asks(&there, "home"),
            ("lib".to_string(), json!({"commit": id}))
        );
        assert!(there["answer"].is_null());
        let v = from_project(json!({"items": [{"item": {"id": "a"}}]}), "lib");
        assert_eq!(v["items"][0]["item"]["project"], "lib");

        let c = json!({"id": id, "project": "far", "model": ["x: 1 → 2"]});
        let far = commit_diff(&c, &served);
        let (model, none, notes) = diff_words(&far["answer"]);
        assert_eq!((model, none), (vec!["x: 1 → 2".to_string()], false));
        assert!(
            matches!(&notes[..], [n] if n.contains("`tyr --project far diff -c 01234567`")),
            "{notes:?}"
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
    /// Browse's Edit text sits at the item's top right, beside its first line, above its
    /// title, text and fields, keeps the corner and its size when that line wraps, lines
    /// up with the line's rows, names its key `e` and is drawn in one place only.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edit_text_tops_the_item() {
        let css = include_str!("../static/tyr.css");
        let rule = |start: &str| {
            (css.lines())
                .find(|l| l.starts_with(start))
                .unwrap_or_else(|| panic!("no rule {start}"))
        };
        // Two columns where there is an action: the first line wraps in its own, the
        // button keeps the other, sized by its `auto` track (no margin pushes it).
        let head = rule(".item-head:has(> .edit-text, > .read-only-badge) {");
        assert!(
            head.contains("grid-template-columns: minmax(0, 1fr) auto"),
            "{head}"
        );
        assert!(head.contains("align-items: start"), "{head}");
        assert!(!css.contains(".edit-text { margin-left"));
        // Its rows as tall as the button: the first line centres on it.
        let rows = rule(".item-head:has(> .edit-text, > .read-only-badge) > .item-meta {");
        assert!(rows.contains("line-height: var(--h-sm)"), "{rows}");
        let src = crate::views::SOURCE;
        assert_eq!(
            src.matches("id=\"edit-text\" class=\"sm edit-text\" aria-keyshortcuts=\"e\"")
                .count(),
            1
        );
        // In `item_body` the action follows the first line in the head, before the title,
        // the text and the field blocks.
        let body = &src[src.find("fn item_body(").unwrap()..src.find("fn field_blocks(").unwrap()];
        let at = |s: &str| body.find(s).unwrap_or_else(|| panic!("no {s}"));
        assert!(at("<div class=\"item-head\">") < at("<div class=\"item-meta\">"));
        // After the first line closes, inside the head.
        assert!(
            at("<div class=\"item-meta\">") < at("</div>\n            {action}\n        </div>")
        );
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

    /// <tyr-item id="a83c5b16-7f02-4d9e-b1c4-90e6d2f7a358" type="unittest">
    /// A link to an anchor that a document writes itself goes to the heading at it: on the same
    /// line, just below, or the one whose text holds it.
    /// <tyr-link type="verifies" target="e72c5cf6-4170-4602-a52a-011b97346c04"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_a_document_writes_itself() {
        let v = json!({"file": "a.md", "parts": [
            {"line": 1, "text": "# T\n\n<a id=\"one\"></a>\n## One"},
            {"line": 8, "id": "x"},
            {"line": 12, "text": "## <a name=\"two\"></a>Two\n\nText <a id=\"in\"></a>x."},
        ]});
        for (anchor, line) in [("one", 4), ("two", 12), ("in", 12)] {
            let at = document::heading_at_anchor(&v, anchor).map(|h| h.line);
            assert_eq!(at, Some(line), "{anchor}");
        }
        assert!(document::heading_at_anchor(&v, "nowhere").is_none());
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
            ".doc-item, .doc .prose, .doc .doc-table, .doc .md-h, .doc .new-item { scroll-margin-top: var(--doc-scroll-margin); }"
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

    /// <tyr-item id="e0a38821-f554-4c4f-a60d-ec04686a17d1" type="unittest">
    /// Check lists a missing link under Gaps whether the model requires or only wants it,
    /// other problems under Errors or Warnings by their severity.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_groups_missing_links_as_gaps() {
        let d = |severity: &str, code: &str| crate::state::Diag {
            file: "a.md".into(),
            line: 1,
            col: 1,
            severity: severity.into(),
            code: code.into(),
            message: String::new(),
            item: None,
        };
        assert_eq!(group(&d("error", "missing-incoming-link")), "Gaps");
        assert_eq!(group(&d("warning", "missing-outgoing-link")), "Gaps");
        assert_eq!(group(&d("error", "dangling-link")), "Errors");
        // The first page counts them as `tyr check` does: its numbers are found again here.
        let gap = |severity| d(severity, "missing-incoming-link");
        let gaps = [gap("error"), gap("warning"), gap("warning")];
        assert_eq!(
            of_gaps("Gaps", &gaps).as_deref(),
            Some("1 error, 2 warnings")
        );
        assert_eq!(of_gaps("Gaps", &gaps[1..]).as_deref(), Some("2 warnings"));
        assert_eq!(of_gaps("Warnings", &gaps), None);
        assert_eq!(group(&d("warning", "suspect-link")), "Warnings");
        assert_eq!(group(&d("warning", "broken-link")), "Broken links");
    }

    /// <tyr-item id="ff712509-0b7a-42a9-8fab-2e0167909584" type="unittest">
    /// In Check, only a suspect-link or unreviewed-link row offers Review: its button
    /// stops the row's click and opens Review at the row's item (by id while the index lacks
    /// it), its title naming 5; under 760 px the row's place goes to a line of its own.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_offers_review_on_link_warnings() {
        assert!(to_review("suspect-link"));
        assert!(to_review("unreviewed-link"));
        for code in ["dangling-link", "link-to-obsolete", "stale-ref"] {
            assert!(!to_review(code), "{code}");
        }
        let views = crate::views::SOURCE;
        let views = &views[..views.find("#[cfg(test)]").expect("the tests")];
        let at = views
            .find("<button class=\"mini to-review\"")
            .expect("the button");
        let button = &views[at..at + views[at..].find("</button>").expect("its end")];
        assert!(button.contains("ev.stop_propagation();"));
        assert!(button.contains("s.go(review_at(&s.project(), n.clone()));"));
        assert!(button.contains("\"Review\""));
        assert!(
            views
                .contains("format!(\"Open {} in Review (5)\", shown.unwrap_or_else(|| n.clone()))")
        );
        // By key from the index, else by id while the item is not in it yet.
        assert!(
            views.contains(
                "target.clone().or_else(|| x.item_name()).filter(|_| to_review(&x.code))"
            )
        );
        // Between the message and the place.
        let row = &views[views
            .find("<span class=\"msg\">{target")
            .expect("the message")..];
        assert!(
            row.find("{review}").expect("the button")
                < row.find("<span class=\"where\"").expect("the place")
        );
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(
            ".check-view .diag.reviews { grid-template-columns: 18px minmax(0, 1fr) auto auto; }"
        ));
        // Narrow, the place goes to a line of its own.
        assert!(css.contains(
            "@media (max-width: 759.98px) { .check-view .diag .where { grid-column: 2 / -1; max-width: none; } }"
        ));
    }

    /// <tyr-item id="be5b73f9-c3f0-40d9-a2f9-e1ed1b5e9ccd" type="unittest">
    /// An added item of a diff says where its text stood, in the core's words; one without
    /// `stood_in` nothing.
    /// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_item_says_where_its_text_stood() {
        use super::diff::stood_words;
        let item = |key: &str| json!({"id": "a", "short_id": "a", "key": key, "type": "req", "title": "T", "file": "a.md", "line": 1});
        let d = json!({"change": "added", "item": item("R-9"), "stood_in": {"items": [item("R-2")], "whole": false}});
        let said = "part of its text stood in R-2";
        assert_eq!(stood_words(&d).as_deref(), Some(said));
        assert_eq!(
            stood_words(&json!({"change": "added", "item": item("R-9")})),
            None
        );
        assert!(crate::views::SOURCE.contains(".or_else(|| stood_words(&d))"));
    }

    /// <tyr-item id="689ec64a-60ab-4b58-83aa-a672e62cba04" type="unittest">
    /// An item made from a document's text, or turned back into it, says so in the core's
    /// words: under the item in a diff (Diff, Log) all of it, in Impact's row what
    /// happened; an item without `prose` says nothing.
    /// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
    /// </tyr-item>
    #[test]
    fn made_from_the_text_in_words() {
        use super::diff::prose_words;
        let made = json!({"change": "added", "prose": {"removed": 1, "added": 2, "title": "## T"}});
        assert_eq!(
            prose_words(&made, true).as_deref(),
            Some("made from the text, 2 words changed, title added")
        );
        assert_eq!(
            prose_words(&made, false).as_deref(),
            Some("(made from the text)")
        );
        let back = json!({"change": "removed", "prose": {"removed": 0, "added": 0}});
        assert_eq!(
            prose_words(&back, true).as_deref(),
            Some("turned back into text, wording unchanged")
        );
        assert_eq!(prose_words(&json!({"change": "added"}), true), None);
        let views = crate::views::SOURCE;
        assert!(views.contains("{prose_words(&d, true).map("));
        assert!(views.contains("{super::diff::prose_words(&c, false).map("));
    }

    /// <tyr-item id="55a405c4-7c14-4c2d-b726-ecf5ca7877af" type="unittest">
    /// A diff's long fields are apart from the short ones, by the core's rule, each
    /// whole; they alone bring the switches above the diff.
    /// <tyr-link type="verifies" target="ad2e29f1-5c63-4741-b20a-9c0929f9b23a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_fields_apart_from_short() {
        let long = "x ".repeat(30);
        let d = json!({"fields": [
            {"name": "status", "old": "draft", "new": "approved"},
            {"name": "why", "old": long, "new": format!("{long}more")},
            {"name": "market", "old": long, "new": long, "added": ["uk"], "removed": ["eu"]},
            {"name": "note", "new": "a\nb"}
        ]});
        let (l, s) = long_and_short(&d);
        let names = |f: Vec<&str>| f.join(" ");
        assert_eq!(
            names(l.iter().map(|f| f.0.name.as_str()).collect()),
            "why note"
        );
        assert_eq!(
            names(s.iter().map(|f| f.name.as_str()).collect()),
            "status market"
        );
        assert_eq!(l[0].1.new, format!("{long}more"));
        assert!(has_text(&json!({"items": [d]})));
        assert!(!has_text(&json!({"items": [{"fields": [d["fields"][0]]}]})));
        // The core does send what is read here, by these names.
        let sent = serde_json::to_value(&l[0].0).unwrap();
        assert_eq!(sent, d["fields"][1]);
    }

    /// <tyr-item id="1f5f868a-d87e-4233-abec-bc405c2bde62" type="unittest">
    /// A long field's Markdown as rich text: a point added to a list of three is one
    /// added block, a word changed at the end of a long value is marked, and tags in a
    /// value are shown, not run.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_field_as_rich_text() {
        let html = |old: &str, new: &str| {
            let leaves = |t: &str| crate::md::leaves(t, &());
            rich_html(&leaves(old), &leaves(new), usize::MAX, false)
        };
        let three = "- One.\n- Two.\n- <script>alert(1)</script>";
        let (h, otherwise) = html(three, &format!("{three}\n- Four."));
        assert!(otherwise);
        assert_eq!(h.matches("dl insert").count(), 1, "{h}");
        assert_eq!(h.matches("dl delete").count(), 0, "{h}");
        assert_eq!(h.matches("dl equal").count(), 3, "{h}");
        assert!(
            !h.contains("<script") && h.contains("&lt;script&gt;"),
            "{h}"
        );
        let long = "It goes on. ".repeat(250);
        let (h, _) = html(&format!("{long}first"), &format!("{long}last"));
        assert!(
            h.contains(">last</ins>") && h.contains(">first</del>"),
            "{h}"
        );
    }
}
