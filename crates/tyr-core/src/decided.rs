//! What is decided (`done:`, ADR 0063) and the content it was decided for: one rule for all
//! that say when a yes stands beside another content than it was given to.

use std::collections::BTreeMap;

use crate::model::done::not_counted;
use crate::model::{FieldDef, FieldKind, Model};
use crate::scan::Item;

/// A field whose value means that the item is decided.
#[derive(Debug, Clone, Copy)]
pub struct Decided<'a> {
    pub field: &'a FieldDef,
    pub value: &'a str,
}

/// The fields of an item type whose values can mean that an item is decided, in the model's
/// order. Not a computed one: nobody gave it its value.
pub fn fields<'a>(model: &'a Model, item_type: &str) -> impl Iterator<Item = &'a FieldDef> {
    (model.item_type(item_type).into_iter())
        .flat_map(|t| &t.fields)
        .filter(|f| !f.done.is_empty() && not_counted(f, true).is_none() && f.derive.is_none())
}

/// The fields by which `it` is decided; empty for one that is not.
pub fn values<'a>(model: &'a Model, it: &Item) -> Vec<Decided<'a>> {
    fields(model, &it.item_type)
        .filter_map(|field| {
            let given = it.raw_fields.iter().find(|f| f.name == field.name)?;
            let value = field.done.iter().find(|d| *d == given.value.trim())?;
            Some(Decided { field, value })
        })
        .collect()
}

/// The fields by which an item is decided as it was before, with the same value: a yes that still
/// stands, whatever became of the content. None for an obsolete item.
pub fn still<'a>(before: (&Model, &Item), after: (&'a Model, &Item)) -> Vec<Decided<'a>> {
    if before.1.obsolete || after.1.obsolete {
        return Vec::new();
    }
    let was = values(before.0, before.1);
    let mut now = values(after.0, after.1);
    now.retain(|d| (was.iter()).any(|w| w.field.name == d.field.name && w.value == d.value));
    now
}

/// Whether the field `name` of an item of this type is part of what a decision or a review is
/// about: one that counts in a review, but not one that says how far the item is (its status, or
/// a field with `done:`).
pub fn is_content(model: &Model, item_type: &str, name: &str) -> bool {
    !matches!(name, "id" | "type" | "obsolete")
        && !name.eq_ignore_ascii_case("status")
        && crate::review::counts(model.item_type(item_type), name)
        && (model.item_type(item_type).and_then(|t| t.field(name)))
            .is_none_or(|f| f.done.is_empty())
}

/// What differs between two versions of an item, each with its model, of what a decision is
/// about: `type`, `text` and the names of its fields. White space and what tyr writes itself
/// (the text of a reference, the rows of a query) are no difference, nor are its links.
pub fn parts(before: (&Model, &Item), after: (&Model, &Item)) -> Vec<String> {
    let mut out = Vec::new();
    if before.1.item_type != after.1.item_type {
        out.push("type".to_string());
    }
    if text(before.1) != text(after.1) {
        out.push("text".to_string());
    }
    let (a, b) = (content(before), content(after));
    let mut names: Vec<&str> = (a.keys().chain(b.keys()).copied())
        .filter(|n| a.get(n) != b.get(n))
        .collect();
    names.sort_unstable();
    names.dedup();
    out.extend(names.into_iter().map(str::to_string));
    out
}

/// The fields of an item that are content, each with its values as they are compared.
fn content<'a>((model, it): (&Model, &'a Item)) -> BTreeMap<&'a str, Vec<String>> {
    let mut out: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for f in &it.raw_fields {
        if f.value.trim().is_empty() || !is_content(model, &it.item_type, &f.name) {
            continue;
        }
        let def = model
            .item_type(&it.item_type)
            .and_then(|t| t.field(&f.name));
        let several = def.filter(|d| d.multiple);
        match several.and_then(|d| d.values(&f.value).ok()) {
            Some(all) => out.entry(&f.name).or_default().extend(all),
            None => (out.entry(&f.name).or_default()).push(value(def, &f.value)),
        }
        if several.is_some() {
            out.entry(&f.name).and_modify(|all| {
                all.sort_unstable();
                all.dedup();
            });
        }
    }
    out
}

