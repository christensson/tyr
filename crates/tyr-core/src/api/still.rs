//! The project a running front end opened is the one it stays with: read again in its own
//! folder, never in one above it, and refused when it is not there any more (SW-ARCH-13). A
//! command looks upwards from where it runs ([`At::From`]), a refresh doesn't ([`At::Again`]).

use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

use super::shared::Sharing;
use super::{Access, Snapshot, Workspace};
use crate::model::Model;
use crate::model::index::{Found, locate, still_in};
use crate::resolver::{Locations, model_file_at};
use crate::scan::Project;
use crate::{Error, Gone, Result, err};

/// Where a project is opened.
#[derive(Debug, Clone, Copy)]
pub enum At<'a> {
    /// The project that contains this directory: found upwards from it, as a command finds it
    /// ([`crate::model::index::locate`]).
    From(&'a Path),
    /// The project in this directory itself, never one above it.
    In(&'a Path),
    /// The project opened before, in its own directory; with `patient` its model file may be
    /// gone for a moment ([`still_in`]).
    Again { was: &'a Found, patient: bool },
}

impl At<'_> {
    pub(super) fn found(self) -> Result<Found> {
        match self {
            At::From(start) => locate(start),
            At::In(root) => Ok(Found {
                model_file: model_file_at(root).map_err(|why| err!(Model, "{why}"))?,
                via_index: None,
            }),
            At::Again { was, patient } => Ok(Found {
                model_file: still_in(&was.model_file, patient)?,
                via_index: was.via_index.clone(),
            }),
        }
    }

    /// The directory it is looked for in.
    pub(super) fn dir(self) -> std::path::PathBuf {
        match self {
            At::From(start) => start.to_path_buf(),
            _ => self.lock_root(),
        }
    }

    /// The model file there.
    pub(super) fn model_file(self) -> Result<std::path::PathBuf> {
        Ok(self.found()?.model_file)
    }

    /// The directory whose write lock a write there takes.
    pub(super) fn lock_root(self) -> std::path::PathBuf {
        match self {
            At::From(start) => (Model::find_plain(start).ok())
                .and_then(|m| m.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| start.to_path_buf()),
            At::In(root) => root.to_path_buf(),
            At::Again { was, .. } => (was.model_file.parent())
                .unwrap_or(Path::new("."))
                .to_path_buf(),
        }
    }
}

/// Refused when `now`, read where the project `id` was, is another: its id is another, and it
/// has none of its `items`. One whose id was changed has them still; of two without items, as
/// while a new project gets its id, nothing can be mixed up. Where they are not known (`None`),
/// the id alone says it, as it does for two projects without one.
fn still_one(id: Option<&str>, items: Option<&[Had]>, now: &Project) -> Result<()> {
    let new = now.model.id.as_deref();
    let same = match items {
        _ if id == new => true,
        None => id.is_none(),
        Some(had) => {
            let has: std::collections::HashSet<&str> =
                now.items.iter().map(|it| it.id.as_str()).collect();
            had.iter().any(|(_, id)| has.contains(id.as_str()))
                || had.is_empty() && now.items.is_empty()
        }
    };
    match same {
        true => Ok(()),
        false => Err(another(&now.model.root, new, id)),
    }
}

fn another(root: &Path, new: Option<&str>, id: Option<&str>) -> Error {
    let name = |id: Option<&str>| match id {
        Some(id) => format!("'{id}'"),
        None => "one without an id".to_string(),
    };
    Error {
        gone: Some(Gone::Another),
        ..err!(
            Model,
            "the folder {} holds another project now ({}, not {})",
            root.display(),
            name(new),
            name(id)
        )
    }
}

/// An item a project had: its file, in the project, and its id.
type Had = (String, String);

/// `e`, why the project `id` can't be read under the id it has now, or that it is another's: none
/// of the files its items were in holds one still. Where nothing is known of them, `e`.
fn unread(model_file: &Path, id: Option<&str>, items: &[Had], e: Error) -> Error {
    let root = model_file.parent().unwrap_or(Path::new("."));
    let mut texts = std::collections::HashMap::new();
    let here = |(file, id): &Had| {
        let text = texts
            .entry(file.clone())
            .or_insert_with(|| crate::store::read_string(&root.join(file)).unwrap_or_default());
        text.to_lowercase().contains(id.as_str())
    };
    if e.gone.is_some() || items.is_empty() || items.iter().any(here) {
        return e;
    }
    let now = (crate::store::read_string(model_file).ok())
        .and_then(|t| crate::model::shared::as_written(&t))
        .and_then(|m| m.id);
    another(root, now.as_deref(), id)
}

/// What works from the files alone may go on after `read`: refused where the project is gone,
/// not where its model can't be read, which may be repaired.
fn repairable(read: Result<()>) -> Result<()> {
    match read {
        Err(e) if e.gone.is_none() => Ok(()),
        read => read,
    }
}

/// Refused when the project `id`, another's external, is not in `dir` itself: nothing is there,
/// or a project that names itself otherwise, or not at all unless its model is to be read or
/// changed as text (`by_text`), to give it the id. A model that can't be read is taken for it.
pub fn holds(dir: &Path, id: &str, by_text: bool) -> Result<()> {
    let text = crate::store::read_string(&At::In(dir).model_file()?)?;
    let Some(model) = crate::model::shared::as_written(&text) else {
        return Ok(());
    };
    match model.id {
        None if !by_text => Err(err!(
            Model,
            "the model in {} has no id; add `id: {id}` to it",
            dir.display()
        )),
        Some(now) if now != id => Err(err!(
            Model,
            "{} holds project '{now}', not '{id}'",
            dir.display()
        )),
        _ => Ok(()),
    }
}

fn had(p: &Project) -> Vec<Had> {
    (p.items.iter().filter(|it| !it.id.is_empty()))
        .map(|it| (it.file.clone(), it.id.clone()))
        .collect()
}

/// Whether the model file is there and names the project `id`, by its text alone; also where
/// that says nothing, since it can't be read.
fn as_written(model_file: &Path, id: Option<&str>) -> bool {
    let Ok(text) = crate::store::read_string(model_file) else {
        return false;
    };
    crate::model::shared::as_written(&text).is_none_or(|now| now.id.as_deref() == id)
}

/// When a front end goes on by itself.
fn until(gone: Gone) -> &'static str {
    match gone {
        Gone::Folder => "the folder is back",
        Gone::Model => "the file is back",
        Gone::Another => "that project is back; to open the other, start tyr again",
    }
}

