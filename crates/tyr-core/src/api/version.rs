//! The project as another version holds it, for `tyr report` to check and count it with
//! the same code as the working tree (ADR 0041): the working tree's files, each file that
//! differs read as that version has it, the model too when it changed. A changed ignore
//! file (`.gitignore`, `.tyrignore`) could change which files are scanned: the version is
//! then written out whole from version control and scanned there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::stamp::ModelStamp;
use super::{External, ExternalState, LoadTiming, Loaded, Snapshot, Workspace, load_externals};
use crate::Result;
use crate::graph::{Cross, Graph};
use crate::model::Model;
use crate::scan::{Keep, Project};
use crate::vcs::{FileStatus, Vcs};

/// A version of the project: its snapshot (`None` when its model does not load there),
/// what names it, and what could not be read as it was.
pub(super) struct At {
    pub snapshot: Option<Snapshot>,
    /// The model as that version has it, or why it does not load.
    pub model: std::result::Result<ModelStamp, String>,
    /// Each external project's commit at that version, where it is known, by id.
    pub externals: Vec<(String, Option<String>)>,
    pub notes: Vec<String>,
}

/// The project of `ws` and its externals as revision `rev` of `vcs` (the project's version
/// control) holds them.
pub(super) fn at(ws: &Workspace, vcs: &dyn Vcs, rev: &str) -> Result<At> {
    let snap = ws.snapshot();
    let mut notes = Vec::new();
    let project = match project_at(&snap.project.model, vcs, rev, &mut notes)? {
        Ok(p) => p,
        Err(why) => {
            return Ok(At {
                snapshot: None,
                model: Err(why),
                externals: Vec::new(),
                notes,
            });
        }
    };
    let model = ModelStamp {
        file: project.model.rel_path(&project.model.model_path),
        sha256: project.model.sha256.clone(),
    };
    let own_repository = std::cell::OnceCell::new();
    let mut externals = Vec::new();
    let mut commits = Vec::new();
    // A project that this version's model lists and that is not loaded for the one here (no
    // longer listed, listed with another place): its links may cover items at this version.
    let loaded = |id: &str| (snap.externals.iter()).any(|e| e.id == id && e.loaded().is_some());
    let more = match (project.model.externals.iter()).all(|x| loaded(&x.id)) {
        true => Vec::new(),
        false => {
            let texts = Default::default();
            load_externals(
                &project.model,
                ws.locations(),
                &texts,
                Keep::Nothing,
                Default::default(),
            )?
        }
    };
    let more: Vec<&External> = more.iter().filter(|e| !loaded(&e.id)).collect();
    let kept = (snap.externals.iter()).filter(|e| !more.iter().any(|m| m.id == e.id));
    for e in kept.chain(more.iter().copied()) {
        let (state, commit) = match &e.state {
            ExternalState::Loaded(l) => {
                let (project, commit) =
                    external_at(ws, vcs, rev, &e.id, &l.project, &own_repository, &mut notes)?;
                let loaded = match project {
                    Some(project) => {
                        let graph = Arc::new(Graph::new(&project));
                        let project = Arc::new(project);
                        Loaded { project, graph }
                    }
                    None => l.clone(),
                };
                (ExternalState::Loaded(loaded), commit)
            }
            ExternalState::Unavailable(why) => (ExternalState::Unavailable(why.clone()), None),
        };
        commits.push((e.id.clone(), commit));
        externals.push(External {
            id: e.id.clone(),
            direct: e.direct,
            location: e.location.clone(),
            state,
        });
    }
    // A project taken as it is now is said once: its own note covers the definitions
    // taken from it (ADR 0048).
    crate::model::shared::said_once(&mut notes);
    Ok(At {
        snapshot: Some(snapshot(project, externals)),
        model: Ok(model),
        externals: commits,
        notes,
    })
}

