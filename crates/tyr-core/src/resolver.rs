//! Where other tyr projects are: finding the directory of a project a model declares under
//! `externals`.
//!
//! A project is referred to by its id, never by a path, since each user (and each agent in
//! its own worktree) may keep it somewhere else. The first source that names the id wins:
//!
//! 1. overrides given for one run ([`Locations::overrides`]: the command line and the
//!    `TYR_PROJECTS` environment variable);
//! 2. a [`PROJECTS_FILE`] in the declaring project's directory or any directory above it,
//!    nearest first (one checkout, or one folder of checkouts);
//! 3. `path:` in the model (a project in the same repository);
//! 4. the user's registry ([`Locations::user_registry`], one per machine).
//!
//! Sources 2 and 4 are files of the same form, written by `tyr projects add`. The
//! directory found must hold a model with the expected id.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::edit::Was;
use crate::model::shared::Texts;
use crate::model::{ExternalDecl, MODEL_NAMES, Model, is_project_id};
use crate::{Context, Result, bail, err};

/// The name of a file listing where projects are.
pub const PROJECTS_FILE: &str = "tyr-projects.yml";

/// What the frontend knows about project locations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locations {
    /// `id` → directory, for this run only; relative paths are taken as given (relative to
    /// the process's directory).
    pub overrides: Vec<(String, PathBuf)>,
    /// The user's registry file, when the system has a place for one. It need not exist.
    pub user_registry: Option<PathBuf>,
    /// Do not load external projects at all.
    pub skip: bool,
}

impl Locations {
    /// Overrides from text such as the `TYR_PROJECTS` environment variable: `id=path`
    /// entries, already split.
    pub fn add_override(&mut self, entry: &str) -> Result<()> {
        let Some((id, path)) = entry.split_once('=') else {
            bail!(InvalidInput, "'{entry}': expected ID=PATH");
        };
        let (id, path) = (id.trim(), path.trim());
        if !is_project_id(id) || path.is_empty() {
            bail!(
                InvalidInput,
                "'{entry}': expected ID=PATH with a project id"
            );
        }
        self.overrides.push((id.to_string(), PathBuf::from(path)));
        Ok(())
    }
}

/// The locations of this process, as the front end set them ([`set_default`]).
static DEFAULT: std::sync::OnceLock<Locations> = std::sync::OnceLock::new();

/// Set the locations a model is read with when no others are given: where the projects it
/// takes definitions from are (ADR 0048). The first call wins.
pub fn set_default(locations: Locations) {
    let _ = DEFAULT.set(locations);
}

/// The locations [`set_default`] set, else none beyond the files and the model's paths.
pub fn default_locations() -> Locations {
    DEFAULT.get().cloned().unwrap_or_default()
}

/// Which source gave a project's location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The command line or the environment.
    Override,
    /// A [`PROJECTS_FILE`] at or above the project.
    Local(PathBuf),
    /// `path:` in the declaring model.
    ModelPath,
    /// The user's registry.
    User(PathBuf),
}

impl Source {
    /// A short text for listings.
    pub fn describe(&self) -> String {
        match self {
            Source::Override => "given for this run".into(),
            Source::Local(p) | Source::User(p) => p.display().to_string(),
            Source::ModelPath => "model path".into(),
        }
    }
}

/// A project's directory and where that was learnt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub path: PathBuf,
    pub source: Source,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawRegistry {
    #[serde(default)]
    projects: Option<BTreeMap<String, String>>,
}

/// A [`PROJECTS_FILE`]: project ids and their directories, relative to the file or
/// absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry {
    pub file: PathBuf,
    pub projects: BTreeMap<String, String>,
    /// The file as read, which [`Registry::save`] compares with; `None`: it was not there.
    was: Option<String>,
}

impl Registry {
    /// Read `file`; a missing file is an empty registry.
    pub fn load(file: &Path) -> Result<Registry> {
        let was = crate::store::read_if_present(file)
            .map_err(|e| err!(Io, "cannot read {}: {e}", file.display()))?;
        let text = was.as_deref().unwrap_or_default();
        let blank = text
            .lines()
            .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'));
        let raw: RawRegistry = if blank {
            RawRegistry::default()
        } else {
            serde_saphyr::from_str(text)
                .map_err(|e| err!(InvalidInput, "invalid {}: {e}", file.display()))?
        };
        let projects = raw.projects.unwrap_or_default();
        if let Some(bad) = projects.keys().find(|k| !is_project_id(k)) {
            bail!(
                InvalidInput,
                "invalid {}: '{bad}' is not a project id",
                file.display()
            );
        }
        Ok(Registry {
            file: file.to_path_buf(),
            projects,
            was,
        })
    }

