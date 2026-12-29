//! Of a run judged at a version (`--head`): the projects that the judgement rests on and that
//! are read as they are now, or not at all, since what stood for that version is not known (ADR 0059). A
//! warning each, so that `--strict` never passes on evidence that cannot be made again.

use std::collections::BTreeSet;

use super::{Judged, TypeSection};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::World;
use crate::model::split_qualified;
use crate::query::Query;

/// The functions of a query that follow links into another project than the one asked.
const ACROSS: [&str; 4] = ["reaches", "reached_by", "related", "linked_from"];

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
    /// sections `types` rest on: one whose items they judge, or by whose links (`judged`); one
    /// that a rule excusing items may look into; and one that the model takes definitions from.
    pub(super) fn unnamed(
        &self,
        types: &[TypeSection],
        judged: &BTreeSet<String>,
    ) -> Vec<Diagnostic> {
        let Some(at) = self.at else {
            return Vec::new();
        };
        let model = &self.ws.project().model;
        let mut used: BTreeSet<&str> = judged.iter().map(String::as_str).collect();
        let mut across = false;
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
            for q in rules {
                across |= follows_links(q);
                if q.contains("selected") {
                    across |= self.selections(q, &mut used);
                }
            }
        }
        // Links count that are written here and in the projects listed: no other is looked into.
        if across {
            used.extend(crate::users::looked_into(&self.world));
        }
        (1..self.world.ids.len())
            .filter_map(|k| Some((k, self.world.ids[k]?, at.unknown(k)?)))
            .filter(|(_, id, _)| {
                let taken = format!("the definitions taken from {id} are as it is now");
                used.contains(id)
                    || model.taken_notes.iter().any(|n| n.starts_with(&taken))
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
}

impl<'a> Judged<'a> {
    /// Add to `used` the projects that the selections which the query `q` asks for are of: those
    /// their references and queries name. Whether one of their queries follows links.
    fn selections<'s>(&'s self, q: &str, used: &mut BTreeSet<&'s str>) -> bool {
        let p = self.ws.project();
        let names = Query::compile(q).map(|q| q.selected_names());
        let selects = |ty: &str| match &names {
            Ok(names) => names.iter().any(|n| n.as_deref().is_none_or(|n| n == ty)),
            Err(_) => true,
        };
        let types = p.model.selection_types();
        let of_one = |item: Option<usize>| {
            item.map(|i| &p.items[i])
                .is_some_and(|it| types.contains(&it.item_type.as_str()) && selects(&it.item_type))
        };
        let refs = p.refs.iter().filter(|r| of_one(r.item));
        used.extend(refs.filter_map(|r| r.project.as_deref()));
        let mut across = false;
        for x in p.queries.iter().filter(|x| of_one(x.item)) {
            used.extend(x.spec.project.as_deref());
            across |= follows_links(&x.spec.q);
        }
        across
    }
}

/// Whether the query `q` calls a function that follows links.
fn follows_links(q: &str) -> bool {
    ACROSS.iter().any(|f| q.contains(f))
}

/// The project that the name `PROJECT:NAME` is of.
fn of(name: &str) -> Option<&str> {
    split_qualified(name).map(|(p, _)| p)
}
