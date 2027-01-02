//! The other projects of a version, told by its own models: those it lists, and theirs in turn,
//! each where the model there says it is. One in this repository is read from that version, also
//! when its folder is gone, renamed or another project's by now (ADR 0041).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::whole::{Whole, whole};
use crate::Result;
use crate::api::shared::Sharing;
use crate::api::{External, ExternalState, Loaded, NOT_FOUND, NOT_LOADED, Workspace};
use crate::model::shared::Texts;
use crate::model::{ExternalDecl, MODEL_NAMES, Model};
use crate::resolver::{self, Located, Source};
use crate::scan::Keep;
use crate::vcs::{self, Vcs};

/// Another project that a version lists.
pub(super) struct Listed {
    pub id: String,
    pub direct: bool,
    pub location: Option<Located>,
    pub found: Found,
}

pub(super) enum Found {
    /// In this repository: as the version has it, with the commit.
    There(Box<Whole>, String),
    /// Here now, where the version says: its own history tells what it was.
    Now(Loaded),
    /// Here now, where the version holds nothing: why.
    Unheld(Loaded, String),
    /// Not to be had: why.
    Away(String),
}

impl Listed {
    /// One as it is loaded now, or not.
    pub fn now(e: External) -> Listed {
        Listed {
            id: e.id,
            direct: e.direct,
            location: e.location,
            found: match e.state {
                ExternalState::Loaded(l) => Found::Now(l),
                ExternalState::Unavailable(why) => Found::Away(why),
            },
        }
    }
}

/// The projects that `model` lists, the one of `ws` at the version `rev` of its history `own`
/// (the commit `commit`), and theirs in turn; then those of `newer`, the version it is compared
/// with, that it does not list, where it holds them: what they were says what changed.
pub(super) fn listed(
    ws: &Workspace,
    own: &dyn Vcs,
    (rev, commit): (&str, &str),
    model: &Model,
    newer: Option<&Workspace>,
) -> Result<Vec<Listed>> {
    let asked = Asked {
        ws,
        own,
        rev,
        commit,
        texts: Texts::default(),
    };
    let mut out: Vec<Listed> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(PathBuf, ExternalDecl, bool)> = (model.externals.iter())
        .map(|d| (model.root.clone(), d.clone(), true))
        .collect();
    while let Some((declaring_root, decl, direct)) = queue.pop_front() {
        // The project itself, reached again through a cycle, is not another one.
        if model.id.as_deref() == Some(decl.id.as_str()) {
            continue;
        }
        if !seen.insert(decl.id.clone()) {
            // Those listed directly come first.
            continue;
        }
        let (mut location, mut found) = (None, Found::Away(NOT_LOADED.into()));
        if !ws.locations().skip {
            location = resolver::locate(&model.root, &declaring_root, &decl, ws.locations())?;
            let theirs;
            (found, theirs) = match &location {
                Some(at) => match asked.find(&decl.id, at) {
                    // Nothing here fails for a project that is no business of this one.
                    Err(e) if !direct => (Found::Away(e.message), None),
                    found => found?,
                },
                None => (Found::Away(NOT_FOUND.into()), None),
            };
            if let Some(m) = theirs {
                // From where it was listed, as a checkout finds them: a link may lead there.
                let from = (location.as_ref()).map_or(&m.root, |at| &at.path);
                queue.extend((m.externals.iter()).map(|d| (from.clone(), d.clone(), false)));
            }
        }
        out.push(Listed {
            id: decl.id,
            direct,
            location,
            found,
        });
    }
    let theirs = newer.map_or(&[][..], |w| &w.snapshot().externals);
    for e in theirs.iter().filter(|e| !seen.contains(&e.id)) {
        let Some(at) = &e.location else { continue };
        if let Ok((found @ (Found::There(..) | Found::Now(_)), _)) = asked.find(&e.id, at) {
            out.push(Listed {
                id: e.id.clone(),
                direct: e.direct,
                location: e.location.clone(),
                found,
            });
        }
    }
    Ok(out)
}

struct Asked<'a> {
    ws: &'a Workspace,
    own: &'a dyn Vcs,
    rev: &'a str,
    commit: &'a str,
    texts: Texts,
}

