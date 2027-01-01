//! The Review perspective: the links to review, grouped by the target that changed, with
//! the item the link is written in and what changed in the target since the link was
//! reviewed beside them. It is `tyr review` in the TUI, and exists only when the model has
//! a link type with `review: true`. Links whose targets have only the same small change (ADR
//! 0057) are one row, above those to judge one by one: found after the list is shown, on a
//! thread of its own ([`Looking`]).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use tyr_core::api::Workspace;
use tyr_core::api::review::card;
use tyr_core::api::review::{
    self, Listed, ONE_BY_ONE, ONLY_SMALL, ReviewArgs, ReviewElsewhere, ReviewGroup, ReviewLink,
    ReviewResult,
};
use tyr_core::review::same::SmallChange;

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

/// A row of the list. A group and a link can be selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// The heading over the groups of links with the same small change, or over the others.
    Section(&'static str),
    /// Links with the same small change, by their place in `groups`; their own rows follow
    /// while it is open.
    Small(usize),
    /// The heading over the links to one target.
    Group { label: String, count: usize },
    /// By its place in `links`.
    Link(usize),
}

/// A search for the links with the same small change, on a thread of its own: it reads the
/// history, which takes seconds in a large project. Dropped, it stops.
pub struct Looking {
    _waiting: tyr_core::stop::Waiting,
    found: Receiver<tyr_core::Result<ReviewResult>>,
}

impl std::fmt::Debug for Looking {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Looking")
    }
}

impl Looking {
    /// List the links again in the snapshot of `ws`, now with the versions they were reviewed
    /// against.
    fn start(ws: &Workspace, args: ReviewArgs) -> std::io::Result<Looking> {
        let waiting = tyr_core::stop::Waiting::default();
        let (flag, mut ws) = (waiting.flag(), ws.clone());
        let (tell, found) = channel();
        std::thread::Builder::new()
            .name("review groups".into())
            .stack_size(crate::STACK_SIZE)
            .spawn(move || {
                // All links by one commit, that which the versions found are remembered by.
                let _once = tyr_core::vcs::once();
                if let Some(r) = tyr_core::stop::with(&flag, || review::run(&mut ws, &args)) {
                    // Nobody waits for it any more.
                    let _ = tell.send(r);
                }
            })?;
        Ok(Looking {
            _waiting: waiting,
            found,
        })
    }
}

/// What the list is narrowed to (`f`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrow {
    pub query: String,
    /// `in tests/pump/`.
    pub words: String,
}

/// What is selected, to be found again in another list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum At {
    Link(LinkKey),
    /// A group, by its change and its id.
    Group(Vec<SmallChange>, String),
}

