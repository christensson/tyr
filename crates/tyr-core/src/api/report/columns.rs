//! The fields `--field` names beside the items of the report's tables of gaps and of a run: how
//! far a safety class is open is read there, not looked up in the list of all items.

use std::collections::BTreeMap;

use super::{Named, ReportArgs, Section, named_summary, value_text};
use crate::api::events::EventsResult;
use crate::api::{ItemSummary, Workspace};
use crate::model::Model;
use crate::scan::Item;

/// Refuse a name among `args.fields` that is no field of the projects whose items the report
/// lists: this one, and with a run's results those whose items it judges, as a table's columns
/// are judged by the projects it asks (ADR 0071). What nobody can judge, since such a project is
/// not available, is told in notes.
pub(super) fn check(ws: &Workspace, args: &ReportArgs) -> crate::Result<Vec<String>> {
    let own = &ws.project().model;
    let refuse = |models: &[&Model], f: &String| {
        crate::api::diff::check_fields(models, "listed", std::slice::from_ref(f))
    };
    let world = ws.snapshot().world();
    let run = !args.events.is_empty()
        && (args.sections.is_empty() || args.sections.contains(&Section::Events));
    let (others, away) = match run && !args.fields.is_empty() {
        true => crate::api::events::judged_projects(&world, own),
        false => Default::default(),
    };
    let models: Vec<&Model> = (others.iter())
        .filter_map(|&k| Some(&world.member(k)?.project.model))
        .collect();
    let models: Vec<&Model> = [own].into_iter().chain(models).collect();
    let mut notes = Vec::new();
    for f in &args.fields {
        match (refuse(&models, f), away.is_empty()) {
            (Ok(()), _) => {}
            (Err(e), true) => return Err(e),
            (Err(_), false) => {
                let away: Vec<String> = away.iter().map(|p| format!("'{p}'")).collect();
                notes.push(format!(
                    "whether '{f}' is a field is not known, and its column is empty: no project read has it, and project {} is not available",
                    away.join(", ")
                ));
            }
        }
    }
    Ok(notes)
}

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
