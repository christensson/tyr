//! What a long-running front end looks at to notice that a history changed: the files and
//! folders that version control writes then, found by running it once and looked at by their
//! times and lengths from then on. A look every 2 s starts no program (ADR 0030).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use super::{VcsKind, WatchPaths, git};
use crate::disk::Stamp;
use crate::model::Model;
use crate::store::stamp_followed;

/// When each file or folder that shows a change of a history last changed, and its length
/// (`None`: it does not exist): another state than before means that the history changed. The
/// length tells two commits in one tick of a coarse clock apart: the log of `HEAD` grew.
pub type State = Vec<(PathBuf, Stamp)>;

/// The projects looked at, each with where its history is.
#[derive(Clone, Default)]
pub struct Watched {
    at: BTreeMap<PathBuf, Repository>,
    /// The folders of refs, by the uppermost: projects of one repository share them.
    trees: BTreeMap<PathBuf, Tree>,
    asked: usize,
}

/// Where the history of one project is.
#[derive(Clone)]
struct Repository {
    kind: VcsKind,
    /// What on the disk says which repository it is: with another, the paths are found again.
    place: git::Place,
    paths: WatchPaths,
}

/// A folder of refs and all below it, as they were listed.
#[derive(Clone)]
struct Tree {
    folders: State,
    /// When they were listed.
    listed: SystemTime,
}

impl Watched {
    /// The state of the history of each project of `models` that has version control. Version
    /// control is asked where it is only for a project not seen before, or whose repository may
    /// be another by now; and where it gave no answer, again at each `walk`.
    pub fn look<'m>(&mut self, models: impl IntoIterator<Item = &'m Model>, walk: bool) -> State {
        self.look_as(models.into_iter().map(|m| (m, m.vcs)), walk)
    }

    /// [`Watched::look`] with the version control each project is read through, which is not its own
    /// where its model names none and the project that opened it has one.
    pub fn look_as<'m>(
        &mut self,
        models: impl IntoIterator<Item = (&'m Model, Option<VcsKind>)>,
        walk: bool,
    ) -> State {
        let mut was = std::mem::take(&mut self.at);
        for (model, kind) in models {
            let Some(kind) = kind else { continue };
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
            let repository = known.unwrap_or_else(|| {
                self.asked += 1;
                let found = super::open_if_there(Some(kind), model).ok().flatten();
                let paths = found.map(|v| v.watch_paths());
                Repository {
                    kind,
                    place,
                    paths: paths.unwrap_or_default(),
                }
            });
            self.at.insert(model.root.clone(), repository);
        }
        // Projects of one repository name the same files and folders: each is looked at once.
        let paths = || self.at.values().map(|r| &r.paths);
        let files: std::collections::BTreeSet<&PathBuf> = paths().flat_map(|p| &p.files).collect();
        let mut state: State = (files.into_iter())
            .map(|p| (p.clone(), stamp_followed(p)))
            .collect();
        let mut trees = std::mem::take(&mut self.trees);
        for top in self.at.values().flat_map(|r| &r.paths.trees) {
            if self.trees.contains_key(top) {
                continue;
            }
            let tree = Tree::looked_at(top, trees.remove(top));
            state.extend(tree.folders.iter().cloned());
            self.trees.insert(top.clone(), tree);
        }
        state.sort();
        state
    }

    /// How often version control was asked where a repository is, for the front ends' tests.
    #[doc(hidden)]
    pub fn asked(&self) -> usize {
        self.asked
    }
}

impl Tree {
    /// The folder `top` now: listed again when a folder changed since `was`.
    fn looked_at(top: &std::path::Path, was: Option<Tree>) -> Tree {
        if let Some(was) = was {
            // A folder made in the same tick as the listing does not show in the time.
            let same = |(p, t): &(PathBuf, Stamp)| {
                stamp_followed(p) == *t && !crate::disk::racy(t, was.listed)
            };
            if was.folders.iter().all(same) {
                return was;
            }
        }
        let listed = SystemTime::now();
        let (mut folders, mut left) = (State::new(), vec![top.to_path_buf()]);
        while let Some(dir) = left.pop() {
            // Each with its time from before it is read.
            let stamp = stamp_followed(&dir);
            left.extend(crate::store::folders_in(&dir));
            folders.push((dir, stamp));
        }
        Tree { folders, listed }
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

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a12" type="unittest">
    /// Projects in folders of one repository are followed by the same files, each looked at once.
    /// Another repository is found when the link that a `.git` file goes through leads elsewhere,
    /// and when a `HEAD` that git refused is mended.
    /// <tyr-link type="verifies" target="54fe6f2f-6a55-4bef-a6f7-04de25662adb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn projects_of_one_repository_share_its_files() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        git(&top, &["init", "-q"]);
        let models = ["p1", "p2", "p3"].map(|p| {
            std::fs::create_dir(top.join(p)).unwrap();
            model(&top.join(p), "git")
        });
        let one = Watched::default().look([&models[0]], true);
        assert_eq!(Watched::default().look(&models, true), one);

        // A `HEAD` git cannot read: it takes the repository above, until it is mended.
        let near = top.join("p1/.git");
        git(&top.join("p1"), &["init", "-q"]);
        let head = std::fs::read(near.join("HEAD")).unwrap();
        std::fs::write(near.join("HEAD"), "?").unwrap();
        let mut watched = Watched::default();
        assert_eq!(watched.look([&models[0]], true).len(), one.len());
        assert!(
            watched.look([&models[0]], false)[0]
                .0
                .starts_with(top.join(".git"))
        );
        std::fs::write(near.join("HEAD"), head).unwrap();
        assert!(watched.look([&models[0]], false)[0].0.starts_with(&near));

        #[cfg(unix)]
        {
            let (a, b, link) = (top.join("a"), top.join("b"), top.join("link"));
            std::fs::rename(&near, &a).unwrap();
            git(&top, &["init", "-q", "--bare", "b"]);
            git(&b, &["config", "core.bare", "false"]);
            std::os::unix::fs::symlink(&a, &link).unwrap();
            std::fs::write(&near, "gitdir: ../link\n").unwrap();
            assert!(watched.look([&models[0]], false)[0].0.starts_with(&a));
            std::fs::remove_file(&link).unwrap();
            std::os::unix::fs::symlink(&b, &link).unwrap();
            assert!(watched.look([&models[0]], false)[0].0.starts_with(&b));
        }
    }
}
