//! How far the projects that use a served one are, for the web UI's first page: a few rows at a
//! time, each counted from that project's own workspace, as its own first page is, and kept
//! until the project changes.

use std::sync::{Arc, Mutex, PoisonError};

use tyr_core::api::how_far::{NOT_SERVED, Row, UNREAD, Using, UsingRow, not_available, short};
use tyr_core::users::Users;

use crate::Hub;
use crate::hub::Project;

/// What a window asks: the rows from this one on.
#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AskUsing {
    pub(crate) from: usize,
}

/// A project's row, and which numbers those were ([`Project::to_count`]).
#[derive(Default)]
pub(crate) struct Counted(Mutex<Option<(u64, Row)>>);

impl Hub {
    /// The projects that use `project`, from the row asked for on, and the revision of `project`.
    /// It ends between two of them when nobody waits for it any more; those counted are kept.
    pub(crate) async fn using(
        self: &Arc<Self>,
        project: &str,
        ask: AskUsing,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let hub = self.clone();
        let read = move |ws: &tyr_core::api::Workspace| {
            let world = ws.snapshot().world();
            let users = Users::new(&world);
            let mut all: Vec<(&str, Option<String>)> =
                (users.using().into_iter()).map(|id| (id, None)).collect();
            all.extend(users.unknown.iter().map(|id| {
                let why = world.index_of(id).and_then(|k| world.problems[k]);
                (*id, Some(not_available(why.unwrap_or("not loaded"))))
            }));
            all.sort();
            let served = hub.projects();
            let rows = all.iter().skip(ask.from).take(Using::AT_ONCE);
            let rows: Vec<UsingRow> = rows
                .map(|(id, problem)| {
                    tyr_core::stop::here();
                    let p = served.iter().find(|p| p.id == *id);
                    UsingRow {
                        id: id.to_string(),
                        name: p.map_or_else(|| id.to_string(), |p| p.name.clone()),
                        said: match (problem, p) {
                            (Some(why), _) => Err(why.clone()),
                            (None, None) => Err(NOT_SERVED.to_string()),
                            (None, Some(p)) => hub.counted(p),
                        },
                    }
                })
                .collect();
            let next = ask.from.saturating_add(rows.len());
            let using = Using {
                total: all.len(),
                next: (!rows.is_empty() && next < all.len()).then_some(next),
                rows,
            };
            Ok(using.to_json())
        };
        self.read(project, read).await
    }

    /// The row of `p`, counted again only where it changed since; or why there is none.
    pub(crate) fn counted(&self, p: &Project) -> Result<Row, String> {
        let s = p.served();
        if let Some(why) = &s.unavailable {
            return Err(not_available(why));
        }
        if s.broken.is_some() {
            return Err(UNREAD.to_string());
        }
        // Another window that asks meanwhile waits for this count, and has it.
        let mut kept = p.counted.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (ws, at) = p.to_count().map_err(|e| not_available(&e.message))?;
        if let Some((was, row)) = &*kept
            && *was == at
        {
            return Ok(row.clone());
        }
        #[cfg(test)]
        self.counts.lock().unwrap().push(p.id.clone());
        let info = tyr_core::api::info::run(&ws, &Default::default()).map_err(|e| e.message)?;
        let row = short(&ws, &info);
        *kept = Some((at, row.clone()));
        Ok(row)
    }
}