/// A snapshot of `project` and its `externals`, linked.
fn snapshot(project: Project, externals: Vec<External>) -> Snapshot {
    let graph = Arc::new(Graph::new(&project));
    let mut snap = Snapshot {
        project: Arc::new(project),
        graph,
        timing: LoadTiming::default(),
        externals,
        cross: Cross::default(),
        memo: Default::default(),
    };
    if !snap.externals.is_empty() {
        let cross = {
            let w = snap.world();
            Cross::new(&w.ids, &w.members)
        };
        snap.cross = cross;
    }
    snap
}

/// An external project as this project's version `rev` has it, with its commit there: in
/// this project's repository, at `rev`; in a repository of its own nested here (a git
/// submodule), at the commit `rev` records for it; elsewhere, at `rev` when its history has
/// the same commit. Otherwise it is taken as it is now (`None`), and a note says so.
fn external_at(
    ws: &Workspace,
    own: &dyn Vcs,
    rev: &str,
    id: &str,
    project: &Project,
    own_repository: &std::cell::OnceCell<Option<PathBuf>>,
    notes: &mut Vec<String>,
) -> Result<(Option<Project>, Option<String>)> {
    let model = &project.model;
    let as_now = |why: &str, notes: &mut Vec<String>| {
        notes.push(format!(
            "project '{id}': {why}; it is taken as it is now at {rev}"
        ));
        (None, None)
    };
    let vcs = match crate::vcs::open_external(&ws.project().model, model) {
        Ok(Some(v)) => v,
        Ok(None) => return Ok(as_now("it has no history", notes)),
        Err(e) => return Ok(as_now(&e.message, notes)),
    };
    let mine = own_repository.get_or_init(|| own.repository());
    let theirs = vcs.repository();
    let at = if mine.is_some() && theirs == *mine {
        rev.to_string()
    } else {
        let nested = relative(&ws.project().model.root, &model.root)
            .map(|p| own.nested_commit(rev, &p))
            .transpose()?
            .flatten();
        match nested {
            Some(c) => c,
            None => {
                let here = own.show(rev)?.commit.id;
                match vcs.show(rev) {
                    Ok(c) if c.commit.id == here => rev.to_string(),
                    _ => {
                        return Ok(as_now(
                            &format!(
                                "it is in another repository that this version does not name \
                                 (`tyr report --base REV --project {id}` compares it in its own)"
                            ),
                            notes,
                        ));
                    }
                }
            }
        }
    };
    let commit = vcs.show(&at)?.commit.id;
    match project_at(model, vcs.as_ref(), &at, notes)? {
        Ok(p) => Ok((Some(p), Some(commit))),
        Err(why) => Ok(as_now(
            &format!("its model does not load there: {why}"),
            notes,
        )),
    }
}

/// `to` relative to `from`, with `/`, `../` where it lies outside; `None` when they share
/// no root (another drive).
fn relative(from: &Path, to: &Path) -> Option<String> {
    let canon = |p: &Path| crate::store::canonical(p).unwrap_or_else(|_| p.to_path_buf());
    let (from, to) = (canon(from), canon(to));
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); a.len() - common];
    parts.extend(
        b[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    Some(if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    })
}

