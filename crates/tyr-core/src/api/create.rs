//! `tyr create`: add a new item, rendered from its type's template.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::{Result, bail, err};
use serde::{Deserialize, Serialize};

use super::link::choose_link_type;
use super::{Workspace, split_field};
use crate::edit::{self, NewItem, Placement};
use crate::graph::value_text;
use crate::model::{FieldKind, FileType};
use crate::scan::Project;
use crate::template::{self, TemplateContext};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct CreateArgs {
    /// Item type, as defined in the model.
    #[serde(rename = "type")]
    pub item_type: String,
    /// File to append the item to (created if missing). Relative to the current directory
    /// (for MCP: the project root). Not needed with `after`.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// Title: the first line of the item's text.
    #[serde(default)]
    pub title: Option<String>,
    /// Field values as `name=value`.
    #[serde(default)]
    pub field: Vec<String>,
    /// Insert after this item (id, id prefix or unique field value), in its file.
    #[serde(default)]
    pub after: Option<String>,
    /// Links from the new item as `linktype=item` or just `item` when only one link type is
    /// allowed.
    #[serde(default)]
    pub link: Vec<String>,
    /// The item's text below the title, instead of the template's placeholder text.
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CreateResult {
    pub id: String,
    /// Project-relative file, or `None` when the item was only rendered (no file given).
    pub file: Option<String>,
    pub line: Option<usize>,
    /// The item text, when it was rendered without writing a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Field values tyr chose: next free keys (`key=SW-ARCH-#`, or a missing required key).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub assigned: BTreeMap<String, String>,
}

pub fn run(ws: &Workspace, args: &CreateArgs) -> Result<CreateResult> {
    let model = &ws.project().model;
    let def = model.item_type(&args.item_type).ok_or_else(|| {
        err!(
            InvalidInput,
            "unknown item type '{}' (the model defines: {})",
            args.item_type,
            model
                .items
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;

    // Where it goes
    if args.after.is_some() || args.file.is_some() {
        ws.require_write("create items")?;
    }
    let placement = match (&args.after, &args.file) {
        (Some(r), file) => {
            let a = ws.resolve_own(r, "insert after")?;
            let anchor = ws.item(a);
            if let Some(f) = file {
                let p = edit::project_path(model, ws.cwd(), &ws.locate(f))?;
                if p != anchor.path {
                    bail!(
                        InvalidInput,
                        "--after item {} is in {}, not in {}",
                        anchor.short_id(),
                        anchor.file,
                        f.display()
                    );
                }
            }
            Some(Placement::After {
                path: anchor.path.clone(),
                id: anchor.id.clone(),
            })
        }
        (None, Some(f)) => Some(Placement::Append(edit::project_path(
            model,
            ws.cwd(),
            &ws.locate(f),
        )?)),
        (None, None) => None,
    };
    let (path, ft): (Option<PathBuf>, &FileType) = match &placement {
        Some(Placement::Append(p)) | Some(Placement::After { path: p, .. }) => {
            let ft = model.file_type_for(p).ok_or_else(|| {
                err!(
                    NotAllowed,
                    "{} has an extension the model does not know (known: {})",
                    p.display(),
                    model
                        .files
                        .iter()
                        .flat_map(|f| f.extensions.iter().cloned())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            })?;
            (Some(p.clone()), ft)
        }
        None => {
            // Rendering only: use the first file type the item may live in, else markdown.
            let name = def.files.first().map(String::as_str).unwrap_or("markdown");
            (None, model.file_type(name).unwrap_or(&model.files[0]))
        }
    };
    let rel = path.as_ref().map(|p| model.rel_path(p)).unwrap_or_default();
    if path.is_some() {
        if !def.allows_file_type(&ft.name) {
            bail!(
                NotAllowed,
                "{} items may not be in {} files (allowed: {})",
                def.name,
                ft.name,
                def.files.join(", ")
            );
        }
        if !def.allows_path(&rel) {
            bail!(
                NotAllowed,
                "{} items may not be in {rel} (allowed: {})",
                def.name,
                def.paths.join(", ")
            );
        }
    }

    // Fields
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    let mut assigned: BTreeMap<String, String> = BTreeMap::new();
    for f in &args.field {
        let (k, mut v) = split_field(f)?;
        // `PREFIX#`: the next free number after PREFIX.
        if let Some(prefix) = v.trim().strip_suffix('#') {
            v = next_free(ws.project(), &k, prefix);
            assigned.insert(k.clone(), v.clone());
        }
        let fd = def.field(&k).ok_or_else(|| {
            err!(
                InvalidInput,
                "unknown field '{k}' for {} (known: {})",
                def.name,
                def.fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
        let typed = fd
            .kind
            .parse(&v)
            .map_err(|e| err!(InvalidInput, "field '{k}': {e}"))?;
        if fd.unique {
            let text = value_text(&typed);
            if let Some(other) = ws
                .project()
                .items
                .iter()
                .find(|it| it.fields.get(&k).map(value_text).as_deref() == Some(text.as_str()))
            {
                bail!(
                    Conflict,
                    "field '{k}' must be unique, but '{text}' is already used by {} at {}",
                    other.short_id(),
                    other.location()
                );
            }
        }
        if fields.insert(k.clone(), v.trim().to_string()).is_some() {
            bail!(InvalidInput, "field '{k}' is given twice");
        }
    }
    // A required unique key whose pattern is a fixed prefix and a number gets the next one.
    for fd in &def.fields {
        if fd.required
            && fd.unique
            && !fields.contains_key(&fd.name)
            && let Some(prefix) = fixed_prefix(&fd.kind)
        {
            let v = next_free(ws.project(), &fd.name, &prefix);
            assigned.insert(fd.name.clone(), v.clone());
            fields.insert(fd.name.clone(), v);
        }
    }
    let missing: Vec<String> = def
        .fields
        .iter()
        .filter(|f| f.required && !fields.contains_key(&f.name))
        .map(|f| format!("{} ({})", f.name, f.kind.describe()))
        .collect();
    if !missing.is_empty() {
        bail!(
            InvalidInput,
            "missing required field(s): {}; give them with --field name=value",
            missing.join(", ")
        );
    }

    // Links
    let mut links = Vec::new();
    for l in &args.link {
        let (lt, r) = match split_field(l) {
            Ok((t, r)) if model.has_link(&t) => (Some(t), r),
            _ => (None, l.clone()),
        };
        let target = super::link::resolve_target(ws, &r)?;
        let lt = choose_link_type(model, &def.name, &target.type_name, lt.as_deref())?;
        let reviewed = model
            .reviewed_type(&lt)
            .then(|| crate::review::fingerprint_in(&ws.snapshot().world(), target.item));
        links.push(edit::NewLink {
            link_type: lt,
            target: target.id,
            project: target.project,
            reviewed,
        });
    }

    let id = edit::new_id();
    let title = args
        .title
        .clone()
        .unwrap_or_else(|| "TODO: title".to_string());
    let body = template::render(
        def,
        ft.is_markdown(),
        &TemplateContext {
            id: &id,
            item_type: &def.name,
            title: &title,
            fields: &fields,
            file: &rel,
            text: args.text.as_deref().filter(|t| !t.trim().is_empty()),
        },
    )?;
    let (node_fields, attr_fields): (Vec<_>, Vec<_>) = fields
        .into_iter()
        .partition(|(k, _)| def.field(k).is_some_and(|f| f.show));
    let item = NewItem {
        id: id.clone(),
        item_type: &def.name,
        body,
        attr_fields,
        node_fields,
        links,
    };

    match placement {
        None => {
            let text = edit::render_item(ft, &item);
            Ok(CreateResult {
                id,
                file: None,
                line: None,
                text: Some(text),
                assigned,
            })
        }
        Some(pl) => {
            let (p, line) = edit::insert_item(model, &pl, &item)?;
            Ok(CreateResult {
                id,
                file: Some(model.rel_path(&p)),
                line: Some(line),
                text: None,
                assigned,
            })
        }
    }
}

/// The next free value of `field` after `prefix`: the highest number that follows `prefix`
/// in any item's value, plus one, padded like that value (`REQ-007` → `REQ-008`). Items of
/// every type and state count, so a number is never handed out twice.
pub fn next_free(project: &Project, field: &str, prefix: &str) -> String {
    let mut best: Option<(u64, usize)> = None;
    for it in &project.items {
        let Some(v) = it.fields.get(field).map(value_text) else {
            continue;
        };
        let Some(rest) = v.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(n) = rest.parse::<u64>()
            && best.is_none_or(|(b, _)| n > b)
        {
            best = Some((n, rest.len()));
        }
    }
    let (n, width) = best.map_or((1, 1), |(n, w)| (n + 1, w));
    format!("{prefix}{n:0width$}")
}

/// The literal prefix of a pattern field of the form `PREFIX\d+` (e.g. `STK-\d+`), whose
/// next value tyr can choose by itself.
pub fn fixed_prefix(kind: &FieldKind) -> Option<String> {
    let FieldKind::Pattern(re) = kind else {
        return None;
    };
    let src = re.as_str().strip_prefix("^(?:")?.strip_suffix(")$")?;
    let prefix = src
        .strip_suffix("\\d+")
        .or_else(|| src.strip_suffix("[0-9]+"))?;
    let mut out = String::new();
    let mut chars = prefix.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().filter(|c| !c.is_alphanumeric())?),
            c if c.is_alphanumeric()
                || c == '-'
                || c == '_'
                || c == ' '
                || c == '/'
                || c == ':' =>
            {
                out.push(c)
            }
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The key to suggest for a new item's unique field: the next free value after the prefix
/// of `like`'s value (a sibling), else after the most common prefix among items of the type.
pub fn suggest_key(
    project: &Project,
    item_type: &str,
    field: &str,
    like: Option<usize>,
) -> Option<String> {
    let prefix_of = |v: &str| {
        let p = v.trim_end_matches(|c: char| c.is_ascii_digit());
        (p.len() < v.len()).then(|| p.to_string())
    };
    if let Some(i) = like
        && let Some(p) = project.items[i]
            .fields
            .get(field)
            .map(value_text)
            .and_then(|v| prefix_of(&v))
    {
        return Some(next_free(project, field, &p));
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for it in project.items.iter().filter(|it| it.item_type == item_type) {
        if let Some(p) = it
            .fields
            .get(field)
            .map(value_text)
            .and_then(|v| prefix_of(&v))
        {
            *counts.entry(p).or_default() += 1;
        }
    }
    let best = counts
        .into_iter()
        .max_by_key(|(p, n)| (*n, std::cmp::Reverse(p.clone())))?;
    Some(next_free(project, field, &best.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="78c09ac4-abf0-4c89-8fa2-bf81c7dc3519" type="unittest">
    /// Only a pattern that is a fixed prefix and a number gives a prefix tyr can number
    /// by itself; escaped punctuation counts as literal.
    /// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"/>
    /// </tyr-item>
    #[test]
    fn fixed_prefixes() {
        let p = |src: &str| {
            let re = regex::Regex::new(&format!("^(?:{src})$")).unwrap();
            fixed_prefix(&FieldKind::Pattern(re))
        };
        assert_eq!(p(r"STK-\d+").as_deref(), Some("STK-"));
        assert_eq!(p(r"REQ\.[0-9]+").as_deref(), Some("REQ."));
        assert_eq!(p(r"SW-[A-Z]+-\d+"), None);
        assert_eq!(p(r"STK-\d"), None);
        assert_eq!(p(r"\d+"), None);
        assert_eq!(fixed_prefix(&FieldKind::String), None);
    }
}
