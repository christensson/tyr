//! `tyr model --replace|--content`: change `tyr-model.yaml` through tyr, so that an
//! assistant need not edit it by hand.
//!
//! The file is changed as text, so its comments and layout stay. It is written only when the
//! result is a valid model; otherwise every problem is reported and nothing is written. Like
//! `init`, it runs without a loaded project, so that a broken model can be repaired.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::Model;
use crate::{Context, Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct EditModelArgs {
    /// Text of tyr-model.yaml to replace; it must occur once. With `with`.
    #[serde(default)]
    pub replace: Option<String>,
    /// The text to put in place of `replace` (empty: remove it).
    #[serde(default)]
    pub with: Option<String>,
    /// The whole new tyr-model.yaml, instead of `replace` and `with`.
    #[serde(default)]
    pub content: Option<String>,
    /// Only validate the result (or, without a change, the current file); write nothing.
    #[serde(default)]
    pub check: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct EditModelResult {
    /// The model file, relative to the project root.
    pub path: String,
    /// The change makes the text different from the file's.
    pub changed: bool,
    /// The file was written: it changed, and `check` was not given.
    pub written: bool,
    /// Item types and link rules of the valid result.
    pub item_types: usize,
    pub link_rules: usize,
    /// What to do next, as a command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// `tyr-model.yaml` as written, with its comments.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RawModel {
    /// The model file, relative to the project root.
    pub path: String,
    pub text: String,
}

/// The model file as text, read even when it is not a valid model.
pub fn raw(dir: &Path) -> Result<RawModel> {
    let path = Model::find(dir)?;
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let path = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(RawModel { path, text })
}

pub fn run(dir: &Path, args: &EditModelArgs) -> Result<EditModelResult> {
    let path = Model::find(dir)?;
    let old = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let new = match (&args.replace, &args.with, &args.content) {
        (Some(_), _, Some(_)) => bail!(
            InvalidInput,
            "give `replace` and `with` (`tyr model --replace OLD --with NEW`), or `content` (`tyr model --content TEXT`), not both"
        ),
        (Some(r), Some(w), None) => {
            if r.is_empty() {
                bail!(InvalidInput, "`replace` is empty");
            }
            match old.matches(r.as_str()).count() {
                1 => old.replacen(r.as_str(), w, 1),
                0 => bail!(
                    NotFound,
                    "the model does not contain the text to replace; `tyr model --raw` shows it as written"
                ),
                n => bail!(
                    InvalidInput,
                    "the text to replace occurs {n} times in the model; give more of it"
                ),
            }
        }
        (Some(_), None, None) => bail!(
            InvalidInput,
            "`replace` needs `with` (`tyr model --replace OLD --with NEW`; empty `with` removes it)"
        ),
        (None, Some(_), _) => bail!(
            InvalidInput,
            "`with` needs `replace` (`tyr model --replace OLD --with NEW`)"
        ),
        (None, None, Some(c)) => c.clone(),
        (None, None, None) if args.check => old.clone(),
        (None, None, None) => bail!(
            InvalidInput,
            "give `replace` and `with` (`tyr model --replace OLD --with NEW`), `content` (`tyr model --content TEXT`), or `check` to validate the current model (`tyr model --check`)"
        ),
    };
    let root = path.parent().unwrap_or(dir);
    let model = Model::from_str(&new, root, &path)?;
    let changed = new != old;
    let written = !args.check && changed;
    if written {
        std::fs::write(&path, &new).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(EditModelResult {
        path: model.rel_path(&path),
        changed,
        written,
        hint: written.then(|| {
            "items may not fit the new model: `tyr check --summary` shows what to change".into()
        }),
        item_types: model.items.len(),
        link_rules: model.links.len(),
    })
}
