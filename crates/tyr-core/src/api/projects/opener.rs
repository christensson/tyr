//! What the model of the project that opened another one says of it now: whether it may still be
//! changed from there, for a front end that keeps running (ADR 0013, "Read-only externals").

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::{in_own_directory, read_only_here};
use crate::api::Home;
use crate::disk::Stamp;
use crate::model::Model;
use crate::model::shared::{Texts, as_written};
use crate::resolver::{Locations, locate, model_at_with, model_file_at};
use crate::shell::Word;
use crate::{ErrorKind, Result, err};

/// What a model says of a project it, or one it uses, lists under `externals`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Writable,
    /// `readonly: true`: changed only in its own directory.
    Readonly,
    /// No longer listed.
    Gone,
    /// In another folder than the one it was opened in; `None`: no source names one.
    Elsewhere(Option<PathBuf>),
}

/// The project that opened another as its external, to be asked again before each write
/// there: its model may have been changed since.
#[derive(Debug, Clone)]
pub struct Opener {
    dir: PathBuf,
    /// The id it gives the project it opened, and where that was then.
    id: String,
    at: PathBuf,
    locations: Locations,
    /// This tyr was opened in the project it asks for (`--project`).
    opened_here: bool,
    started_read_only: bool,
}

impl Opener {
    /// The project in `home`'s directory, which opened the one in `at`.
    pub fn new(home: &Home, at: &Path, locations: Locations) -> Opener {
        Opener {
            dir: home.dir.clone(),
            id: home.id.clone(),
            at: at.to_path_buf(),
            locations,
            opened_here: false,
            started_read_only: false,
        }
    }

    /// For a tyr opened in that project (`--project`): what it says names the model it asks by its
    /// folder, since the user is in another project, and another folder needs a new start.
    pub fn opened_here(mut self) -> Opener {
        self.opened_here = true;
        self
    }

    /// For a server that serves the project read-only as long as it runs, since the entry said
    /// `readonly: true` when it was started: its tools and its endpoint were set by that.
    pub fn started_read_only(mut self, so: bool) -> Opener {
        self.started_read_only = so;
        self
    }

    /// The time and length of its model file: as long as they stay, it says the same.
    pub fn stamp(&self) -> Stamp {
        crate::store::stamp(&model_file_at(&self.dir).ok()?)
    }