impl Workspace {
    /// The project read again where it was opened: in its own folder, never one above it, and
    /// refused when that is gone or holds another project ([`crate::Error::gone`]). A front end
    /// that keeps running then keeps the snapshot it has.
    pub(super) fn load_again(&self, with: Sharing) -> Result<Snapshot> {
        let was = &self.snapshot.project;
        let found = Found {
            model_file: was.model.model_path.clone(),
            via_index: was.model.index.clone(),
        };
        let at = At::Again {
            was: &found,
            patient: !self.missed.load(Relaxed),
        };
        let read = Snapshot::load_keeping(at, &self.locations, self.keep, with).and_then(|s| {
            if s.project.model.id != was.model.id {
                still_one(was.model.id.as_deref(), Some(&had(was)), &s.project)?;
            }
            Ok(s)
        });
        let gone = read.as_ref().err().and_then(|e| e.gone);
        self.missed.store(gone.is_some(), Relaxed);
        read.map_err(|e| self.said(e))
    }

    /// `e`, with what follows when the project is gone.
    fn said(&self, e: Error) -> Error {
        match e.gone {
            Some(gone) => Error {
                message: format!(
                    "{}. tyr shows the project as it was last read, and writes nothing. It goes \
                     on by itself when {}",
                    e.message,
                    until(gone)
                ),
                ..e
            },
            None => e,
        }
    }

