//! `tyr check`: validate every item against the model.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::Session;
use crate::scan::{Diagnostic, Severity};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct CheckArgs {
    /// Give a new UUIDv4 to every item that has no id, and rewrite Markdown tags in the style
    /// the model asks for (`files: tags`), then check.
    #[serde(default)]
    pub fix: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fixed {
    pub file: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// Items whose tags were rewritten to the model's tag style.
    #[serde(skip_serializing_if = "is_zero")]
    pub restyled: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub ok: bool,
    pub files_scanned: usize,
    pub items: usize,
    pub links: usize,
    pub errors: usize,
    pub warnings: usize,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixed: Vec<Fixed>,
}

pub fn run(session: &mut Session, args: &CheckArgs) -> Result<CheckResult> {
    let mut fixed = Vec::new();
    if args.fix {
        let mut files: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
        for i in crate::check::items_without_id(&session.project) {
            let it = session.item(i);
            files.insert(it.file.clone(), it.path.clone());
        }
        for (rel, path) in files {
            let ids = crate::edit::assign_ids(&session.project.model, &path)?;
            if !ids.is_empty() {
                fixed.push(Fixed {
                    file: rel,
                    ids,
                    restyled: 0,
                });
            }
        }
        let restyle: BTreeMap<String, std::path::PathBuf> = session
            .project
            .diagnostics
            .iter()
            .filter(|d| d.code == "tag-style")
            .map(|d| (d.file.clone(), session.project.model.root.join(&d.file)))
            .collect();
        for (rel, path) in restyle {
            let n = crate::edit::convert_tags(&session.project.model, &path)?;
            if n == 0 {
                continue;
            }
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.restyled = n,
                None => fixed.push(Fixed {
                    file: rel,
                    ids: Vec::new(),
                    restyled: n,
                }),
            }
        }
        if !fixed.is_empty() {
            session.reload()?;
        }
    }
    let diagnostics = crate::check::check(&session.project, &session.graph);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    Ok(CheckResult {
        ok: errors == 0,
        files_scanned: session.project.files_scanned,
        items: session.project.items.len(),
        links: session.project.items.iter().map(|i| i.links.len()).sum(),
        errors,
        warnings: diagnostics.len() - errors,
        diagnostics,
        fixed,
    })
}
