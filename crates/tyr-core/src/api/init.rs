//! `tyr init`: write a starter `tyr-model.yaml`, so that a project exists to work in; with
//! `index`, a `tyr-index.yaml` that opens a project below (ADR 0029).
//!
//! It runs without a project, unlike the other operations, so that an assistant connected
//! to an empty directory can start one.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::lock::WriteLock;
use crate::model::index::{self, INDEX_NAME};
use crate::model::{MODEL_NAMES, Model, starter_model};
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InitArgs {
    /// Overwrite an existing model file (with `index`: an existing tyr-index.yaml). For a person
    /// on the command line alone ([`super::ops::Operation::not_from_here`]), so no tool lists it.
    #[serde(default)]
    #[schemars(skip)]
    pub force: bool,
    /// The project id (`my-org/regulations`); default: from the directory's name.
    #[serde(default)]
    pub id: Option<String>,
    /// Write tyr-index.yaml here instead, opening the project in this directory below
    /// (`software/reqs`; a starter model there if none).
    #[serde(default)]
    pub index: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct InitResult {
    /// The model file written; absent when `index` names a project that has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The tyr-index.yaml written (`index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<String>,
    /// The directory the index opens, relative to it (`software/reqs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
    /// The version control found (`git`), written as `vcs:` in the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vcs: Option<String>,
    /// The project this directory was part of until now; it is a project of its own now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_from: Option<String>,
}

/// Write the starter model into `dir`; with `index`, the index (and the model below
/// when there is none). The caller holds the write lock of [`lock_root`] of `dir`.
pub fn run(dir: &Path, args: &InitArgs) -> Result<InitResult> {
    run_locking(dir, args, &WriteLock::acquire)
}

/// What `init` in `dir` locks: the nearest directory at or above `dir` that holds a model,
/// else `dir` itself; never the project that an index opens from there, which may lie
/// below `dir`.
pub fn lock_root(dir: &Path) -> PathBuf {
    let holds_model = |d: &&Path| (MODEL_NAMES.iter()).any(|n| crate::store::is_file(&d.join(n)));
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    (dir.ancestors().find(holds_model))
        .unwrap_or(&dir)
        .to_path_buf()
}

/// [`run`], taking the write lock of the project below that `index` names with `lock`: a
/// front end's own wait and message.
pub fn run_locking(
    dir: &Path,
    args: &InitArgs,
    lock: &dyn Fn(&Path) -> Result<WriteLock>,
) -> Result<InitResult> {
    match &args.index {
        Some(entry) => with_index(dir, entry, args, lock),
        None => start(dir, args),
    }
}

/// What `init` says over a file that is there: not how to replace it, since an assistant
/// that meets this did not mean to. The command line adds that itself.
pub const NOT_WRITTEN: &str = ", so nothing was written";

/// `init` without `index`: the starter model in `dir`.
fn start(dir: &Path, args: &InitArgs) -> Result<InitResult> {
    let beside = dir.join(INDEX_NAME);
    if crate::store::is_file(&beside) {
        let opens = match index::read(&beside) {
            Ok(p) => format!(
                "opens the project in {}",
                p.strip_prefix(dir).unwrap_or(&p).display()
            ),
            Err(_) => "is meant to open a project below".to_string(),
        };
        bail!(
            Conflict,
            "{} holds {INDEX_NAME}, which {opens}; a directory holds a project or names one \
             below it, not both: start a project in another directory with `tyr -C PATH init`",
            dir.display()
        );
    }
    let existing: Vec<PathBuf> = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .filter(|p| crate::store::exists(p))
        .collect();
    if !existing.is_empty() && !args.force {
        bail!(
            Conflict,
            "{} already exists{NOT_WRITTEN}: change it with `tyr model --replace OLD --with NEW`",
            existing[0].display()
        );
    }
    // The project this directory belongs to by its place, not one an index names.
    let parent = dir.parent().and_then(|p| Model::find_file(p).ok());
    let path = existing
        .into_iter()
        .next()
        .unwrap_or_else(|| dir.join(MODEL_NAMES[0]));
    crate::edit::writable_in(dir, &path)?;
    crate::store::create_dir(dir)?;
    if let Some(id) = &args.id
        && !crate::model::is_project_id(id)
    {
        bail!(
            InvalidInput,
            "'{id}' is not a project id: lower-case words joined by '-', '_' or '/'"
        );
    }
    let text = starter_model(dir, args.id.as_deref());
    crate::store::replace_atomic(&path, text.as_bytes())?;
    Ok(InitResult {
        path: Some(path.display().to_string()),
        index: None,
        opens: None,
        vcs: text.contains("\nvcs: git\n").then(|| "git".to_string()),
        split_from: parent.map(|p| p.display().to_string()),
    })
}

/// `init` with `index`: write `dir`'s tyr-index.yaml naming `entry`, after a starter model
/// there when it has none.
fn with_index(
    dir: &Path,
    entry: &str,
    args: &InitArgs,
    lock: &dyn Fn(&Path) -> Result<WriteLock>,
) -> Result<InitResult> {
    if let Some(m) = index::model_in(dir)? {
        bail!(
            Conflict,
            "{} already holds {}; a directory holds a project or names one below it, not \
             both: write the index in the directory above, or move the project down",
            dir.display(),
            m.file_name().unwrap_or_default().to_string_lossy()
        );
    }
    // An index inside a project would hide that project from the directories under it.
    if let Ok(m) = Model::find_file(dir) {
        bail!(
            Conflict,
            "{} is inside the project at {}: an index here would open another project from \
             its directories; write the index at the top of the repository, above the project",
            dir.display(),
            m.parent().unwrap_or(dir).display()
        );
    }
    let bad = |e: crate::Error| crate::err!(InvalidInput, "{}", e.message);
    let parts = index::parts(entry).map_err(bad)?;
    let target = index::target(dir, entry).map_err(bad)?;
    let file = dir.join(INDEX_NAME);
    if crate::store::exists(&file) && !args.force {
        bail!(
            Conflict,
            "{} already exists{NOT_WRITTEN}: edit it to open another project from here",
            file.display()
        );
    }
    crate::edit::writable_in(dir, &file)?;
    // The project below has a lock of its own, taken while the caller holds this
    // directory's: always the outer one first, so that two writers never wait for each
    // other. A link back to this directory names the lock already held.
    let below = lock_root(&target);
    let real = |p: &Path| crate::store::canonical(p).ok();
    let _lock = match real(&below).is_some_and(|b| Some(b) == real(dir)) {
        true => None,
        false => Some(lock(&below)?),
    };
    let mut out = match index::model_in(&target)? {
        Some(_) => InitResult {
            path: None,
            index: None,
            opens: None,
            vcs: None,
            split_from: None,
        },
        None => start(
            &target,
            &InitArgs {
                force: false,
                id: args.id.clone(),
                index: None,
            },
        )?,
    };
    let rel = parts.join("/");
    out.opens = Some(rel.clone());
    let plain = !rel.contains([':', '#', '\'', '"', '{', '}', '[', ']', ',', '&', '*', '!'])
        && !rel.contains(['|', '>', '%', '@', '`'])
        && rel.trim() == rel;
    let quoted = if plain {
        rel
    } else {
        serde_json::to_string(&rel).unwrap_or_default()
    };
    let text = format!(
        "# tyr opens the project below when started here or in a directory under here\n\
         # (`tyr -C DIR` opens another; see `tyr init --help`).\n\
         projects:\n  - {quoted}\n"
    );
    crate::store::replace_atomic(&file, text.as_bytes())?;
    out.index = Some(file.display().to_string());
    Ok(out)
}
