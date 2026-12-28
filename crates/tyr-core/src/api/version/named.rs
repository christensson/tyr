//! The version of another project that the model names (`version:` under `externals`,
//! ADR 0058), and what the copy found here is against it: compared by the content of the
//! files that hold tags, so that a commit that touches none of them is no other version.
//!
//! It is found when a snapshot is made and kept with it: `check` reads nothing outside.
//! What it was found for is kept too ([`Judged::stands`]), so that it is found again only
//! for a project read again, or when a tag or commit may have come or moved.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use schemars::JsonSchema;
use serde::Serialize;

use crate::Result;
use crate::api::External;
use crate::api::shared::Round;
use crate::model::Model;
use crate::scan::Project;
use crate::vcs::{FileStatus, Named, Vcs, VcsKind};

/// What the copy of a project is against the version named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CopyIs {
    /// No file with tyr tags, nor the model, differs from that version.
    Same,
    Differs,
    /// Its history has no such version.
    Lacks,
    /// Not known: `problem` says why.
    NotCompared,
}

/// The version of another project the model names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NamedVersion {
    /// As the model writes it: a tag or a commit.
    pub name: String,
    /// The commit it names in the copy found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// What the copy found is against it.
    pub copy: CopyIs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl NamedVersion {
    /// Whether the copy is another version, or one that is older, as far as can be told:
    /// what is wrong with a link into it may be the copy's fault.
    pub fn first_get_it(&self) -> bool {
        matches!(self.copy, CopyIs::Differs | CopyIs::Lacks)
    }

    /// What was read of the project is against it, in words for a list: `version v2.0`,
    /// `not version v2.0, which the model names`.
    pub fn words(&self) -> String {
        let name = &self.name;
        match self.copy {
            CopyIs::Same => format!("version {name}"),
            CopyIs::Differs => format!("not version {name}, which the model names"),
            CopyIs::Lacks => format!("without version {name}, which the model names"),
            CopyIs::NotCompared => {
                format!("not compared with version {name}, which the model names")
            }
        }
    }

    /// What `check` warns of for project `id`; nothing when the copy is that version. Names
    /// no path and no commit of this machine: `tyr projects` does.
    pub fn warning(&self, id: &str) -> Option<String> {
        let name = &self.name;
        Some(match (self.copy, &self.problem) {
            (CopyIs::Same, _) => return None,
            (CopyIs::Differs, _) => format!(
                "project '{id}': the copy here is not version {name}, which this model names: links and \
                 values are judged against other texts. Get that version (`tyr projects` shows \
                 where the copy is and its commit), or name the one you mean under `externals`"
            ),
            (CopyIs::Lacks, why) => format!(
                "project '{id}': the copy here has no version {name}, which this model names, so \
                 links and values may be judged against other texts: {}. Fetch that version \
                 (`tyr projects` shows where the copy is and its commit)",
                why.as_deref().unwrap_or("it is probably older")
            ),
            (CopyIs::NotCompared, why) => format!(
                "project '{id}': whether the copy here is version {name}, which this model names, \
                 is not known: {}",
                why.as_deref().unwrap_or("it cannot be compared")
            ),
        })
    }
}

/// The version `model` names of its external `id`. Of the opened project's model: another's
/// says what that one needs.
pub fn of<'a>(model: &'a Model, id: &str) -> Option<&'a str> {
    (model.externals.iter().find(|d| d.id == id))?
        .version
        .as_deref()
}

/// [`NamedVersion`], and what it was found for.
#[derive(Clone)]
pub struct Judged {
    pub named: NamedVersion,
    /// The project it was found for, as it was read.
    project: Weak<Project>,
    /// The version control asked for, as the opened project's model sets it.
    own: Option<VcsKind>,
    /// Where a tag or commit comes and moves, with the times from before it was looked for.
    names: Vec<(PathBuf, Option<SystemTime>)>,
}

impl Judged {
    /// What `project` is against its version `name`, as it is now or at commit `at` of its
    /// history. `own`: the version control the opened project's model sets.
    pub fn of(
        own: Option<VcsKind>,
        name: &str,
        project: &Arc<Project>,
        at: Option<&str>,
    ) -> Judged {
        let mut names = Vec::new();
        let named = match find(own, name, project, at, &mut names) {
            Ok(n) => n,
            Err(e) => not_compared(name, e.message),
        };
        Judged {
            named,
            project: Arc::downgrade(project),
            own,
            names,
        }
    }