    /// Whether the project is still where it was opened, for what works from its files alone
    /// (the model's text): refused as [`Workspace::refresh`] is when its folder or model file
    /// is gone, or the folder holds another project; not when its model can't be read, which
    /// may be repaired.
    pub fn still_there(&self) -> Result<()> {
        let was = &self.project().model;
        if as_written(&was.model_path, was.id.as_deref()) {
            return Ok(());
        }
        let read = self.load_again(Default::default()).map(drop);
        repairable(read.map_err(|e| match e.gone {
            Some(_) => e,
            None => {
                let items = had(self.project());
                self.said(unread(&was.model_path, was.id.as_deref(), &items, e))
            }
        }))
    }
}

/// The project a front end opens anew for each call (MCP over standard input), as it was
/// opened last: each call finds it where the first did.
#[derive(Clone)]
pub struct Opened {
    found: Found,
    /// Its id, as its model's text says it, if it does.
    id: Option<String>,
    /// Its items, once it was read.
    items: Option<Vec<Had>>,
    /// Its model names external projects, as last read.
    externals: bool,
    missed: bool,
}

impl Opened {
    /// The project a front end started in `start` opens, if there is one; also one whose model
    /// can't be read.
    pub fn from(start: &Path) -> Option<Opened> {
        let mut opened = Opened {
            found: crate::model::index::locate_plain(start).ok()?,
            id: None,
            items: None,
            externals: false,
            missed: false,
        };
        opened.written();
        Some(opened)
    }

    /// Its items too, for a front end that starts: what tells it from another project when
    /// somebody changes its id before the first call. Nothing where it can't be read.
    pub fn with_items(mut self, locations: &Locations) -> Opened {
        if let Ok(ws) = Workspace::open_at(self.at(), Access::ReadOnly, locations.clone()) {
            self.read(ws.project());
        }
        self
    }

    /// The directory of the project.
    pub fn root(&self) -> &Path {
        self.found.model_file.parent().unwrap_or(Path::new("."))
    }

    /// The model file, and the model or why it can't be read.
    pub fn model(&self) -> (&Path, Result<Model>) {
        let at = At::Again {
            was: &self.found,
            patient: false,
        };
        let model = (at.found())
            .and_then(|f| Model::load(&f.model_file))
            .map_err(|e| self.said(e));
        (&self.found.model_file, model)
    }

    /// Whether its model names external projects: as last read while it can't be.
    pub fn takes_externals(&mut self) -> bool {
        if let (_, Ok(m)) = self.model() {
            self.externals = !m.externals.is_empty();
        }
        self.externals
    }

