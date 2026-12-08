//! `tyr init`: write a starter `tyr-model.yaml`, so that a project exists to work in.
//!
//! It runs without a project, unlike the other operations, so that an assistant connected
//! to an empty directory can start one.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{MODEL_NAMES, Model, starter_model};
use crate::{Context, Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct InitArgs {
    /// Overwrite an existing model file.
    #[serde(default)]
    pub force: bool,
    /// The project id (`my-org/regulations`); default: from the directory's name.
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct InitResult {
    /// The model file written.
    pub path: String,
    /// The version control found (`git`), written as `vcs:` in the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vcs: Option<String>,
    /// The project this directory was part of until now; it is a project of its own now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_from: Option<String>,
}

/// Write the starter model into `dir`.
pub fn run(dir: &Path, args: &InitArgs) -> Result<InitResult> {
    let existing: Vec<PathBuf> = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .filter(|p| p.exists())
        .collect();
    if !existing.is_empty() && !args.force {
        bail!(
            Conflict,
            "{} already exists (overwrite it with force)",
            existing[0].display()
        );
    }
    // The project this directory belongs to by its place, not one an index names.
    let parent = dir.parent().and_then(|p| Model::find_file(p).ok());
    let path = existing
        .into_iter()
        .next()
        .unwrap_or_else(|| dir.join(MODEL_NAMES[0]));
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    if let Some(id) = &args.id
        && !crate::model::is_project_id(id)
    {
        bail!(
            InvalidInput,
            "'{id}' is not a project id: lower-case words joined by '-', '_' or '/'"
        );
    }
    let text = starter_model(dir, args.id.as_deref());
    std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(InitResult {
        path: path.display().to_string(),
        vcs: text.contains("\nvcs: git\n").then(|| "git".to_string()),
        split_from: parent.map(|p| p.display().to_string()),
    })
}
