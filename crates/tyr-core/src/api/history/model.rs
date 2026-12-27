//! What changed in the model between two versions, for `diff` and `log`: its file, and the
//! definitions it takes from other projects (ADR 0048).

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::At;
use crate::Result;
use crate::model::Model;
use crate::model::shared::Repositories;
use crate::vcs::{FileChange, FileStatus, Vcs};

/// The two versions a model is compared between.
#[derive(Clone, Copy)]
pub(in crate::api) enum Between<'a> {
    Versions(At<'a>, At<'a>),
    /// A commit (its full id) and the version before it; for a merge, one of those it
    /// joined ([`Vcs::joined`]), 0 for the first.
    Commit(&'a str, usize),
}

/// What changed in the model between two versions.
#[derive(Default)]
pub(in crate::api) struct ModelDiff {
    /// One line each (see [`crate::model::model_changes`]): the model file's, then those of
    /// the definitions it takes from other projects.
    pub(in crate::api) lines: Vec<String>,
    /// What the readers of those projects said: one read as it is now.
    pub(in crate::api) notes: Vec<String>,
    /// Why those definitions are not compared: the version whose model does not load, and
    /// what is wrong with it.
    pub(in crate::api) failed: Option<(String, String)>,
}

impl ModelDiff {
    /// The lines, and all there is to say about them.
    pub(in crate::api) fn with_notes(self) -> (Vec<String>, Vec<String>) {
        let mut notes = self.notes;
        notes.extend(self.failed.map(|(version, why)| {
            format!(
                "the definitions the model takes are not compared: its model at {version} does not load: {why}"
            )
        }));
        (self.lines, notes)
    }
}

/// What changed in the model file among `changes` (not filtered to item files), and in the
/// definitions the model takes from other projects, which may change where the file does
/// not (ADR 0048); no lines when nothing did.
pub(in crate::api) fn model_diff(
    model: &Model,
    repositories: &Repositories,
    between: Between,
    changes: &[FileChange],
) -> Result<ModelDiff> {
    // A commit's changes carry their content handles.
    let at = match between {
        Between::Versions(old, new) => (old, new),
        Between::Commit(..) => (At::Nowhere, At::Nowhere),
    };
    let lines = model_file_diff(model, repositories.vcs, at, changes)?;
    let mut out = if model.taken.is_empty() && model_file_in(model, changes).is_none() {
        ModelDiff::default()
    } else {
        taken_diff(model, repositories, between, None)?
    };
    out.lines.splice(0..0, lines);
    Ok(out)
}

/// What a commit changed in the model, from what it changed against each version before it
/// (`diff`, by its number): for a merge, only what is new against all of them, as against
/// the first.
pub(super) fn of_every_side(
    sides: usize,
    mut diff: impl FnMut(usize) -> Result<ModelDiff>,
) -> Result<ModelDiff> {
    // What a line is about: its values differ from one version to another.
    let about = |l: &str| l.split(": ").next().unwrap_or(l).to_string();
    let mut out = diff(0)?;
    for side in 1..sides {
        if out.lines.is_empty() {
            break;
        }
        let other = diff(side)?;
        // One that cannot be compared leaves nothing out.
        if other.failed.is_none() {
            let there: Vec<String> = other.lines.iter().map(|l| about(l)).collect();
            out.lines.retain(|l| there.contains(&about(l)));
        }
    }
    Ok(out)
}

/// A project's models as its commits have them, each read once.
pub(super) struct PastModels<'a> {
    vcs: &'a dyn Vcs,
    /// Opened with the first model that is read.
    repositories: OnceCell<Repositories<'a>>,
    /// By commit; `None`: as it is now, or it does not load there.
    at: HashMap<String, Option<Rc<Model>>>,
    /// By the text's hash, those that take nothing from other projects: the text alone
    /// makes them.
    by_text: HashMap<String, Option<Rc<Model>>>,
}