/// The value before the decided ones, as the model lists them: what sets an item back. `None`
/// where the first value is a decided one.
pub fn back(field: &FieldDef) -> Option<&str> {
    let FieldKind::Enum(all) = &field.kind else {
        return None;
    };
    let first = all.iter().position(|v| field.done.contains(v))?;
    all[..first].last().map(String::as_str)
}

/// [`back`], but only where it reads as a step back: a model may list a refusal just before the
/// first decided value (`in_review, rejected, agreed`), and nobody who changed a text means that.
/// The order alone does not tell, so the usual words for one are left out.
pub fn step_back(field: &FieldDef) -> Option<&str> {
    const NO_STEP: [&str; 21] = [
        "reject", "declin", "refus", "denied", "cancel", "abandon", "withdr", "drop", "discard",
        "defer", "postpon", "obsolet", "deprecat", "supersed", "retir", "won", "hold", "on_hold",
        "on hold", "block", "fail",
    ];
    back(field).filter(|v| {
        let word = v.trim_start().to_lowercase();
        !NO_STEP.iter().any(|no| word.starts_with(no))
    })
}

/// The text of an item as two versions are compared: the words, and what its references point
/// to.
pub(crate) fn text(it: &Item) -> String {
    let mut text = squash(&crate::refs::without_contents(&it.data));
    for t in &it.ref_targets {
        text.push('\0');
        text.push_str(t);
    }
    text
}

/// One value of a field as two versions are compared: `10` and `10.0` are one number.
pub(crate) fn value(def: Option<&FieldDef>, written: &str) -> String {
    match def.and_then(|d| d.kind.parse(written).ok()) {
        Some(serde_json::Value::String(s)) => squash(&s),
        Some(v) => v.to_string(),
        None => squash(written),
    }
}

/// `s` with each run of white space as one space.
pub(crate) fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Project;

    const MODEL: &str = concat!(
        "items:\n  - name: req\n    fields:\n",
        "      - {name: status, type: {type: enum, values: [draft, in_review, agreed, built], done: [agreed, built]}}\n",
        "      - {name: gate, type: {type: enum, values: [passed, open], done: [passed]}}\n",
        "      - {name: gates, type: {type: enum, values: [a, b], done: [a]}, multiple: true}\n",
        "      - {name: limit, type: float}\n",
        "      - {name: note, type: string, suspect: false}\n",
        "      - {name: tags, type: string, multiple: true}\n",
        "  - {name: test}\n",
    );

    /// <tyr-item id="e365f9b5-9c97-448c-8a96-0c4615a7719b" type="unittest">
    /// By which values an item is decided, which value sets it back, and what differs between
    /// two versions of what a decision is about: its type, its text and the fields that count,
    /// not how far it is, white space, another way to write a number or the order of several
    /// values.
    /// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_decision_is_about() {
        let d = tempfile::tempdir().unwrap();
        let versions = [
            "type=\"req\" status=\"agreed\" gate=\"open\" gates=\"a\" limit=\"10\" tags=\"x, y\">One two.",
            "type=\"req\" status=\"draft\" gate=\"passed\" limit=\"10.0\" note=\"n\" tags=\"y,x\">One\ntwo.",
            "type=\"req\" limit=\"11\" tags=\"x\">One three.",
            "type=\"test\">One two.",
        ];
        let text = (versions.iter().enumerate())
            .map(|(n, v)| {
                format!("<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" {v}</tyr-item>\n\n")
            })
            .collect::<String>();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(d.path().join("a.md"), text).unwrap();
        let p = Project::load(d.path()).unwrap();
        let (m, it) = (&p.model, |n: usize| &p.items[n]);
        let of = |n: usize| -> Vec<(&str, &str)> {
            (values(m, it(n)).iter())
                .map(|d| (d.field.name.as_str(), d.value))
                .collect()
        };
        assert_eq!(of(0), [("status", "agreed")]);
        assert_eq!(of(1), [("gate", "passed")]);
        assert!(of(2).is_empty() && of(3).is_empty());
        let backs: Vec<_> = fields(m, "req").map(back).collect();
        assert_eq!(backs, [Some("in_review"), None]);
        let between = |a: usize, b: usize| parts((m, it(a)), (m, it(b)));
        assert!(between(0, 1).is_empty(), "{:?}", between(0, 1));
        assert_eq!(between(0, 2), ["text", "limit", "tags"]);
        assert_eq!(between(0, 3), ["type", "limit", "tags"]);
    }
}