    /// Whether it holds for `project` and `name` still.
    fn stands(&self, own: Option<VcsKind>, name: &str, project: &Arc<Project>) -> bool {
        // The weak reference keeps the address from being used again.
        std::ptr::eq(self.project.as_ptr(), Arc::as_ptr(project))
            && self.named.name == name
            && self.own == own
            && (self.names.iter()).all(|(p, t)| crate::store::modified(p) == *t)
    }
}

/// Whether what was found of one of `externals` does not stand any more.
pub(in crate::api) fn moved(model: &Model, externals: &[External]) -> bool {
    (externals.iter()).any(|e| match (&e.version, of(model, &e.id), e.loaded()) {
        (Some(j), Some(name), Some(l)) => !j.stands(model.vcs, name, &l.project),
        _ => false,
    })
}

/// The versions `model` names of `externals`, found again where they don't stand: in a
/// `round` once for each copy and version, however many projects name it. Whether one is
/// another than before; `None` when all stood.
pub(in crate::api) fn judge(
    model: &Model,
    externals: &mut [External],
    round: Option<&Round>,
) -> Option<bool> {
    let mut found = None;
    for e in externals {
        let name = of(model, &e.id);
        let now = match (name, e.loaded()) {
            (Some(name), Some(l)) => {
                if (e.version.as_ref()).is_some_and(|j| j.stands(model.vcs, name, &l.project)) {
                    continue;
                }
                let known =
                    round.and_then(|r| r.judged(&|j| j.stands(model.vcs, name, &l.project)));
                Some(known.unwrap_or_else(|| {
                    let j = Judged::of(model.vcs, name, &l.project, None);
                    if let Some(r) = round {
                        r.keep_judged(j.clone());
                    }
                    j
                }))
            }
            _ if e.version.is_none() => continue,
            _ => None,
        };
        let other = now.as_ref().map(|j| &j.named) != e.version.as_ref().map(|j: &Judged| &j.named);
        e.version = now;
        found = Some(found.unwrap_or(false) || other);
    }
    found
}

fn not_compared(name: &str, why: String) -> NamedVersion {
    NamedVersion {
        name: name.to_string(),
        commit: None,
        copy: CopyIs::NotCompared,
        problem: Some(why),
    }
}

fn find(
    own: Option<VcsKind>,
    name: &str,
    project: &Project,
    at: Option<&str>,
    names: &mut Vec<(PathBuf, Option<SystemTime>)>,
) -> Result<NamedVersion> {
    let model = &project.model;
    if model.vcs.or(own).is_none() {
        let why = "neither its model nor this one sets `vcs: git`";
        return Ok(not_compared(name, why.into()));
    }
    let Some(vcs) = crate::vcs::open_if_there(own, model)? else {
        // Where it would be, for one made later.
        *names = crate::vcs::watch_state(&[model.root.join(".git")]);
        return Ok(not_compared(
            name,
            "the copy is not in a git repository".into(),
        ));
    };
    *names = crate::vcs::watch_state(&vcs.naming_paths(name));
    let commit = match vcs.named(name)? {
        Named::Commit(id) => id,
        Named::Moves => {
            return Ok(not_compared(
                name,
                format!("'{name}' can move, as a branch does: name a tag or a commit"),
            ));
        }
        Named::Missing { shallow } => {
            return Ok(NamedVersion {
                name: name.to_string(),
                commit: None,
                copy: CopyIs::Lacks,
                problem: shallow.then(|| {
                    "it is a shallow clone, which holds only a part of the history".into()
                }),
            });
        }
    };
    let same = at == Some(commit.as_str()) || same_texts(project, &*vcs, &commit, at)?;
    Ok(NamedVersion {
        name: name.to_string(),
        commit: Some(commit),
        copy: match same {
            true => CopyIs::Same,
            false => CopyIs::Differs,
        },
        problem: None,
    })
}

/// Files that say what a scan leaves out.
const IGNORE_FILES: [&str; 2] = [".gitignore", ".tyrignore"];

