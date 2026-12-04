//! `tyr set`: change the fields of an item, with the model enforced.
//!
//! Each value is checked against the field's type (enumerated values, patterns, numbers,
//! uniqueness) before anything is written; a required field cannot be removed. The rest of
//! the file stays byte for byte (see [`crate::edit::set_field`]).

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace, split_field};
use crate::graph::value_text;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct SetArgs {
    /// Item id, unique id prefix, or value of a unique field.
    pub item: String,
    /// `name=value` pairs; an empty value removes the field.
    pub fields: Vec<String>,
}

/// One field as it was and as it is now; `None` for a field that is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct FieldChange {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SetResult {
    /// The item as it is now.
    pub item: ItemSummary,
    /// The fields that changed; a field given its current value is not listed.
    pub changed: Vec<FieldChange>,
}

/// Names that are not fields of the model: set by other commands.
const NOT_FIELDS: &[(&str, &str)] = &[
    ("id", "an item's id never changes"),
    (
        "type",
        "an item's type cannot be changed; create an item of the other type",
    ),
    (
        "obsolete",
        "use `tyr obsolete` (or its undo) to retire an item",
    ),
];

pub fn run(ws: &mut Workspace, args: &SetArgs) -> Result<SetResult> {
    ws.require_write("change fields")?;
    if args.fields.is_empty() {
        bail!(InvalidInput, "give at least one name=value");
    }
    let i = ws.resolve_own(&args.item, "change")?;
    let it = ws.item(i).clone();
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    }
    let project = ws.project();
    let model = &project.model;
    let Some(def) = model.item_type(&it.item_type) else {
        bail!(
            InvalidInput,
            "the model has no item type '{}'",
            it.item_type
        );
    };

    // Check every value before writing any.
    let mut plan: Vec<(String, Option<String>, bool)> = Vec::new();
    for pair in &args.fields {
        let (name, value) = split_field(pair)?;
        if let Some((_, why)) = NOT_FIELDS.iter().find(|(n, _)| *n == name) {
            bail!(InvalidInput, "'{name}' is not a field: {why}");
        }
        let Some(fd) = def.field(&name) else {
            let names: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
            bail!(
                InvalidInput,
                "{} has no field '{name}'; its fields: {}",
                it.item_type,
                names.join(", ")
            );
        };
        let value = value.trim().to_string();
        if value.is_empty() {
            if fd.required {
                bail!(
                    InvalidInput,
                    "field '{name}' is required and cannot be removed"
                );
            }
            plan.push((name, None, fd.show));
            continue;
        }
        let typed = fd
            .kind
            .parse(&value)
            .map_err(|msg| crate::err!(InvalidInput, "field '{name}': {msg}"))?;
        if fd.unique {
            let text = value_text(&typed);
            if let Some(other) = project.items.iter().find(|o| {
                o.id != it.id && o.fields.get(&name).map(value_text).as_deref() == Some(&text)
            }) {
                bail!(
                    InvalidInput,
                    "field '{name}' must be unique, but '{text}' is used by {} at {}",
                    other.short_id(),
                    other.location()
                );
            }
        }
        plan.push((name, Some(value), fd.show));
    }

    let path = it.path.clone();
    let mut changed = Vec::new();
    for (name, value, show) in plan {
        let old = it
            .raw_fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.trim().to_string());
        let done = crate::edit::set_field(
            &ws.project().model,
            &path,
            &it.id,
            &name,
            value.as_deref(),
            show,
        )?;
        if done {
            changed.push(FieldChange {
                name,
                old,
                new: value,
            });
        }
    }
    if !changed.is_empty() {
        ws.refresh()?;
    }
    let i = ws.resolve(&it.id)?;
    Ok(SetResult {
        item: ws.summary(i),
        changed,
    })
}
