//! Field names and fixed values in plain words (ADR 0037): reading views show them as the
//! model's `display:` gives them ([`tyr_core::display::ModelDisplay`], read from the model
//! with it), with the text as written as a tooltip where the two differ. Forms and pickers
//! show them so too, with the text as written faint beside one that reads apart
//! ([`crate::choice`]); diffs keep them as written. Non-generic, so that each call site
//! adds no copy of a view to the wasm. They read the model's display tracked: a view
//! drawn before the model is read draws again with it. The model is that of the project the
//! type is of ([`TypeOf`], ADR 0070), not always of the one shown.

use crate::prelude::*;
use serde_json::Value;

use crate::choice::{Choice, written_view};
use crate::state::{TypeOf, store};

/// The name of `ty`'s field `name` as the model shows it.
pub fn name_text(ty: &TypeOf, name: &str) -> String {
    let d = store().display_of(ty.project());
    d.name(ty.name(), name).into_owned()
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
pub fn name_view(ty: &TypeOf, name: &str) -> AnyView {
    let shown = name_text(ty, name);
    let title = tip(name, &shown);
    view! { <span title=title>{shown}</span> }.into_any()
}

/// The fixed value `v` of `ty`'s field `name` as its model shows it; none for another value.
fn fixed(ty: &TypeOf, name: &str, v: &Value) -> Option<String> {
    (store().display_of(ty.project())).value(ty.name(), name, v)
}

/// The value `v` of `ty`'s field `name` as text to read: a fixed value as the model shows
/// it, anything else as [`crate::edit::value_text`] gives it.
pub fn value_text(ty: &TypeOf, name: &str, v: &Value) -> String {
    fixed(ty, name, v).unwrap_or_else(|| crate::edit::value_text(v))
}

/// A field's value to read: a fixed value as the model shows it, the written value its
/// tooltip; anything else as [`crate::edit::field_view`] draws it.
pub fn value_view(ty: &TypeOf, name: &str, v: &Value) -> AnyView {
    match fixed(ty, name, v) {
        Some(shown) => {
            let title = crate::edit::value_text(v);
            view! { <span title=title>{shown}</span> }.into_any()
        }
        None => crate::edit::field_view(v),
    }
}

/// A status as its pill: coloured by the value as written (`s-review`), reading as the
/// model shows it, with the written value as its tooltip where they differ.
pub fn status_pill(ty: &TypeOf, st: &str) -> AnyView {
    let class = format!("status s-{st}");
    // The field as the item's type spells it.
    let fields = crate::edit::type_fields(ty);
    let name = fields.iter().find(|f| crate::state::is_status(&f.name));
    let name = name.map_or("status", |f| f.name.as_str());
    let shown = value_text(ty, name, &Value::from(st));
    let title = tip(st, &shown).map_or_else(|| format!("status {st}"), |w| format!("status {w}"));
    view! { <span class=class title=title>{shown}</span> }.into_any()
}

/// A field's name as a form's label: as the model shows it, the written name faint beside
/// it where the two read apart (hidden from screen readers).
pub fn name_label(ty: &TypeOf, name: &str) -> AnyView {
    let shown = name_text(ty, name);
    let written = tyr_core::display::reads_apart(name, &shown).then(|| name.to_string());
    view! { <span class="label-text">{shown}{written_view(written)}</span> }.into_any()
}

/// A column's name in a list of columns to tick, as [`name_label`].
pub fn column_label(name: &str) -> AnyView {
    let shown = column_text(name);
    let written = tyr_core::display::reads_apart(name, &shown).then(|| name.to_string());
    view! { <span class="label-text">{shown}{written_view(written)}</span> }.into_any()
}

/// The fixed `values` of `ty`'s field `name` to choose from: as the model shows them, the
/// written value beside one that reads apart; each answers its value as written.
pub fn value_choices(ty: &TypeOf, name: &str, values: &[String]) -> Vec<Choice> {
    let d = untrack(|| store().display_of(ty.project()));
    value_choices_in(&d, ty.name(), name, values)
}

/// The same, as the model's display `d` shows them.
pub fn value_choices_in(
    d: &tyr_core::display::ModelDisplay,
    ty: &str,
    name: &str,
    values: &[String],
) -> Vec<Choice> {
    (values.iter())
        .map(|v| {
            let shown = d.value(ty, name, &Value::from(v.as_str()));
            Choice::new(v, shown.unwrap_or_else(|| v.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// <tyr-item id="c9ff635e-a897-4b44-a767-93836c9042ec" type="unittest">
    /// The values offered in the forms read as the model shows them, the written value
    /// kept beside one that reads apart (not for a change of case) and answered as
    /// written; the edit and new item forms and the builder choose fixed values and the
    /// builder's fields through the combobox, its written text hidden from screen readers;
    /// a status pill keeps its colour class by the written value.
    /// <tyr-link type="verifies" target="163cb664-bd16-4543-9642-3fb7fd9f8c27"></tyr-link>
    /// </tyr-item>
    #[test]
    fn values_offered_in_plain_words() {
        let m = json!({
            "display": {"values": "sentence"},
            "items": [{"name": "req", "fields": [
                {"name": "status", "type": "enum", "values": ["draft", "in_review"],
                 "labels": {"in_review": "Under review"}},
                {"name": "safe", "type": "bool", "labels": {"true": "Yes"}},
            ]}],
        });
        let d = tyr_core::display::ModelDisplay::from_model_json(&m);
        let vs = |n: &str, v: &[&str]| -> Vec<(String, String, Option<String>)> {
            let v: Vec<String> = v.iter().map(|x| x.to_string()).collect();
            (value_choices_in(&d, "req", n, &v).into_iter())
                .map(|c| (c.value, c.shown, c.written))
                .collect()
        };
        assert_eq!(
            vs("status", &["draft", "in_review"]),
            [
                ("draft".into(), "Draft".into(), None),
                (
                    "in_review".into(),
                    "Under review".into(),
                    Some("in_review".into())
                ),
            ]
        );
        assert_eq!(
            vs("safe", &["true", "false"]),
            [
                ("true".into(), "Yes".into(), Some("true".into())),
                ("false".into(), "False".into(), None),
            ]
        );
        // As the pill reads it; its class is the written value.
        assert_eq!(
            d.value("req", "status", &json!("in_review")).as_deref(),
            Some("Under review")
        );
        let words = include_str!("words.rs");
        assert!(words.contains(r#"let class = format!("status s-{st}");"#));
        let choice = include_str!("choice.rs");
        assert!(choice.contains(r#"<span class="written" aria-hidden="true">"#));
        let edit = include_str!("edit.rs");
        let builder = include_str!("builder.rs");
        for (name, src) in [("edit.rs", edit), ("builder.rs", builder)] {
            assert!(src.contains("choice_box("), "{name}");
            assert!(!src.contains("<option value=v"), "{name}");
            assert!(!src.contains("<option value=o.clone()>"), "{name}");
            assert!(!src.contains("<option value=f.name.clone()"), "{name}");
        }
    }
}
