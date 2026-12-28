//! The Review perspective: the links to review, grouped by the target that changed, with
//! the item the link is written in and what changed in the target since the link was
//! reviewed beside them. It is `tyr review` in the TUI, and exists only when the model has
//! a link type with `review: true`.

use std::cell::Cell;
use std::collections::HashSet;

use tyr_core::api::Workspace;
use tyr_core::api::review::card;
use tyr_core::api::review::{self, Listed, ReviewArgs, ReviewElsewhere, ReviewLink};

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

/// What is read of the selected link beside its two items, once for a selection.
#[derive(Debug, Default)]
pub struct Beside {
    /// The type of each other link to the target.
    pub types: Vec<String>,
    /// Those of them that are named, by their place in `types`.
    pub others: Vec<(usize, Other)>,
    /// The code below the comment the link is written in.
    pub code: Option<card::Code>,
}

/// Another link to the target: the item it is written in, and its state
/// ([`card::state`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    pub link_type: String,
    pub name: String,
    pub title: String,
    pub state: &'static str,
}

#[derive(Debug)]
pub struct ReviewView {
    pub links: Vec<ReviewLink>,
    pub rows: Vec<Row>,
    /// The selected row: always a link while there is one.
    pub sel: usize,
    pub pane: Pane,
    /// The list is shown (`t`).
    pub list: bool,
    /// The first row in sight when the list was last drawn.
    pub first: Cell<usize>,
    /// The other links to the target and the code below the item; `None` until read.
    pub beside: Option<Beside>,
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
    /// That link, when the list read does not have it: nothing was chosen in its place.
    pub missed: Option<(String, String, String)>,
    /// The hash of the selected link's target as it was before what is shown of it was read
    /// (`read_target`): what `R` confirms. An error when it has none, such as an id two items
    /// share; `None` while it is not read.
    pub target_hash: Option<Result<String, String>>,
    /// Why the selected link's target could not be compared: it is shown as it is now.
    pub diff_error: Option<String>,
    /// The links other projects write to this one's items that wait for review there.
    pub elsewhere: Vec<ReviewElsewhere>,
    /// The links whose reviewed version was looked up since the list was read: the list
    /// is read without them (`look_up`).
    pub looked: HashSet<(String, String, String)>,
    /// The selected link's reviewed version is still to be looked up.
    pub version_pending: bool,
    /// Why the selected link's reviewed version could not be looked up.
    pub version_error: Option<String>,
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
            list: true,
            first: Cell::new(0),
            beside: None,
            diff: None,
            item_scroll: 0,
            item_max: Cell::new(0),
            target_scroll: 0,
            target_max: Cell::new(0),
            loading: true,
            want: None,
            want_link: None,
            missed: None,
            target_hash: None,
            diff_error: None,
            elsewhere: Vec::new(),
            looked: HashSet::new(),
            version_pending: false,
            version_error: None,
        }
    }

    /// What waits for review in other projects, one line each, as `tyr review` says it,
    /// with the command that opens it there: `tyr --project ID review --list --tui`.
    pub fn elsewhere_lines(&self) -> Vec<String> {
        (self.elsewhere.iter())
            .map(|e| format!("{} (`{} --tui`)", e.waiting(&e.project), e.command))
            .collect()
    }

    /// Read the links to review, keeping the selection on the same link, else on another
    /// link of its group (to the same target), else on the one now at its place. Only the
    /// links of items in `paths` (the tree's scope), as `tyr review --list PATH`. Read
    /// without their reviewed versions: the selected link's is looked up alone
    /// (`look_up`).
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
                reviewed_version: false,
                ..ReviewArgs::default()
            },
        )?;
        self.looked.clear();
        self.links = r.links;
        self.elsewhere = r.elsewhere;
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
        if let Some(l) = self.want_link.take()
            && !self.select_link(&l.0, &l.1, &l.2)
        {
            self.missed = Some(l);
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

    /// Look up the selected link's reviewed version (`version_pending`), once until the
    /// list is read again, and compare its target since.
    pub fn look_up(&mut self, ws: &mut Workspace) -> tyr_core::Result<()> {
        if !std::mem::take(&mut self.version_pending) {
            return Ok(());
        }
        let Some(Row::Link(i)) = self.rows.get(self.sel).cloned() else {
            return Ok(());
        };
        let l = &self.links[i];
        self.looked.insert(key(l));
        let args = ReviewArgs {
            list: true,
            items: vec![l.item.id.clone()],
            link_type: Some(l.link_type.clone()),
            to: Some(target(l)),
            ..ReviewArgs::default()
        };
        let r = match review::run(ws, &args) {
            Ok(r) => r,
            Err(e) => {
                self.follow();
                self.version_error = Some(e.message.clone());
                return Err(e);
            }
        };
        let k = key(l);
        if let Some(found) = r.links.into_iter().find(|f| key(f) == k) {
            let l = &mut self.links[i];
            l.reviewed_version = found.reviewed_version;
            l.history = found.history;
        }
        self.follow();
        Ok(())
    }

    /// Compare the selected link's target since its reviewed version, keeping the diff's
    /// layout and parts; for a suspect link whose version is not looked up yet, mark it
    /// to be (`look_up`).
    pub fn follow(&mut self) {
        self.item_scroll = 0;
        self.target_scroll = 0;
        self.version_error = None;
        self.target_hash = None;
        self.beside = None;
        self.diff_error = None;
        self.version_pending = self.current().is_some_and(|l| {
            l.state == "suspect"
                && l.history == Some(true)
                && l.reviewed_version.is_none()
                && !self.looked.contains(&key(l))
        });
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
            d.in_review = true;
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

    /// Keep the hash of the selected link's target as `ws` has it, once for a selection: call
    /// it before the target's change is read, so that a change made between the two is
    /// refused when the link is marked, never missed.
    pub fn read_target(&mut self, ws: &Workspace) {
        if self.target_hash.is_none()
            && let Some(l) = self.current()
        {
            let read = match ws.resolve_any(&target(l)) {
                Ok(r) => Ok(ws.item_ref(r).hash()),
                Err(e) => Err(e.message),
            };
            self.target_hash = Some(read);
        }
    }

    /// Read the other links to the selected link's target and the code below the item it is
    /// written in, once for a selection.
    pub fn read_beside(&mut self, ws: &Workspace) {
        if self.beside.is_none()
            && let Some(l) = self.current()
        {
            self.beside = Some(beside(ws, l));
        }
    }

    /// Why the target is shown as it is now, when it is: `None` when its change is shown,
    /// and while its reviewed version is looked for.
    pub fn no_diff_reason(&self) -> Option<&'static str> {
        if self.version_pending || self.version_error.is_some() || self.diff_error.is_some() {
            return None;
        }
        self.current()?.no_diff_reason()
    }

    /// Whether something slow is still to be read.
    pub fn pending(&self) -> bool {
        self.loading
            || self.version_pending
            || (self.current().is_some() && (self.target_hash.is_none() || self.beside.is_none()))
            || self.diff.as_ref().is_some_and(|d| d.loading)
    }
}

