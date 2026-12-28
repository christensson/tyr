//! What a front end that keeps running remembers of the versions links were reviewed against
//! ([`Workspace::watched`](crate::api::Workspace::watched)), so that listing the links again
//! after a write reads the history of the changed targets alone. An answer stands for one
//! content of a target, one fingerprint, one last commit and one model: another of them
//! asks the history anew.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::same::Judged;
use crate::Result;
use crate::api::history::ReviewedIn;
use crate::model::Model;
use crate::model::shared::Taken;
use crate::vcs::Vcs;

/// The history and the model an answer was read from.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::api) struct AsOf {
    commit: Option<String>,
    begins: Option<String>,
    model: String,
    taken: Vec<Taken>,
}

impl AsOf {
    pub(in crate::api) fn now(vcs: &dyn Vcs, model: &Model) -> Result<AsOf> {
        Ok(AsOf {
            commit: vcs.last_commit()?,
            begins: vcs.begins()?,
            model: model.sha256.clone(),
            taken: model.taken.clone(),
        })
    }
}

/// A question about a target: its id, its file, what it holds and what its references name, the
/// fingerprint a link records of it, and the commit that wrote that.
pub(super) type Question = (String, String, String, String, Option<String>);

/// The answers of one project.
struct Answers {
    as_of: AsOf,
    judged: HashMap<Question, Option<Arc<Judged>>>,
    /// The commit that last wrote a fingerprint into a file, by file and fingerprint.
    written: HashMap<(String, String), Option<String>>,
    recorded: HashMap<Review, ReviewedIn>,
}

/// A review: its item's id, its link's type, its target's id and the fingerprint recorded.
pub(in crate::api) type Review = (String, String, String, String);

/// The answers by the project's directory.
#[derive(Default)]
pub(in crate::api) struct Kept(Mutex<HashMap<PathBuf, Answers>>);

impl Kept {
    /// Never held over a read of the history, which may be stopped.
    fn all(&self) -> MutexGuard<'_, HashMap<PathBuf, Answers>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask<T>(
        &self,
        root: &Path,
        as_of: &AsOf,
        f: impl FnOnce(&Answers) -> Option<T>,
    ) -> Option<T> {
        self.all()
            .get(root)
            .filter(|a| a.as_of == *as_of)
            .and_then(f)
    }

    /// Keep an answer read `as_of`; those of another commit or model are dropped.
    fn keep(&self, root: &Path, as_of: &AsOf, f: impl FnOnce(&mut Answers)) {
        let mut all = self.all();
        if all.get(root).is_none_or(|a| a.as_of != *as_of) {
            let new = Answers {
                as_of: as_of.clone(),
                judged: HashMap::new(),
                written: HashMap::new(),
                recorded: HashMap::new(),
            };
            all.insert(root.to_path_buf(), new);
        }
        if let Some(a) = all.get_mut(root) {
            f(a);
        }
    }

    pub(super) fn judged(
        &self,
        root: &Path,
        as_of: &AsOf,
        q: &Question,
    ) -> Option<Option<Arc<Judged>>> {
        self.ask(root, as_of, |a| a.judged.get(q).cloned())
    }

    pub(super) fn keep_judged(
        &self,
        root: &Path,
        as_of: &AsOf,
        q: Question,
        answer: Option<Arc<Judged>>,
    ) {
        self.keep(root, as_of, |a| {
            a.judged.insert(q, answer);
        });
    }

    /// The commit that recorded a review; one that has none yet is not kept, since the files
    /// decide that too.
    pub(in crate::api) fn recorded(
        &self,
        root: &Path,
        as_of: &AsOf,
        r: &Review,
    ) -> Option<ReviewedIn> {
        self.ask(root, as_of, |a| a.recorded.get(r).cloned())
    }

    pub(in crate::api) fn keep_recorded(
        &self,
        root: &Path,
        as_of: &AsOf,
        found: Vec<(Review, ReviewedIn)>,
    ) {
        self.keep(root, as_of, |a| a.recorded.extend(found));
    }

    pub(super) fn written(
        &self,
        root: &Path,
        as_of: &AsOf,
        file: &str,
        text: &str,
    ) -> Option<Option<String>> {
        let q = (file.to_string(), text.to_string());
        self.ask(root, as_of, |a| a.written.get(&q).cloned())
    }

    pub(super) fn keep_written(
        &self,
        root: &Path,
        as_of: &AsOf,
        file: &str,
        text: &str,
        commit: Option<String>,
    ) {
        self.keep(root, as_of, |a| {
            (a.written).insert((file.to_string(), text.to_string()), commit);
        });
    }
}
