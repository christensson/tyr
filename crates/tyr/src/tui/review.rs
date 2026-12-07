//! The Review perspective: the links to review, grouped by the target that changed, with
//! the item the link is written in and what changed in the target since the link was
//! reviewed beside them. It is `tyr review` in the TUI, and exists only when the model has
//! a link type with `review: true`.

use std::cell::Cell;

use tyr_core::api::Workspace;
use tyr_core::api::review::{self, ReviewArgs, ReviewLink};

use super::diff::{DiffView, Versions};

/// The panes of the Review perspective.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The links to review.
    List,
    /// The item the selected link is written in.
    Item,
    /// What changed in the link's target since it was reviewed.
    Diff,
}

/// A row of the list: a group heading, or a link (an index into `links`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Group { label: String, count: usize },
    Link(usize),
}

/// Why the target is shown as it is now, and not as a change.
pub const NO_VCS: &str = "no version control: what changed cannot be shown";
pub const NOT_IN_HISTORY: &str = "the reviewed version is not among the target's commits \
     (reviewed before it was committed, or in older history)";
pub const NEVER: &str = "unreviewed: the link records no version of its target";
pub const ELSEWHERE: &str =
    "the target is in another project: see what changed there with `tyr diff`";

#[derive(Debug)]
pub struct ReviewView {
    pub links: Vec<ReviewLink>,
    pub rows: Vec<Row>,
    /// The selected row: always a link while there is one.
    pub sel: usize,
    pub pane: Pane,
    /// What changed in the selected link's target, when its reviewed version is known.
    pub diff: Option<DiffView>,
    /// The scroll of the item pane, and how far it can scroll (set when drawn).
    pub item_scroll: u16,
    pub item_max: Cell<u16>,
    /// The scroll of the target pane, when it shows the target as it is.
    pub target_scroll: u16,
    pub target_max: Cell<u16>,
    /// The list is still to be read (see `App::load`).
    pub loading: bool,
    /// The item to select once the list is read: the focused item when Review was entered.
    pub want: Option<String>,
    /// The link to select once the list is read (an agent pointed at it): item, type,
    /// target, by id.
    pub want_link: Option<(String, String, String)>,
}

impl Default for ReviewView {
    fn default() -> Self {
        Self::new()
    }
}

impl ReviewView {
    pub fn new() -> ReviewView {
        ReviewView {
            links: Vec::new(),
            rows: Vec::new(),
            sel: 0,
            pane: Pane::List,
            diff: None,
            item_scroll: 0,
            item_max: Cell::new(0),
            target_scroll: 0,
            target_max: Cell::new(0),
            loading: true,
            want: None,
            want_link: None,
        }
    }

    /// Read the links to review, keeping the selection on the same link, else on another
    /// link of its group (to the same target), else on the one now at its place. Only the
    /// links of items in `paths` (the tree's scope), as `tyr review --list PATH`.
    pub fn load(&mut self, ws: &mut Workspace, paths: &[String]) -> tyr_core::Result<()> {
        self.loading = false;
        let before = self.current().map(key);
        let group = self
            .current()
            .filter(|l| l.state == "suspect")
            .map(|l| l.target.id.clone());
        let at = self.sel;
        let r = review::run(
            ws,
            &ReviewArgs {
                list: true,
                items: paths.to_vec(),
                ..ReviewArgs::default()
            },
        )?;
        self.links = r.links;
        self.rows = rows(&self.links);
        self.sel = before
            .and_then(|k| {
                self.rows
                    .iter()
                    .position(|r| matches!(r, Row::Link(i) if key(&self.links[*i]) == k))
            })
            .or_else(|| {
                let t = group?;
                let same = |l: &ReviewLink| l.state == "suspect" && l.target.id == t;
                let rows = &self.rows;
                // The next link of the group from where the reviewed one was, else the first.
                (at..rows.len())
                    .chain(0..at)
                    .find(|&r| matches!(rows.get(r), Some(Row::Link(i)) if same(&self.links[*i])))
            })
            .or_else(|| self.link_row(at, true))
            .or_else(|| self.link_row(at, false))
            .unwrap_or(0);
        self.follow();
        if let Some(id) = self.want.take() {
            self.select_item(&id);
        }
        if let Some((a, t, b)) = self.want_link.take() {
            self.select_link(&a, &t, &b);
        }
        Ok(())
    }

    /// Select a link of item `id`: the selected one when it is written in it or links to it,
    /// else the first written in it, else the first to it. False when there is none, and
    /// the selection stays.
    pub fn select_item(&mut self, id: &str) -> bool {
        if self
            .current()
            .is_some_and(|l| l.item.id == id || l.target.id == id)
        {
            return true;
        }
        let find = |of: &dyn Fn(&ReviewLink) -> bool| {
            self.rows
                .iter()
                .position(|r| matches!(r, Row::Link(i) if of(&self.links[*i])))
        };
        let Some(r) = find(&|l| l.item.id == id).or_else(|| find(&|l| l.target.id == id)) else {
            return false;
        };
        if r != self.sel {
            self.sel = r;
            self.follow();
        }
        true
    }

