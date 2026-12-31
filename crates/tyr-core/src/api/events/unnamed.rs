//! Of a run judged at a version (`--head`): the projects that the judgement rests on and that
//! are read as they are now, or not at all, since what stood for that version is not known (ADR 0059). A
//! warning each, so that `--strict` never passes on evidence that cannot be made again.
//!
//! And of any run: those whose copy is not the version the model names, or not known to be,
//! as `check` says it (ADR 0058), since the items judged are then that copy's; and where items
//! may stand that were not read, in this project or in one the judgement rests on; and the
//! projects it rests on that are not available, whose items are in no list then.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{Judged, TypeSection, external};
use crate::api::version::named::{CopyIs, NamedVersion};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::{ItemRef, World};
use crate::model::{Model, split_qualified};
use crate::vcs::Vcs;
use crate::vcs::across::Across;

/// The ids of the other projects whose items the sections `types` judge, or are judged by.
pub(crate) fn judged_by(world: &World, types: &[TypeSection]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for t in types {
        out.extend((t.targets.iter()).filter_map(|r| r.item.project.clone()));
        for i in t.through.iter().flat_map(|x| &x.items) {
            out.extend(i.item.project.clone());
            let targets = i.targets.iter().filter(|l| l.at.project > 0);
            out.extend(targets.filter_map(|l| world.ids[l.at.project].map(str::to_string)));
        }
    }
    out
}