impl Asked<'_> {
    /// The project `id` at `at`, and the model that says which projects it lists.
    fn find(&self, id: &str, at: &Located) -> Result<(Found, Option<Model>)> {
        // A place given by this machine, not by the model, says nothing of the version.
        let here = match at.source {
            Source::ModelPath => self.own.place(&at.path),
            _ => None,
        };
        let Some((top, place)) = here else {
            return Ok(self.now(id, at));
        };
        let mut place = place;
        let mut root = at.path.clone();
        let mut file = self.model_file(self.commit, &place)?;
        if file.is_none()
            && let Some(real) = self.own.place_at(self.commit, &place)?
            && real != place
        {
            // Through a link that the version holds.
            file = self.model_file(self.commit, &real)?;
            root = resolver::lexical(&top.join(&real));
            place = real;
        }
        let Some((name, text)) = file else {
            return self.lacking(id, at, (&top, &place));
        };
        let path = root.join(name);
        let read = |vcs: &dyn Vcs| match Model::from_str_at(&text, &root, &path, vcs, self.commit) {
            Ok(m) => resolver::of_id(m, &at.path, id),
            Err(e) => Err(format!("invalid model {}: {}", path.display(), e.message)),
        };
        if let Some(l) = (self.loaded(id, at)).filter(|l| self.stands(l, &top, &place, name))
            && let Ok(model) = read(self.own)
        {
            return Ok((Found::Now(l), Some(model)));
        }
        // Its own history: its folder is gone, something else is there, or it lacks a file.
        let Some(vcs) = vcs::open_held(&top, &place)? else {
            return Ok((Found::Away("its repository is gone".into()), None));
        };
        let model = match read(&*vcs) {
            Ok(m) => m,
            Err(why) => return Ok((Found::Away(why), None)),
        };
        Ok(match whole(&model, &*vcs, self.commit)? {
            Ok(w) => {
                let found = Found::There(Box::new(w), self.commit.to_string());
                (found, Some(model))
            }
            Err(why) => (Found::Away(why), None),
        })
    }

    /// The project `id` where the version holds no model: one in a submodule or in a folder that
    /// version control ignores is taken as it is here; one that came later is not the
    /// version's.
    fn lacking(
        &self,
        id: &str,
        at: &Located,
        (top, place): (&Path, &str),
    ) -> Result<(Found, Option<Model>)> {
        let now = self.now(id, at);
        if self.nested(top, place)? {
            return Ok(match &now.0 {
                Found::Now(l) if self.shares(l) => {
                    let why = format!("it was in a submodule at {}, which is not here", self.rev);
                    (Found::Away(why), None)
                }
                _ => now,
            });
        }
        let lacks = format!("{} has no {}", self.rev, under(place, MODEL_NAMES[0]));
        Ok(match now {
            // In a repository of its own, which is asked.
            (Found::Now(l), lists) if !self.shares(&l) => (Found::Now(l), lists),
            (Found::Now(l), lists) if self.own.ignores(&under(place, MODEL_NAMES[0]))? => {
                (Found::Unheld(l, lacks), lists)
            }
            _ => (Found::Away(lacks), None),
        })
    }

    /// The project `id` at `at` as it is now.
    fn now(&self, id: &str, at: &Located) -> (Found, Option<Model>) {
        if let Some(l) = self.loaded(id, at) {
            let model = l.project.model.clone();
            return (Found::Now(l), Some(model));
        }
        let with = Sharing::default();
        match with.external(&at.path, id, &self.texts) {
            Err(why) => (Found::Away(why), None),
            Ok(m) => {
                let ((project, graph), _) = with.load(m.clone(), Keep::Nothing);
                (Found::Now(Loaded { project, graph }), Some(m))
            }
        }
    }

    /// The project `id`, when it is loaded here from `at`.
    fn loaded(&self, id: &str, at: &Located) -> Option<Loaded> {
        (self.ws.snapshot().externals.iter())
            .find(|e| e.id == id && e.location.as_ref() == Some(at))?
            .loaded()
            .cloned()
    }

    /// Whether the project loaded here is the one in the folder `place` of this work tree, with
    /// its model in the file `name`: no link leads elsewhere, and no repository of its own is
    /// there by now.
    fn stands(&self, l: &Loaded, top: &Path, place: &str, name: &str) -> bool {
        let m = &l.project.model;
        let canonical = |p: &Path| crate::store::canonical(p).ok();
        let names = place.split('/').filter(|n| !n.is_empty());
        let meant = canonical(top).map(|t| names.fold(t, |at, n| at.join(n)));
        meant.is_some()
            && canonical(&m.root) == meant
            && m.model_path.file_name().is_some_and(|n| n == name)
            && self.shares(l)
    }

    /// Whether the project loaded here is in this repository.
    fn shares(&self, l: &Loaded) -> bool {
        let theirs = vcs::open_external(&self.ws.project().model, &l.project.model);
        let theirs = (theirs.ok().flatten()).and_then(|v| v.repository());
        theirs.is_some() && theirs == self.own.repository()
    }

    /// The model file in the folder `place` at `rev`, by name, with its text.
    fn model_file(&self, rev: &str, place: &str) -> Result<Option<(&'static str, String)>> {
        for name in MODEL_NAMES {
            if let Some(text) = self.own.read_from_top(rev, &under(place, name))? {
                return Ok(Some((name, text)));
            }
        }
        Ok(None)
    }

    /// Whether `place` is in a repository of its own that the version records (a submodule).
    fn nested(&self, top: &Path, place: &str) -> Result<bool> {
        let Some(whole) = vcs::open_held(top, "")? else {
            return Ok(false);
        };
        let holds = |dir: &str| {
            (place.strip_prefix(dir)).is_some_and(|r| r.is_empty() || r.starts_with('/'))
        };
        Ok((whole.nested(self.commit)?.iter()).any(|(dir, _)| holds(dir)))
    }
}

/// `name` in the folder `place`, with `/`.
fn under(place: &str, name: &str) -> String {
    match place {
        "" => name.to_string(),
        _ => format!("{place}/{name}"),
    }
}
