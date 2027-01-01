//! The mark a link had before the one it has (`tyr review --undo`): of a mark that no commit
//! holds yet, the one in the last commit; else the one before the commit that recorded it.
//! Where the history does not tell for certain, there is none: a link without a mark waits for
//! review, and never counts as reviewed by a guess.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::{in_project, scan_version};
use super::{Asked, Mark, NOT_YET, recorded};
use crate::Result;
use crate::api::Workspace;
use crate::model::Model;
use crate::scan::Item;
use crate::vcs::{FileChange, FileStatus, Vcs};

/// For each of `marks`, of items of the opened project as they are in the working tree, the
/// mark its link had before.
pub(in crate::api) fn marks_before(ws: &Workspace, marks: &[Mark]) -> Vec<Option<String>> {
    let none = || vec![None; marks.len()];
    let (Ok(vcs), Ok(found)) = (ws.vcs(), recorded(ws, None, marks)) else {
        return none();
    };
    let w = ws.snapshot().world();
    let mut reads = Reads {
        ws,
        vcs: &*vcs,
        model: &ws.project().model,
        moved: None,
        shown: HashMap::new(),
        files: HashMap::new(),
    };
    (marks.iter().zip(found))
        .map(|(mark, found)| {
            crate::stop::here();
            let asked = Asked::of(&w, mark);
            let before = match (&found.commit, found.not_known.as_deref()) {
                (Some(commit), _) => reads.before(commit, asked.item),
                (None, Some(NOT_YET)) => reads.in_last_commit(asked.item),
                _ => return None,
            };
            only_mark(&asked, &before.ok()?)
        })
        .collect()
}

/// The one mark that the versions `its` of an item have on the link asked about; `None` when
/// they have none, or not all the same.
fn only_mark(asked: &Asked, its: &[Item]) -> Option<String> {
    let mut marks = (its.iter().flat_map(|it| &it.links))
        .filter(|l| asked.typed(&l.link_type) && asked.to_target(l))
        .map(|l| l.reviewed.as_deref());
    let first = marks.next()??;
    marks.all(|m| m == Some(first)).then(|| first.to_string())
}

/// A version of a file, its items read when one of them may be asked for.
#[derive(Default)]
struct Version {
    text: String,
    items: OnceCell<Vec<Item>>,
}

/// What was read of the history, each commit and each version of a file once, however many links
/// are asked about.
struct Reads<'a> {
    ws: &'a Workspace,
    vcs: &'a dyn Vcs,
    model: &'a Model,
    /// The files that differ from the last commit.
    moved: Option<Rc<Vec<FileChange>>>,
    /// The files that a commit changed.
    shown: HashMap<String, Rc<Vec<FileChange>>>,
    /// By path and the content's handle; without one, of the last commit.
    files: HashMap<(String, Option<String>), Rc<Version>>,
}

impl Reads<'_> {
    /// The items of the version `handle` of `path`, else of the last commit's, with the id of
    /// `item`.
    fn with_id(&mut self, path: &str, handle: Option<&str>, item: &Item) -> Result<Vec<Item>> {
        crate::stop::here();
        let key = (path.to_string(), handle.map(str::to_string));
        let version = match self.files.get(&key) {
            Some(v) => v.clone(),
            None => {
                let text = match handle {
                    Some(h) => self.vcs.read_content(h)?,
                    None => self.vcs.read_at(Some(self.vcs.head()), path)?,
                };
                let v = Rc::new(Version {
                    text: text.unwrap_or_default(),
                    items: OnceCell::new(),
                });
                self.files.insert(key, v.clone());
                v
            }
        };
        if !version.text.contains(&item.id) {
            return Ok(Vec::new());
        }
        let items = (version.items)
            .get_or_init(|| scan_version(self.model, path, version.text.clone()).items);
        Ok((items.iter().filter(|it| it.id == item.id))
            .cloned()
            .collect())
    }

    /// `item` as the last commit has it: in its file, else in one that differs from it.
    fn in_last_commit(&mut self, item: &Item) -> Result<Vec<Item>> {
        let here = self.with_id(&item.file, None, item)?;
        if !here.is_empty() {
            return Ok(here);
        }
        let files = match &self.moved {
            Some(files) => files.clone(),
            None => {
                let now = super::changes(self.ws.project(), self.vcs, self.vcs.head(), None)?;
                self.moved.insert(Rc::new(now.files)).clone()
            }
        };
        let mut out = Vec::new();
        for f in files.iter().filter(|f| f.status != FileStatus::Added) {
            if f.path != item.file && in_project(self.model, &f.path) {
                out.extend(self.with_id(&f.path, None, item)?);
            }
        }
        Ok(out)
    }

    /// `item` before `commit`, which changed it: in its file, else in another that the commit
    /// changed. Before a merge, in the line it was merged into.
    fn before(&mut self, commit: &str, item: &Item) -> Result<Vec<Item>> {
        let files = match self.shown.get(commit) {
            Some(files) => files.clone(),
            None => {
                let files = Rc::new(self.vcs.show(commit)?.files);
                self.shown.insert(commit.to_string(), files.clone());
                files
            }
        };
        let mut out = Vec::new();
        for own in [true, false] {
            for f in files.iter().filter(|f| (f.path == item.file) == own) {
                if let Some(old) = f.old.as_deref().filter(|_| in_project(self.model, &f.path)) {
                    out.extend(self.with_id(&f.path, Some(old), item)?);
                }
            }
            if !out.is_empty() {
                break;
            }
        }
        Ok(out)
    }
}