/// The project of `model` as revision `rev` of `vcs` holds it, or why its model does not
/// load there.
pub(crate) fn project_at(
    model: &Model,
    vcs: &dyn Vcs,
    rev: &str,
    notes: &mut Vec<String>,
) -> Result<std::result::Result<Project, String>> {
    let changes = vcs.changed(rev, None)?;
    let model_rel = model.rel_path(&model.model_path);
    // A model that takes definitions is read at the version too: they may differ there
    // (ADR 0048).
    let model_text = match changes.iter().any(|c| c.path == model_rel) || !model.taken.is_empty() {
        true => match vcs.read_at(Some(rev), &model_rel)? {
            Some(t) => Some(t),
            None => return Ok(Err(format!("{rev} has no {model_rel}"))),
        },
        false => None,
    };
    let at_model = match &model_text {
        Some(t) => match Model::from_str_at(t, &model.root, &model.model_path, vcs, rev) {
            Ok(m) => {
                notes.extend(m.taken_notes.iter().cloned());
                m
            }
            Err(e) => return Ok(Err(e.message)),
        },
        None => model.clone(),
    };
    let ignores = |p: &str| {
        let name = p.rsplit('/').next().unwrap_or(p);
        name == ".gitignore" || name == ".tyrignore"
    };
    if changes.iter().any(|c| ignores(&c.path)) {
        notes.push(format!(
            "the ignore files differ at {rev}: it was read whole from version control"
        ));
        return written_out(model, at_model, vcs, rev).map(Ok);
    }
    let mut over: HashMap<String, Option<String>> = HashMap::new();
    let mut extra = Vec::new();
    for c in changes {
        crate::stop::here();
        let text = || -> Result<Option<String>> {
            match c.old.as_deref() {
                Some(h) => vcs.read_content(h),
                None => vcs.read_at(Some(rev), &c.path),
            }
        };
        match c.status {
            FileStatus::Added => {
                over.insert(c.path, None);
            }
            FileStatus::Modified => {
                let t = text()?;
                over.insert(c.path, t);
            }
            FileStatus::Deleted => {
                if super::history::in_project(&at_model, &c.path)
                    && let Some(t) = text()?
                {
                    extra.push((c.path, t));
                }
            }
        }
    }
    // A file here that the version does not hold, though version control did not name it
    // as added (one it ignores, as `.git/info/exclude` says, and the walk does not): absent
    // there.
    let known = vcs.files_at(rev)?;
    crate::stop::here();
    Ok(Ok(Project::scan_overlaid(
        at_model,
        &over,
        &extra,
        known.as_ref(),
    )))
}