    /// Where a call opens it, once [`Opened::still_there`] found it: git may take the file away
    /// for a moment after that too.
    pub fn at(&self) -> At<'_> {
        At::Again {
            was: &self.found,
            patient: true,
        }
    }

    /// Before a call: whether it is still where it was opened.
    pub fn still_there(&mut self, locations: &Locations) -> Result<()> {
        let patient = !std::mem::replace(&mut self.missed, false);
        if as_written(&self.found.model_file, self.id.as_deref()) {
            return Ok(());
        }
        let at = At::Again {
            was: &self.found,
            patient,
        };
        let read = Workspace::open_at(at, Access::ReadOnly, locations.clone())
            .and_then(|ws| self.still_it(ws.project()));
        self.missed = read.as_ref().is_err_and(|e| e.gone.is_some());
        repairable(read.map_err(|e| {
            let items = self.items.as_deref().unwrap_or_default();
            self.said(unread(&self.found.model_file, self.id.as_deref(), items, e))
        }))
    }

    /// Whether `now`, as a call opened it, is that project still.
    pub fn still_it(&self, now: &Project) -> Result<()> {
        still_one(self.id.as_deref(), self.items.as_deref(), now)
    }

    /// A call opened it: as it is now.
    pub fn read(&mut self, now: &Project) {
        self.found = Found {
            model_file: now.model.model_path.clone(),
            via_index: now.model.index.clone(),
        };
        self.id.clone_from(&now.model.id);
        self.items = Some(had(now));
    }

    /// A call changed its model: what the text says now.
    pub fn written(&mut self) {
        let text = crate::store::read_string(&self.found.model_file);
        if let Some(m) = text.ok().and_then(|t| crate::model::shared::as_written(&t)) {
            self.id = m.id;
            self.externals = !m.externals.is_empty();
        }
    }

    /// `e`, with what follows for a front end that keeps nothing.
    pub fn said(&self, e: Error) -> Error {
        match e.gone {
            Some(gone) => Error {
                message: format!(
                    "{}. Nothing is read or written until {}",
                    e.message,
                    until(gone)
                ),
                ..e
            },
            None => e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";

    fn project(dir: &Path, id: &str, item: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let text = format!("<tyr-item id=\"{item}\" type=\"req\">\n\nThe {id}.\n\n</tyr-item>\n");
        std::fs::write(dir.join("i.md"), text).unwrap();
    }

    /// A project `outer`, with the project `sub` in its folder.
    fn nested() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let outer = d.path().canonicalize().unwrap().join("outer");
        let sub = outer.join("sub");
        project(&outer, "outer", A);
        project(&sub, "sub", B);
        (d, outer, sub)
    }

    fn shows(ws: &Workspace) -> (Option<&str>, Vec<&str>) {
        let p = ws.project();
        (
            p.model.id.as_deref(),
            p.items.iter().map(|i| i.id.as_str()).collect(),
        )
    }

    /// <tyr-item id="7e68742d-bf4e-4768-b458-caeaec642c60" type="unittest">
    /// A project whose folder went is never the one above it: a refresh says that the folder is
    /// gone, or only the model file, and that it goes on when it is back, without naming `init`, and
    /// what was read stays. It goes on when the folder is back, also after it held another project,
    /// which is told by both ids; a project whose own id was changed is no other.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refresh_stays_in_its_folder() {
        let (_d, outer, sub) = nested();
        // Started below its root, as a user may.
        std::fs::create_dir(sub.join("docs")).unwrap();
        let mut ws = Workspace::open(&sub.join("docs"), Access::ReadWrite).unwrap();
        let own = (Some("demo/sub"), vec![B]);
        let refused = |ws: &mut Workspace, gone: Gone| {
            let e = ws.refresh().unwrap_err();
            assert_eq!(e.gone, Some(gone), "{e}");
            assert_eq!(e.kind, crate::ErrorKind::Model);
            assert!(!e.message.contains("init"), "{e}");
            assert_eq!(ws.still_there().unwrap_err(), e);
            assert_eq!(shows(ws), own);
            e.message
        };
        let away = outer.join("away");
        std::fs::rename(&sub, &away).unwrap();
        assert_eq!(
            refused(&mut ws, Gone::Folder),
            format!(
                "the folder {} is gone (deleted, moved, or not in this branch). tyr shows the \
                 project as it was last read, and writes nothing. It goes on by itself when the \
                 folder is back",
                sub.display()
            )
        );
        // In its place another one.
        project(&sub, "other", A);
        let said = refused(&mut ws, Gone::Another);
        assert!(said.contains("('demo/other', not 'demo/sub')"), "{said}");
        std::fs::remove_dir_all(&sub).unwrap();
        std::fs::rename(&away, &sub).unwrap();
        ws.refresh().unwrap();
        ws.still_there().unwrap();
        assert_eq!(shows(&ws), own);

        let (model, kept) = (sub.join("tyr-model.yaml"), sub.join("kept"));
        std::fs::rename(&model, &kept).unwrap();
        let said = refused(&mut ws, Gone::Model);
        let what = format!("tyr-model.yaml is gone from {}; put it back", sub.display());
        assert!(said.starts_with(&what), "{said}");
        std::fs::rename(&kept, &model).unwrap();

        project(&sub, "renamed", B);
        ws.still_there().unwrap();
        ws.refresh().unwrap();
        assert_eq!(shows(&ws), (Some("demo/renamed"), vec![B]));
    }

    /// <tyr-item id="112fd5ab-349c-46f4-bb5d-9faa70ae6bcf" type="unittest">
    /// A project opened stays the one it is when another could be found from where tyr was started:
    /// one that a branch brings into the folder it was started in, and one that `tyr-index.yaml` names
    /// by now. A command started there opens those.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_nearer_project_is_not_gone_over_to() {
        let (_d, outer, sub) = nested();
        let below = sub.join("docs");
        std::fs::create_dir(&below).unwrap();
        let mut ws = Workspace::open(&below, Access::ReadWrite).unwrap();
        project(&below, "nearer", A);
        ws.refresh().unwrap();
        assert_eq!(ws.project().model.id.as_deref(), Some("demo/sub"));
        let anew = Workspace::open(&below, Access::ReadWrite).unwrap();
        assert_eq!(anew.project().model.id.as_deref(), Some("demo/nearer"));

        std::fs::remove_file(outer.join("tyr-model.yaml")).unwrap();
        let index = outer.join(crate::model::index::INDEX_NAME);
        std::fs::write(&index, "projects: [sub]\n").unwrap();
        let mut ws = Workspace::open(&outer, Access::ReadWrite).unwrap();
        project(&outer.join("second"), "second", A);
        std::fs::write(&index, "projects: [second]\n").unwrap();
        ws.refresh().unwrap();
        assert_eq!(ws.project().model.id.as_deref(), Some("demo/sub"));
        let anew = Workspace::open(&outer, Access::ReadWrite).unwrap();
        assert_eq!(anew.project().model.id.as_deref(), Some("demo/second"));
    }

    /// <tyr-item id="4a1b1404-9a4d-40dd-9653-bc0a4683ebea" type="unittest">
    /// A model file that is away for a moment, as while git replaces it, is no gone project: a refresh
    /// waits for it. One that was gone already is not waited for again until it was back.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_model_replaced_is_waited_for() {
        let (_d, _outer, sub) = nested();
        let mut ws = Workspace::open(&sub, Access::ReadWrite).unwrap();
        let (model, kept) = (sub.join("tyr-model.yaml"), sub.join("kept"));
        std::fs::rename(&model, &kept).unwrap();
        // Put back at the first look that misses it.
        let (from, to) = (kept.clone(), model.clone());
        crate::model::index::MISSED
            .set(Some(Box::new(move || std::fs::rename(&from, &to).unwrap())));
        ws.refresh().unwrap();
        assert_eq!(shows(&ws), (Some("demo/sub"), vec![B]));

        std::fs::rename(&model, &kept).unwrap();
        assert_eq!(ws.refresh().unwrap_err().gone, Some(Gone::Model));
        let (from, to) = (kept.clone(), model.clone());
        crate::model::index::MISSED
            .set(Some(Box::new(move || std::fs::rename(&from, &to).unwrap())));
        assert_eq!(ws.refresh().unwrap_err().gone, Some(Gone::Model));
        assert!(kept.exists());
        crate::model::index::MISSED.set(None);
        std::fs::rename(&kept, &model).unwrap();
        ws.refresh().unwrap();
    }

    /// <tyr-item id="ab566874-432b-4431-a3c4-f1518437409b" type="unittest">
    /// An external project is opened only where it lies: with its folder gone, or holding another
    /// project, an operation run in it is refused, naming the folder, and the project above it is not
    /// written.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_external_is_not_the_project_above_it() {
        let (_d, outer, sub) = nested();
        let home = crate::api::Home {
            dir: outer.clone(),
            vcs: None,
            id: "demo/sub".into(),
            read_only: None,
        };
        let text = std::fs::read_to_string(outer.join("i.md")).unwrap();
        for other in [false, true] {
            let _ = std::fs::remove_dir_all(&sub);
            if other {
                project(&sub, "other", A);
            }
            let calls = [
                ("set", serde_json::json!({"item": A, "title": "Written"})),
                ("check", serde_json::json!({})),
            ];
            let edit = (
                "edit_model",
                serde_json::json!({"replace": "demo/", "with": "x/"}),
            );
            for (name, args) in calls.into_iter().chain((!other).then_some(edit)) {
                let e = (crate::api::ops::find(name).unwrap())
                    .run_external(
                        &sub,
                        Access::ReadWrite,
                        Locations::default(),
                        Some(home.clone()),
                        args,
                    )
                    .err()
                    .unwrap();
                let folder = sub.display().to_string();
                assert!(e.message.contains(&folder), "{name}: {e}");
            }
            for dir in [Some(&outer), other.then_some(&sub)].into_iter().flatten() {
                let now = std::fs::read_to_string(dir.join("i.md")).unwrap();
                assert!(!now.contains("Written"), "{now}");
            }
            assert_eq!(std::fs::read_to_string(outer.join("i.md")).unwrap(), text);
        }
    }

    /// <tyr-item id="248ca5c7-dbc5-410e-b4de-b94401455ed8" type="unittest">
    /// What tells another project from one whose id was changed: an item read before, in its model's
    /// text also where the model can't be read, so that a fault made with the new id can be repaired,
    /// but not in another's model. A project without items may get another id, and isn't taken for
    /// one with items; a project without an id is not an external's.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_project_is_told_from_a_changed_one() {
        let edit = crate::api::ops::find("edit_model").unwrap();
        let args = serde_json::json!({"replace": "from: nope", "with": "from: req"});
        let broken = |dir: &Path, id: &str| {
            let link = "links:\n  - {name: uses, from: nope, to: req, direction: up}\n";
            let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n{link}");
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        };
        let (_d, _, sub) = nested();
        let mut ws = Workspace::open(&sub, Access::ReadWrite).unwrap();
        let mut opened = Opened::from(&sub)
            .unwrap()
            .with_items(&Locations::default());
        project(&sub, "other", A);
        broken(&sub, "other");
        let e = edit.run(&mut ws, args.clone()).err().unwrap();
        assert_eq!(e.gone, Some(Gone::Another), "{e}");
        let e = opened.still_there(&Locations::default()).unwrap_err();
        assert_eq!(e.gone, Some(Gone::Another), "{e}");
        project(&sub, "mine", B);
        broken(&sub, "mine");
        assert!(ws.refresh().unwrap_err().gone.is_none());
        opened.still_there(&Locations::default()).unwrap();
        edit.run(&mut ws, args).unwrap();
        ws.refresh().unwrap();
        assert_eq!(shows(&ws), (Some("demo/mine"), vec![B]));

        // Without items.
        std::fs::remove_file(sub.join("i.md")).unwrap();
        ws.refresh().unwrap();
        let model = "id: demo/new\nitems:\n  - name: req\n";
        std::fs::write(sub.join("tyr-model.yaml"), model).unwrap();
        ws.refresh().unwrap();
        project(&sub, "other", A);
        assert_eq!(ws.refresh().unwrap_err().gone, Some(Gone::Another));

        holds(&sub, "demo/other", false).unwrap();
        std::fs::write(sub.join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        holds(&sub, "demo/other", true).unwrap();
        let e = holds(&sub, "demo/other", false).unwrap_err();
        assert!(
            e.message.ends_with("has no id; add `id: demo/other` to it"),
            "{e}"
        );
    }
}
