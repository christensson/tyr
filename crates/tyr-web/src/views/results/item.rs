//! What a run says of the item in the item pane: the core's rows of it, each a line or two.

use super::*;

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
    let a = answers(Some(item));
    let head = a.lines(|r, at, now, why, again| r.brief(at, now, why, again));
    let results = memo(move || a.shown.with(|s| s.as_ref().map(|s| s.results.clone())));
    let all = RwSignal::new(false);
    view! {
        <section class="run-of" class:stale=move || a.doubts.with(|d| d.0.is_some())>
            <h3>"Results"</h3>
            {a.instead()}
            {part(move || head.get().map(said_lines))}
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
        </section>
    }
    .into_any()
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