/// The project as `rev` has it, written out whole into a directory of its own and scanned
/// there, then given `at_model` (rooted at the project's root, as the version's other
/// parts are named): for a version whose ignore files differ.
fn written_out(model: &Model, at_model: Model, vcs: &dyn Vcs, rev: &str) -> Result<Project> {
    crate::stop::here();
    let dir = crate::store::Scratch::new("tyr-report")?;
    let root = vcs.export(rev, dir.path())?;
    crate::stop::here();
    let rel = model.rel_path(&model.model_path);
    let text = (crate::store::read_utf8(&root.join(&rel)).ok().flatten()).unwrap_or_default();
    // Its externals are found from the project's own directory, not the copy's.
    let repositories = crate::model::shared::Repositories::new(vcs);
    let mut sources = crate::model::shared::AtRevision::new(&repositories, rev);
    sources.stands_for = Some((root.clone(), model.root.clone()));
    let there = Model::from_str_with(&text, &root, &root.join(&rel), &sources)?;
    // Kept whole, with the text: the check reads plain keys from it, not from the files
    // here.
    let mut project = Project::scan_with(there, Keep::Whole);
    project.model = at_model;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::disk::tests::brake;
    use crate::model::Model;
    use crate::scan::Project;

    fn git(dir: &Path, args: &[&str]) -> String {
        let o = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}");
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    }

    fn edit(root: &Path, file: &str, from: &str, to: &str) {
        let p = root.join(file);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(from), "{file} has no '{from}'");
        std::fs::write(p, text.replacen(from, to, 1)).unwrap();
    }

    /// What a scan found, without the absolute paths: items, documents, files.
    fn seen(p: &Project) -> Vec<String> {
        let mut out: Vec<String> = (p.items.iter())
            .map(|i| {
                format!(
                    "{} {} {}:{}-{} {:?} {} {:?} {:?} {}",
                    i.id,
                    i.item_type,
                    i.file,
                    i.line,
                    i.end_line,
                    i.fields,
                    i.obsolete,
                    i.links,
                    i.title,
                    i.hash()
                )
            })
            .collect();
        out.extend(p.docs.iter().map(|d| format!("doc {}", d.key)));
        out.extend(
            p.diagnostics
                .iter()
                .map(|d| format!("{}:{} {}", d.file, d.line, d.message)),
        );
        out.sort();
        out
    }

    fn checkout(repo: &Path, rev: &str, to: &Path) -> Project {
        let _ = std::fs::remove_dir_all(to);
        git(
            repo.parent().unwrap(),
            &["clone", "-q", repo.to_str().unwrap(), to.to_str().unwrap()],
        );
        git(to, &["checkout", "-q", rev]);
        Project::scan(Model::load(&to.join("tyr-model.yaml")).unwrap())
    }

    /// <tyr-item id="80ffb929-be05-452d-afe8-18bc2ad91aa7" type="unittest">
    /// Base overlay is a scan of the base: the head's files with those that differ read at
    /// the base (added ones left out, removed ones read back, the model at the base) find
    /// what a scan of a checkout of the base finds, also beside a new file git ignores
    /// (`.git/info/exclude`) and the walk reads; with an ignore file changed, the version
    /// written out whole does.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn base_overlay_is_a_scan_of_the_base() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let (tmp, root) = brake();
        let p = root.as_path();
        let sys = "requirements/system/brake.md";
        let sw = "requirements/software/brake-sw.md";
        git(p, &["init", "-q"]);
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "First"]);
        let first = git(p, &["rev-parse", "HEAD"]);

        // Second: a reworded item, a file removed, a new file, a field in the model.
        edit(
            p,
            sys,
            "when the driver presses the brake pedal",
            "within 50 ms of a press",
        );
        let overview = std::fs::read_to_string(p.join("requirements/overview.md")).unwrap();
        std::fs::remove_file(p.join("requirements/overview.md")).unwrap();
        std::fs::write(
            p.join("requirements/extra.md"),
            "# Extra\n\n```xml tyr\n<tyr-item id=\"0b4d1c52-8f0e-4c7a-9d36-2a5be0f0c111\" type=\"sys_req\" asil=\"A\">\n```\n\n### Extra\n\nThe controller shall log.\n\n```xml tyr\n</tyr-item>\n```\n",
        )
        .unwrap();
        edit(p, "tyr-model.yaml", "vcs: git", "vcs: git\n# a comment");
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "Second"]);

        // Not committed: another edit, the removed file back under a new name.
        edit(
            p,
            sw,
            "Pedal to actuator latency",
            "Pedal to actuator delay",
        );
        std::fs::write(p.join("requirements/again.md"), &overview).unwrap();

        let head = Model::load(&p.join("tyr-model.yaml")).unwrap();
        let vcs = crate::vcs::open(&head, p).unwrap();
        let other = tmp.path().join("checkout");
        for rev in [first.as_str(), "HEAD"] {
            let mut notes = Vec::new();
            let at = super::project_at(&head, &*vcs, rev, &mut notes)
                .unwrap()
                .unwrap();
            assert_eq!(seen(&at), seen(&checkout(p, rev, &other)), "at {rev}");
            assert!(notes.is_empty(), "{notes:?}");
        }

        // A new file that git ignores by `.git/info/exclude`, which the walk does not
        // read: absent at the base all the same.
        std::fs::write(p.join(".git/info/exclude"), "requirements/excluded.md\n").unwrap();
        std::fs::write(p.join("requirements/excluded.md"), &overview).unwrap();
        let mut notes = Vec::new();
        let at = super::project_at(&head, &*vcs, "HEAD", &mut notes)
            .unwrap()
            .unwrap();
        assert_eq!(seen(&at), seen(&checkout(p, "HEAD", &other)), "excluded");
        std::fs::remove_file(p.join("requirements/excluded.md")).unwrap();

        // An ignore file changed since: the version is written out whole.
        std::fs::write(p.join(".gitignore"), "requirements/extra.md\n").unwrap();
        git(p, &["add", ".gitignore"]);
        git(p, &["commit", "-qm", "Third"]);
        let mut notes = Vec::new();
        let at = super::project_at(&head, &*vcs, &first, &mut notes)
            .unwrap()
            .unwrap();
        assert_eq!(seen(&at), seen(&checkout(p, &first, &other)));
        assert!(notes[0].contains("the ignore files differ"), "{notes:?}");
    }
}
