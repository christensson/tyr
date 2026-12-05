//! `tyr check`: validate every item against the model.

use std::collections::BTreeMap;

use crate::Result;
use serde::{Deserialize, Serialize};

use super::Workspace;
use super::scope::Scope;
use crate::diagnostic::{Diagnostic, Severity};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct CheckArgs {
    /// Give a new UUIDv4 to every item that has no id, and rewrite Markdown tags in the style
    /// the model asks for (`files: tags`), then check. Not part of the `check` operation's
    /// arguments, which only reads: the `assign_ids` operation sets it.
    #[serde(skip)]
    #[schemars(skip)]
    pub fix: bool,
    /// Also apply the wording rules: every item has a title, and items whose type lists
    /// `required_words` in the model contain one of those words.
    #[serde(default)]
    pub strict: bool,
    /// Only report diagnostics in these files or directories (or matching these globs),
    /// relative to the current directory (for MCP: the project root); `assign_ids` only
    /// changes files there. Model errors are always reported.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Report an external project that is not available as an error, not a warning: for
    /// CI and releases, where every link must have been checked.
    #[serde(default)]
    pub require_externals: bool,
    /// Give the diagnostics as counts per code and severity, each with its first three, in
    /// place of the full list: for a long list such as a coverage rule set to `warn`.
    #[serde(default)]
    pub summary: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Fixed {
    pub file: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// Items whose tags were rewritten to the model's tag style.
    #[serde(skip_serializing_if = "is_zero")]
    pub restyled: usize,
    /// Opening tags wrapped to the file type's `line_width`.
    #[serde(skip_serializing_if = "is_zero")]
    pub rewrapped: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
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
    /// The paths that limited the check, project-relative, when any did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Vec<String>>,
    /// With `summary`: the diagnostics by code and severity, most first; `diagnostics` is
    /// then empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Vec<CodeCount>>,
}

/// How many diagnostics of one code and severity, with the first few.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CodeCount {
    pub code: crate::diagnostic::Code,
    pub severity: Severity,
    pub count: usize,
    pub examples: Vec<Diagnostic>,
}

/// Diagnostics as counts per code and severity, most first, keeping the first three of each.
fn summarise(diagnostics: Vec<Diagnostic>) -> Vec<CodeCount> {
    let mut out: Vec<CodeCount> = Vec::new();
    for d in diagnostics {
        match out
            .iter_mut()
            .find(|c| c.code == d.code && c.severity == d.severity)
        {
            Some(c) => {
                c.count += 1;
                if c.examples.len() < 3 {
                    c.examples.push(d);
                }
            }
            None => out.push(CodeCount {
                code: d.code,
                severity: d.severity,
                count: 1,
                examples: vec![d],
            }),
        }
    }
    out.sort_by_key(|c| (c.severity != Severity::Error, std::cmp::Reverse(c.count)));
    out
}

/// Name the item each diagnostic is in, so that a reader need not open the file to see it.
fn name_items(ws: &Workspace, diagnostics: &mut [crate::diagnostic::Diagnostic]) {
    let items = &ws.project().items;
    for d in diagnostics.iter_mut().filter(|d| d.item.is_none()) {
        // The innermost item holding the line.
        let found = items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.file == d.file && it.line <= d.line && d.line <= it.end_line)
            .max_by_key(|(_, it)| it.line);
        if let Some((i, it)) = found
            && !it.id.is_empty()
        {
            let s = ws.summary(i);
            d.item = Some(s.key.unwrap_or(s.short_id));
        }
    }
}

pub fn run(ws: &mut Workspace, args: &CheckArgs) -> Result<CheckResult> {
    let scope = Scope::resolve(ws, &args.paths)?;
    let mut fixed = Vec::new();
    if args.fix {
        ws.require_write("assign ids")?;
        let mut files: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
        for i in crate::check::items_without_id(ws.project()) {
            let it = ws.item(i);
            if scope.contains(&it.file) {
                files.insert(it.file.clone(), it.path.clone());
            }
        }
        for (rel, path) in files {
            let ids = crate::edit::assign_ids(&ws.project().model, &path)?;
            if !ids.is_empty() {
                fixed.push(Fixed {
                    file: rel,
                    ids,
                    restyled: 0,
                    rewrapped: 0,
                });
            }
        }
        let restyle: BTreeMap<String, std::path::PathBuf> = ws
            .project()
            .items
            .iter()
            .filter(|it| {
                scope.contains(&it.file)
                    && crate::check::wrong_tag_style(ws.project(), it).is_some()
            })
            .map(|it| (it.file.clone(), it.path.clone()))
            .collect();
        for (rel, path) in restyle {
            let n = crate::edit::convert_tags(&ws.project().model, &path)?;
            if n == 0 {
                continue;
            }
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.restyled = n,
                None => fixed.push(Fixed {
                    file: rel,
                    ids: Vec::new(),
                    restyled: n,
                    rewrapped: 0,
                }),
            }
        }
        if !fixed.is_empty() {
            ws.refresh()?;
        }
        // Long opening tags, after restyling, which may have moved them into tag blocks.
        let long: std::collections::BTreeSet<String> = ws
            .project()
            .diagnostics
            .iter()
            .filter(|d| d.code == crate::diagnostic::Code::LongTag && scope.contains(&d.file))
            .map(|d| d.file.clone())
            .collect();
        let mut rewrapped_any = false;
        for rel in long {
            let path = ws.project().model.root.join(&rel);
            let n = crate::edit::wrap_long_tags(&ws.project().model, &path)?;
            if n == 0 {
                continue;
            }
            rewrapped_any = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.rewrapped = n,
                None => fixed.push(Fixed {
                    file: rel,
                    ids: Vec::new(),
                    restyled: 0,
                    rewrapped: n,
                }),
            }
        }
        if rewrapped_any {
            ws.refresh()?;
        }
    }
    let mut diagnostics = crate::check::check(&ws.snapshot().world());
    if args.require_externals {
        for d in &mut diagnostics {
            if d.code == crate::diagnostic::Code::ExternalUnavailable {
                d.severity = Severity::Error;
            }
        }
    }
    if args.strict {
        diagnostics.extend(crate::check::strict(ws.project()));
        crate::diagnostic::sort_diagnostics(&mut diagnostics);
    }
    // Problems of the model itself are reported whatever the scope.
    let model = &ws.project().model;
    let model_file = model.rel_path(&model.model_path);
    diagnostics.retain(|d| scope.contains(&d.file) || d.file == model_file);
    name_items(ws, &mut diagnostics);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics.len() - errors;
    let (diagnostics, summary) = if args.summary {
        (Vec::new(), Some(summarise(diagnostics)))
    } else {
        (diagnostics, None)
    };
    Ok(CheckResult {
        ok: errors == 0,
        files_scanned: ws.project().files_scanned,
        items: ws
            .project()
            .items
            .iter()
            .filter(|i| scope.contains(&i.file))
            .count(),
        links: ws
            .project()
            .items
            .iter()
            .filter(|i| scope.contains(&i.file))
            .map(|i| i.links.len())
            .sum(),
        errors,
        warnings,
        diagnostics,
        summary,
        fixed,
        scope: (!scope.is_all()).then(|| scope.labels().to_vec()),
    })
}
