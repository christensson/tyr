//! The project's own page in Browse, beside its row at the top of the tree: how far the
//! project is (ADR 0063). The words, the numbers and the place each opens are the core's
//! ([`how_far::lines`]), counted as `tyr info` counts them, once for each state of the project.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use tyr_core::api::events::results::{Results, Shown};
use tyr_core::api::how_far::{self, HowFar, Kind, Part, Run};
use tyr_core::api::info::{self, InfoArgs, InfoResult};
use tyr_core::api::{Snapshot, Workspace};

use super::app::Pane;
use super::results::ResultsView;

/// The project whose row is selected, and the pane with the keys.
pub type Page = (usize, Pane);

/// What [`info::run`] says, or why it says nothing.
type Info = Rc<Result<InfoResult, String>>;

/// The project as read and the paths that were counted, and what came of it.
type Counted = (Weak<Snapshot>, Vec<String>, Info);

pub struct ProjectView {
    /// The number chosen: its line, and which one of those there that open something. So it
    /// stays chosen when a line above it comes or goes.
    pub sel: (Kind, usize),
    /// An item was focused that the tree does not show: it is shown, though the project's row
    /// is selected.
    pub away: bool,
    /// The page when Browse was left, for Esc.
    pub left: Option<Page>,
    /// The options of Check from before a number of the page was opened there, for when it is
    /// left.
    pub check: Option<super::check::Options>,
    /// The first row shown, and the last one that can be, written by the drawing.
    pub top: Cell<u16>,
    pub max: Cell<u16>,
    /// The number chosen is to be in view at the next draw.
    pub follow: Cell<bool>,
    /// The counts, and what they are of: the project as read, and the paths.
    counts: RefCell<Option<Counted>>,
    /// How often they were made.
    #[cfg(test)]
    pub made: Cell<usize>,
}

impl Default for ProjectView {
    fn default() -> ProjectView {
        ProjectView {
            sel: (Kind::Decided, 0),
            away: false,
            left: None,
            check: None,
            top: Cell::new(0),
            max: Cell::new(0),
            follow: Cell::new(true),
            counts: RefCell::new(None),
            #[cfg(test)]
            made: Cell::new(0),
        }
    }
}

impl ProjectView {
    /// What `tyr info` says of `paths`: made once for each state of the project.
    pub fn info(&self, ws: &Workspace, paths: &[String]) -> Info {
        let mut kept = self.counts.borrow_mut();
        let now = Arc::downgrade(ws.snapshot());
        if let Some((_, _, i)) =
            (kept.as_ref()).filter(|(s, p, _)| Weak::ptr_eq(s, &now) && p == paths)
        {
            return i.clone();
        }
        #[cfg(test)]
        self.made.set(self.made.get() + 1);
        let args = InfoArgs {
            paths: paths.to_vec(),
            ..Default::default()
        };
        let i = Rc::new(info::run(ws, &args).map_err(|e| e.message));
        *kept = Some((now, paths.to_vec(), i.clone()));
        i
    }

    pub fn scroll(&self, by: isize) {
        self.follow.set(false);
        let top = self.top.get().min(self.max.get());
        let to = usize::from(top).saturating_add_signed(by);
        self.top.set(to.min(self.max.get().into()) as u16);
    }

    /// The place of the number chosen among `parts`: it, else the nearest in its line, else
    /// the first.
    pub fn chosen(&self, parts: &[Place]) -> Option<usize> {
        let (kind, n) = self.sel;
        let of_line = || (0..parts.len()).filter(|&i| parts[i].0.0 == kind);
        (of_line().take_while(|&i| parts[i].0.1 <= n).last())
            .or_else(|| (!parts.is_empty()).then_some(0))
    }
}

/// A number that opens something: its line and which one there, and the part.
pub type Place<'a> = ((Kind, usize), &'a Part);

/// The numbers of `h` that open something, in order.
pub fn places(h: &HowFar) -> Vec<Place<'_>> {
    let mut out = Vec::new();
    for l in &h.lines {
        let parts = l.rows.iter().flat_map(|r| &r.parts);
        let open = parts.filter(|p| p.open.is_some()).enumerate();
        out.extend(open.map(|(n, p)| ((l.kind, n), p)));
    }
    out
}

/// The lines for `info`, with the run `v` keeps as it stands at `now`.
pub fn lines(ws: &Workspace, info: &InfoResult, v: &ResultsView, now: u64) -> HowFar {
    if !v.named() {
        return how_far::lines(ws, info, Run::None);
    }
    // Without the run's rows, which are many and not looked at.
    let mut results = Results::default();
    results.refused.clone_from(&v.shown.refused);
    results.tested.clone_from(&v.shown.tested);
    results.against.clone_from(&v.shown.against);
    results.version = v.shown.version.clone();
    let shown = Shown {
        none: None,
        at: v.at,
        stale: v.doubt().map(str::to_string),
        results,
    };
    how_far::lines(ws, info, Run::Kept { shown: &shown, now })
}
