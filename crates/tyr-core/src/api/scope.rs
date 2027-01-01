//! Locality: limiting an operation to some files or directories of the project.
//!
//! Paths are given relative to the workspace's directory (the user's current directory for
//! the CLI, the project root for MCP), or absolute. A directory stands for everything below
//! it, a file for itself, and a glob (`reqs/**/*.md`) is matched against project-relative
//! paths, since not every shell expands globs (Windows shells do not). The project is always
//! loaded whole, so links across the boundary resolve; a scope only selects what an
//! operation reports.

use std::path::{Component, Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};

use super::Workspace;
use crate::{Result, err};

#[derive(Debug, Clone)]
enum Part {
    /// A directory, project-relative with a trailing `/`; empty for the root.
    Dir(String),
    /// A file, project-relative.
    File(String),
    Glob(GlobMatcher),
}

/// The files an operation covers. Empty means the whole project.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    parts: Vec<Part>,
    /// The parts as project-relative paths, for display (`reqs/sw/`, `reqs/sw/tui.md`).
    labels: Vec<String>,
}

fn has_glob(s: &str) -> bool {
    s.contains(['*', '?', '[', '{'])
}

/// `p` with `.` and `..` resolved lexically.
fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// `/`-separated form of a relative path.
fn slashed(p: &Path) -> String {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

impl Scope {
    /// The whole project.
    pub fn all() -> Scope {
        Scope::default()
    }

    /// Resolve `paths` against the workspace's directory. Fails for a path outside the
    /// project (`InvalidInput`) and for one that does not exist (`NotFound`).
    pub fn resolve(ws: &Workspace, paths: &[String]) -> Result<Scope> {
        Scope::resolve_or(ws, paths, |name| {
            let word = crate::api::command_word(name);
            Some(crate::hint!("{name} is an item: `tyr show {}`", word))
        })
    }

    /// [`Scope::resolve`] for an operation that answers what is meant by an item's name
    /// given as a path in another way: `instead(name)` says how, as `; …` after the refusal.
    pub fn resolve_or(
        ws: &Workspace,
        paths: &[String],
        instead: impl Fn(&str) -> Option<String>,
    ) -> Result<Scope> {
        Scope::resolve_raw(ws, paths).map_err(|mut e| {
            // The first path that is not there, as the refusal is about that one.
            let named = (paths.iter())
                .find(|p| e.message.contains(&format!("directory '{p}'")))
                .map(|p| ws.resolve_any(p));
            let item = match named {
                Some(Ok(r)) => Some(ws.name_across(r)),
                Some(Err(slip)) => {
                    e.message.push_str(slip.near_key());
                    None
                }
                None => None,
            };
            if let (crate::ErrorKind::NotFound, Some(how)) =
                (e.kind, item.as_deref().and_then(instead))
            {
                e.message.push_str(&format!("; {how}"));
            }
            e
        })
    }

    fn resolve_raw(ws: &Workspace, paths: &[String]) -> Result<Scope> {
        let root = &ws.project().model.root;
        match &ws.held {
            Some(files) => Scope::resolve_held(root, &ws.bases(), paths, files),
            None => Scope::resolve_in(root, &ws.bases(), paths),
        }
    }

    /// [`Scope::resolve_in`] for a version of the project that holds `files`: a path is one
    /// of them, or a directory over some, whatever the directory here holds.
    fn resolve_held(
        root: &Path,
        bases: &[&Path],
        paths: &[String],
        files: &std::collections::HashSet<String>,
    ) -> Result<Scope> {
        let canon_root = crate::store::canonical(root).unwrap_or_else(|_| root.to_path_buf());
        let mut scope = Scope::default();
        for raw in paths.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
            if has_glob(raw) {
                let one = Scope::resolve_in(root, bases, &[raw.to_string()])?;
                scope.parts.extend(one.parts);
                scope.labels.extend(one.labels);
                continue;
            }
            let inside: Vec<String> = (bases.iter())
                .filter_map(|b| {
                    let joined = lexical(&b.join(raw));
                    (joined.strip_prefix(&canon_root))
                        .or_else(|_| joined.strip_prefix(root))
                        .ok()
                        .map(slashed)
                })
                .collect();
            if inside.is_empty() {
                return Err(outside(raw, root));
            }
            if inside.iter().any(String::is_empty) {
                return Ok(Scope::default());
            }
            let part = inside.iter().find_map(|rel| {
                let dir = format!("{rel}/");
                match files.contains(rel) {
                    true => Some((rel.clone(), Part::File(rel.clone()))),
                    false => (files.iter().any(|f| f.starts_with(&dir)))
                        .then(|| (dir.clone(), Part::Dir(dir))),
                }
            });
            let (label, part) = part.ok_or_else(|| {
                err!(
                    NotFound,
                    "no file or directory '{raw}' in that version: paths are of the version \
                     reported on ({})",
                    relative_to(bases)
                )
            })?;
            scope.labels.push(label);
            scope.parts.push(part);
        }
        Ok(scope)
    }

    /// Resolve `paths` against `bases`, in order: a path is taken under the first base
    /// where it exists (a pattern: where it falls inside the project).
    pub fn resolve_in(root: &Path, bases: &[&Path], paths: &[String]) -> Result<Scope> {
        let canon_root = crate::store::canonical(root).unwrap_or_else(|_| root.to_path_buf());
        let mut scope = Scope::default();
        for raw in paths {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            if has_glob(raw) {
                // Make the pattern project-relative: the part before the first glob
                // character is a path like any other.
                // Under the first base where the directory before the first glob
                // character exists, else the first base.
                let fixed = &raw[..raw.find(['*', '?', '[', '{']).unwrap_or(raw.len())];
                let dir = &fixed[..fixed.rfind(['/', '\\']).map_or(0, |i| i + 1)];
                let base = bases
                    .iter()
                    .find(|b| crate::store::is_dir(&b.join(dir)))
                    .or(bases.first())
                    .ok_or_else(|| outside(raw, root))?;
                let joined = lexical(&base.join(raw));
                let rel = joined
                    .strip_prefix(&canon_root)
                    .or_else(|_| joined.strip_prefix(root))
                    .map_err(|_| outside(raw, root))?;
                let pattern = slashed(rel);
                // `*` stays within a directory; `**` crosses them.
                let glob = GlobBuilder::new(&pattern)
                    .literal_separator(true)
                    .build()
                    .map_err(|e| err!(InvalidInput, "invalid pattern '{raw}': {e}"))?
                    .compile_matcher();
                scope.parts.push(Part::Glob(glob));
                scope.labels.push(pattern);
                continue;
            }
            let target = bases
                .iter()
                .find_map(|b| crate::store::canonical(&lexical(&b.join(raw))).ok())
                .ok_or_else(|| {
                    err!(
                        NotFound,
                        "no file or directory '{raw}' ({})",
                        relative_to(bases)
                    )
                })?;
            let rel = target
                .strip_prefix(&canon_root)
                .map_err(|_| outside(raw, root))?;
            let rel = slashed(rel);
            if crate::store::is_dir(&target) {
                let dir = if rel.is_empty() {
                    String::new()
                } else {
                    format!("{rel}/")
                };
                scope.labels.push(if dir.is_empty() {
                    "./".into()
                } else {
                    dir.clone()
                });
                scope.parts.push(Part::Dir(dir));
            } else {
                scope.labels.push(rel.clone());
                scope.parts.push(Part::File(rel));
            }
        }
        // The root covers everything: the same as no scope.
        if scope
            .parts
            .iter()
            .any(|p| matches!(p, Part::Dir(d) if d.is_empty()))
        {
            scope.parts.clear();
            if scope.labels.iter().all(|l| l == "./") {
                scope.labels.clear();
            }
        }
        Ok(scope)
    }

    /// Whether the scope is the whole project.
    pub fn is_all(&self) -> bool {
        self.parts.is_empty()
    }

    /// Whether the project-relative `file` is in scope. Directories match whole path
    /// components: `reqs/sw` does not contain `reqs/swx.md`.
    pub fn contains(&self, file: &str) -> bool {
        self.parts.is_empty()
            || self.parts.iter().any(|p| match p {
                Part::Dir(d) => file.starts_with(d.as_str()),
                Part::File(f) => file == f,
                Part::Glob(g) => g.is_match(file),
            })
    }

    /// The scope's files and directories, project-relative, for narrowing a search such as
    /// a version control log; `None` for the whole project or when a glob is part of it.
    /// Callers still filter with [`Scope::contains`].
    pub fn literal_paths(&self) -> Option<Vec<String>> {
        if self.parts.is_empty() {
            return None;
        }
        self.parts
            .iter()
            .map(|p| match p {
                Part::Dir(d) => Some(d.trim_end_matches('/').to_string()),
                Part::File(f) => Some(f.clone()),
                Part::Glob(_) => None,
            })
            .collect()
    }

    /// The scope's paths, project-relative (`reqs/sw/`, `src/a.rs`, `reqs/**/*.md`).
    pub fn labels(&self) -> &[String] {
        &self.labels
    }
}

