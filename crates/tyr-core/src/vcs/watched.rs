//! What a long-running front end looks at to notice that a history changed: the files and
//! folders that version control writes then, found by running it once and looked at by their
//! times from then on. A look every 2 s starts no program (ADR 0030).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use super::{VcsKind, WatchPaths, git};
use crate::model::Model;

/// When each file or folder that shows a change of a history last changed (`None`: it does
/// not exist): another state than before means that the history changed.
pub type State = Vec<(PathBuf, Option<SystemTime>)>;

/// The projects looked at, each with where its history is.
#[derive(Clone, Default)]
pub struct Watched {
    at: BTreeMap<PathBuf, Repository>,
    asked: usize,
}

/// Where the history of one project is.
#[derive(Clone)]
struct Repository {
    kind: VcsKind,
    /// What on the disk says which repository it is: with another, the paths are found again.
    place: git::Place,
    paths: WatchPaths,
    /// The folders below [`WatchPaths::trees`] and those themselves, as they were listed.
    folders: State,
    /// When they were listed.
    listed: SystemTime,
}

impl Watched {
    /// The state of the history of each project of `models` that has version control. Version
    /// control is asked where it is only for a project not seen before, or whose repository may
    /// be another by now; and where it gave no answer, again at each `walk`.
    pub fn look<'m>(&mut self, models: impl IntoIterator<Item = &'m Model>, walk: bool) -> State {
        let mut was = std::mem::take(&mut self.at);
        let mut state = State::new();
        for model in models {
            let Some(kind) = model.vcs else { continue };
            if self.at.contains_key(&model.root) {
                continue;
            }
            // Before it is asked: a repository made meanwhile is found at the next look.
            let place = match kind {
                VcsKind::Git => git::place(&model.root),
            };
            let known = was.remove(&model.root).filter(|r| {
                r.kind == kind && r.place == place && !(walk && r.paths.files.is_empty())
            });
            let mut repository = known.unwrap_or_else(|| {
                self.asked += 1;
                let paths = super::open(model, &model.root).map(|v| v.watch_paths());
                Repository {
                    kind,
                    place,
                    paths: paths.unwrap_or_default(),
                    folders: State::new(),
                    listed: SystemTime::UNIX_EPOCH,
                }
            });
            state.extend(repository.state());
            self.at.insert(model.root.clone(), repository);
        }
        // Projects of one repository name the same files.
        state.sort();
        state.dedup_by(|a, b| a.0 == b.0);
        state
    }

    /// How often version control was asked where a repository is, for the front ends' tests.
    #[doc(hidden)]
    pub fn asked(&self) -> usize {
        self.asked
    }
}

impl Repository {
    fn state(&mut self) -> State {
        let time = |p: PathBuf| {
            let t = crate::store::modified(&p);
            (p, t)
        };
        let folders: State = (self.folders.iter().map(|(p, _)| time(p.clone()))).collect();
        // A folder made in the same tick as the listing does not show in the time.
        let fresh = |t: &Option<SystemTime>| crate::disk::racy(&t.map(|t| (t, 0)), self.listed);
        if folders.is_empty() || folders != self.folders || folders.iter().any(|(_, t)| fresh(t)) {
            self.list();
        }
        (self.paths.files.iter().cloned().map(time))
            .chain(self.folders.iter().cloned())
            .collect()
    }