/// Whether `project`, read as it is now or at commit `at`, holds the texts that commit
/// `version` has: its model, and every file with a tag in one of the two, line ends aside.
fn same_texts(project: &Project, vcs: &dyn Vcs, version: &str, at: Option<&str>) -> Result<bool> {
    let model = &project.model;
    let model_file = model.rel_path(&model.model_path);
    let known = |p: &str| (project.known_files.binary_search_by(|k| k.as_str().cmp(p))).is_ok();
    let in_project = |p: &str| crate::api::history::in_project(model, p);
    let tagged = |t: &Option<String>| t.as_deref().is_some_and(|t| t.contains("<tyr-"));
    let lines = |t: Option<String>| t.map(|t| t.replace("\r\n", "\n"));
    let mut ignores = false;
    let changes = vcs.differing(version, at)?;
    for c in &changes {
        crate::stop::here();
        let own = c.path == model_file;
        let name = c.path.rsplit('/').next().unwrap_or(&c.path);
        if !own && IGNORE_FILES.contains(&name) {
            ignores = true;
            continue;
        }
        if !own && !in_project(&c.path) {
            continue;
        }
        let then = match c.status {
            FileStatus::Added => None,
            _ => vcs.read_at(Some(version), &c.path)?,
        };
        if !own && !known(&c.path) && !tagged(&then) {
            continue;
        }
        let now = match c.status {
            FileStatus::Deleted => None,
            _ => vcs.read_at(at, &c.path)?,
        };
        if lines(then) != lines(now) {
            return Ok(false);
        }
    }
    // What the comparison does not name: a file here that version control ignores or does not
    // track yet, and one the version has that a sparse checkout left out.
    if let Some(there) = vcs.files_at(version)? {
        // A repository nested here (a submodule) stands there as one path.
        let nested = |f: &str| {
            let dir = (f.match_indices('/'))
                .map(|(i, _)| &f[..i])
                .find(|d| there.contains(*d));
            dir.is_some_and(|d| changes.iter().all(|c| c.path != d))
        };
        if (project.known_files.iter()).any(|f| !there.contains(f) && !nested(f)) {
            return Ok(false);
        }
        let mut dirs = HashSet::new();
        for f in there.iter().filter(|_| at.is_none()) {
            crate::stop::here();
            let path = model.root.join(f);
            // An ignore file here that is not in version control.
            let dir = f.rsplit_once('/').map_or("", |(d, _)| d);
            ignores |= dirs.insert(dir)
                && IGNORE_FILES.iter().any(|i| {
                    let at = [dir, i].join("/");
                    !there.contains(at.trim_start_matches('/'))
                        && crate::store::present(&path.with_file_name(i))
                });
            if model.file_type_for(&path).is_some()
                && !crate::store::present(&path)
                && in_project(f)
                && tagged(&vcs.read_at(Some(version), f)?)
            {
                return Ok(false);
            }
        }
    }
    // Other ignore files may leave out a file that is the same in both.
    if ignores {
        return Ok(
            match super::project_at(model, vcs, version, &mut Vec::new())? {
                Ok(then) => then.known_files == project.known_files,
                Err(_) => false,
            },
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use super::{CopyIs, NamedVersion};
    use crate::api::shared::{Round, Shared};
    use crate::api::{Access, Workspace};
    use crate::resolver::Locations;
    use crate::vcs::testing::{git, has_git};

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "aaaaaaaa-0000-4000-8000-000000000002";

    fn need(id: &str, key: &str, text: &str) -> String {
        format!("<tyr-item id=\"{id}\" type=\"need\" key=\"{key}\">\n{text}\n</tyr-item>\n\n")
    }

    const LIB: &str = "id: x/lib\nvcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  \
                       - name: need\n    fields:\n      \
                       - {name: key, type: string, unique: true}\n";

    /// A library with the versions `v1.0` and `v2.0` (an annotated tag), and `main`, which
    /// changed only a file without tags since; the project `name` that needs `version` of it.
    struct Two {
        _d: tempfile::TempDir,
        top: PathBuf,
    }

    impl Two {
        fn new() -> Two {
            let d = tempfile::tempdir().unwrap();
            let top = d.path().canonicalize().unwrap();
            let t = Two { _d: d, top };
            let lib = t.lib();
            std::fs::create_dir(&lib).unwrap();
            std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
            std::fs::write(lib.join(".gitattributes"), "* -text\n").unwrap();
            let both = |a: &str| need(A, "N-1", a) + &need(B, "N-2", "Beep.");
            std::fs::write(lib.join("n.md"), both("Stop in 5 s.")).unwrap();
            git(&lib, &["init", "-q"]);
            t.commit("one");
            git(&lib, &["tag", "v1.0"]);
            std::fs::write(lib.join("n.md"), both("Stop in 3 s.")).unwrap();
            t.commit("two");
            git(&lib, &["tag", "-a", "v2.0", "-m", "two"]);
            std::fs::write(lib.join("README.md"), "Read me.\n").unwrap();
            t.commit("readme");
            t
        }

        fn lib(&self) -> PathBuf {
            self.top.join("lib")
        }

        fn commit(&self, name: &str) {
            git(&self.lib(), &["add", "-A"]);
            git(&self.lib(), &["commit", "-qm", name]);
        }

        fn app(&self, name: &str, version: &str) -> PathBuf {
            let dir = self.top.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let model = format!(
                "id: x/{name}\nexternals:\n  - {{id: x/lib, path: ../lib, version: {version}}}\n\
                 items:\n  - name: req\n"
            );
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
            dir
        }

        fn against(&self, version: &str) -> NamedVersion {
            named(&open(&self.app("app", version)))
        }
    }

    fn open(dir: &Path) -> Workspace {
        Workspace::open(dir, Access::ReadOnly).unwrap()
    }

    fn named(ws: &Workspace) -> NamedVersion {
        (ws.snapshot().externals[0].version.as_ref())
            .expect("a version is named")
            .named
            .clone()
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c01" type="unittest">
    /// The copy of a project is the version named when no file with tags differs: whatever
    /// commit is out, whatever the line ends. A changed text, a file not tracked, one gone
    /// and one hidden from `git status` make it another; `problem` says why none is known.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_copy_is_compared_by_its_texts() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        let is = |v: &str| t.against(v).copy;
        assert_eq!((is("v2.0"), is("v1.0")), (CopyIs::Same, CopyIs::Differs));
        let id = git(&lib, &["rev-parse", "v1.0"]);
        assert_eq!(t.against("v1.0").commit.as_deref(), Some(id.trim()));
        // A commit by its id, whole or short, and as `git describe` writes it.
        let two = git(&lib, &["rev-parse", "v2.0^{commit}"]);
        for name in [two.trim(), &two[..9], &format!("v1.0-1-g{}", &two[..9])] {
            assert_eq!(is(&format!("\"{name}\"")), CopyIs::Same, "{name}");
        }

        let text = std::fs::read_to_string(lib.join("n.md")).unwrap();
        std::fs::write(lib.join("n.md"), text.replace('\n', "\r\n")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same, "line ends");
        std::fs::write(lib.join("n.md"), text.replace("3 s", "4 s")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a changed text");
        std::fs::remove_file(lib.join("n.md")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file gone");
        std::fs::write(lib.join("n.md"), &text).unwrap();
        let new = need("aaaaaaaa-0000-4000-8000-000000000003", "N-3", "Light.");
        std::fs::write(lib.join("new.md"), &new).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file not tracked");
        std::fs::write(lib.join(".git/info/exclude"), "new.md\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file git ignores");
        std::fs::write(lib.join("new.md"), "No tags.\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same, "a file without tags");
        std::fs::write(lib.join("tyr-model.yaml"), format!("{LIB}links: []\n")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "the model");
        std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
        // The same files in both, one of them left out by an ignore file.
        std::fs::write(lib.join(".tyrignore"), "n.md\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "an ignore file");
        std::fs::remove_file(lib.join(".tyrignore")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same);

        // A file left out of a sparse checkout is no change to git.
        git(&lib, &["update-index", "--skip-worktree", "n.md"]);
        std::fs::remove_file(lib.join("n.md")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a sparse checkout");
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c02" type="unittest">
    /// No match is claimed that was not checked: a branch, one that only the remote has, an
    /// unknown name, a shallow clone, a directory outside git and models without `vcs` each
    /// say what is known. A tag that moved names what it names now.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_cannot_be_compared_is_said() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        let says = |v: &str| {
            let n = t.against(v);
            let w = n.warning("x/lib").unwrap_or_default();
            assert!(!w.contains(&*t.top.to_string_lossy()), "{w}");
            (n.copy, w)
        };
        let (copy, w) = says("main");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("name a tag or a commit"), "{w}");
        let (copy, w) = says("v9");
        assert_eq!(copy, CopyIs::Lacks);
        assert!(w.contains("probably older"), "{w}");
        git(&lib, &["tag", "-f", "v2.0", "v1.0"]);
        assert_eq!(says("v2.0").0, CopyIs::Differs, "the tag moved");
        git(&lib, &["branch", "later"]);

        let old = t.top.join("whole");
        std::fs::rename(&lib, &old).unwrap();
        let url = format!("file://{}", old.to_string_lossy().replace('\\', "/"));
        let clone = [
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-single-branch",
            &url,
            "lib",
        ];
        git(&t.top, &clone);
        let (copy, w) = says("v1.0");
        // Its tags came with the branches, or not: never called the same.
        assert!(copy != CopyIs::Same, "{w}");
        let (copy, w) = says("\"0123456789\"");
        assert_eq!(copy, CopyIs::Lacks);
        assert!(w.contains("shallow clone"), "{w}");
        assert_eq!(says("later").0, CopyIs::NotCompared, "the remote's branch");

        std::fs::remove_dir_all(&lib).unwrap();
        std::fs::create_dir(&lib).unwrap();
        std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
        let (copy, w) = says("v2.0");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("not in a git repository"), "{w}");
        std::fs::write(lib.join("tyr-model.yaml"), LIB.replace("vcs: git\n", "")).unwrap();
        let (copy, w) = says("v2.0");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("sets `vcs: git`"), "{w}");
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c03" type="unittest">
    /// In one look of a server, projects that name one version of a shared copy have it
    /// compared once, and one that names another gets its own answer. Looking again runs no
    /// version control until a tag moves; one that names none runs none.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_shared_copy_is_compared_once_for_each_version() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let dirs: Vec<PathBuf> = (1..=4)
            .map(|n| t.app(&format!("app{n}"), if n == 4 { "v1.0" } else { "v2.0" }))
            .collect();
        let shared = Arc::new(Shared::default());
        let round = Round::new(&shared);
        let compared = || {
            let runs = crate::vcs::take_runs();
            (runs.iter())
                .filter(|r| r.iter().any(|a| a == "diff"))
                .count()
        };
        let _ = compared();
        let mut all: Vec<Workspace> = (dirs.iter())
            .map(|d| {
                let l = Locations::default();
                Workspace::open_shared(d, Access::ReadOnly, l, &round).unwrap()
            })
            .collect();
        assert_eq!(compared(), 2, "one comparison for each version");
        let copies: Vec<CopyIs> = all.iter().map(|ws| named(ws).copy).collect();
        assert_eq!(copies[..3], [CopyIs::Same; 3]);
        assert_eq!(copies[3], CopyIs::Differs);
        let p = |ws: &Workspace| ws.snapshot().externals[0].loaded().unwrap().project.clone();
        assert!(Arc::ptr_eq(&p(&all[0]), &p(&all[3])), "one copy");

        let round = Round::new(&shared);
        let _ = crate::vcs::take_runs();
        assert!(!all.iter_mut().any(|ws| ws.refresh_versions(Some(&round))));
        assert_eq!(crate::vcs::take_runs().len(), 0, "nothing moved");
        git(&t.lib(), &["tag", "-f", "v2.0", "v1.0"]);
        let other: Vec<bool> = (all.iter_mut())
            .map(|ws| ws.refresh_versions(Some(&round)))
            .collect();
        assert_eq!(other, [true, true, true, false]);
        assert_eq!(compared(), 1);
        assert_eq!(named(&all[0]).copy, CopyIs::Differs);

        let plain = t.top.join("plain");
        std::fs::create_dir(&plain).unwrap();
        let model =
            "id: x/plain\nexternals:\n  - {id: x/lib, path: ../lib}\nitems:\n  - name: req\n";
        std::fs::write(plain.join("tyr-model.yaml"), model).unwrap();
        let _ = crate::vcs::take_runs();
        let mut ws = open(&plain);
        assert!(!ws.refresh_versions(None));
        let _ = crate::check::check(&ws.snapshot().world());
        assert_eq!(crate::vcs::take_runs().len(), 0, "no version named");
    }
}
