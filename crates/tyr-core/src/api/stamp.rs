//! The stamp (`--stamp` on `check`, `coverage`, `info` and `review --list`): which tyr,
//! which model and which commit made a report, so that an archived report names its
//! source. One type made by one function ([`stamp`]), for every report that carries one.
//!
//! No date and no time: the same binary, files and commit give the same stamp, so a report
//! with it stays the same on every run (SW-SCAN-4). The version and build of tyr come from
//! the front end ([`set_tool`]): the core knows nothing of how it was built.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde::Serialize;

use super::Workspace;
use super::version::named::NamedVersion;
use crate::Result;
use crate::model::Model;
use crate::vcs::{Reads, Revision, VcsKind};

/// Which tyr, model and commit made a report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Stamp {
    /// tyr's version.
    pub tyr: String,
    /// The commit tyr was built from, for an official build; absent for a local one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    /// The model file read, relative to the project's root, and its SHA-256.
    pub model: ModelStamp,
    /// The list of known gaps read beside the model, when there is one (ADR 0065); an empty hash for one
    /// that cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_gaps: Option<FileStamp>,
    /// With version control: the last commit, and whether the files differ from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<Revision>,
    /// Why the version could not be read, when the model sets version control that cannot
    /// be run here (git missing, not a work tree).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Each external project the report rests on: those the model lists, those its definitions
    /// come through, and those whose items a run was judged by.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub externals: Vec<ExternalStamp>,
    /// The files of a run's events a report was made with (`report --events`), each with
    /// the SHA-256 of its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub event_files: Vec<FileStamp>,
}

/// A file read and the SHA-256 of its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct FileStamp {
    pub file: String,
    pub sha256: String,
}

/// A model file and the SHA-256 of its bytes as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ModelStamp {
    pub file: String,
    pub sha256: String,
}

/// An external project's model and commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ExternalStamp {
    pub id: String,
    /// Absent when the project is not available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelStamp>,
    /// With version control, as for the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<Revision>,
    /// Why the project, or its version, could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The version of it the model names (`version:`), and what the copy is against it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<NamedVersion>,
}

impl ExternalStamp {
    /// What the project read is against the version named of it.
    pub fn version_words(&self) -> Option<String> {
        let at = self.vcs.as_ref().and_then(Revision::unchanged);
        Some(self.version.as_ref()?.words(at))
    }
}

/// tyr's version and the commit it was built from, as the front end gave them.
static TOOL: OnceLock<(String, Option<String>)> = OnceLock::new();

/// Tell the core which tyr it is part of: its version and, for an official build, the
/// commit it was built from (an empty one counts as none). The first call wins; without
/// one the stamp names the core's version and no build.
pub fn set_tool(version: &str, build: Option<&str>) {
    let build = build.map(str::trim).filter(|b| is_commit(b));
    let _ = TOOL.set((version.to_string(), build.map(str::to_string)));
}

/// Whether `text` can name a commit: hex digits only, at least one.
pub fn is_commit(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit())
}

fn tool() -> (String, Option<String>) {
    TOOL.get()
        .cloned()
        .unwrap_or_else(|| (env!("CARGO_PKG_VERSION").to_string(), None))
}

/// The stamp of the workspace's project and its externals as they are now, of these those the
/// project rests on ([`crate::users::rests_on`]). Version control
/// that cannot be read (git missing, not a work tree) is named in `problem`: the report
/// is made as without the stamp.
pub fn stamp(ws: &Workspace) -> Result<Stamp> {
    stamp_with(ws, &BTreeSet::new())
}

/// [`stamp`], with the projects `also` by their ids: those whose items a run was judged by.
pub(crate) fn stamp_with(ws: &Workspace, also: &BTreeSet<String>) -> Result<Stamp> {
    let (tyr, build) = tool();
    let model = &ws.project().model;
    let (vcs, problem) = match revision(ws.home_vcs, model, &ws.project().known_files) {
        Ok(v) => (v, None),
        Err(e) => (None, Some(e.message)),
    };
    let own = model.vcs.or(ws.home_vcs);
    let world = ws.snapshot().world();
    let rests = crate::users::rests_on_in(&world);
    let externals = (1..world.ids.len())
        .filter_map(|k| {
            let id = world.ids[k].filter(|id| rests.contains(id) || also.contains(*id))?;
            let id = id.to_string();
            let Some(m) = world.members[k] else {
                return Some(ExternalStamp {
                    id,
                    model: None,
                    vcs: None,
                    problem: Some(world.problems[k].unwrap_or("not available").to_string()),
                    version: None,
                });
            };
            let model = &m.project.model;
            let named = world.versions[k].is_some();
            let files = &m.project.known_files;
            let (vcs, problem) = match external_revision(ws, own, model, files, named) {
                Ok(v) => (v, None),
                Err(e) => (None, Some(e.message)),
            };
            Some(ExternalStamp {
                id,
                model: Some(model_stamp(model)),
                vcs,
                problem,
                version: world.versions[k].cloned(),
            })
        })
        .collect();
    Ok(Stamp {
        tyr,
        build,
        model: model_stamp(model),
        known_gaps: (model.known_gaps.sha256.clone()).map(|sha256| FileStamp {
            file: crate::known_gaps::FILE.to_string(),
            sha256,
        }),
        vcs,
        problem,
        externals,
        event_files: Vec::new(),
    })
}

/// [`stamp`] when `asked` (a report's `stamp` argument), else `None`.
pub fn if_asked(ws: &Workspace, asked: bool) -> Result<Option<Stamp>> {
    asked.then(|| stamp(ws)).transpose()
}

fn model_stamp(model: &Model) -> ModelStamp {
    ModelStamp {
        file: model.rel_path(&model.model_path),
        sha256: model.sha256.clone(),
    }
}

