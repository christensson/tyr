//! `tyr-index.yaml`: a file at the top of a repository that names the project tyr opens
//! from there, when the project lies in a sub-directory (ADR 0029).
//!
//! ```yaml
//! projects:
//!   - software/reqs
//! ```
//!
//! Walking up from where tyr starts, a directory's model file wins, then its index. The
//! index names one directory below it that holds a model, so there are no chains of
//! indexes; a path leaving the index's directory (`..`, an absolute path, a symbolic link)
//! is refused, so that a cloned repository cannot point tyr outside its tree.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::MODEL_NAMES;
use crate::{Result, bail, err};

/// The name of the index file.
pub const INDEX_NAME: &str = "tyr-index.yaml";

/// The model file tyr opens from a directory, and the index that led to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub model_file: PathBuf,
    /// The `tyr-index.yaml` that named the project, when one did.
    pub via_index: Option<PathBuf>,
}

/// The file as written. Entries are paths now; a later version may allow objects beside
/// them, which this version refuses.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawIndex {
    #[serde(default)]
    projects: Option<Vec<String>>,
}

/// The model file in `dir` itself, if any; both names there is an error.
pub fn model_in(dir: &Path) -> Result<Option<PathBuf>> {
    let found: Vec<PathBuf> = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .filter(|p| p.is_file())
        .collect();
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.into_iter().next()),
        _ => bail!(
            Model,
            "both {} and {} exist in {}; keep only one",
            MODEL_NAMES[0],
            MODEL_NAMES[1],
            dir.display()
        ),
    }
}

/// Walk up from `start` to the first directory holding a model file or an index, and
/// return the model file it opens. A directory holding both is an error.
pub fn locate(start: &Path) -> Result<Found> {
    let start = std::path::absolute(start)
        .map_err(|e| err!(Io, "cannot resolve {}: {e}", start.display()))?;
    let mut dir = Some(start.as_path());
    while let Some(d) = dir {
        let model = model_in(d)?;
        let index = d.join(INDEX_NAME);
        match (model, index.is_file()) {
            (Some(_), true) => bail!(
                Model,
                "both {} and {INDEX_NAME} exist in {}; keep only one: a directory holds a \
                 project or names one below it",
                MODEL_NAMES[0],
                d.display()
            ),
            (Some(m), false) => {
                return Ok(Found {
                    model_file: m,
                    via_index: None,
                });
            }
            (None, true) => {
                let target = read(&index)?;
                return Ok(Found {
                    model_file: model_in(&target)?.expect("checked by read"),
                    via_index: Some(index),
                });
            }
            (None, false) => dir = d.parent(),
        }
    }
    let mut msg = format!(
        "no {} found in {} or any parent directory (`init` creates one)",
        MODEL_NAMES[0],
        start.display()
    );
    msg.push_str(&below_hint(&projects_below(&start)));
    Err(err!(Model, "{msg}"))
}

/// Read the index file `index` and return the directory of the project it names.
pub fn read(index: &Path) -> Result<PathBuf> {
    let text = std::fs::read_to_string(index)
        .map_err(|e| err!(Io, "cannot read {}: {e}", index.display()))?;
    let raw: RawIndex = serde_saphyr::from_str(&text).map_err(|e| {
        err!(
            Model,
            "invalid {} (this tyr reads `projects:`, a list of one path; a newer tyr may \
             read more): {e}",
            index.display()
        )
    })?;
    let projects = raw.projects.unwrap_or_default();
    let entry = match projects.as_slice() {
        [one] => one,
        [] => bail!(Model, "{} names no project", index.display()),
        many => bail!(
            Model,
            "{} names {} projects; this tyr opens one: keep one, or open another with \
             `tyr -C PATH`",
            index.display(),
            many.len()
        ),
    };
    let dir = index.parent().unwrap_or(Path::new("."));
    let target = target(dir, entry).map_err(|e| e.context(format!("in {}", index.display())))?;
    if model_in(&target)?.is_none() {
        bail!(
            Model,
            "{} names {entry}, which holds no {} (`tyr -C {entry} init` starts one)",
            index.display(),
            MODEL_NAMES[0]
        );
    }
    Ok(target)
}

