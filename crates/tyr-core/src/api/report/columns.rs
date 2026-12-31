//! The fields `--field` names beside the items of the report's tables of gaps and of a run: how
//! far a safety class is open is read there, not looked up in the list of all items.

use std::collections::BTreeMap;

use super::{Named, named_summary, value_text};
use crate::api::events::EventsResult;
use crate::api::{ItemSummary, Workspace};
use crate::scan::Item;

/// The fields asked for, of the items of `ws` and of the projects it uses.
#[derive(Clone, Copy)]
pub(super) struct Columns<'a> {
    pub(super) ws: &'a Workspace,
    pub(super) fields: &'a [String],
}

impl Columns<'_> {
    /// `s` named, with these fields.
    pub(super) fn named(&self, s: &ItemSummary) -> Named {
        Named {
            fields: self.of(s),
            ..named_summary(s)
        }
    }

    /// The fields of the item that it has; none are asked for: none.
    fn of(&self, s: &ItemSummary) -> BTreeMap<String, String> {
        let item = (!self.fields.is_empty()).then(|| self.item(s)).flatten();
        let Some(it) = item else {
            return BTreeMap::new();
        };
        let value = |f: &str| match f {
            "type" => Some(it.item_type.clone()),
            "obsolete" => it.obsolete.then(|| "true".to_string()),
            f => it.fields.get(f).map(value_text),
        };
        (self.fields.iter())
            .filter_map(|f| Some((f.clone(), value(f)?)))
            .collect()
    }

    fn item(&self, s: &ItemSummary) -> Option<&Item> {
        let w = self.ws.snapshot().world();
        let k = match &s.project {
            None => 0,
            Some(p) => w.index_of(p)?,
        };
        let m = w.member(k)?;
        m.project.items.get(*m.graph.by_id.get(&s.id)?)
    }

    /// The items a run's results are said of.
    pub(super) fn of_run(&self, e: &mut EventsResult) {
        if self.fields.is_empty() {
            return;
        }
        for i in (e.types.iter_mut())
            .flat_map(|t| &mut t.through)
            .flat_map(|x| &mut x.items)
        {
            i.fields = self.of(&i.item);
        }
    }
}