/// What is read beside the two items of link `l`. The state is worked out for the links
/// that are named alone: each takes the target's fingerprint again.
fn beside(ws: &Workspace, l: &ReviewLink) -> Beside {
    let mut out = Beside::default();
    if let Ok(i) = ws.resolve_any(&l.item.id) {
        let it = ws.item_ref(i);
        // A file that cannot be read has no code to show; what is judged is the item.
        let below = tyr_core::edit::text_below(&ws.project().model, &it.path, &it.id);
        out.code = (below.ok().flatten()).and_then(|(line, text)| card::code(&text, line));
    }
    let Ok(t) = ws.resolve_any(&target(l)) else {
        return out;
    };
    let w = ws.snapshot().world();
    let mut links: Vec<_> = (w.edges(t).into_iter())
        .filter(|e| !e.outgoing)
        .filter(|e| !(w.item(e.other).id == l.item.id && w.link(e).link_type == l.link_type))
        .collect();
    links.sort_by_key(|e| {
        let it = w.item(e.other);
        let ty = w.link(e).link_type.as_str();
        (ty, e.other.project, it.file.as_str(), it.line)
    });
    links.dedup_by(|a, b| a.other == b.other && w.link(a).link_type == w.link(b).link_type);
    out.types = (links.iter().map(|e| w.link(e).link_type.clone())).collect();
    let types: Vec<&str> = out.types.iter().map(String::as_str).collect();
    let named = card::Target {
        name: "",
        changed: None,
        text: false,
        fields: &[],
        others: &types,
    };
    for part in card::parts(&named, &l.link_type) {
        let card::Part::Others { links: shown, .. } = part else {
            continue;
        };
        for k in shown {
            let e = &links[k];
            let s = ws.summary_ref(e.other);
            let gone = if w.item(e.other).obsolete {
                " (obsolete)"
            } else {
                ""
            };
            out.others.push((
                k,
                Other {
                    link_type: types[k].to_string(),
                    name: match &s.project {
                        Some(p) => format!("{p}:{}", name(&s)),
                        None => name(&s),
                    },
                    title: format!("{}{gone}", s.title),
                    state: card::state(tyr_core::review::edge_review(&w, t, e)),
                },
            ));
        }
    }
    out
}

/// A link, by the item it is written in, its type and its target.
fn key(l: &ReviewLink) -> (String, String, String) {
    (l.item.id.clone(), l.link_type.clone(), l.target.id.clone())
}

/// The target of `l` as `tyr review --to` takes it: its id, with its project for one of
/// another project.
pub fn target(l: &ReviewLink) -> String {
    match &l.target.project {
        Some(p) => format!("{p}:{}", l.target.id),
        None => l.target.id.clone(),
    }
}

/// The name of an item in a row or a message: its key, else its short id.
pub fn name(s: &tyr_core::api::ItemSummary) -> String {
    s.key.clone().unwrap_or_else(|| s.short_id.clone())
}

/// The rows: the links in their groups ([`tyr_core::api::review::groups`]).
fn rows(links: &[ReviewLink]) -> Vec<Row> {
    let names: Vec<String> = links.iter().map(|l| name(&l.target)).collect();
    let listed: Vec<Listed> = (links.iter().zip(&names))
        .map(|(l, name)| Listed {
            suspect: l.state == "suspect",
            target: &l.target.id,
            name,
            place: (
                l.target.project.as_deref(),
                &l.target.file,
                l.target.line as u64,
            ),
        })
        .collect();
    let mut out = Vec::new();
    for (label, these) in tyr_core::api::review::groups(&listed) {
        out.push(Row::Group {
            label,
            count: these.len(),
        });
        out.extend(these.into_iter().map(Row::Link));
    }
    out
}