#[derive(Debug)]
pub struct ReviewView {
    pub links: Vec<ReviewLink>,
    /// The links with the same small change, and the places of each group's in `links`, in the
    /// order of its targets.
    pub groups: Vec<ReviewGroup>,
    pub members: Vec<Vec<usize>>,
    /// The groups whose links are shown, by their change: their ids change with each link
    /// marked.
    open: HashSet<Vec<SmallChange>>,
    /// The groups are to be looked for, are being looked for, and why they could not be.
    to_look: bool,
    pub looking: Option<Looking>,
    /// A key moved in the list since Review was opened: what is selected stays so.
    pub touched: bool,
    /// The next list differs by what the user did here; and so may its groups.
    pub own: bool,
    own_groups: bool,
    /// What was selected is gone from the list, not by what the user did here, and a link
    /// stands selected in its place: no answer is taken for it before another key.
    pub moved: bool,
    /// The item focused while a group was selected, which has none of its own.
    pub beside_group: Option<String>,
    pub narrow: Option<Narrow>,
    pub rows: Vec<Row>,
    /// The selected row: always a link or a group while there is one.
    pub sel: usize,
    pub pane: Pane,
    /// The list is shown (`t`).
    pub list: bool,
    /// The first row in sight when the list was last drawn.
    pub first: Cell<usize>,
    /// The other links to the target and the code below the item; `None` until read.
    pub beside: Option<card::Beside>,
    /// What changed in the selected link's target, when its reviewed version is known.
    pub diff: Option<DiffView>,
    /// The scroll of the item pane, and how far it can scroll (set when drawn).
    pub item_scroll: usize,
    pub item_max: Cell<usize>,
    /// The scroll of the target pane, when it shows the target as it is.
    pub target_scroll: usize,
    pub target_max: Cell<usize>,
    /// The list is still to be read (see `App::load`).
    pub loading: bool,
    /// The item to select once the list is read: the focused item when Review was entered.
    pub want: Option<String>,
    /// The link to select once the list is read (an agent pointed at it): item, type,
    /// target, by id.
    pub want_link: Option<(String, String, String)>,
    /// That link, when the list read does not have it: nothing was chosen in its place.
    pub missed: Option<(String, String, String)>,
    /// The links whose review was taken back (`U`): the first there is selected once the list is
    /// read, of several their group when it is found again.
    pub want_back: Vec<LinkKey>,
    /// None of them is in the list read.
    pub unseen: bool,
    /// The hash of the selected link's target as it was before what is shown of it was read
    /// (`read_target`): what `R` confirms. An error when it has none, such as an id two items
    /// share; `None` while it is not read.
    pub target_hash: Option<Result<String, String>>,
    /// What was read then of the item the link is written in, which `R` confirms too.
    pub item_read: String,
    /// A link whose text another changed while it was shown, and the item that changed: the
    /// next `R` on it says so and marks nothing.
    pub reworded: Option<(LinkKey, String)>,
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
            groups: Vec::new(),
            members: Vec::new(),
            open: HashSet::new(),
            to_look: false,
            looking: None,
            touched: false,
            own: false,
            own_groups: false,
            moved: false,
            beside_group: None,
            narrow: None,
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
            want_back: Vec::new(),
            unseen: false,
            target_hash: None,
            item_read: String::new(),
            reworded: None,
            diff_error: None,
            elsewhere: Vec::new(),
            looked: HashSet::new(),
            version_pending: false,
            version_error: None,
        }
    }

    /// Whether the whole list was read and no link of it waits.
    pub fn none_waits(&self) -> bool {
        !self.loading && self.narrow.is_none() && self.links.is_empty()
    }

    /// What waits for review in other projects, one line each, as `tyr review` says it,
    /// with the command that opens it there: `tyr --project ID review --list --tui`.
    pub fn elsewhere_lines(&self) -> Vec<String> {
        (self.elsewhere.iter())
            .map(|e| tyr_core::hint!("{} (`{} --tui`)", e.waiting(&e.project), e.command))
            .collect()
    }

    /// The list as `tyr review --list PATH…` gives it, narrowed as here: what the groups are
    /// of, and what marks one.
    pub fn args(&self, paths: &[String]) -> ReviewArgs {
        ReviewArgs {
            list: true,
            items: paths.to_vec(),
            query: self.narrow.as_ref().map(|n| n.query.clone()),
            ..ReviewArgs::default()
        }
    }

    /// Read the links to review, keeping the selection on the same link, else on the next
    /// below that is still there, at the end on the first. Only the
    /// links of items in `paths` (the tree's scope), as `tyr review --list PATH`. Read
    /// without their reviewed versions: the selected link's is looked up alone
    /// (`look_up`). The groups stay as they were until they are found again (`look`).
    pub fn load(&mut self, ws: &mut Workspace, paths: &[String]) -> tyr_core::Result<()> {
        self.loading = false;
        self.looking = None;
        let (was, below) = (self.at(), self.below());
        let args = ReviewArgs {
            reviewed_version: false,
            ..self.args(paths)
        };
        let once = tyr_core::vcs::once();
        let r = review::run(ws, &args)?;
        drop(once);
        self.looked.clear();
        let mut known: HashMap<_, _> = (self.links.drain(..))
            .map(|l| (key(&l), (l.group, l.changed)))
            .collect();
        self.links = r.links;
        for l in self.links.iter_mut().filter(|l| l.state == "suspect") {
            (l.group, l.changed) = known.remove(&key(l)).unwrap_or_default();
        }
        self.elsewhere = r.elsewhere;
        self.to_look = (self.links.iter()).any(|l| l.state == "suspect" && l.history == Some(true));
        if !self.to_look {
            self.links.iter_mut().for_each(|l| l.group = None);
        }
        self.arrange();
        self.back_to(was.as_ref(), &below);
        self.own_groups = std::mem::take(&mut self.own);
        self.note_moved(was.as_ref(), self.own_groups);
        self.follow();
        if let Some(id) = self.want.take() {
            self.select_item(&id);
        }
        if let Some(l) = self.want_link.take()
            && !self.select_link(&l.0, &l.1, &l.2)
        {
            self.missed = Some(l);
        }
        let back = std::mem::take(&mut self.want_back);
        if !back.is_empty() {
            self.unseen = !(back.iter()).any(|l| self.select_link(&l.0, &l.1, &l.2));
            // What no key chose goes into its group once that is found, and the group stays closed.
            self.touched &= back.len() == 1;
        }
        Ok(())
    }

    /// Start to look for the groups of the list read, when it is due.
    pub fn look(&mut self, ws: &Workspace, paths: &[String]) -> std::io::Result<()> {
        if std::mem::take(&mut self.to_look) {
            self.looking = Some(Looking::start(ws, self.args(paths))?);
        }
        Ok(())
    }

    /// Take the groups when they are found within `wait`: `None` while they are looked for
    /// still. Else whether something else is selected than before, and whether the group
    /// selected is not the one that was shown.
    pub fn take_groups(&mut self, wait: Duration) -> Option<tyr_core::Result<(bool, bool)>> {
        let found = match self.looking.as_ref()?.found.recv_timeout(wait) {
            Ok(found) => found,
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => Err(tyr_core::err!(
                Internal,
                "the search for equal changes ended without an answer"
            )),
        };
        self.looking = None;
        let own = self.own_groups;
        let (was, below) = (self.at(), self.below());
        let done = match found {
            Ok(r) => {
                self.looked = r.links.iter().map(key).collect();
                (self.links, self.groups) = (r.links, r.groups);
                Ok(())
            }
            Err(e) => {
                self.links.iter_mut().for_each(|l| l.group = None);
                Err(e)
            }
        };
        self.arrange();
        self.back_to(was.as_ref(), &below);
        self.note_moved(was.as_ref(), own);
        let is = self.at();
        let other = is != was;
        if other
            || self.current().is_some_and(|l| l.reviewed_version.is_some())
                && self.diff.is_none()
                && self.diff_error.is_none()
        {
            self.follow();
        }
        let changed = match (&was, &is) {
            (Some(At::Group(a, x)), Some(At::Group(b, y))) => a == b && x != y && !own,
            _ => false,
        };
        Some(done.map(|()| (other, changed)))
    }

    /// Put the links in their groups, and these in rows.
    fn arrange(&mut self) {
        let mut of: HashMap<&str, usize> = HashMap::new();
        self.groups
            .retain(|g| (self.links.iter()).any(|l| l.group.as_ref() == Some(&g.group)));
        for (k, g) in self.groups.iter().enumerate() {
            of.insert(&g.group, k);
        }
        let mut members = vec![Vec::new(); self.groups.len()];
        for (i, l) in self.links.iter().enumerate() {
            if let Some(&k) = l.group.as_deref().and_then(|g| of.get(g)) {
                members[k].push(i);
            }
        }
        for (g, members) in self.groups.iter().zip(&mut members) {
            let place: HashMap<(Option<&str>, &str), usize> = (g.targets.iter().enumerate())
                .map(|(n, t)| ((t.item.0.as_deref(), t.item.1.as_str()), n))
                .collect();
            members.sort_by_key(|&i| {
                let t = &self.links[i].target;
                place.get(&(t.project.as_deref(), t.id.as_str())).copied()
            });
        }
        self.members = members;
        self.lay_rows();
    }

    fn lay_rows(&mut self) {
        let mut rows = Vec::new();
        if !self.groups.is_empty() {
            rows.push(Row::Section(ONLY_SMALL));
        }
        for (k, g) in self.groups.iter().enumerate() {
            rows.push(Row::Small(k));
            if self.open.contains(&g.changes) {
                rows.extend(self.members[k].iter().copied().map(Row::Link));
            }
        }
        let others = one_by_one(&self.links);
        if !self.groups.is_empty() && !others.is_empty() {
            rows.push(Row::Section(ONE_BY_ONE));
        }
        rows.extend(others);
        self.rows = rows;
    }

    /// The place in `groups` of the group that link `i` is in.
    fn group_of(&self, i: usize) -> Option<usize> {
        let id = self.links[i].group.as_ref()?;
        self.groups.iter().position(|g| g.group == *id)
    }

    fn at(&self) -> Option<At> {
        self.at_row(self.sel)
    }

    fn at_row(&self, r: usize) -> Option<At> {
        match *self.rows.get(r)? {
            Row::Link(i) => Some(At::Link(key(&self.links[i]))),
            Row::Small(k) => {
                let g = &self.groups[k];
                Some(At::Group(g.changes.clone(), g.group.clone()))
            }
            _ => None,
        }
    }

    /// Select what was selected in the list before, at row `at` there. A link that is in a
    /// closed group now stays selected, its group opened, when a key chose it; else its group
    /// is. For one that is gone the nearest of the rows that stood `below` it and are still
    /// there: by what they show, as headings and a group's rows can leave with it. With none, the
    /// first row.
    fn back_to(&mut self, was: Option<&At>, below: &[At]) {
        let found = match was {
            Some(At::Link(k)) => match self.links.iter().position(|l| key(l) == *k) {
                Some(i) if self.touched => {
                    self.reveal(i);
                    return;
                }
                Some(i) => self.row_with(i),
                None => self.first_of(below),
            },
            Some(At::Group(changes, _)) => self
                .rows
                .iter()
                .position(|r| matches!(r, Row::Small(k) if self.groups[*k].changes == *changes))
                .or_else(|| self.first_of(below)),
            None => None,
        };
        self.sel = found.or_else(|| self.stop(0, true)).unwrap_or(0);
    }

    /// The row of the first of `those` that is still there.
    fn first_of(&self, those: &[At]) -> Option<usize> {
        let links: HashMap<LinkKey, usize> = (self.links.iter().enumerate())
            .map(|(i, l)| (key(l), i))
            .collect();
        those.iter().find_map(|a| match a {
            At::Link(k) => self.row_with(*links.get(k)?),
            At::Group(changes, _) => (self.rows.iter())
                .position(|r| matches!(r, Row::Small(k) if self.groups[*k].changes == *changes)),
        })
    }

    /// What can be selected below the selected row, in its order; after a closed group its links,
    /// which may stand alone where the group is none any more.
    fn below(&self) -> Vec<At> {
        let hidden = |r: usize| match self.rows[r] {
            Row::Small(k) if !self.is_open(k) => &self.members[k][..],
            _ => &[],
        };
        (self.sel..self.rows.len())
            .flat_map(|r| {
                let row = self.at_row(r).filter(|_| r > self.sel);
                let links = hidden(r).iter().map(|&i| At::Link(key(&self.links[i])));
                row.into_iter().chain(links)
            })
            .collect()
    }

    /// Whether a link is selected now that `was` not, in a list that changed by itself.
    fn note_moved(&mut self, was: Option<&At>, own: bool) {
        let another = match (was, self.current()) {
            (Some(At::Link(k)), Some(l)) => key(l) != *k,
            (Some(At::Group(..)), Some(_)) => true,
            _ => false,
        };
        self.moved = !own && (self.moved || another);
    }

    /// The row of link `i`, or of its group while that is closed.
    fn row_with(&self, i: usize) -> Option<usize> {
        let group = self.group_of(i);
        (self.rows.iter().position(|r| *r == Row::Link(i))).or_else(|| {
            self.rows
                .iter()
                .position(|r| Some(r) == group.map(Row::Small).as_ref())
        })
    }

    /// Select link `i`, its group opened.
    fn reveal(&mut self, i: usize) {
        if let Some(k) = self.group_of(i)
            && self.open.insert(self.groups[k].changes.clone())
        {
            self.lay_rows();
        }
        if let Some(r) = self.rows.iter().position(|r| *r == Row::Link(i)) {
            self.sel = r;
        }
    }

    /// Select what shows a link of item `id`: what is selected when it does, else the first
    /// written in it, else the first to it; a link in a closed group by its group. False when
    /// there is none, and the selection stays.
    pub fn select_item(&mut self, id: &str) -> bool {
        let written = |i: &usize| self.links[*i].item.id == id;
        let to = |i: &usize| self.links[*i].target.id == id;
        let here: &[usize] = match self.rows.get(self.sel) {
            Some(Row::Link(i)) => std::slice::from_ref(i),
            Some(Row::Small(k)) => &self.members[*k],
            _ => &[],
        };
        if here.iter().any(|i| written(i) || to(i)) {
            return true;
        }
        let first = |of: &dyn Fn(&usize) -> bool| {
            self.rows.iter().position(|r| match r {
                Row::Link(i) => of(i),
                Row::Small(k) => {
                    !self.open.contains(&self.groups[*k].changes) && self.members[*k].iter().any(of)
                }
                _ => false,
            })
        };
        let Some(r) = first(&written).or_else(|| first(&to)) else {
            return false;
        };
        if r != self.sel {
            self.sel = r;
            self.follow();
        }
        true
    }

    /// Select the link of type `ty` written in item `id` to `target`, its group opened; false
    /// when it does not wait for review (any more), and the selection stays.
    pub fn select_link(&mut self, id: &str, ty: &str, target: &str) -> bool {
        let Some(i) = (self.links.iter())
            .position(|l| l.item.id == id && l.link_type == ty && l.target.id == target)
        else {
            return false;
        };
        let before = self.at();
        self.touched = true;
        self.reveal(i);
        if self.at() != before {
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

    /// The selected group, by its place in `groups`.
    pub fn small(&self) -> Option<usize> {
        match self.rows.get(self.sel) {
            Some(Row::Small(k)) => Some(*k),
            _ => None,
        }
    }

    pub fn is_open(&self, k: usize) -> bool {
        self.open.contains(&self.groups[k].changes)
    }

    /// Show the links of group `k`, or hide them and select it.
    pub fn set_open(&mut self, k: usize, open: bool) {
        let changes = self.groups[k].changes.clone();
        match open {
            true => self.open.insert(changes),
            false => self.open.remove(&changes),
        };
        self.lay_rows();
        let row = self.rows.iter().position(|r| *r == Row::Small(k));
        if let Some(r) = row.filter(|r| *r != self.sel) {
            self.sel = r;
            self.follow();
        }
    }

    /// Select the first link of group `k`, opened.
    pub fn open_at_first(&mut self, k: usize) {
        if let Some(&i) = self.members[k].first() {
            self.reveal(i);
            self.follow();
        }
    }

    /// Close the group of the selected link and select it; false when it is in none.
    pub fn out_of_group(&mut self) -> bool {
        let group = match self.rows.get(self.sel) {
            Some(Row::Link(i)) => self.group_of(*i),
            _ => None,
        };
        if let Some(k) = group {
            self.set_open(k, false);
        }
        group.is_some()
    }

    /// Select what comes after the selected group and its links; false when nothing does.
    pub fn past_group(&mut self) -> bool {
        let Some(k) = self.small() else { return false };
        let shown = if self.is_open(k) {
            self.members[k].len()
        } else {
            0
        };
        match self.stop(self.sel + shown + 1, true) {
            Some(r) => {
                self.sel = r;
                self.follow();
                true
            }
            None => false,
        }
    }

    /// The first row from `k` on (down), or before it (up), that can be selected.
    fn stop(&self, k: usize, down: bool) -> Option<usize> {
        let stops = |r: &usize| matches!(self.rows.get(*r), Some(Row::Link(_) | Row::Small(_)));
        if down {
            (k..self.rows.len()).find(stops)
        } else {
            (0..k.min(self.rows.len())).rev().find(stops)
        }
    }

    /// Select the row `by` rows away (headings skipped). False when there is none that way.
    pub fn step(&mut self, by: isize) -> bool {
        // Nothing left to review: no row to go to.
        let last = self.rows.len().saturating_sub(1);
        let to = self.sel.saturating_add_signed(by).min(last);
        let found = if by >= 0 {
            self.stop(to, true).or_else(|| self.stop(to, false))
        } else {
            self.stop(to + 1, false).or_else(|| self.stop(to, true))
        };
        match found {
            Some(r) if r != self.sel => {
                (self.sel, self.moved) = (r, false);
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
        let once = tyr_core::vcs::once();
        let r = review::run(ws, &args);
        drop(once);
        let r = match r {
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

    /// Keep the hash of the selected link's target as `ws` has it, and what its item says, once
    /// for a selection: call it before the target's change is read, so that a change made between the two is
    /// refused when the link is marked, never missed.
    pub fn read_target(&mut self, ws: &Workspace) {
        if self.target_hash.is_none()
            && let Some(l) = self.current()
        {
            let (read, item_read) = texts(ws, l);
            // Another link: what it says now is what is read.
            let k = key(l);
            self.reworded = self.reworded.take().filter(|(of, _)| *of == k);
            self.item_read = item_read;
            self.target_hash = Some(read);
        }
    }

    /// The selected link, once it is shown, with its texts in `ws`: taken before a rescan, for
    /// [`ReviewView::note_reworded`].
    pub fn shown_texts(&self, ws: &Workspace) -> Option<(ReviewLink, Texts)> {
        self.target_hash.as_ref()?;
        let l = self.current()?;
        Some((l.clone(), texts(ws, l)))
    }

    /// Note when `ws`, read again after another's change, has other texts of the link than
    /// those `shown`: of its target, else of the item it is written in. A change in the file
    /// `own` is the user's.
    pub fn note_reworded(
        &mut self,
        (l, was): (ReviewLink, Texts),
        ws: &Workspace,
        own: Option<&std::path::Path>,
    ) {
        let now = texts(ws, &l);
        let k = key(&l);
        let noted = self.reworded.as_ref().is_some_and(|(of, _)| *of == k);
        let others = |name: &str| {
            let at = ws.resolve_any(name).ok().map(|r| &ws.item_ref(r).path);
            own.is_none() || at.map(|p| p.as_path()) != own
        };
        let target_changed = now.0 != was.0 && others(&target(&l));
        let of = match (target_changed, now.1 != was.1 && others(&l.item.id)) {
            (true, _) => &l.target,
            (_, true) if !noted => &l.item,
            _ => return,
        };
        self.reworded = Some((k, name(of)));
    }

    /// The item of the selected link that another changed while it was shown: told once.
    pub fn take_reworded(&mut self) -> Option<String> {
        let k = key(self.current()?);
        let (of, name) = self.reworded.take()?;
        (of == k).then_some(name)
    }

    /// Read the other links to the selected link's target and the code below the item it is
    /// written in, once for a selection.
    pub fn read_beside(&mut self, ws: &Workspace) {
        if self.beside.is_none()
            && let Some(l) = self.current()
        {
            self.beside = Some(card::beside(ws, &l.item.id, &l.link_type, &target(l)));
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

    /// Whether the groups shown, if any, may not be those of the list.
    pub fn finding_groups(&self) -> bool {
        self.loading || self.to_look || self.looking.is_some()
    }

    /// Whether something slow is still to be read.
    pub fn pending(&self) -> bool {
        self.loading
            || self.finding_groups()
            || self.version_pending
            || (self.current().is_some() && (self.target_hash.is_none() || self.beside.is_none()))
            || self.diff.as_ref().is_some_and(|d| d.loading)
    }
}

/// The hash of a link's target, or why it has none, and what its own item says.
type Texts = (Result<String, String>, String);

/// The texts that `R` on `l` confirms, as `ws` has them.
fn texts(ws: &Workspace, l: &ReviewLink) -> Texts {
    let target = match ws.resolve_any(&target(l)) {
        Ok(r) => Ok(ws.item_ref(r).hash()),
        Err(e) => Err(e.message),
    };
    let item = review::item_read(ws, &l.item.id).unwrap_or_default();
    (target, item)
}

/// What [`key`] gives.
type LinkKey = (String, String, String);

/// A link, by the item it is written in, its type and its target.
pub fn key(l: &ReviewLink) -> LinkKey {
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

/// The rows of the links in no group with the same small change, under the targets that
/// changed ([`tyr_core::api::review::groups`]).
fn one_by_one(links: &[ReviewLink]) -> Vec<Row> {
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
            changed: &l.changed,
            grouped: l.group.is_some(),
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
