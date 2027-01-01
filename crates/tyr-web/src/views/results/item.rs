//! What a run says of the item in the item pane: the core's rows of it, each a line or two.

use super::*;
use crate::shell::folds::Head;
use tyr_core::api::events::results::at;

/// The rows drawn at first: an item may have hundreds of results.
const FIRST: usize = 12;
/// What takes the keyboard in it.
const CONTROLS: &str = ".run-of :is(a, button)";

/// The part "Results" for the item `id`, of project `of` when that is one the project shown uses,
/// where result files are named.
pub fn of_item(id: String, of: Option<String>) -> AnyView {
    let on = memo(files::named);
    part(move || {
        on.get()
            .then(|| untrack(|| section((id.clone(), of.clone()))))
    })
}

fn section(item: Item) -> AnyView {
    let own = item.1.is_none().then(|| item.0.clone());
    let a = answers(Some(item));
    let head = a.lines(|r, at, now, why, again| r.brief(at, now, why, again));
    let results = memo(move || a.shown.with(|s| s.as_ref().map(|s| s.results.clone())));
    let all = RwSignal::new(false);
    let body = view! {
        <div class="run-of" class:stale=move || a.doubts.with(|d| d.0.is_some())>
            {a.instead()}
            {part(move || head.get().map(said_lines))}
            {part(move || {
                let base = results.with(|r| r.as_ref().and_then(other_version))?;
                Some(change_link(own.clone()?, base))
            })}
            {part(move || {
                let r = results.get()?;
                if crate::keyboard::is_in(".run-of") {
                    crate::keyboard::after(&[CONTROLS]);
                }
                let n = r.rows.len();
                // One row more is no longer than the button that shows it.
                let drawn = if all.get() || n <= FIRST + 1 { n } else { FIRST };
                let rows = (0..drawn).map(|k| row(&r, k)).collect_view();
                let more = (drawn < n).then(|| view! {
                    <button class="sm" on:click=move |_| all.set(true)>{format!("Show all {n} rows")}</button>
                });
                Some(view! { <ul>{rows}</ul>{more} })
            })}
        </div>
    };
    let says = memo(move || {
        let doubt = a.doubts.with(|d| d.0.is_some());
        a.answer.with(|r| match r.as_ref()? {
            Ok((_, shown)) => outcome(shown, doubt),
            Err(_) => Some((Tone::Failed, "error".to_string())),
        })
    });
    let says = part(move || {
        says.get()
            .map(|(t, w)| view! { <span class=format!("only-folded {}", class_of(t))>{w}</span> })
    });
    let head = Head {
        says,
        ..Head::new("results", "Results")
    };
    crate::shell::folds::section(head, body.into_any())
}

/// The version the verdicts are for, where the item read otherwise there.
pub(super) fn other_version(r: &Results) -> Option<String> {
    r.version.clone().filter(|_| r.other_text.is_some())
}

/// To what changed in the item `id` since `base`, in Impact.
fn change_link(id: String, base: String) -> AnyView {
    let s = store();
    let mut to = crate::views::review::review_at(&s.project(), id.clone());
    (to.persp, to.base) = (Persp::Impact, Some(base.clone()));
    let href = to.url();
    view! {
        <p><a href=href on:click=move |ev| {
            if crate::shell::opens_elsewhere(&ev) { return; }
            ev.prevent_default();
            s.pick.set(Some(Pick::Change { item: id.clone(), base: Some(base.clone()) }));
            s.go(to.clone());
        }>"Show the change"</a></p>
    }
    .into_any()
}

/// What the heading says while the rest is folded: the item's own outcome, the worst where there
/// are several, why there is none, that it is for another text of the item than the one shown, and
/// that it may be out of date (`doubt`).
pub(super) fn outcome(shown: &Shown, doubt: bool) -> Option<(Tone, String)> {
    let r = &shown.results;
    if shown.none.is_some() || shown.at == 0 {
        return None;
    }
    if r.refused.is_some() {
        return Some((Tone::Warn, "not judged".to_string()));
    }
    // Never a verdict of another version as if it were of now.
    let mut at = (r.version.as_deref()).map_or(String::new(), |v| format!(" {}", at(v)));
    let other = r.other_text.is_some();
    if other {
        at.push_str(", another text");
    }
    let own = |k: &usize| {
        let row = &r.rows[*k];
        matches!(row.level, 1 | 2) && row.name.is_empty() && !row.word.is_empty()
    };
    let worst = (0..r.rows.len())
        .filter(own)
        .max_by_key(|&k| match r.tone(k) {
            Tone::Failed => 2,
            Tone::Warn => 1,
            _ => 0,
        });
    let Some(k) = worst else {
        return doubt.then(|| (Tone::Warn, "may be out of date".to_string()));
    };
    let tone = match r.tone(k) {
        Tone::Failed => Tone::Failed,
        _ if doubt || other => Tone::Warn,
        t => t,
    };
    let doubt = if doubt { ", may be out of date" } else { "" };
    Some((tone, format!("{}{at}{doubt}", r.rows[k].word)))
}

fn row(r: &Results, k: usize) -> AnyView {
    let row = &r.rows[k];
    let tone = class_of(r.tone(k));
    let said = (row.line().into_iter())
        .map(|(p, t)| {
            let class = match p {
                Part::Name if row.level < 3 && !row.id.is_empty() => return chip(row),
                Part::Name => "name",
                Part::Word => tone,
                Part::Text => "text",
                Part::Title => "title",
            };
            view! { <span class=class>{t.to_string()}</span> }.into_any()
        })
        .collect_view();
    let place = (row.place().zip(r.path_of(row))).map(|(short, whole)| {
        let title = format!("Copy {whole}");
        view! {
            <button class="place" title=title on:click=move |_| crate::shell::copy(&whole, "the place")>
                {short.to_string()}</button>
        }
    });
    let class = match row.name.is_empty() && row.level < 3 {
        true => "own".to_string(),
        false => format!("r{}", row.level),
    };
    view! { <li class=class>{said}{place}</li> }.into_any()
}

/// The item a row names, to go to where it can be shown.
fn chip(row: &OpenRow) -> AnyView {
    let s = store();
    let (id, name, title) = (row.id.clone(), row.name.clone(), row.title.clone());
    if let Some(p) = &row.project {
        return match s.served_ids().contains(p) {
            true => crate::shell::route_chip(name, title, crate::shell::other_route(p, &id)),
            false => view! { <span class="chip inert" title=title>{name}</span> }.into_any(),
        };
    }
    let there = memo(move || s.index.with(|i| i.find(&id).map(Row::name)));
    part(move || match there.get() {
        Some(now) => crate::shell::item_chip(now, title.clone()),
        None => {
            view! { <span class="chip inert" title="Not in the project now">{name.clone()}</span> }
                .into_any()
        }
    })
}