    /// Select the link of type `ty` written in item `id` to `target`; false when it does
    /// not wait for review (any more), and the selection stays.
    pub fn select_link(&mut self, id: &str, ty: &str, target: &str) -> bool {
        let Some(r) = self.rows.iter().position(|r| {
            matches!(r, Row::Link(i) if {
                let l = &self.links[*i];
                l.item.id == id && l.link_type == ty && l.target.id == target
            })
        }) else {
            return false;
        };
        if r != self.sel {
            self.sel = r;
            self.follow();
        }
        true
    }

    /// The selected link.
    pub fn current(&self) -> Option<&ReviewLink> {
        match self.rows.get(self.sel) {
            Some(Row::Link(i)) => self.links.get(*i),
            _ => None,
        }
    }

    /// The first link row from `k` on (down), or before it (up).
    fn link_row(&self, k: usize, down: bool) -> Option<usize> {
        let is_link = |r: &usize| matches!(self.rows.get(*r), Some(Row::Link(_)));
        if down {
            (k..self.rows.len()).find(is_link)
        } else {
            (0..k.min(self.rows.len())).rev().find(is_link)
        }
    }

    /// Select the link `by` rows away (headings skipped). False when there is none that way.
    pub fn step(&mut self, by: isize) -> bool {
        let to = (self.sel as isize + by).clamp(0, self.rows.len() as isize - 1) as usize;
        let found = if by >= 0 {
            self.link_row(to, true).or_else(|| self.link_row(to, false))
        } else {
            self.link_row(to + 1, false)
                .or_else(|| self.link_row(to, true))
        };
        match found {
            Some(r) if r != self.sel => {
                self.sel = r;
                self.follow();
                true
            }
            _ => false,
        }
    }

    /// Compare the selected link's target since its reviewed version, keeping the diff's
    /// layout and parts.
    pub fn follow(&mut self) {
        self.item_scroll = 0;
        self.target_scroll = 0;
        let old = self.diff.take();
        self.diff = self.current().and_then(|l| {
            let c = l.reviewed_version.as_ref()?;
            let mut d = DiffView::new(
                Some(l.target.id.clone()),
                Versions::Range {
                    base: c.id.clone(),
                    head: None,
                },
            );
            if let Some(o) = &old {
                d.side_by_side = o.side_by_side;
                d.words = o.words;
                d.show = o.show;
                d.ignore_whitespace = o.ignore_whitespace;
                d.rendered = o.rendered;
            }
            Some(d)
        });
    }

    /// Why the target is shown as it is now, when it is: `None` when its change is shown.
    pub fn no_diff_reason(&self, has_vcs: bool) -> Option<&'static str> {
        let l = self.current()?;
        if l.reviewed_version.is_some() {
            return None;
        }
        Some(if l.state == "unreviewed" {
            NEVER
        } else if l.target.project.is_some() {
            ELSEWHERE
        } else if !has_vcs {
            NO_VCS
        } else {
            NOT_IN_HISTORY
        })
    }

    /// Whether something slow is still to be read.
    pub fn pending(&self) -> bool {
        self.loading || self.diff.as_ref().is_some_and(|d| d.loading)
    }
}

/// A link, by the item it is written in, its type and its target.
fn key(l: &ReviewLink) -> (String, String, String) {
    (l.item.id.clone(), l.link_type.clone(), l.target.id.clone())
}

/// The name of an item in a row or a message: its key, else its short id.
pub fn name(s: &tyr_core::api::ItemSummary) -> String {
    s.key.clone().unwrap_or_else(|| s.short_id.clone())
}

/// The rows: a group for each target with suspect links, in the order of the targets in
/// the project (so that a group stays where it is while its links are reviewed), then the
/// unreviewed links in a group of their own.
fn rows(links: &[ReviewLink]) -> Vec<Row> {
    let mut targets: Vec<&tyr_core::api::ItemSummary> = Vec::new();
    for l in links.iter().filter(|l| l.state == "suspect") {
        if !targets.iter().any(|t| t.id == l.target.id) {
            targets.push(&l.target);
        }
    }
    targets.sort_by(|a, b| (&a.project, &a.file, a.line).cmp(&(&b.project, &b.file, b.line)));
    let targets: Vec<&str> = targets.iter().map(|t| t.id.as_str()).collect();
    let mut out = Vec::new();
    for t in targets {
        let of: Vec<usize> = (0..links.len())
            .filter(|&i| links[i].state == "suspect" && links[i].target.id == t)
            .collect();
        let target = &links[of[0]].target;
        out.push(Row::Group {
            label: format!("{} changed (suspect)", name(target)),
            count: of.len(),
        });
        out.extend(of.into_iter().map(Row::Link));
    }
    let never: Vec<usize> = (0..links.len())
        .filter(|&i| links[i].state != "suspect")
        .collect();
    if !never.is_empty() {
        out.push(Row::Group {
            label: "Unreviewed".into(),
            count: never.len(),
        });
        out.extend(never.into_iter().map(Row::Link));
    }
    out
}