    /// What its model says of the project now, read from the file. Fails when it can't be
    /// read; one that only lacks another project it needs says it all the same.
    pub fn says(&self) -> Result<Entry> {
        let file = model_file_at(&self.dir).map_err(|why| err!(Model, "{why}"))?;
        let texts = Texts::default();
        let externals = match Model::load_with(&file, &self.locations, &texts) {
            Ok(m) => m.externals,
            Err(e) if e.kind == ErrorKind::Unavailable => {
                match texts.read(&file).ok().and_then(|t| as_written(&t)) {
                    Some(m) => m.externals,
                    None => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        if externals.iter().any(|d| d.id == self.id && d.readonly) {
            return Ok(Entry::Readonly);
        }
        // As opening it goes: its externals first, then theirs.
        let own = externals.iter().position(|d| d.id == self.id);
        let mut queue: VecDeque<_> = match own {
            Some(n) => [(self.dir.clone(), externals[n].clone())].into(),
            None => (externals.into_iter().map(|d| (self.dir.clone(), d))).collect(),
        };
        let mut seen = HashSet::new();
        while let Some((declaring, decl)) = queue.pop_front() {
            if !seen.insert(decl.id.clone()) {
                continue;
            }
            let at = locate(&self.dir, &declaring, &decl, &self.locations)?.map(|l| l.path);
            if decl.id == self.id {
                return Ok(match at {
                    Some(at) if crate::resolver::same_dir(&at, &self.at) => Entry::Writable,
                    at => Entry::Elsewhere(at),
                });
            }
            if let Some(m) = at.and_then(|at| model_at_with(&at, &decl.id, &texts).ok()) {
                queue.extend(m.externals.into_iter().map(|d| (m.root.clone(), d)));
            }
        }
        Ok(Entry::Gone)
    }

    /// Why nothing may be written in the project now, if it may not; `command`: what makes the
    /// change in its own directory, as the words after `tyr -C DIR`.
    pub fn refuses(&self, command: &Word) -> Option<String> {
        match self.says() {
            Ok(Entry::Writable) => (self.started_read_only).then(|| {
                format!(
                    "project '{}' was read-only from the project that opened it when this tyr was \
                     started; start it again to change it here",
                    self.id
                )
            }),
            Ok(Entry::Readonly) => Some(read_only_here(&self.id, &self.at, command)),
            Ok(Entry::Gone) => Some(gone(&self.id, &self.at, &self.model_said(), command)),
            Ok(Entry::Elsewhere(at)) => Some(crate::hint!(
                "project '{}' is {} by {} now, not in {}: {} to change it there, or change this \
                 copy in its own directory (`{}`)",
                self.id,
                at.map_or("in no known folder".into(), |at| {
                    format!("in {}", crate::store::shown_dir(&at))
                }),
                self.model_said(),
                crate::store::shown_dir(&self.at),
                match self.opened_here {
                    true => "start tyr again",
                    false => "try again",
                },
                in_own_directory(&self.at, command)
            )),
            Err(e) => Some(format!(
                "nothing written in project '{}': {} can't be read, so tyr can't tell whether it \
                 may be changed from here: {}",
                self.id,
                self.model_said(),
                e.message
            )),
        }
    }

    /// The model asked, as a refusal names it.
    fn model_said(&self) -> String {
        match self.opened_here {
            true => format!("the model in {}", crate::store::shown_dir(&self.dir)),
            false => THIS_MODEL.into(),
        }
    }
}

const THIS_MODEL: &str = "this project's model";

/// The refusal of a write in project `id`, at `dir`, that the opened project's model listed
/// when tyr was started, and no longer does.
pub fn not_listed(id: &str, dir: &Path, command: &Word) -> String {
    gone(id, dir, THIS_MODEL, command)
}

fn gone(id: &str, dir: &Path, model: &str, command: &Word) -> String {
    crate::hint!(
        "project '{id}' is no longer listed under `externals` in {model}: add it \
         again, or change it in its own directory (`{}`)",
        in_own_directory(dir, command)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="d47ed657-3889-4a19-bb05-fb4f3ab9d8b5" type="unittest">
    /// The project that opened another is asked of it by its files as they are: a mark set and
    /// taken away, an entry removed, given another folder or none, and a model that can't be
    /// read each say so, and the refusal names the way out. One that only an external lists is
    /// found through it, one that lacks a project it needs says it all the same, and a server
    /// started while the project was marked refuses after the mark went.
    /// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_opening_project_is_asked_again() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path();
        let model = |dir: &str, text: &str| {
            std::fs::create_dir_all(t.join(dir)).unwrap();
            std::fs::write(t.join(dir).join("tyr-model.yaml"), text).unwrap();
        };
        let items = "items:\n  - name: req\n";
        let a = |entry: &str| model("a", &format!("id: a\n{items}externals:\n  - {entry}\n"));
        model(
            "b",
            &format!("id: b\n{items}externals:\n  - {{id: c, path: ../c, readonly: true}}\n"),
        );
        model("c", &format!("id: c\n{items}"));
        let opener = |id: &str| {
            let home = Home {
                dir: t.join("a"),
                vcs: None,
                id: id.into(),
                read_only: None,
            };
            Opener::new(&home, &t.join(id), Locations::default())
        };
        let b = opener("b");
        let says = || b.says().unwrap();

        a("{id: b, path: ../b}");
        let first = b.stamp();
        assert_eq!(says(), Entry::Writable);
        assert_eq!(b.refuses(&"tui".into()), None);
        // Of c, only a's own entry counts.
        assert_eq!(opener("c").says().unwrap(), Entry::Writable);
        a("{id: b, path: ../b, readonly: true}");
        assert_ne!(b.stamp(), first);
        assert_eq!(says(), Entry::Readonly);
        assert_eq!(
            b.refuses(&"tui".into()),
            Some(read_only_here("b", &t.join("b"), &"tui".into()))
        );
        a("{id: b, path: ../c}");
        assert_eq!(says(), Entry::Elsewhere(Some(t.join("c"))));
        let why = b.refuses(&"tui".into()).unwrap();
        assert!(
            why.contains("by this project's model now") && why.contains("try again"),
            "{why}"
        );
        let why = b.clone().opened_here().refuses(&"tui".into()).unwrap();
        let by = crate::store::shown_dir(&t.join("a"));
        assert!(
            why.contains(&format!("by the model in {by} now"))
                && why.contains("start tyr again")
                && why.contains("tui`)"),
            "{why}"
        );
        a("{id: b}");
        assert_eq!(says(), Entry::Elsewhere(None));
        assert!(
            b.refuses(&"tui".into())
                .unwrap()
                .contains("in no known folder")
        );
        a("{id: other, path: ../c}");
        assert_eq!(says(), Entry::Gone);
        assert!(
            b.refuses(&"tui".into())
                .unwrap()
                .contains("no longer listed")
        );
        // Not to be read, with a word of what is wrong; nor there at all.
        a("{id: b, path: ../b, readonly: maybe}");
        let why = b.refuses(&"tui".into()).unwrap();
        assert!(why.starts_with("nothing written in project 'b'"), "{why}");
        std::fs::remove_file(t.join("a/tyr-model.yaml")).unwrap();
        assert!(b.says().is_err() && b.refuses(&"tui".into()).is_some());
        // It lacks a project it takes definitions from: its entries can be read.
        let lacks = |more: &str| {
            let uses = "externals:\n  - {id: lib, path: ../lib, uses: {field_types: [verdict]}}\n";
            model(
                "a",
                &format!("id: a\n{items}{uses}  - {{id: b, path: ../b{more}}}\n"),
            );
            says()
        };
        assert_eq!(lacks(""), Entry::Writable);
        assert_eq!(lacks(", readonly: true"), Entry::Readonly);

        let b = opener("b").started_read_only(true);
        assert_eq!(
            b.refuses(&"tui".into()),
            Some(read_only_here("b", &t.join("b"), &"tui".into()))
        );
        a("{id: b, path: ../b}");
        assert!(b.refuses(&"tui".into()).unwrap().contains("start it again"));
    }
}
