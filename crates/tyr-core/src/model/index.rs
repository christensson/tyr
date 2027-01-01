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
use crate::shell::Word;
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
        .filter(|p| crate::store::is_file(p))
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

/// [`locate_plain`], and where no model is found, the error names projects found below
/// ([`projects_below`]) with the commands that open them: for an error that is shown.
pub fn locate(start: &Path) -> Result<Found> {
    locate_plain(start).map_err(|e| match e.kind {
        crate::ErrorKind::NotFound => {
            let start = std::path::absolute(start).unwrap_or_else(|_| start.to_path_buf());
            let mut msg = e.message;
            msg.push_str(&below_hint(&start, &projects_below(&start)));
            err!(Model, "{msg}")
        }
        _ => e,
    })
}

/// Walk up from `start` to the first directory holding a model file or an index, and
/// return the model file it opens. A directory holding both is an error; finding none is
/// a `NotFound` error without looking below (for a caller that drops it).
pub fn locate_plain(start: &Path) -> Result<Found> {
    let start = std::path::absolute(start)
        .map_err(|e| err!(Io, "cannot resolve {}: {e}", start.display()))?;
    let mut dir = Some(start.as_path());
    while let Some(d) = dir {
        let model = model_in(d)?;
        let index = d.join(INDEX_NAME);
        match (model, crate::store::is_file(&index)) {
            (Some(m), true) => bail!(
                Model,
                "both {} and {INDEX_NAME} exist in {}; keep only one: a directory holds a \
                 project or names one below it",
                m.file_name().unwrap_or_default().to_string_lossy(),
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
    bail!(
        NotFound,
        "no {} found in {} or any parent directory (`init` creates one)",
        MODEL_NAMES[0],
        start.display()
    )
}

/// How long a model file that is not there is waited for before it counts as gone: git
/// removes the file and writes it anew when a switch changes it.
const BACK_WITHIN: std::time::Duration = std::time::Duration::from_millis(200);

#[cfg(test)]
thread_local! {
    /// Runs once, when a model file is waited for (a test puts it back).
    pub(crate) static MISSED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = Default::default();
}

/// The model file of a project that was opened, `was`, as it is named in its folder now: in
/// that folder itself, never above it, where another project may lie. Without one the error
/// says what is gone ([`crate::Error::gone`]), with `patient` only when it is not back in a
/// moment.
pub fn still_in(was: &Path, patient: bool) -> Result<PathBuf> {
    let root = was.parent().unwrap_or(Path::new("."));
    let until = std::time::Instant::now() + BACK_WITHIN;
    loop {
        if let Some(file) = model_in(root)? {
            return Ok(file);
        }
        if !patient || std::time::Instant::now() >= until {
            break;
        }
        #[cfg(test)]
        if let Some(f) = MISSED.take() {
            f();
        }
        std::thread::sleep(BACK_WITHIN / 10);
    }
    let gone = |what, message| {
        Err(crate::Error {
            gone: Some(what),
            ..crate::Error::new(crate::ErrorKind::Model, message)
        })
    };
    let name = was.file_name().unwrap_or_default().to_string_lossy();
    if !crate::store::is_dir(root) {
        return gone(
            crate::Gone::Folder,
            format!(
                "the folder {} is gone (deleted, moved, or not in this branch)",
                root.display()
            ),
        );
    }
    gone(
        crate::Gone::Model,
        format!(
            "{name} is gone from {}; put it back, from version control if it is there",
            root.display()
        ),
    )
}

/// `path` as a command typed where the program runs takes it: relative to the working
/// directory when below it, else whole; quoted when it holds a space.
fn typed(path: &Path) -> Word {
    let cwd = std::env::current_dir().ok();
    let p = match cwd.as_deref().and_then(|c| path.strip_prefix(c).ok()) {
        Some(r) if !r.as_os_str().is_empty() => r
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        _ => path.display().to_string(),
    };
    quoted(&p)
}

fn quoted(p: &str) -> Word {
    crate::shell::word(p, spaced)
}

/// `p` in quotes when it holds a space.
fn spaced(p: &str) -> String {
    match p.contains(char::is_whitespace) {
        true => format!("\"{p}\""),
        false => p.to_string(),
    }
}

/// Read the index file `index` and return the directory of the project it names.
pub fn read(index: &Path) -> Result<PathBuf> {
    let text = crate::store::read_string(index)
        .map_err(|e| err!(Io, "cannot read {}: {e}", index.display()))?;
    let raw: RawIndex = serde_saphyr::from_str(&text).map_err(|e| {
        use crate::scan::yaml_conflict::{AGAIN, told};
        if let Some(said) = told(&index.display().to_string(), &text) {
            return err!(Model, "{said}{AGAIN}");
        }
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
            "{} names {} projects; this tyr opens one: keep one, or open another: \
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
            "{}",
            crate::hint!(
                "{} names {entry}, which holds no {} (`tyr -C {} init` starts one)",
                index.display(),
                MODEL_NAMES[0],
                typed(&target)
            )
        );
    }
    if crate::store::is_file(&target.join(INDEX_NAME)) {
        bail!(
            Model,
            "{} names {entry}, which holds both a model and {INDEX_NAME}; keep only the model",
            index.display()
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
    // The nearest part that is there, a symbolic link that leads nowhere too.
    let existing = target.ancestors().find(|p| crate::store::present(p));
    let real = existing.map(crate::store::canonical);
    if matches!(real, Some(Err(_))) {
        bail!(
            Model,
            "'{entry}' leads through a symbolic link that cannot be followed; the project \
             must lie below the index"
        );
    }
    if let (Some(Ok(real)), Ok(top)) = (real, crate::store::canonical(dir))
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
    let mut walk = crate::store::walk_down(start, BELOW_DEPTH);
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
        e.path() == top
            || parent == top
            || MODEL_NAMES
                .iter()
                .all(|n| !crate::store::is_file(&parent.join(n)))
    });
    let mut found: Vec<(usize, String)> = Vec::new();
    for e in walk.build().flatten() {
        if e.depth() == 0
            || MODEL_NAMES
                .iter()
                .all(|n| !crate::store::is_file(&e.path().join(n)))
        {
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

/// The sentences the no-model error adds about the projects found below `start`.
fn below_hint(start: &Path, projects: &[String]) -> String {
    let Some(first) = projects.first() else {
        return String::new();
    };
    let list: Vec<String> = projects.iter().map(|p| spaced(p)).collect();
    let c = typed(&start.join(first));
    let p = quoted(first);
    if projects.len() == 1 {
        crate::hint!(
            ". A project lies below, in {}: open it with `tyr -C {} check`, or write \
             {INDEX_NAME} to open it from here with `tyr init --index {}`",
            list[0],
            c,
            p
        )
    } else {
        crate::hint!(
            ". Projects lie below, in {}: open one with `tyr -C {} check`, or write \
             {INDEX_NAME} to open one from here with `tyr init --index {}`",
            list.join(", "),
            c,
            p
        )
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
    /// absolute path, a drive, a symbolic link out or leading nowhere, a directory without
    /// a model (so no chain of indexes) or with an index too, none or two entries and an
    /// unknown key are refused.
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
        // The command names the directory as typed where the program runs.
        let sw = typed(&top.join("sw")).or_why();
        fails(
            &["sw"],
            &format!("holds no tyr-model.yaml (`tyr -C {sw} init` starts one)"),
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
            // A link that leads nowhere yet.
            std::os::unix::fs::symlink(d.path().join("not-yet"), top.join("dangling")).unwrap();
            let e = target(&top, "dangling/sub").unwrap_err();
            assert!(e.message.contains("cannot be followed"), "{e}");
        }
        // The target holds an index beside its model.
        index(&top.join("sw/reqs"), &["x"]);
        fails(&["sw/reqs"], "holds both a model and tyr-index.yaml");
    }

    /// <tyr-item id="daf3ccc1-6b45-462c-a27e-637aa1d2d92f" type="unittest">
    /// Without a model, the error names up to three projects at most three directories
    /// below, the shallowest first, skipping what `.gitignore` excludes, hidden
    /// directories, `target`, `node_modules` and a project's own sub-directories, with the
    /// `tyr -C` and `tyr init --index` commands for the first (paths as typed where the
    /// program runs); a caller that drops the error does not look.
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
        assert_eq!(e.kind, crate::ErrorKind::Model);
        let c = typed(&top.join("sw/reqs")).or_why();
        assert!(
            e.message.contains(&format!(
                "(`init` creates one). A project lies below, in sw/reqs: open it with \
                 `tyr -C {c} check`, or write tyr-index.yaml to open it from here with \
                 `tyr init --index sw/reqs`"
            )),
            "{e}"
        );
        // A caller that drops the error does not look below.
        let e = locate_plain(top).unwrap_err();
        assert!(e.message.ends_with("(`init` creates one)"), "{e}");
        for p in ["a/b/c", "m", "n/o", "q"] {
            write(&top.join(p).join(".tyr-model.yaml"), MODEL);
        }
        assert_eq!(projects_below(top), ["m", "q", "n/o"]);
        let e = locate(top).unwrap_err();
        let c = typed(&top.join("m")).or_why();
        assert!(e.message.contains(&format!(
            "Projects lie below, in m, q, n/o: open one with `tyr -C {c} check`"
        )));
        write(&top.join("a b/tyr-model.yaml"), MODEL);
        assert_eq!(
            below_hint(top, &["a b".into()])[..33],
            *". A project lies below, in \"a b\":"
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