/// The directory `entry` names below `dir`: a relative path with `/` or `\` between its
/// parts, without `..`, whose real path (symbolic links followed, as far as it exists)
/// lies below `dir`'s.
pub fn target(dir: &Path, entry: &str) -> Result<PathBuf> {
    let parts = parts(entry)?;
    let mut target = dir.to_path_buf();
    target.extend(&parts);
    let existing = target.ancestors().find(|p| p.exists());
    if let (Some(Ok(real)), Ok(top)) = (existing.map(Path::canonicalize), dir.canonicalize())
        && !real.starts_with(&top)
    {
        bail!(
            Model,
            "'{entry}' leads outside {} (through a symbolic link); the project must lie \
             below the index",
            dir.display()
        );
    }
    Ok(target)
}

/// The parts of the relative path `entry` (separated by `/` or `\`), `.` left out; an
/// absolute path, a drive, `..` or an empty path is refused.
pub fn parts(entry: &str) -> Result<Vec<&str>> {
    let below = || {
        err!(
            Model,
            "'{entry}' is not a path below the index: write a relative path without `..`"
        )
    };
    let e = entry.trim();
    if e.starts_with(['/', '\\']) || Path::new(e).is_absolute() {
        return Err(below());
    }
    let parts: Vec<&str> = e
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    // `C:`, `C:x` (a drive) or `..` anywhere.
    let drive = |p: &str| p.len() >= 2 && p.as_bytes()[1] == b':';
    if parts.is_empty() || parts.iter().any(|p| *p == ".." || drive(p)) {
        return Err(below());
    }
    Ok(parts)
}

/// How many projects the no-model error names, and how deep it looks for them.
const BELOW_MAX: usize = 3;
const BELOW_DEPTH: usize = 3;