#[cfg(test)]
thread_local! {
    /// The commits whose model was parsed on this thread, in order, for tests to count.
    static MODELS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The commits whose model was parsed on this thread since the last call.
#[cfg(test)]
pub(in crate::api) fn take_models() -> Vec<String> {
    MODELS.with(|m| std::mem::take(&mut *m.borrow_mut()))
}

impl<'a> PastModels<'a> {
    pub(super) fn new(vcs: &'a dyn Vcs) -> PastModels<'a> {
        PastModels {
            vcs,
            repositories: OnceCell::new(),
            at: HashMap::new(),
            by_text: HashMap::new(),
        }
    }

    /// The model of the project of `now`, its model as it is now, at `commit`; `None` when it
    /// is the same, and when the commit has none that loads.
    pub(super) fn at(&mut self, now: &Model, commit: &str) -> Option<Rc<Model>> {
        if let Some(m) = self.at.get(commit) {
            return m.clone();
        }
        crate::stop::here();
        let m = self.read(now, commit);
        self.at.insert(commit.to_string(), m.clone());
        m
    }

    fn read(&mut self, now: &Model, commit: &str) -> Option<Rc<Model>> {
        let rel = now.rel_path(&now.model_path);
        let text = self.vcs.read_at(Some(commit), &rel).ok().flatten()?;
        let hash = crate::model::sha256_hex(text.as_bytes());
        if hash == now.sha256 && now.taken.is_empty() {
            return None;
        }
        if let Some(m) = self.by_text.get(&hash) {
            return m.clone();
        }
        #[cfg(test)]
        MODELS.with(|m| m.borrow_mut().push(commit.to_string()));
        let repositories = (self.repositories).get_or_init(|| Repositories::new(self.vcs));
        let read = Model::from_str_in(&text, &now.root, &now.model_path, repositories, commit);
        // One that does not load may at another commit, by what it takes there.
        let own = match &read {
            Ok(m) => m.taken.is_empty(),
            Err(_) => crate::model::shared::takes(&text) == Some(false),
        };
        let m = (read.ok())
            .filter(|m| m.sha256 != now.sha256 || m.taken != now.taken)
            .map(Rc::new);
        if own {
            self.by_text.insert(hash, m.clone());
        }
        m
    }
}

/// The change of the model's file among `changes`.
pub(super) fn model_file_in<'c>(
    model: &Model,
    changes: &'c [FileChange],
) -> Option<&'c FileChange> {
    let rel = model.rel_path(&model.model_path);
    changes.iter().find(|c| c.path == rel)
}

/// How a log compares what its model takes from other projects in their commits.
pub(super) struct TakenFrom<'a> {
    pub(super) model: &'a Model,
    /// The repository the commits are in.
    pub(super) repositories: &'a Repositories<'a>,
    /// The model as it is now, for a repository that does not hold it.
    pub(super) text: Option<&'a str>,
}

impl TakenFrom<'_> {
    /// What commit `id` changed in the definitions taken (against `side` of a merge).
    pub(super) fn changed_by(&self, id: &str, side: usize) -> Result<ModelDiff> {
        taken_diff(
            self.model,
            self.repositories,
            Between::Commit(id, side),
            self.text,
        )
    }
}

/// How a message names commit `id`.
pub(super) fn commit_name(id: &str) -> String {
    crate::api::diff::short(id).to_string()
}

/// What changed in the definitions `model` takes from other projects, read at both versions;
/// with `text`, by what that text of the model takes, instead of the model's at each.
fn taken_diff(
    model: &Model,
    repositories: &Repositories,
    between: Between,
    text: Option<&str>,
) -> Result<ModelDiff> {
    let vcs = repositories.vcs;
    let before;
    let (at, names) = match between {
        Between::Versions(old, new) => {
            let name = |a: At| match a {
                At::Rev(rev) => rev.to_string(),
                _ => "the working tree".to_string(),
            };
            ((old, new), (name(old), name(new)))
        }
        Between::Commit(id, side) => {
            before = vcs.joined(id, side);
            let name = commit_name(id);
            (
                (At::Rev(&before), At::Rev(id)),
                (format!("the commit before {name}"), name),
            )
        }
    };
    let rel = model.rel_path(&model.model_path);
    let read = |at: At| match (text, at) {
        (Some(t), _) => Ok(Some(t.to_string())),
        (None, At::Rev(rev)) => vcs.read_at(Some(rev), &rel),
        (None, At::WorkingTree) => vcs.read_at(None, &rel),
        (None, At::Nowhere) => Ok(None),
    };
    let texts = (read(at.0)?, read(at.1)?);
    // `None`: a version that does not parse, which cannot be told.
    let takes = |t: &Option<String>| match t {
        Some(t) => crate::model::shared::takes(t),
        None => Some(false),
    };
    let takes = (takes(&texts.0), takes(&texts.1));
    if model.taken.is_empty() && takes.0 != Some(true) && takes.1 != Some(true) {
        return Ok(ModelDiff::default());
    }
    let mut out = ModelDiff::default();
    let mut taken = Vec::new();
    for (text, at, name, takes) in [
        (&texts.0, at.0, &names.0, takes.0),
        (&texts.1, at.1, &names.1, takes.1),
    ] {
        // Whatever else is wrong with it, a version that takes nothing has nothing to read.
        let Some(text) = text.as_ref().filter(|_| takes != Some(false)) else {
            taken.push(Vec::new());
            continue;
        };
        let m = match at {
            At::Rev(rev) => {
                Model::from_str_in(text, &model.root, &model.model_path, repositories, rev)
            }
            _ => Model::from_str(text, &model.root, &model.model_path),
        };
        match m {
            Ok(m) => {
                // A project read as it is now, not at the version: said even when nothing
                // changed, since a change there would not show.
                for n in m.taken_notes {
                    if !out.notes.contains(&n) {
                        out.notes.push(n);
                    }
                }
                taken.push(m.taken);
            }
            // A version whose model does not load: its definitions are not compared, rather
            // than all shown as taken or no longer taken.
            Err(e) => {
                let why = match at {
                    // The hint changes where projects are found now, which may be right.
                    At::Rev(rev) => {
                        crate::model::shared::without_hint(&e.message).replace(rev, name)
                    }
                    _ => e.message,
                };
                return Ok(ModelDiff {
                    failed: Some((name.clone(), why)),
                    ..Default::default()
                });
            }
        }
    }
    out.lines = crate::model::shared::taken_changes(&taken[0], &taken[1]);
    Ok(out)
}