/// The revision of the project of `model`, which found tags in `files`, seen from a project
/// that uses `own`; `None` without version control (ADR 0007).
pub(super) fn revision(
    own: Option<VcsKind>,
    model: &Model,
    files: &[String],
) -> Result<Option<Revision>> {
    if model.vcs.is_none() && own.is_none() {
        return Ok(None);
    }
    crate::vcs::open_in(own, model)?
        .map(|v| v.revision(&Reads::new(model, files)))
        .transpose()
}

/// [`revision`] of another project than the one opened. Where its version is `named`, a change
/// anywhere in its repository counts, as the version is all of its commit (ADR 0058).
pub(super) fn external_revision(
    ws: &Workspace,
    own: Option<VcsKind>,
    model: &Model,
    files: &[String],
    named: bool,
) -> Result<Option<Revision>> {
    let mut r = revision(own, model, files)?;
    if let Some(r) = r.as_mut().filter(|r| named && !r.dirty)
        && let Some(vcs) = crate::vcs::open_in(own, model)?
    {
        r.dirty = vcs.changed_outside(&ws.project().model.root)?;
    }
    Ok(r)
}

/// `, 3 files left out`, by a sparse checkout; nothing where the project has all its files.
pub fn left_out(r: &Revision) -> String {
    match r.left_out {
        0 => String::new(),
        n => format!(", {} left out", super::events::words::count_of(n, "file")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::vcs::testing::{git, has_git};
    use std::path::Path;

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            if e.path().is_dir() {
                copy(&e.path(), &to.join(e.file_name()));
            } else {
                std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
            }
        }
    }

    /// The JSON of `check`, `coverage` and `info` with `stamp`, `info`'s timing left out,
    /// from a fresh workspace.
    fn reports(root: &Path) -> Vec<String> {
        let mut ws = Workspace::open(root, Access::ReadOnly).unwrap();
        let check = crate::api::check::CheckArgs {
            stamp: true,
            ..Default::default()
        };
        let coverage = crate::api::coverage::CoverageArgs {
            stamp: true,
            ..Default::default()
        };
        let info = crate::api::info::InfoArgs {
            stamp: true,
            ..Default::default()
        };
        let mut info = serde_json::to_value(crate::api::info::run(&ws, &info).unwrap()).unwrap();
        info.as_object_mut().unwrap().remove("timing");
        vec![
            serde_json::to_string(&crate::api::check::run(&mut ws, &check).unwrap()).unwrap(),
            serde_json::to_string(&crate::api::coverage::run(&ws, &coverage).unwrap()).unwrap(),
            info.to_string(),
        ]
    }

    /// <tyr-item id="65d7af00-ca98-47aa-8706-160fb3f970c9" type="unittest">
    /// With `stamp`, a fresh workspace on the same files and commit gives byte-identical
    /// `check`, `coverage` and `info` reports (timings apart), each with the same stamp: the
    /// model's SHA-256 is that of the file's bytes, the commit is the last one, `dirty`
    /// turns true when a tracked file changes and false again once it is committed, and
    /// an external project in the same repository is named with its own model.
    /// <tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"></tyr-link>
    /// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn stamp_is_the_same_twice() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for name in ["brake", "brake-customer-reqs"] {
            copy(&examples.join(name), &t.path().join(name));
        }
        let top = t.path();
        let root = top.join("brake");
        git(top, &["init", "-q"]);
        git(top, &["add", "-A"]);
        git(top, &["commit", "-q", "-m", "First"]);
        let head = git(top, &["rev-parse", "HEAD"]).trim().to_string();

        let first = reports(&root);
        assert_eq!(first, reports(&root));
        let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
        let s = stamp(&ws).unwrap();
        let bytes = std::fs::read(root.join("tyr-model.yaml")).unwrap();
        assert_eq!(s.model.file, "tyr-model.yaml");
        assert_eq!(s.model.sha256, crate::model::sha256_hex(&bytes));
        assert_eq!(s.model.sha256.len(), 64);
        let clean = Revision {
            commit: Some(head.clone()),
            dirty: false,
            left_out: 0,
        };
        assert_eq!(s.vcs.as_ref(), Some(&clean));
        assert_eq!(s.build, None);
        assert_eq!(s.tyr, env!("CARGO_PKG_VERSION"));
        assert_eq!(s.externals.len(), 1);
        let e = &s.externals[0];
        assert_eq!(e.id, "tyr/brake-customer-reqs");
        assert_eq!(e.vcs.as_ref(), Some(&clean));
        assert!(e.problem.is_none());
        assert_ne!(e.model.as_ref().unwrap().sha256, s.model.sha256);
        for r in &first {
            let v: serde_json::Value = serde_json::from_str(r).unwrap();
            assert_eq!(v["stamp"], serde_json::to_value(&s).unwrap(), "{r}");
        }

        // A tracked file changed: the project is dirty, its external is not.
        let doc = root.join("requirements/system/brake.md");
        let text = std::fs::read_to_string(&doc).unwrap();
        std::fs::write(&doc, format!("{text}\n")).unwrap();
        let s = stamp(&Workspace::open(&root, Access::ReadOnly).unwrap()).unwrap();
        assert_eq!(s.vcs.as_ref().map(|v| v.dirty), Some(true));
        assert_eq!(s.externals[0].vcs.as_ref(), Some(&clean));
        assert_ne!(reports(&root), first);
        git(top, &["commit", "-q", "-am", "Second"]);
        let s = stamp(&Workspace::open(&root, Access::ReadOnly).unwrap()).unwrap();
        let v = s.vcs.unwrap();
        assert!(!v.dirty && v.commit.is_some() && v.commit != Some(head));
    }
}
