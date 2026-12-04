//! `tyr projects`: the opened project, the external projects it may link into and where
//! each was found; and the files that say where projects are (see [`crate::resolver`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{ExternalState, Workspace};
use crate::model::{Model, is_project_id};
use crate::resolver::{self, Locations, PROJECTS_FILE, Registry};
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ProjectsArgs {
    /// Also list the projects the location files know that this project does not use.
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The opened project.
    This,
    /// Declared under `externals` in the opened project's model.
    External,
    /// Declared only by one of the externals.
    Indirect,
    /// Known to a location file, not used by this project.
    Registered,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ProjectInfo {
    /// The project id; missing when the opened project's model has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub role: Role,
    /// Whether the project was found and read.
    pub available: bool,
    /// Its directory, when a source names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Where the directory was learnt: a file, "model path", or "given for this run".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<usize>,
    /// Why it is not available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ProjectsResult {
    pub projects: Vec<ProjectInfo>,
}

pub fn run(ws: &Workspace, args: &ProjectsArgs) -> Result<ProjectsResult> {
    let snap = ws.snapshot();
    let model = &snap.project.model;
    let mut projects = vec![ProjectInfo {
        id: model.id.clone(),
        name: model.name.clone(),
        role: Role::This,
        available: true,
        path: Some(model.root.display().to_string()),
        source: None,
        items: Some(snap.project.items.len()),
        problem: None,
    }];
    for e in &snap.externals {
        let (loaded, problem) = match &e.state {
            ExternalState::Loaded(l) => (Some(l), None),
            ExternalState::Unavailable(why) => (None, Some(why.clone())),
        };
        projects.push(ProjectInfo {
            id: Some(e.id.clone()),
            name: loaded.and_then(|l| l.project.model.name.clone()),
            role: if e.direct {
                Role::External
            } else {
                Role::Indirect
            },
            available: loaded.is_some(),
            path: e.location.as_ref().map(|l| l.path.display().to_string()),
            source: e.location.as_ref().map(|l| l.source.describe()),
            items: loaded.map(|l| l.project.items.len()),
            problem,
        });
    }
    if args.all {
        let mut files = resolver::local_files(&model.root);
        if let Some(u) = &ws.locations().user_registry
            && !files.contains(u)
        {
            files.push(u.clone());
        }
        for f in files {
            let reg = Registry::load(&f)?;
            for id in reg.projects.keys() {
                if projects
                    .iter()
                    .any(|p| p.id.as_deref() == Some(id.as_str()))
                {
                    continue;
                }
                let path = reg.get(id).unwrap_or_default();
                let found = resolver::model_at(&path, id);
                projects.push(ProjectInfo {
                    id: Some(id.clone()),
                    name: found.as_ref().ok().and_then(|m| m.name.clone()),
                    role: Role::Registered,
                    available: found.is_ok(),
                    path: Some(path.display().to_string()),
                    source: Some(f.display().to_string()),
                    items: None,
                    problem: found.err(),
                });
            }
        }
    }
    Ok(ProjectsResult { projects })
}

/// Which location file a change goes to.
fn target_file(cwd: &Path, locations: &Locations, local: bool) -> Result<PathBuf> {
    if local {
        // Beside the model of the project here, else in the directory itself.
        let dir = match Model::find(cwd) {
            Ok(m) => m.parent().map(Path::to_path_buf).unwrap_or_default(),
            Err(_) => cwd.to_path_buf(),
        };
        return Ok(dir.join(PROJECTS_FILE));
    }
    match &locations.user_registry {
        Some(u) => Ok(u.clone()),
        None => bail!(
            NotFound,
            "no user configuration directory on this system; use --local, or set TYR_CONFIG"
        ),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RegistryChange {
    pub id: String,
    /// The project's directory (for a removal: where it was).
    pub path: String,
    /// The location file that was changed.
    pub file: String,
}

/// Record where a project is. Without `dir`: the project containing `cwd`. With `id`: the
/// project at `dir` must have that id. Goes to the user's registry, or with `local` to a
/// [`PROJECTS_FILE`] in the project at `cwd`. An id already recorded elsewhere is kept
/// unless `force`.
pub fn add(
    cwd: &Path,
    locations: &Locations,
    id: Option<&str>,
    dir: Option<&Path>,
    local: bool,
    force: bool,
) -> Result<RegistryChange> {
    let model = match dir {
        Some(d) => {
            let d = resolver::lexical(&cwd.join(d));
            match id {
                Some(id) => {
                    resolver::model_at(&d, id).map_err(|why| crate::err!(InvalidInput, "{why}"))?
                }
                None => Model::discover(&d)?,
            }
        }
        None => Model::discover(cwd)?,
    };
    let Some(id) = model.id.clone() else {
        bail!(
            InvalidInput,
            "the model {} has no id; add `id: …` to it first",
            model.model_path.display()
        );
    };
    let file = target_file(cwd, locations, local)?;
    let mut reg = Registry::load(&file)?;
    let root = std::path::absolute(&model.root).unwrap_or(model.root.clone());
    let root = resolver::lexical(&root);
    if let Some(old) = reg.get(&id)
        && std::path::absolute(&old)
            .map(|o| resolver::lexical(&o))
            .ok()
            != Some(root.clone())
        && !force
    {
        bail!(
            Conflict,
            "'{id}' is already recorded at {} in {}. For another checkout (a worktree), \
             record it for that checkout only with --local; to replace the entry, use --force",
            old.display(),
            file.display()
        );
    }
    reg.set(&id, &root, local)?;
    reg.save()?;
    Ok(RegistryChange {
        id,
        path: root.display().to_string(),
        file: file.display().to_string(),
    })
}

/// Forget where a project is, in the user's registry or (`local`) the file in the project
/// at `cwd`.
pub fn remove(cwd: &Path, locations: &Locations, id: &str, local: bool) -> Result<RegistryChange> {
    if !is_project_id(id) {
        bail!(InvalidInput, "'{id}' is not a project id");
    }
    let file = target_file(cwd, locations, local)?;
    let mut reg = Registry::load(&file)?;
    let Some(old) = reg.get(id) else {
        bail!(NotFound, "'{id}' is not recorded in {}", file.display());
    };
    reg.projects.remove(id);
    reg.save()?;
    Ok(RegistryChange {
        id: id.to_string(),
        path: old.display().to_string(),
        file: file.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;

    fn project(dir: &Path, model: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            dir.join("r.md"),
            format!(
                "<tyr-item id=\"{}\" type=\"req\">\nA\n</tyr-item>\n",
                uuid::Uuid::new_v4()
            ),
        )
        .unwrap();
    }

    /// <tyr-item id="32caea88-2623-4e0f-92b5-fc673e828f0e" type="unittest">
    /// Externals are loaded with their own externals, each once, also when two projects
    /// name each other; one that is missing or holds another id is unavailable with the
    /// reason while the rest loads; `skip` loads none.
    /// <tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"/>
    /// </tyr-item>
    #[test]
    fn externals_are_loaded_once() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path();
        let items = "items:\n  - name: req\n";
        project(
            &t.join("a"),
            &format!(
                "id: a\nexternals:\n  - {{id: b, path: ../b}}\n  - {{id: gone}}\n  - {{id: wrong, path: ../c}}\n{items}"
            ),
        );
        // b names a (a cycle) and c; c names b again.
        project(
            &t.join("b"),
            &format!(
                "id: b\nexternals:\n  - {{id: a, path: ../a}}\n  - {{id: c, path: ../c}}\n{items}"
            ),
        );
        project(
            &t.join("c"),
            &format!("id: c\nexternals:\n  - {{id: b, path: ../b}}\n{items}"),
        );

        let ws = Workspace::open(&t.join("a"), Access::ReadOnly).unwrap();
        let r = run(&ws, &ProjectsArgs::default()).unwrap();
        let rows: Vec<(&str, Role, bool, Option<usize>)> = r
            .projects
            .iter()
            .map(|p| (p.id.as_deref().unwrap(), p.role, p.available, p.items))
            .collect();
        assert_eq!(
            rows,
            [
                ("a", Role::This, true, Some(1)),
                ("b", Role::External, true, Some(1)),
                ("gone", Role::External, false, None),
                ("wrong", Role::External, false, None),
                ("c", Role::Indirect, true, Some(1)),
            ]
        );
        assert_eq!(
            r.projects[2].problem.as_deref(),
            Some(crate::api::NOT_FOUND)
        );
        let why = r.projects[3].problem.as_deref().unwrap();
        assert!(why.contains("holds project 'c', not 'wrong'"), "{why}");
        assert_eq!(r.projects[1].source.as_deref(), Some("model path"));
        assert!(ws.snapshot().external("c").unwrap().loaded().is_some());

        let skip = Locations {
            skip: true,
            ..Locations::default()
        };
        let ws = Workspace::open_with(&t.join("a"), Access::ReadOnly, skip).unwrap();
        assert!(ws.snapshot().externals.iter().all(|e| e.loaded().is_none()));
        assert_eq!(ws.snapshot().externals.len(), 3);
    }
}
