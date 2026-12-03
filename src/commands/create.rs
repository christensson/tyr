//! `tyr create`: add a new item, rendered from its type's template.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::link::choose_link_type;
use super::{Session, Styles, split_field};
use crate::edit::{self, NewItem, Placement};
use crate::graph::value_text;
use crate::model::{FileType, Syntax};
use crate::template::{self, TemplateContext};

#[derive(Debug, Clone, Default, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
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
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateResult {
    pub id: String,
    /// Project-relative file, or `None` when the item was only rendered (no file given).
    pub file: Option<String>,
    pub line: Option<usize>,
    /// The item text, when it was rendered without writing a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl CreateResult {
    pub fn text(&self, s: &Styles) -> String {
        match (&self.text, &self.file) {
            (Some(t), _) => t.clone(),
            (None, Some(f)) => format!(
                "{}  {}\n",
                s.id(&self.id),
                s.dim(&format!("{f}:{}", self.line.unwrap_or(1)))
            ),
            (None, None) => format!("{}\n", self.id),
        }
    }
}

pub fn run(session: &Session, args: &CreateArgs) -> Result<CreateResult> {
    let model = &session.project.model;
    let def = model.item_type(&args.item_type).ok_or_else(|| {
        anyhow!(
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
    let placement = match (&args.after, &args.file) {
        (Some(r), file) => {
            let a = session.resolve(r)?;
            let anchor = session.item(a);
            if let Some(f) = file {
                let p = edit::project_path(model, &session.cwd, f)?;
                if p != anchor.path {
                    bail!(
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
            &session.cwd,
            f,
        )?)),
        (None, None) => None,
    };
    let (path, ft): (Option<PathBuf>, &FileType) = match &placement {
        Some(Placement::Append(p)) | Some(Placement::After { path: p, .. }) => {
            let ft = model.file_type_for(p).ok_or_else(|| {
                anyhow!(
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
                "{} items may not be in {} files (allowed: {})",
                def.name,
                ft.name,
                def.files.join(", ")
            );
        }
        if !def.allows_path(&rel) {
            bail!(
                "{} items may not be in {rel} (allowed: {})",
                def.name,
                def.paths.join(", ")
            );
        }
    }

    // Fields
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    for f in &args.field {
        let (k, v) = split_field(f)?;
        let fd = def.field(&k).ok_or_else(|| {
            anyhow!(
                "unknown field '{k}' for {} (known: {})",
                def.name,
                def.fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
        let typed = fd.kind.parse(&v).map_err(|e| anyhow!("field '{k}': {e}"))?;
        if fd.unique {
            let text = value_text(&typed);
            if let Some(other) = session
                .project
                .items
                .iter()
                .find(|it| it.fields.get(&k).map(value_text).as_deref() == Some(text.as_str()))
            {
                bail!(
                    "field '{k}' must be unique, but '{text}' is already used by {} at {}",
                    other.short_id(),
                    other.location()
                );
            }
        }
        if fields.insert(k.clone(), v.trim().to_string()).is_some() {
            bail!("field '{k}' is given twice");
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
        let t = session.resolve(&r)?;
        let target = session.item(t);
        let lt = choose_link_type(model, &def.name, &target.item_type, lt.as_deref())?;
        links.push((lt, target.id.clone()));
    }

    let id = edit::new_id();
    let title = args
        .title
        .clone()
        .unwrap_or_else(|| "TODO: title".to_string());
    let body = template::render(
        def,
        ft.syntax,
        &TemplateContext {
            id: &id,
            item_type: &def.name,
            title: &title,
            fields: &fields,
            file: &rel,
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
            let lines = edit::item_lines(ft.syntax, ft.tags, &item);
            let prefix = match ft.syntax {
                Syntax::Markdown => String::new(),
                s => format!("{} ", s.line_comment().unwrap_or("")),
            };
            let text: String = lines
                .iter()
                .map(|l| {
                    if l.is_empty() {
                        format!("{}\n", prefix.trim_end())
                    } else {
                        format!("{prefix}{l}\n")
                    }
                })
                .collect();
            Ok(CreateResult {
                id,
                file: None,
                line: None,
                text: Some(text),
            })
        }
        Some(pl) => {
            let (p, line) = edit::insert_item(model, &pl, &item)?;
            Ok(CreateResult {
                id,
                file: Some(model.rel_path(&p)),
                line: Some(line),
                text: None,
            })
        }
    }
}
