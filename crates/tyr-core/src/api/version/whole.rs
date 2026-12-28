//! A version of the project judged in place of the working tree (`tyr events --head`, `tyr
//! report --head`): the workspace with that version's items and model, and those of its
//! external projects (ADR 0059). What cannot be read as it was is refused, or for another
//! project named: never taken for that version in silence.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{At, ExternalAt, IGNORES_DIFFER, NOT_HERE, at_with};
use crate::api::Workspace;
use crate::api::report::{ExternalVersion, VersionInfo};
use crate::api::stamp::{self, Stamp};
use crate::model::Model;
use crate::vcs::Revision;
use crate::{Result, bail};

/// The project of a workspace as a version of it has it.
pub(crate) struct AtVersion {
    /// The workspace, its snapshot that version.
    pub ws: Workspace,
    /// The version: as it was given, its commit, its model, its externals.
    pub info: VersionInfo,
    /// What could not be read as it was, and how it was taken.
    pub notes: Vec<String>,
    /// The external projects, in the order of the snapshot's.
    externals: Vec<ExternalAt>,
    /// The project as it is now.
    now: Workspace,
}

impl AtVersion {
    /// The project of `ws` and its externals as revision `rev` holds them. Refused without
    /// version control, for a revision that is not there, and where a part of the project
    /// cannot be read there, or its model does not load.
    pub fn read(ws: &Workspace, rev: &str) -> Result<AtVersion> {
        let vcs = ws.vcs()?;
        let commit = vcs.show(rev)?.commit.id;
        let mut unread = Vec::new();
        let at = at_with(ws, &*vcs, rev, Some(&mut unread))?;
        if !unread.is_empty() {
            let more = match unread.len().saturating_sub(3) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            unread.truncate(3);
            bail!(
                InvalidInput,
                "{rev} cannot be judged from here, since not all of it can be read: {}{more}. \
                 Check it out in a directory of its own, and judge it there",
                unread.join("; ")
            );
        }
        let info = VersionInfo::of(rev, Some(commit.clone()), &at);
        let At {
            snapshot,
            model,
            externals,
            mut notes,
        } = at;
        let Some(snap) = snapshot else {
            bail!(
                InvalidInput,
                "the model at {rev} does not load: {}",
                model.err().unwrap_or_default()
            );
        };
        notes.retain(|n| !n.starts_with(IGNORES_DIFFER));
        // The text of an unfilled template is looked for as the template is now.
        let model = &snap.project.model;
        let templates: BTreeSet<String> = (model.items.iter())
            .filter_map(|i| i.template.as_deref())
            .map(|t| model.rel_path(t))
            .collect();
        for t in templates {
            let now = crate::store::read_string(&model.root.join(&t)).ok();
            let then = vcs.read_at(Some(&commit), &t).ok().flatten();
            let lines = |s: &Option<String>| s.as_ref().map(|s| s.replace("\r\n", "\n"));
            if lines(&now) != lines(&then) {
                notes.push(format!(
                    "the template {t} was another at {rev}: whether an item's text is its \
                     placeholder is judged by the one here now"
                ));
            }
        }
        let mut there = ws.clone();
        there.snapshot = Arc::new(snap);
        Ok(AtVersion {
            ws: there,
            info,
            notes,
            externals,
            now: ws.clone(),
        })
    }

    /// The commit judged.
    pub fn commit(&self) -> &str {
        self.info.commit.as_deref().unwrap_or_default()
    }

    /// The notes of submodules that are not here: what they hold there is not known.
    pub fn not_here(&self) -> impl Iterator<Item = &String> {
        self.notes.iter().filter(|n| n.contains(NOT_HERE))
    }

    /// The project as it is now, whose version control says what is where.
    pub fn now(&self) -> &Workspace {
        &self.now
    }

    /// External project `k` of the world (the opened one is 0).
    fn external(&self, k: usize) -> Option<&ExternalAt> {
        self.externals.get(k.checked_sub(1)?)
    }

    /// The commit of external project `k` of the world there, or why it is not known.
    pub fn external_commit(&self, k: usize) -> std::result::Result<&str, String> {
        let e = self.external(k).ok_or("it is not available")?;
        (e.commit.as_deref()).ok_or_else(|| match &e.unknown {
            Some(why) => format!("not known at {}: {why}", self.info.rev),
            None => "it is not available".to_string(),
        })
    }

    /// Why external project `k` of the world is read as it is now.
    pub fn unknown(&self, k: usize) -> Option<&str> {
        self.external(k)?.unknown.as_deref()
    }

    /// The model of project `k` of the world as it is now: the one version control is asked
    /// with ([`super::project_at`]).
    pub fn model_now(&self, k: usize) -> Option<&Model> {
        match k {
            0 => Some(&self.now.project().model),
            _ => Some(&self.external(k)?.now.as_ref()?.model),
        }
    }

    /// Refuse a path of `paths` under which the version holds no file: here it may be a file
    /// added since, and nothing at all would be reported on.
    pub fn holds(&self, scope: &crate::api::scope::Scope, paths: &[String]) -> Result<()> {
        if scope.is_all() {
            return Ok(());
        }
        let Some(files) = self.now.vcs()?.files_at(self.commit())? else {
            return Ok(());
        };
        for p in paths.iter().filter(|p| !p.trim().is_empty()) {
            let one = crate::api::scope::Scope::resolve(&self.now, std::slice::from_ref(p))?;
            if !one.is_all() && !files.iter().any(|f| one.contains(f)) {
                bail!(
                    NotFound,
                    "no file or directory '{p}' at {}: paths are of the version reported on",
                    self.info.rev
                );
            }
        }
        Ok(())
    }

    /// The stamp a checkout of the version gives: its commit without changes, and each
    /// external project at its commit there, or as it is now with why.
    pub fn stamp(&self) -> Result<Stamp> {
        let mut s = stamp::stamp(&self.ws)?;
        s.vcs = Some(Revision {
            commit: self.info.commit.clone(),
            dirty: false,
        });
        s.problem = None;
        for e in &mut s.externals {
            let Some(at) = self.externals.iter().find(|x| x.id == e.id) else {
                continue;
            };
            if let Some(why) = &at.unknown {
                e.problem = Some(format!(
                    "taken as it is now, its version at {} is not known: {why}",
                    self.info.rev
                ));
            } else if at.commit.is_some() {
                e.vcs = Some(Revision {
                    commit: at.commit.clone(),
                    dirty: false,
                });
                e.problem = None;
            }
        }
        Ok(s)
    }
}

impl VersionInfo {
    /// Version `rev`, at `commit`, as `at` read it.
    pub(in crate::api) fn of(rev: &str, commit: Option<String>, at: &At) -> VersionInfo {
        VersionInfo {
            rev: rev.to_string(),
            commit,
            model: at.model.as_ref().ok().cloned(),
            externals: (at.externals.iter())
                .map(|e| ExternalVersion {
                    id: e.id.clone(),
                    commit: e.commit.clone(),
                    version: e.version.clone(),
                })
                .collect(),
        }
    }
}
