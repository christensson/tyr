//! Of a run judged at a version (`--head`): the projects that the judgement rests on and that
//! are read as they are now, or not at all, since what stood for that version is not known (ADR 0059). A
//! warning each, so that `--strict` never passes on evidence that cannot be made again.

use std::collections::BTreeSet;

use super::{Judged, TypeSection};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::model::split_qualified;

/// The functions of a query that may read an item of another project than the one asked for.
const ACROSS: [&str; 6] = [
    "selected",
    "reaches",
    "reached_by",
    "related",
    "links_to",
    "linked_from",
];

impl Judged<'_> {
    /// An `external-version-unnamed` warning for each project not read as it was that the
    /// sections `types` rest on: one whose items they judge, or by whose links; one that a
    /// rule excusing items may look into; and one that the model takes definitions from.
    pub(super) fn unnamed(&self, types: &[TypeSection]) -> Vec<Diagnostic> {
        let Some(at) = self.at else {
            return Vec::new();
        };
        let model = &self.ws.project().model;
        let mut used: BTreeSet<&str> = BTreeSet::new();
        let mut across = false;
        for t in types {
            let Some(def) = model.event_type(&t.event_type) else {
                continue;
            };
            let through = (def.outcome.iter()).flat_map(|o| &o.through);
            used.extend((def.targets.iter().chain(through)).filter_map(|n| of(n)));
            used.extend((t.targets.iter()).filter_map(|r| r.item.project.as_deref()));
            for x in &t.through {
                for i in &x.items {
                    used.extend(i.item.project.as_deref());
                    used.extend((i.targets.iter()).filter_map(|l| self.world.ids[l.at.project]));
                }
            }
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
            across |= rules
                .into_iter()
                .any(|q| ACROSS.iter().any(|f| q.contains(f)));
        }
        (1..self.world.ids.len())
            .filter_map(|k| Some((k, self.world.ids[k]?, at.unknown(k)?)))
            .filter(|(_, id, _)| {
                let taken = format!("the definitions taken from {id} are as it is now");
                across
                    || used.contains(id)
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

/// The project that the name `PROJECT:NAME` is of.
fn of(name: &str) -> Option<&str> {
    split_qualified(name).map(|(p, _)| p)
}