/// What relative paths are relative to: "paths are relative to A, or to B".
pub fn relative_to(bases: &[&Path]) -> String {
    let names: Vec<String> = bases.iter().map(|b| b.display().to_string()).collect();
    format!("paths are relative to {}", names.join(", or to "))
}

fn outside(raw: &str, root: &Path) -> crate::Error {
    err!(
        InvalidInput,
        "'{raw}' is outside the project at {}",
        root.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for f in ["reqs/sw/a.md", "reqs/swx.md", "reqs/stk.md", "src/x.rs"] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        d
    }

    /// <tyr-item id="8281329b-36ef-46c7-b238-538c59e9696d" type="unittest">
    /// Scopes from paths relative to a directory: directories by whole components, files,
    /// globs, the root as the whole project; paths outside the project or missing fail.
    /// <tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"></tyr-link>
    /// </tyr-item>
    #[test]
    fn scopes() {
        let d = tree();
        let root = d.path();
        let s = |cwd: &str, p: &[&str]| {
            let paths: Vec<String> = p.iter().map(|s| s.to_string()).collect();
            Scope::resolve_in(root, &[&root.join(cwd)], &paths)
        };
        let sw = s("reqs", &["sw"]).unwrap();
        assert!(sw.contains("reqs/sw/a.md"));
        assert!(!sw.contains("reqs/swx.md"));
        assert_eq!(sw.labels(), ["reqs/sw/"]);

        let f = s("reqs/sw", &["a.md", "../stk.md"]).unwrap();
        assert!(f.contains("reqs/sw/a.md") && f.contains("reqs/stk.md"));
        assert!(!f.contains("reqs/swx.md"));

        let g = s("", &["reqs/**/*.md"]).unwrap();
        assert!(g.contains("reqs/sw/a.md") && !g.contains("src/x.rs"));
        let g = s("reqs", &["*.md"]).unwrap();
        assert!(g.contains("reqs/stk.md") && !g.contains("reqs/sw/a.md"));

        let all = s("reqs", &[".."]).unwrap();
        assert!(all.is_all() && all.contains("src/x.rs"));
        assert!(s("", &[]).unwrap().is_all());

        let e = s("", &["nope"]).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotFound, "{e}");
        let e = s("", &["../.."]).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{e}");
        assert!(e.message.contains("outside the project"), "{e}");
    }

    /// <tyr-item id="391f27fc-7cd6-41d1-99bb-6349658b888b" type="unittest">
    /// With two bases (`-C DIR` and the starting directory): a path is taken under the
    /// first where it exists, else under the second; a pattern under the first where it
    /// falls inside the project; a path in neither names both.
    /// <tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"></tyr-link>
    /// </tyr-item>
    #[test]
    fn scopes_with_two_bases() {
        // The project at outer/p; outer has a file of the same name as one of the project.
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("p");
        for f in [
            "p/reqs/sw/a.md",
            "p/reqs/stk.md",
            "p/src/x.rs",
            "reqs/stk.md",
        ] {
            let p = outer.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let s = |p: &[&str]| {
            let paths: Vec<String> = p.iter().map(|s| s.to_string()).collect();
            Scope::resolve_in(&root, &[&root, outer.path()], &paths)
        };
        // Under the project first, then under the starting directory.
        assert_eq!(s(&["reqs/stk.md"]).unwrap().labels(), ["reqs/stk.md"]);
        assert_eq!(s(&["./p/reqs/sw"]).unwrap().labels(), ["reqs/sw/"]);
        let abs = root.join("src/x.rs").display().to_string();
        assert_eq!(s(&[&abs]).unwrap().labels(), ["src/x.rs"]);
        let g = s(&["p/reqs/**/*.md"]).unwrap();
        assert!(g.contains("reqs/sw/a.md") && !g.contains("src/x.rs"));
        let e = s(&["nope.md"]).unwrap_err();
        assert!(
            e.message.contains(&format!(
                "paths are relative to {}, or to {}",
                root.display(),
                outer.path().display()
            )),
            "{e}"
        );
        // A file of the starting directory outside the project is refused.
        let e = s(&["../reqs/stk.md"]).unwrap_err();
        assert!(e.message.contains("outside the project"), "{e}");
    }

    /// <tyr-item id="58d7dc5b-8862-4351-a318-2c951decde1e" type="unittest">
    /// A scope gives its directories and files to narrow a history search, and nothing
    /// for the whole project or when it holds a glob.
    /// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn literal_paths() {
        let d = tree();
        let root = d.path();
        let s = |p: &[&str]| {
            let paths: Vec<String> = p.iter().map(|s| s.to_string()).collect();
            Scope::resolve_in(root, &[root], &paths).unwrap()
        };
        assert_eq!(
            s(&["reqs/sw", "src/x.rs"]).literal_paths(),
            Some(vec!["reqs/sw".to_string(), "src/x.rs".to_string()])
        );
        assert_eq!(s(&[]).literal_paths(), None);
        assert_eq!(s(&["."]).literal_paths(), None);
        assert_eq!(s(&["reqs/sw", "reqs/*.md"]).literal_paths(), None);
    }
}