    /// The directory of `id`, absolute when the file's path is.
    pub fn get(&self, id: &str) -> Option<PathBuf> {
        let p = self.projects.get(id)?;
        let base = self.file.parent().unwrap_or(Path::new("."));
        Some(lexical(&base.join(p)))
    }

    /// Record `id` at `dir`: relative to the file when `relative` (for a file that moves
    /// with the checkouts), else absolute.
    pub fn set(&mut self, id: &str, dir: &Path, relative: bool) -> Result<()> {
        let dir = std::path::absolute(dir)
            .with_context(|| format!("cannot resolve {}", dir.display()))?;
        let base = std::path::absolute(self.file.parent().unwrap_or(Path::new(".")))
            .with_context(|| format!("cannot resolve {}", self.file.display()))?;
        let text = match relative
            .then(|| relative_to(&lexical(&dir), &lexical(&base)))
            .flatten()
        {
            Some(rel) => rel,
            None => lexical(&dir).to_string_lossy().into_owned(),
        };
        self.projects.insert(id.to_string(), text);
        Ok(())
    }

    /// Write the file, creating its directory; refused when another program changed it since
    /// it was read.
    pub fn save(&mut self) -> Result<()> {
        let mut text = String::from(
            "# Where tyr projects are on this machine, by project id. Written by\n\
             # `tyr projects add`; paths are relative to this file or absolute.\n\
             projects:\n",
        );
        if self.projects.is_empty() {
            text = text.replace("projects:\n", "projects: {}\n");
        }
        for (id, path) in &self.projects {
            // A JSON string is a YAML double-quoted string.
            let quoted = serde_json::to_string(path).unwrap_or_else(|_| format!("{path:?}"));
            text.push_str(&format!("  {id}: {quoted}\n"));
        }
        let was = Was::of(self.was.as_deref());
        crate::edit::write_own(&self.file, was, text.as_bytes())?;
        self.was = Some(text);
        Ok(())
    }
}

