//! Which version of another project stands for a revision of this one: a revision names a
//! commit of this project's history, and the other project may be in a repository of its own
//! (ADR 0058). One place for `report`, `diff`, `impact` and the definitions a model takes.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use super::{Named, Vcs};
use crate::Result;

/// The version control of the project a revision is given of.
pub struct Across<'v> {
    own: &'v dyn Vcs,
    /// The project's directory.
    root: PathBuf,
    /// Its repository, asked once and only when needed: it runs the version control.
    repository: OnceCell<Option<PathBuf>>,
}

/// The version of another project that stands for a revision of this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stands {
    /// The revision, in the other project's history.
    pub rev: String,
    /// Found through the version that this project's model named then, not through what its
    /// repository recorded.
    pub by_name: bool,
}

/// Why none is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unknown {
    /// It is in another repository, and this project's model named no version then.
    Unnamed,
    /// The model named one that tells no commit there: why, in words.
    Named(String),
}

impl<'v> Across<'v> {
    pub fn new(own: &'v dyn Vcs, root: &Path) -> Across<'v> {
        Across {
            own,
            root: root.to_path_buf(),
            repository: OnceCell::new(),
        }
    }

    /// Whether `other` is the history of the same work tree.
    pub fn same(&self, other: &dyn Vcs) -> bool {
        let mine = self.repository.get_or_init(|| self.own.repository());
        mine.is_some() && other.repository() == *mine
    }

    /// Whether `rev` names the same commit in `other` as here.
    pub fn same_commit(&self, rev: &str, other: &dyn Vcs) -> Result<bool> {
        let here = self.own.show(rev)?.commit.id;
        Ok(other.show(rev).is_ok_and(|c| c.commit.id == here))
    }

    /// The commit that revision `rev` records for the repository of its own in `dir`, nested
    /// here (a git submodule).
    pub fn nested(&self, rev: &str, dir: &Path) -> Result<Option<String>> {
        match relative(&self.root, dir) {
            Some(p) => self.own.nested_commit(rev, &p),
            None => Ok(None),
        }
    }

    /// The version of the project in `dir`, whose history `other` is, that stands for `rev`:
    /// what was there in the same repository, or the commit a nested one is recorded at;
    /// then the one that `version` names, which the model names at `rev`; without a version,
    /// the same commit in another copy of this history.
    pub fn at(
        &self,
        rev: &str,
        other: &dyn Vcs,
        dir: &Path,
        version: Option<&str>,
    ) -> Result<std::result::Result<Stands, Unknown>> {
        let there = |rev: &str| {
            Ok(Ok(Stands {
                rev: rev.to_string(),
                by_name: false,
            }))
        };
        if self.same(other) {
            return there(rev);
        }
        // The project may be in a directory of the nested repository.
        let top = version
            .and_then(|_| {
                dir.ancestors()
                    .find(|d| crate::store::present(&d.join(".git")))
            })
            .unwrap_or(dir);
        if let Some(commit) = self.nested(rev, top)? {
            return there(&commit);
        }
        let Some(version) = version else {
            return match self.same_commit(rev, other)? {
                true => there(rev),
                false => Ok(Err(Unknown::Unnamed)),
            };
        };
        Ok(match other.named(version)? {
            Named::Commit(rev) => Ok(Stands { rev, by_name: true }),
            Named::Moves => Err(Unknown::Named(format!(
                "'{version}', which the model there names as its version, can move, as a branch does"
            ))),
            Named::NoCommit => Err(Unknown::Named(format!(
                "'{version}', which the model there names as its version, is a tag of something \
                 else than a commit"
            ))),
            Named::Missing { .. } => Err(Unknown::Named(format!(
                "the copy here has no version {version}, which the model there names"
            ))),
        })
    }
}

/// `to` relative to `from`, with `/`, `../` where it lies outside; `None` when they share
/// no root (another drive).
fn relative(from: &Path, to: &Path) -> Option<String> {
    let canon = |p: &Path| crate::store::canonical(p).unwrap_or_else(|_| p.to_path_buf());
    crate::resolver::relative_to(&canon(to), &canon(from))
}
