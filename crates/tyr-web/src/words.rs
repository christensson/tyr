//! Field names and fixed values in plain words (ADR 0037): reading views show them as the
//! model's `display:` gives them ([`tyr_core::display::ModelDisplay`], read from the model
//! with it), with the text as written as a tooltip where the two differ. Forms, pickers,
//! diffs and the query builder keep them as written. Non-generic, so that each call site
//! adds no copy of a view to the wasm. They read the model's display tracked: a view
//! drawn before the model is read draws again with it.

use leptos::prelude::*;
use serde_json::Value;

use crate::state::store;

/// The name of `ty`'s field `name` as the model shows it.
pub fn name_text(ty: &str, name: &str) -> String {
    store().display.with(|d| d.name(ty, name).into_owned())
}

/// A column's heading (a table's, Search's) as the model shows the name.
pub fn column_text(name: &str) -> String {
    store().display.with(|d| d.column(name).into_owned())
}

/// The written text as a tooltip, when `shown` differs from it.
fn tip(written: &str, shown: &str) -> Option<String> {
    (written != shown).then(|| written.to_string())
}

/// A field's name to read: as the model shows it, the written name its tooltip.
pub fn name_view(ty: &str, name: &str) -> AnyView {
    let shown = name_text(ty, name);
    let title = tip(name, &shown);
    view! { <span title=title>{shown}</span> }.into_any()
}

/// The value `v` of `ty`'s field `name` as text to read: a fixed value as the model shows
/// it, anything else as [`crate::edit::value_text`] gives it.
pub fn value_text(ty: &str, name: &str, v: &Value) -> String {
    store()
        .display
        .with(|d| d.value(ty, name, v))
        .unwrap_or_else(|| crate::edit::value_text(v))
}

/// A field's value to read: a fixed value as the model shows it, the written value its
/// tooltip; anything else as [`crate::edit::field_view`] draws it.
pub fn value_view(ty: &str, name: &str, v: &Value) -> AnyView {
    match store().display.with(|d| d.value(ty, name, v)) {
        Some(shown) => {
            let title = crate::edit::value_text(v);
            view! { <span title=title>{shown}</span> }.into_any()
        }
        None => crate::edit::field_view(v),
    }
}

/// A status as its pill: coloured by the value as written (`s-review`), reading as the
/// model shows it, with the written value as its tooltip where they differ.
pub fn status_pill(ty: &str, st: &str) -> AnyView {
    let class = format!("status s-{st}");
    let shown = value_text(ty, "status", &Value::from(st));
    let title = tip(st, &shown).map_or_else(|| format!("status {st}"), |w| format!("status {w}"));
    view! { <span class=class title=title>{shown}</span> }.into_any()
}