/// Directories below `start`, at most [`BELOW_DEPTH`] deep, that hold a model: at most
/// [`BELOW_MAX`], the shallowest first, as paths relative to `start` with `/`. What
/// `.gitignore` files exclude is skipped (with or without git), as are hidden
/// directories, `target` and `node_modules`; a project's own sub-directories are not
/// searched.
pub fn projects_below(start: &Path) -> Vec<String> {
    let mut walk = ignore::WalkBuilder::new(start);
    walk.hidden(true)
        .follow_links(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .ignore(false)
        .parents(false)
        .max_depth(Some(BELOW_DEPTH))
        .sort_by_file_name(|a, b| a.cmp(b));
    let top = start.to_path_buf();
    walk.filter_entry(move |e| {
        if !e.file_type().is_some_and(|t| t.is_dir()) {
            return false;
        }
        let name = e.file_name();
        if name == "target" || name == "node_modules" {
            return false;
        }
        // Inside a project: not further.
        let parent = e.path().parent().unwrap_or(&top);
        e.path() == top || parent == top || MODEL_NAMES.iter().all(|n| !parent.join(n).is_file())
    });
    let mut found: Vec<(usize, String)> = Vec::new();
    for e in walk.build().flatten() {
        if e.depth() == 0 || MODEL_NAMES.iter().all(|n| !e.path().join(n).is_file()) {
            continue;
        }
        let Ok(rel) = e.path().strip_prefix(start) else {
            continue;
        };
        let rel: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        found.push((e.depth(), rel.join("/")));
    }
    found.sort();
    found.into_iter().take(BELOW_MAX).map(|(_, p)| p).collect()
}

/// The sentences the no-model error adds about the projects found below.
fn below_hint(projects: &[String]) -> String {
    let quote = |p: &str| {
        if p.contains(char::is_whitespace) {
            format!("\"{p}\"")
        } else {
            p.to_string()
        }
    };
    match projects {
        [] => String::new(),
        [one] => {
            let p = quote(one);
            format!(
                ". A project lies below, in {one}: open it with `tyr -C {p} check`, or \
                 write {INDEX_NAME} to open it from here with `tyr init --index {p}`"
            )
        }
        many => {
            let p = quote(&many[0]);
            format!(
                ". Projects lie below, in {}: open one with `tyr -C {p} check`, or write \
                 {INDEX_NAME} to open one from here with `tyr init --index {p}`",
                many.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "items:\n  - name: req\n";

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn index(dir: &Path, entries: &[&str]) {
        let list: String = entries.iter().map(|e| format!("  - {e}\n")).collect();
        write(&dir.join(INDEX_NAME), &format!("projects:\n{list}"));
    }

    /// <tyr-item id="345387db-1a3a-46c5-920d-23822e5e639b" type="unittest">
    /// Walking up, the nearest directory wins: its model file, else its index, which opens
    /// the model it names from the index's directory and every directory under it; a
    /// model file and an index side by side are an error.
    /// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
    /// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nearest_model_or_index_wins() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        write(&top.join("sw/reqs/tyr-model.yaml"), MODEL);
        write(&top.join("other/tyr-model.yaml"), MODEL);
        std::fs::create_dir_all(top.join("docs/deep")).unwrap();
        index(top, &["sw/reqs"]);
        let want = Found {
            model_file: top.join("sw/reqs/tyr-model.yaml"),
            via_index: Some(top.join(INDEX_NAME)),
        };
        assert_eq!(locate(top).unwrap(), want);
        assert_eq!(locate(&top.join("docs/deep")).unwrap(), want);
        // Inside the project or another one, the model file is nearer.
        let f = locate(&top.join("sw/reqs")).unwrap();
        assert_eq!(f.via_index, None);
        let f = locate(&top.join("other")).unwrap();
        assert_eq!(f.model_file, top.join("other/tyr-model.yaml"));
        // Both in one directory.
        write(&top.join("tyr-model.yaml"), MODEL);
        let e = locate(top).unwrap_err();
        assert!(
            e.message.contains("both tyr-model.yaml and tyr-index.yaml"),
            "{e}"
        );
    }

    /// <tyr-item id="a43f9f56-3159-4500-bd9d-a87da691aa08" type="unittest">
    /// An index entry must be a relative path below the index, with `/` or `\`: `..`, an
    /// absolute path, a drive, a symbolic link out, a directory without a model (so no
    /// chain of indexes), none or two entries and an unknown key are refused.
    /// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn index_entries_stay_below() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path().join("repo");
        write(&top.join("sw/reqs/tyr-model.yaml"), MODEL);
        write(&d.path().join("outside/tyr-model.yaml"), MODEL);
        // Windows separators and `.` parts are fine.
        assert_eq!(parts(r"sw\reqs").unwrap(), ["sw", "reqs"]);
        assert_eq!(parts("./sw/reqs/").unwrap(), ["sw", "reqs"]);
        index(&top, &[r"sw\reqs"]);
        assert_eq!(
            read(&top.join(INDEX_NAME)).unwrap(),
            top.join("sw").join("reqs")
        );
        for bad in [
            "../outside",
            r"sw\..\..\outside",
            "/etc",
            r"\\server\share",
            r"C:\x",
            "C:x",
            ".",
            "",
        ] {
            let e = parts(bad).unwrap_err();
            assert!(
                e.message.contains("not a path below the index"),
                "{bad}: {e}"
            );
        }
        let fails = |entries: &[&str], text: &str| {
            index(&top, entries);
            let e = locate(&top).unwrap_err();
            assert!(e.message.contains(text), "{entries:?}: {e}");
        };
        fails(&["../outside"], "not a path below the index");
        fails(
            &["sw"],
            "holds no tyr-model.yaml (`tyr -C sw init` starts one)",
        );
        fails(&["missing"], "holds no tyr-model.yaml");
        fails(&[], "names no project");
        fails(&["sw/reqs", "sw/reqs"], "names 2 projects");
        // A chain: the target holds an index, not a model.
        index(&top.join("sw"), &["reqs"]);
        fails(&["sw"], "holds no tyr-model.yaml");
        write(&top.join(INDEX_NAME), "projects: [sw/reqs]\nversion: 2\n");
        let e = locate(&top).unwrap_err();
        assert!(e.message.contains("a newer tyr"), "{e}");
        write(&top.join(INDEX_NAME), "projects:\n  - {path: sw/reqs}\n");
        assert!(locate(&top).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.path().join("outside"), top.join("link")).unwrap();
            fails(&["link"], "through a symbolic link");
            let e = target(&top, "link/new/sub").unwrap_err();
            assert!(e.message.contains("through a symbolic link"), "{e}");
        }
    }

    /// <tyr-item id="daf3ccc1-6b45-462c-a27e-637aa1d2d92f" type="unittest">
    /// Without a model, the error names up to three projects at most three directories
    /// below, the shallowest first, skipping what `.gitignore` excludes, hidden
    /// directories, `target`, `node_modules` and a project's own sub-directories, with the
    /// `tyr -C` and `tyr init --index` commands for the first.
    /// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_model_names_projects_below() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        let e = locate(top).unwrap_err();
        assert!(e.message.ends_with("(`init` creates one)"), "{e}");
        for p in [
            "a/b/c/d",
            "ignored/p",
            "target/p",
            "x/node_modules/p",
            ".hidden/p",
            "sw/reqs",
            "sw/reqs/nested",
        ] {
            write(&top.join(p).join("tyr-model.yaml"), MODEL);
        }
        write(&top.join(".gitignore"), "/ignored/\n");
        assert_eq!(projects_below(top), ["sw/reqs"]);
        let e = locate(top).unwrap_err();
        assert!(
            e.message.contains(
                "(`init` creates one). A project lies below, in sw/reqs: open it with \
                 `tyr -C sw/reqs check`, or write tyr-index.yaml to open it from here with \
                 `tyr init --index sw/reqs`"
            ),
            "{e}"
        );
        for p in ["a/b/c", "m", "n/o", "q"] {
            write(&top.join(p).join(".tyr-model.yaml"), MODEL);
        }
        assert_eq!(projects_below(top), ["m", "q", "n/o"]);
        let e = locate(top).unwrap_err();
        assert!(
            e.message
                .contains("Projects lie below, in m, q, n/o: open one with `tyr -C m check`")
        );
    }

    /// <tyr-item id="98dabd8a-efb1-4166-99ea-345ec6558cf9" type="unittest">
    /// A workspace opened through an index looks up relative paths under the project
    /// root, then where it was opened, then where the program started; at the root
    /// (MCP) only there; and it keys the project as `-C` the project's directory does.
    /// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn opened_through_an_index_as_with_c() {
        use crate::api::{Access, Workspace};
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        write(&top.join("sw/reqs/tyr-model.yaml"), MODEL);
        index(top, &["sw/reqs"]);
        let root = top.join("sw/reqs");
        let ws = Workspace::open(top, Access::ReadOnly).unwrap();
        assert_eq!(ws.cwd(), root);
        assert_eq!(ws.bases(), [root.as_path(), top]);
        let shell = top.join("elsewhere");
        let ws = ws.with_shell_dir(shell.clone());
        assert_eq!(ws.bases(), [root.as_path(), top, shell.as_path()]);
        assert_eq!(
            ws.clone().with_shell_dir(top.to_path_buf()).bases(),
            [root.as_path(), top]
        );
        assert_eq!(ws.clone().at_root().bases(), [root.as_path()]);
        let direct = Workspace::open(&root, Access::ReadOnly).unwrap();
        assert_eq!(direct.bases(), [root.as_path()]);
        assert_eq!(
            crate::lock::root_key(&ws.project().model.root),
            crate::lock::root_key(&direct.project().model.root)
        );
        assert_eq!(ws.project().model.index, Some(top.join(INDEX_NAME)));
        assert_eq!(direct.project().model.index, None);
    }
}
