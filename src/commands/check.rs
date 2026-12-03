//! `tyr check`: validate every item against the model.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::{Session, Styles};
use crate::scan::{Diagnostic, Severity};

#[derive(Debug, Clone, Default, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CheckArgs {
    /// Give a new UUIDv4 to every item that has no id, then check.
    #[serde(default)]
    pub fix: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fixed {
    pub file: String,
    pub ids: Vec<String>,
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
                fixed.push(Fixed { file: rel, ids });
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

impl CheckResult {
    pub fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for f in &self.fixed {
            out.push_str(&format!(
                "{}: assigned {} new id{}\n",
                f.file,
                f.ids.len(),
                if f.ids.len() == 1 { "" } else { "s" }
            ));
        }
        for d in &self.diagnostics {
            let sev = match d.severity {
                Severity::Error => s.err(&format!("error[{}]", d.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", d.code)),
            };
            out.push_str(&format!(
                "{}:{}:{}: {sev}: {}\n",
                d.file, d.line, d.col, d.message
            ));
        }
        let status = if self.errors == 0 {
            s.ok("ok")
        } else {
            s.err("failed")
        };
        out.push_str(&format!(
            "{status}: {} item{}, {} link{} in {} file{}; {} error{}, {} warning{}\n",
            self.items,
            plural(self.items),
            self.links,
            plural(self.links),
            self.files_scanned,
            plural(self.files_scanned),
            self.errors,
            plural(self.errors),
            self.warnings,
            plural(self.warnings),
        ));
        out
    }
}

pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
