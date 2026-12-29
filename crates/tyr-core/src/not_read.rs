//! Places where an item may stand that no read of the project gives: a file that cannot be read
//! or is not UTF-8, a tag that is misspelt, cut short or never closed, an item without a type or
//! of one the model lacks. `check` fails on each. What counts items, such as `coverage`, `events`
//! and `info`, asks here how many there are, since a number that lacks them looks the same as a
//! full one. The only place that decides it, for this project and for the others it asks.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Serialize;

use crate::diagnostic::Severity;
use crate::graph::World;
use crate::model::split_qualified;
use crate::scan::Project;
use crate::users::Listed;

/// How many such places a project has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NotRead {
    /// Another project, by its id; left out for this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub places: usize,
}

impl NotRead {
    /// `1 place could not be read, so items may be missing here`: the same in every front end.
    pub fn text(&self) -> String {
        let s = if self.places == 1 { "" } else { "s" };
        match &self.project {
            None => format!(
                "{} place{s} could not be read, so items may be missing here",
                self.places
            ),
            Some(p) => format!(
                "{} place{s} of {p} could not be read, so items of it may be missing here",
                self.places
            ),
        }
    }
}

/// The places of `p`, each once, by file and line: what the scan found, and the items whose
/// type `check` finds missing or unknown.
pub fn places(p: &Project) -> BTreeSet<(&str, usize)> {
    let hidden = (p.diagnostics.iter())
        .filter(|d| d.severity == Severity::Error && d.code.hides_items())
        .map(|d| (d.file.as_str(), d.line));
    let untyped = (p.items.iter())
        .inspect(|_| {
            #[cfg(test)]
            crate::growth::step();
        })
        .filter(|it| p.model.item_type(&it.item_type).is_none())
        .map(|it| (it.file.as_str(), it.line));
    hidden.chain(untyped).collect()
}

/// The projects that the opened one lists and rests on, by their place in the world: a link
/// written here leads into it, a link rule or event type of the model names its types, or an
/// exception of a rule follows links into it: one not read may excuse an item. What is
/// wrong in any other, such as a customer of this product, is no business of this one.
fn asked(w: &World) -> BTreeSet<usize> {
    let own = w.own().project;
    let links = (own.items.iter())
        .filter(|it| !it.obsolete)
        .flat_map(|it| &it.links)
        .filter_map(|l| l.project.as_deref());
    let rules = own.model.links.iter().flat_map(|r| r.external_projects());
    let events = (own.model.events.iter())
        .flat_map(|e| (e.targets.iter()).chain(e.outcome.iter().flat_map(|o| &o.through)))
        .filter_map(|n| Some(split_qualified(n)?.0));
    let excepted = (own.model.links.iter())
        .flat_map(|r| [true, false].map(|incoming| r.exceptions(incoming)))
        .flatten()
        .map(|x| x.items.as_str());
    let excepted = crate::users::asked_by(w, excepted);
    let named: BTreeSet<&str> = links.chain(rules).chain(events).chain(excepted).collect();
    let listed = Listed::new(w);
    (named.into_iter())
        .filter_map(|id| w.index_of(id))
        .filter(|k| listed.loaded.contains(k))
        .collect()
}

/// The places of the other projects that this one rests on, a row for each that has any.
pub fn elsewhere(w: &World) -> Vec<NotRead> {
    (asked(w).into_iter())
        .filter_map(|k| {
            let places = places(w.member(k)?.project).len();
            (places > 0).then(|| NotRead {
                project: w.ids[k].map(str::to_string),
                places,
            })
        })
        .collect()
}

/// The places of this project, then those [`elsewhere`]: of the whole project, also where
/// only some of its paths are asked for, since what a file that is not read holds is not known.
pub fn of(w: &World) -> Vec<NotRead> {
    let places = places(w.own().project).len();
    let own = (places > 0).then_some(NotRead {
        project: None,
        places,
    });
    own.into_iter().chain(elsewhere(w)).collect()
}

#[cfg(test)]
mod tests;