/// `p` with `.` and `..` resolved lexically.
pub fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// `target` relative to `base` with `/` separators, both absolute and lexically clean;
/// `None` when they share no root (other drives on Windows).
pub(crate) fn relative_to(target: &Path, base: &Path) -> Option<String> {
    let t: Vec<Component> = target.components().collect();
    let b: Vec<Component> = base.components().collect();
    let common = t.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); b.len() - common];
    parts.extend(
        t[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    Some(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

/// The [`PROJECTS_FILE`]s in `dir` and the directories above it, nearest first.
pub fn local_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::path::absolute(dir) else {
        return Vec::new();
    };
    dir.ancestors()
        .map(|d| d.join(PROJECTS_FILE))
        .filter(|p| crate::store::is_file(p))
        .collect()
}

/// Where the project `decl` is, for the model at `declaring_root` that declares it, seen
/// from the project being opened at `root`. `None` when no source names it.
pub fn locate(
    root: &Path,
    declaring_root: &Path,
    decl: &ExternalDecl,
    locations: &Locations,
) -> Result<Option<Located>> {
    if let Some((_, p)) = locations.overrides.iter().find(|(id, _)| *id == decl.id) {
        return Ok(Some(Located {
            path: p.clone(),
            source: Source::Override,
        }));
    }
    let mut files = local_files(declaring_root);
    for f in local_files(root) {
        if !files.contains(&f) {
            files.push(f);
        }
    }
    let user = locations
        .user_registry
        .as_ref()
        .and_then(|u| std::path::absolute(u).ok());
    for f in files {
        // The user's registry has its turn last, wherever it is.
        if user.as_deref() == Some(f.as_path()) {
            continue;
        }
        if let Some(path) = Registry::load(&f)?.get(&decl.id) {
            return Ok(Some(Located {
                path,
                source: Source::Local(f),
            }));
        }
    }
    if let Some(p) = &decl.path {
        return Ok(Some(Located {
            path: lexical(&declaring_root.join(p)),
            source: Source::ModelPath,
        }));
    }
    if let Some(u) = &locations.user_registry
        && let Some(path) = Registry::load(u)?.get(&decl.id)
    {
        return Ok(Some(Located {
            path,
            source: Source::User(u.clone()),
        }));
    }
    Ok(None)
}

/// Where the user's registry has the project `id`, and that file, when `used`, which comes
/// first, is `path:` of a model and another directory: nothing else says that the record is
/// not used. A [`PROJECTS_FILE`] that comes first was written to do so.
pub fn passed_over(id: &str, used: &Located, locations: &Locations) -> Option<(PathBuf, PathBuf)> {
    if used.source != Source::ModelPath {
        return None;
    }
    let file = locations.user_registry.as_ref()?;
    let path = Registry::load(file).ok()?.get(id)?;
    // One that is gone is no way out.
    let there = || model_file_at(&path).is_ok();
    (!same_dir(&path, &used.path) && there()).then(|| (path, file.clone()))
}

/// Whether `a` and `b` are one directory, however written.
pub(crate) fn same_dir(a: &Path, b: &Path) -> bool {
    use crate::store::canonical;
    a == b || matches!((canonical(a), canonical(b)), (Ok(a), Ok(b)) if a == b)
}

/// The model of the project in `dir` (not in a directory above it), which must have the
/// id `id`. The error says what is wrong, for showing to the user.
pub fn model_at(dir: &Path, id: &str) -> std::result::Result<Model, String> {
    model_at_with(dir, id, &Texts::default())
}

/// The model file in `dir` (not in a directory above it), or what is wrong with `dir`.
pub(crate) fn model_file_at(dir: &Path) -> std::result::Result<PathBuf, String> {
    if !crate::store::is_dir(dir) {
        return Err(format!("{} does not exist", dir.display()));
    }
    (MODEL_NAMES.iter())
        .map(|n| dir.join(n))
        .find(|p| crate::store::is_file(p))
        .ok_or_else(|| format!("no {} in {}", MODEL_NAMES[0], dir.display()))
}

/// [`model_at`], the model files through `texts`: those a load has read already are not
/// read again.
pub fn model_at_with(dir: &Path, id: &str, texts: &Texts) -> std::result::Result<Model, String> {
    let file = model_file_at(dir)?;
    let model = Model::load_with(&file, &default_locations(), texts).map_err(|e| {
        match (e.kind, e.missing.is_empty()) {
            (crate::ErrorKind::Unavailable, _) => crate::model::shared::needs(&e.missing),
            // Its faults, and what it lacks: `this project` would be read as the opened one.
            (_, false) => format!("invalid model {}: {}", file.display(), e.message),
            _ => e.to_string(),
        }
    })?;
    of_id(model, dir, id)
}

/// `model`, the one in `dir`, when it is that of the project `id`.
pub(crate) fn of_id(model: Model, dir: &Path, id: &str) -> std::result::Result<Model, String> {
    match model.id.as_deref() {
        Some(found) if found == id => Ok(model),
        Some(found) => Err(format!(
            "{} holds project '{found}', not '{id}'",
            dir.display()
        )),
        None => Err(format!(
            "the model in {} has no id; add `id: {id}` to it",
            dir.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(dir: &Path, id: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("tyr-model.yaml"),
            format!("id: {id}\nitems:\n  - name: req\n"),
        )
        .unwrap();
    }

    fn decl(id: &str, path: Option<&str>) -> ExternalDecl {
        ExternalDecl {
            id: id.into(),
            path: path.map(str::to_string),
            url: None,
            version: None,
            readonly: false,
        }
    }

    /// <tyr-item id="10d12dc7-2a92-4a05-b7c6-20042b78567f" type="unittest">
    /// A project's directory comes from the first source naming its id: an override, the
    /// nearest `tyr-projects.yml` above the project, the model's path, the user's file.
    /// Local files store relative paths. The directory must hold a model with that id.
    /// <tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn location_precedence() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        let root = top.join("work/a");
        project(&root, "org/a");
        for n in ["by-env", "by-near", "by-far", "by-model", "by-user"] {
            project(&top.join(n), "org/b");
        }
        let user = top.join("config/tyr-projects.yml");
        let mut reg = Registry::load(&user).unwrap();
        reg.set("org/b", &top.join("by-user"), false).unwrap();
        reg.save().unwrap();
        let mut loc = Locations {
            user_registry: Some(user.clone()),
            ..Locations::default()
        };
        let find = |loc: &Locations, path: Option<&str>| {
            locate(&root, &root, &decl("org/b", path), loc).unwrap()
        };

        // Only the user's registry knows it.
        let l = find(&loc, None).unwrap();
        assert_eq!(l.path, top.join("by-user"));
        assert_eq!(l.source, Source::User(user.clone()));
        assert_eq!(find(&loc, None).map(|l| l.path), Some(top.join("by-user")));
        assert_eq!(
            locate(&root, &root, &decl("org/zz", None), &loc).unwrap(),
            None
        );

        // The model's path wins over the user's registry.
        let l = find(&loc, Some("../../by-model")).unwrap();
        assert_eq!(
            (l.path, l.source),
            (top.join("by-model"), Source::ModelPath)
        );

        // A file above the project wins over the model's path; the nearest one first.
        let far = top.join(PROJECTS_FILE);
        let mut reg = Registry::load(&far).unwrap();
        reg.set("org/b", &top.join("by-far"), true).unwrap();
        reg.save().unwrap();
        assert!(
            std::fs::read_to_string(&far)
                .unwrap()
                .contains("org/b: \"by-far\"")
        );
        let l = find(&loc, Some("../../by-model")).unwrap();
        assert_eq!((l.path, l.source), (top.join("by-far"), Source::Local(far)));
        let near = top.join("work").join(PROJECTS_FILE);
        let mut reg = Registry::load(&near).unwrap();
        reg.set("org/b", &top.join("by-near"), true).unwrap();
        reg.save().unwrap();
        assert!(
            std::fs::read_to_string(&near)
                .unwrap()
                .contains("\"../by-near\"")
        );
        assert_eq!(find(&loc, None).map(|l| l.path), Some(top.join("by-near")));

        // An override for this run wins over everything.
        loc.add_override(&format!("org/b={}", top.join("by-env").display()))
            .unwrap();
        let l = find(&loc, Some("../../by-model")).unwrap();
        assert_eq!((l.path, l.source), (top.join("by-env"), Source::Override));
        assert!(loc.add_override("nonsense").is_err());
        assert!(loc.add_override("Not An Id=/x").is_err());

        // The directory must hold a model with that id.
        assert!(model_at(&top.join("by-env"), "org/b").is_ok());
        let e = model_at(&root, "org/b").unwrap_err();
        assert!(e.contains("holds project 'org/a', not 'org/b'"), "{e}");
        assert!(
            model_at(&top.join("nope"), "org/b")
                .unwrap_err()
                .contains("does not exist")
        );
        assert!(
            model_at(&top.join("work"), "org/b")
                .unwrap_err()
                .contains("no tyr-model.yaml")
        );
        std::fs::write(top.join("by-far/tyr-model.yaml"), "items:\n  - name: r\n").unwrap();
        assert!(
            model_at(&top.join("by-far"), "org/b")
                .unwrap_err()
                .contains("has no id")
        );
    }

    /// <tyr-item id="a167032f-8bac-49e4-91d6-33e462ec5631" type="unittest">
    /// The list of where projects are is not written over what another program saved in it since
    /// it was read, nor over one made meanwhile; read again, it is written.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_projects_file_saved_meanwhile_stays() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("cfg").join(PROJECTS_FILE);
        let theirs = "projects:\n  org/a: \"a\"\n";
        std::fs::create_dir(d.path().join("cfg")).unwrap();
        for before in [None, Some("projects: {}\n")] {
            let _ = std::fs::remove_file(&file);
            if let Some(t) = before {
                std::fs::write(&file, t).unwrap();
            }
            let mut reg = Registry::load(&file).unwrap();
            reg.set("org/b", &d.path().join("b"), true).unwrap();
            std::fs::write(&file, theirs).unwrap();
            let e = reg.save().unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        }
        let mut reg = Registry::load(&file).unwrap();
        reg.set("org/b", &d.path().join("b"), true).unwrap();
        reg.save().unwrap();
        // Its own write is not another program's.
        reg.set("org/c", &d.path().join("c"), true).unwrap();
        reg.save().unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            ["org/a", "org/b", "org/c"].iter().all(|k| text.contains(k)),
            "{text}"
        );
    }

    /// <tyr-item id="2847cce4-420a-4bde-b6e5-3465a1faced9" type="unittest" runs_on="linux, macos">
    /// A list of where projects are that is a link, as people keep their settings, stays one: the
    /// file it leads to is written, over several links, and one that is not there yet is made.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_linked_projects_file_stays_a_link() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join(PROJECTS_FILE);
        symlink("between", &file).unwrap();
        symlink("kept/real.yml", d.path().join("between")).unwrap();
        for (id, there) in [("org/a", false), ("org/b", true)] {
            let real = d.path().join("kept/real.yml");
            assert_eq!(real.exists(), there);
            let mut reg = Registry::load(&file).unwrap();
            reg.set(id, &d.path().join("x"), true).unwrap();
            reg.save().unwrap();
            assert!(file.is_symlink() && !real.is_symlink());
            assert!(std::fs::read_to_string(&real).unwrap().contains(id));
        }
        assert_eq!(Registry::load(&file).unwrap().projects.len(), 2);

        // Read-only, it is refused by the name it has, without the way the links go.
        let real = d.path().canonicalize().unwrap().join("kept/real.yml");
        let mut mode = std::fs::metadata(&real).unwrap().permissions();
        mode.set_readonly(true);
        std::fs::set_permissions(&real, mode).unwrap();
        std::fs::remove_file(&file).unwrap();
        symlink("kept/../kept/real.yml", &file).unwrap();
        let mut reg = Registry::load(&file).unwrap();
        reg.set("org/c", &d.path().join("x"), true).unwrap();
        let e = reg.save().unwrap_err().to_string();
        assert!(
            e.starts_with(&format!("{} is read-only", real.display())),
            "{e}"
        );
    }
}