impl Judged<'_> {
    /// An `external-version-unnamed` warning for each project not read as it was that the
    /// sections `types` rest on, and one that the model takes definitions from.
    pub(super) fn unnamed(
        &self,
        types: &[TypeSection],
        judged: &BTreeSet<String>,
    ) -> Vec<Diagnostic> {
        let Some(at) = self.at else {
            return Vec::new();
        };
        let model = &self.ws.project().model;
        let used = self.rests_on(types, judged);
        (1..self.world.ids.len())
            .filter_map(|k| Some((k, self.world.ids[k]?, at.unknown(k)?)))
            .filter(|(_, id, _)| {
                let taken = format!("the definitions taken from {id} are as it is now");
                used.contains(id) || model.taken_notes.iter().any(|n| n.starts_with(&taken))
            })
            .map(|(k, id, why)| {
                let rev = &at.info.rev;
                let missing = format!(
                    "project '{id}' is not judged as it was at {rev}: {why}. Items of it, and \
                     what links to them, are left out"
                );
                let message = format!(
                    "project '{id}' is judged as it is now, not as it was at {rev}: {why}. The answer \
                     can change when that project does; name its `version` under `externals` for \
                     the versions to come"
                );
                let message = match self.world.member(k) {
                    Some(_) => message,
                    None => missing,
                };
                crate::check::model_diag(
                    model,
                    Severity::Warning,
                    Code::ExternalVersionUnnamed,
                    message,
                )
            })
            .collect()
    }

    /// An `external-version-differs` warning for each project that the sections `types` rest
    /// on, or that the model takes definitions from, whose copy is not the version named of it,
    /// or not known to be; at a version, for one that stood at another then.
    pub(super) fn other_versions(
        &self,
        types: &[TypeSection],
        judged: &BTreeSet<String>,
    ) -> Vec<Diagnostic> {
        let differ: Vec<(usize, String)> = (1..self.world.ids.len())
            .filter(|&k| self.at.is_none_or(|a| a.unknown(k).is_none()))
            .filter_map(|k| Some((k, self.world.versions[k]?.warning(self.world.ids[k]?)?)))
            .collect();
        if differ.is_empty() {
            return Vec::new();
        }
        let model = &self.ws.project().model;
        let used = self.rests_on(types, judged);
        let last = std::cell::OnceCell::new();
        let mut out = Vec::new();
        for (k, warning) in differ {
            let id = self.world.ids[k].unwrap_or_default();
            if !used.contains(id) && !model.taken.iter().any(|t| t.through().contains(&id)) {
                continue;
            }
            let Some(v) = self.world.versions[k] else {
                continue;
            };
            let message = match self.at {
                Some(at) => format!(
                    "project '{id}' is judged as it was at {}, at commit {}, which is {} version {}, \
                     which the model there names",
                    at.info.rev,
                    short(at.external_commit(k).unwrap_or("not known")),
                    match v.copy {
                        CopyIs::Differs => "not",
                        _ => "not known to be",
                    },
                    v.name
                ),
                // From the same copy, when it has that version.
                None if self.judges_by(last.get_or_init(|| self.last_model()).as_ref(), k, v) => {
                    format!(
                        "{warning}; or judge by that version from this copy: {}",
                        self.command("HEAD")
                    )
                }
                None => warning,
            };
            out.push(crate::check::model_diag(
                model,
                Severity::Warning,
                Code::ExternalVersionDiffers,
                message,
            ));
        }
        out
    }

    /// An `items-not-read` warning for this project, whose own check names each place, and one for
    /// each of those `check` warns of that the sections `types` rest on: an item in such a place
    /// is in no list of what has no result.
    pub(super) fn not_read(
        &self,
        types: &[TypeSection],
        judged: &BTreeSet<String>,
    ) -> Vec<Diagnostic> {
        let all = crate::not_read::of(&self.world);
        if all.is_empty() {
            return Vec::new();
        }
        let own = self.world.own().project;
        let used = self.rests_on(types, judged);
        // (`tyr check` reads the project as it is now, not as it was at a version.)
        let see = if self.at.is_some() {
            ""
        } else {
            " (`tyr check`)"
        };
        (all.into_iter())
            .filter(|n| n.project.as_deref().is_none_or(|id| used.contains(id)))
            .map(|n| {
                let message = n.text() + see;
                let (code, warning) = (Code::ItemsNotRead, Severity::Warning);
                let mut d = crate::check::model_diag(&own.model, warning, code, message);
                if n.project.is_none()
                    && let Some((file, line)) = crate::not_read::places(own).first()
                {
                    (d.file, d.line) = (file.to_string(), *line);
                }
                d
            })
            .collect()
    }

    /// An `external-unavailable` warning for each project that is not available and whose items
    /// the sections `types` judge: one of an event type's targets, of a `PROJECT:LINK`, or that a
    /// link of `through` may go into from a target. Its items without a test would be listed if it
    /// were there, also where nothing here links into it. Nothing of any other listed project, nor
    /// of one that [`Judged::unnamed`] tells.
    pub(super) fn unavailable(
        &self,
        types: &[TypeSection],
        judged: &BTreeSet<String>,
    ) -> Vec<Diagnostic> {
        let model = &self.ws.project().model;
        let w = &self.world;
        let mut missing: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        // The links of the targets that count, by their items and places.
        let mut links: BTreeMap<String, BTreeSet<(ItemRef, usize)>> = BTreeMap::new();
        for t in types {
            let Some(def) = model.event_type(&t.event_type) else {
                continue;
            };
            // Without an outcome nothing is judged: the events are listed.
            let Some(outcome) = &def.outcome else {
                continue;
            };
            let vias: Vec<external::Via> = (outcome.through.iter())
                .map(|l| external::Via::new(w, model, def, l))
                .collect();
            let names = (def.targets.iter().chain(&outcome.through))
                .chain(vias.iter().flat_map(|v| &v.reach));
            let gone: BTreeSet<&str> = (names.filter_map(|n| of(n)))
                .filter(|id| w.index_of(id).is_none_or(|k| w.member(k).is_none()))
                .collect();
            if gone.is_empty() {
                continue;
            }
            for r in self.targets_of(def) {
                for (n, l) in w.item(r).links.iter().enumerate() {
                    if let Some(id) = l.project.as_deref().filter(|id| gone.contains(id))
                        && vias.iter().any(|v| v.meets(r, &l.link_type))
                    {
                        links.entry(id.to_string()).or_default().insert((r, n));
                    }
                }
            }
            for id in gone {
                missing.entry(id.to_string()).or_default().push(&def.name);
            }
        }
        let used = self.rests_on(types, judged);
        let told = |id: &str| {
            let unknown = |k: usize| self.at.is_some_and(|a| a.unknown(k).is_some());
            used.contains(id) && w.index_of(id).is_some_and(unknown)
        };
        // (`tyr projects` shows the projects as they are now, not as they were at a version.)
        let see = match self.at {
            Some(_) => "",
            None => " (see `tyr projects`)",
        };
        (missing.into_iter())
            .filter(|(id, _)| !told(id))
            .map(|(id, by)| {
                let why = w.index_of(&id).and_then(|k| w.problems[k]);
                let by: Vec<String> = by.iter().map(|n| format!("'{n}'")).collect();
                let into = match links.get(&id).map_or(0, BTreeSet::len) {
                    0 => String::new(),
                    1 => ", and 1 link of its targets goes into it".to_string(),
                    n => format!(", and {n} links of its targets go into it"),
                };
                crate::check::model_diag(
                    model,
                    Severity::Warning,
                    Code::ExternalUnavailable,
                    format!(
                        "project '{id}' is not available ({}): the items there that events {} \
                         judges are in no list, tested or not{into}{see}",
                        why.unwrap_or("not loaded"),
                        by.join(", "),
                    ),
                )
            })
            .collect()
    }

    /// The version control of the opened project, its last commit, and its model there.
    fn last_model(&self) -> Option<(Box<dyn Vcs>, String, Model)> {
        let model = &self.ws.project().model;
        if self.paths.is_empty() || (model.vcs.is_none() && self.ws.home_vcs.is_none()) {
            return None;
        }
        let there = || -> crate::Result<Option<_>> {
            let vcs = self.ws.vcs()?;
            let commit = vcs.show(vcs.head())?.commit.id;
            let file = model.rel_path(&model.model_path);
            let Some(text) = vcs.read_at(Some(&commit), &file)? else {
                return Ok(None);
            };
            let m = Model::from_str_at(&text, &model.root, &model.model_path, &*vcs, &commit)?;
            Ok(Some((vcs, commit, m)))
        };
        there().ok().flatten()
    }

    /// Whether `--head HEAD` judges project `k` by `v` from the copy here: the last commit
    /// (`last`) names it too, and the other project is in a repository of its own, not in this
    /// one or a submodule of it, whose version is the one recorded.
    fn judges_by(
        &self,
        last: Option<&(Box<dyn Vcs>, String, Model)>,
        k: usize,
        v: &NamedVersion,
    ) -> bool {
        let (Some((vcs, commit, then)), Some(m)) = (last, self.world.member(k)) else {
            return false;
        };
        let id = self.world.ids[k].unwrap_or_default();
        // Without an event type there, `--head HEAD` is refused.
        if v.commit.is_none()
            || then.events.is_empty()
            || crate::api::version::named::of(then, id) != Some(&*v.name)
        {
            return false;
        }
        let top = |root: &Path| crate::vcs::top(&crate::store::canonical(root).ok()?);
        let root = &self.ws.project().model.root;
        let (Some(here), Some(there)) = (top(root), top(&m.project.model.root)) else {
            return false;
        };
        if here == there {
            return false;
        }
        // In a directory of this repository: a submodule, or a clone it knows nothing of.
        !there.starts_with(&here)
            || (Across::new(&**vcs, root).nested(commit, &there)).is_ok_and(|c| c.is_none())
    }

    /// The projects that the sections `types` rest on: those whose items they judge, or by
    /// whose links (`judged`); and those that a rule excusing items may look into.
    fn rests_on<'s>(
        &'s self,
        types: &[TypeSection],
        judged: &'s BTreeSet<String>,
    ) -> BTreeSet<&'s str> {
        let model = &self.ws.project().model;
        let mut used: BTreeSet<&str> = judged.iter().map(String::as_str).collect();
        let mut queries: Vec<&String> = Vec::new();
        for t in types {
            let Some(def) = model.event_type(&t.event_type) else {
                continue;
            };
            let through = (def.outcome.iter()).flat_map(|o| &o.through);
            used.extend((def.targets.iter().chain(through)).filter_map(|n| of(n)));
            // Through this model's own link, the requirements may be another project's.
            used.extend(
                (model.links.iter())
                    .filter(|l| t.through.iter().any(|x| x.link == l.name))
                    .flat_map(|l| l.to.iter())
                    .filter_map(|n| of(n)),
            );
            let rules = (t.out_of_scope.iter().map(|r| &r.items)).chain(
                t.through
                    .iter()
                    .flat_map(|x| &x.exceptions)
                    .map(|e| &e.items),
            );
            queries.extend(rules);
        }
        used.extend(crate::users::asked_by(
            &self.world,
            queries.iter().map(|q| q.as_str()),
        ));
        used
    }
}

/// A commit's first characters.
fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

/// The project that the name `PROJECT:NAME` is of.
fn of(name: &str) -> Option<&str> {
    split_qualified(name).map(|(p, _)| p)
}