    /// List the folders again, each with its time from before it was read.
    fn list(&mut self) {
        self.listed = SystemTime::now();
        self.folders.clear();
        let mut left = self.paths.trees.clone();
        while let Some(dir) = left.pop() {
            let time = crate::store::modified(&dir);
            left.extend(crate::store::folders_in(&dir));
            self.folders.push((dir, time));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::vcs::testing::{git, has_git};

    fn model(dir: &Path, vcs: &str) -> Model {
        let file = dir.join("tyr-model.yaml");
        std::fs::write(&file, format!("vcs: {vcs}\nitems:\n  - name: req\n")).unwrap();
        Model::load(&file).unwrap()
    }

    fn commit(dir: &Path) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    /// Two changes in one tick of the clock have the same time.
    fn tick() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a06" type="unittest">
    /// A look sees a commit, a file added to the index, a switched branch, a branch and a tag set
    /// or moved, also in a folder made since, packed refs and a fetch, in a clone and in a
    /// further work tree of it; and git is asked where the repository is for the first look
    /// alone. While nothing changes, two looks are the same.
    /// <tyr-link type="verifies" target="54fe6f2f-6a55-4bef-a6f7-04de25662adb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_history_is_followed_without_asking() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (origin, clone, tree) = (top.join("origin"), top.join("clone"), top.join("tree"));
        std::fs::create_dir_all(origin.join("p")).unwrap();
        model(&origin.join("p"), "git");
        git(&origin, &["init", "-q"]);
        commit(&origin);
        git(&top, &["clone", "-q", "origin", "clone"]);
        git(&clone, &["worktree", "add", "-q", "-b", "side", "../tree"]);
        for dir in [&clone, &tree] {
            let project = dir.join("p");
            let model = Model::load(&project.join("tyr-model.yaml")).unwrap();
            let mut watched = Watched::default();
            let mut was = watched.look([&model], true);
            assert!(was.iter().any(|(_, t)| t.is_some()), "{was:?}");
            let mut sees = |what: &str, change: &dyn Fn()| {
                assert_eq!(watched.look([&model], false), was, "before {what}");
                assert_eq!(watched.look([&model], true), was, "before {what}");
                tick();
                change();
                let now = watched.look([&model], false);
                assert_ne!(now, was, "{what} in {}", dir.display());
                was = now;
            };
            let set = |args: &'static [&'static str]| move || drop(git(dir, args));
            sees("a commit", &|| commit(dir));
            sees("a file added", &|| {
                std::fs::write(project.join("a.md"), "a").unwrap();
                git(dir, &["add", "-A"]);
            });
            sees("a branch switched", &set(&["checkout", "-q", "-b", "next"]));
            sees("a tag set", &set(&["tag", "v1"]));
            sees("a tag moved", &set(&["tag", "-f", "v1", "HEAD~1"]));
            sees("a tag in a folder", &set(&["tag", "release/a/v1"]));
            sees(
                "that one moved",
                &set(&["tag", "-f", "release/a/v1", "HEAD~1"]),
            );
            sees("a branch in a folder", &set(&["branch", "f/x"]));
            sees("that one moved", &set(&["branch", "-f", "f/x", "HEAD~1"]));
            sees("a fetch", &|| {
                commit(&origin);
                git(dir, &["fetch", "-q"]);
            });
            sees("packed refs", &set(&["pack-refs", "--all"]));
            sees("a packed tag removed", &set(&["tag", "-d", "v1"]));
            git(dir, &["tag", "-d", "release/a/v1"]);
            git(dir, &["checkout", "-q", "--detach"]);
            git(dir, &["branch", "-D", "next", "f/x"]);
            assert_eq!(watched.asked(), 1);
        }
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a07" type="unittest">
    /// Git is asked again where a repository is when it may be another: made in a folder nearer
    /// to the project, once it is whole; a `.git` folder that became a file; another `vcs:`.
    /// Where it gave no answer, it is asked again at a walk and not at a look. Without `vcs:`
    /// it is never asked, and nothing is looked at.
    /// <tyr-link type="verifies" target="54fe6f2f-6a55-4bef-a6f7-04de25662adb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_repository_is_found_again_when_it_may_be_another() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let project = top.join("p");
        std::fs::create_dir(&project).unwrap();
        let (with, without) = (model(&project, "git"), model(&project, "none"));
        let mut watched = Watched::default();
        assert!(watched.look([&without], true).is_empty());
        assert_eq!(watched.asked(), 0);
        let is_at = |state: &State, dir: &Path| {
            let head = dir.join("HEAD");
            state
                .iter()
                .any(|(p, t)| t.is_some() && crate::store::canonical(p).is_ok_and(|p| p == head))
        };

        // In no repository: asked at a walk alone.
        assert!(watched.look([&with], false).is_empty());
        assert!(watched.look([&with], false).is_empty());
        assert_eq!(watched.asked(), 1);
        assert!(watched.look([&with], true).is_empty());
        assert_eq!(watched.asked(), 2);
        // One above it, found at a look.
        git(&top, &["init", "-q"]);
        assert!(is_at(&watched.look([&with], false), &top.join(".git")));
        assert_eq!(watched.asked(), 3);
        // One nearer, being made: git still takes the one above.
        let near = project.join(".git");
        std::fs::create_dir(&near).unwrap();
        assert!(is_at(&watched.look([&with], false), &top.join(".git")));
        git(&project, &["init", "-q"]);
        assert!(is_at(&watched.look([&with], false), &near));
        assert_eq!(watched.asked(), 5);
        // Its folder moved away, a file in its place.
        let away = top.join("away");
        std::fs::rename(&near, &away).unwrap();
        std::fs::write(&near, "gitdir: ../away\n").unwrap();
        assert!(is_at(&watched.look([&with], false), &away));
        assert_eq!(watched.asked(), 6);
        assert!(is_at(&watched.look([&with], true), &away));
        assert_eq!(watched.asked(), 6);
        // Another model.
        assert!(watched.look([&without], true).is_empty());
        assert!(is_at(&watched.look([&with], false), &away));
        assert_eq!(watched.asked(), 7);
    }
}