/// What changed in the model file itself among `changes`.
fn model_file_diff(
    model: &Model,
    vcs: &dyn Vcs,
    at: (At, At),
    changes: &[FileChange],
) -> Result<Vec<String>> {
    let rel = model.rel_path(&model.model_path);
    let Some(c) = model_file_in(model, changes) else {
        return Ok(Vec::new());
    };
    let read = |handle: Option<&str>, at: At| -> Result<Option<String>> {
        if let Some(h) = handle {
            return vcs.read_content(h);
        }
        match at {
            At::Rev(rev) => vcs.read_at(Some(rev), &rel),
            At::WorkingTree => vcs.read_at(None, &rel),
            At::Nowhere => Ok(None),
        }
    };
    let old = match c.status {
        FileStatus::Added => None,
        _ => read(c.old.as_deref(), at.0)?,
    };
    let new = match c.status {
        FileStatus::Deleted => None,
        _ => read(c.new.as_deref(), at.1)?,
    };
    Ok(crate::model::model_changes(old.as_deref(), new.as_deref()))
}

#[cfg(test)]
mod tests {
    use crate::api::Access;
    use crate::api::Workspace;
    use crate::api::history::{LogArgs, log};

    /// <tyr-item id="7fc589d8-31f5-468b-b56c-48bbc6eed172" type="unittest">
    /// A log of a model that takes a definition opens the other project's repository once,
    /// however many of its commits are compared; one of a model that takes nothing does not
    /// open it to read its model.
    /// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_log_opens_each_source_once() {
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        // The commits listed, and the programs run, for a log over n changes of the type.
        let read = |n: usize, uses: &str| {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path();
            git(top, &["init", "-q"]);
            let platform = |k: usize| {
                let text = format!(
                    "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {{name: verdict, type: enum, values: [v{k}]}}\n"
                );
                ("p/tyr-model.yaml".to_string(), text)
            };
            let own = format!(
                "id: t/a\nvcs: git\nexternals:\n  - {{id: t/p, path: ../p{uses}}}\nitems:\n  - name: req\n"
            );
            let own = ("a/tyr-model.yaml".to_string(), own);
            let mut commits = vec![("First".to_string(), vec![platform(0), own])];
            commits.extend((1..=n).map(|k| (format!("Change {k}"), vec![platform(k)])));
            commit_all(top, &commits);
            let ws = Workspace::open(&top.join("a"), Access::ReadOnly).unwrap();
            let _ = crate::vcs::take_runs();
            let args = LogArgs {
                limit: Some(100),
                ..Default::default()
            };
            let r = log(&ws, &args).unwrap();
            (r.commits.len(), crate::vcs::take_runs())
        };
        let taken = ", uses: {field_types: [verdict]}";
        let (few, few_runs) = read(3, taken);
        let (many, many_runs) = read(40, taken);
        assert_eq!((few, many), (4, 41));
        assert_eq!(few_runs.len(), many_runs.len(), "{many_runs:?}");

        // Nothing taken: its own first commit alone, and each project opened only for its
        // items, once.
        let (none, runs) = read(40, "");
        assert_eq!(none, 1);
        let opened = |runs: &[Vec<String>]| {
            (runs.iter())
                .filter(|r| r.contains(&"--is-inside-work-tree".to_string()))
                .count()
        };
        assert_eq!((opened(&runs), opened(&many_runs)), (2, 3), "{runs:?}");
    }
}
