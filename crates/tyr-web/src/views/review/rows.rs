//! The rows of Review's list: links, groups of links with the same small change (ADR 0057) and
//! headings, which of them is chosen when the list changes, and which are drawn: those in
//! sight, as the browser takes a third of a second to lay out a list of a thousand links.

use std::collections::HashMap;
use std::sync::Arc;

use tyr_core::api::review::{Listed, ONE_BY_ONE, ONLY_SMALL};

use super::*;

/// How high each row is, in the style sheet too (`#review-list .queue > li`).
pub const ROW_H: f64 = 32.0;
/// A list this short is drawn whole, for the browser's own find.
const WHOLE: usize = 200;
/// The rows drawn change by so many at a time, not with each one that is scrolled.
const BLOCK: usize = 20;

/// A row of the list. A group and a link can be chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// The heading over the groups, or over the other links.
    Section(&'static str),
    /// A group, by its place in [`Rows::groups`]; its links follow while it is open.
    Small(usize),
    /// The heading over links, and how many they are.
    Head(String, usize),
    /// A link, by its place in [`Rows::links`].
    Link(usize),
}

/// A group of links with the same small change.
#[derive(Debug, Clone, PartialEq)]
pub struct Small {
    /// What the core marks it by, another one after each change of it.
    pub id: String,
    /// Its change, which it is known by here.
    pub words: String,
    /// Its links in the list, in the order of its items.
    pub members: Vec<usize>,
    /// All its links are in the list.
    pub whole: bool,
    pub open: bool,
    /// As the server gave it (`GroupShown`).
    pub shown: Value,
}

/// The list as it is drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rows {
    pub links: Vec<Value>,
    pub groups: Vec<Small>,
    pub rows: Vec<Line>,
    /// How many links wait for review, those left out with them.
    pub all: usize,
    /// The place of each link by its [`link_id`], and the group each is in.
    ids: HashMap<String, usize>,
    of: Vec<Option<usize>>,
}

/// What of the list is shown: `None` for all of it, else the [`link_id`]s.
type Only<'a> = Option<&'a [String]>;

impl Rows {
    /// The links of `v` (as `review --list` answers) that are shown (`only`), with what was
    /// `found` of them (the server's `groups`) and the groups that are `open`, by their words.
    pub fn of(v: &Value, found: Option<&Value>, open: &[String], only: Only) -> Rows {
        let all: &[Value] = v["links"].as_array().map_or(&[], Vec::as_slice);
        let ids: Vec<String> = all.iter().map(link_id).collect();
        let kept: Option<HashMap<&str, ()>> =
            only.map(|o| o.iter().map(|i| (i.as_str(), ())).collect());
        let mut l = Rows {
            all: all.len(),
            ..Rows::default()
        };
        for (link, id) in all.iter().zip(ids) {
            if kept.as_ref().is_none_or(|k| k.contains_key(id.as_str())) {
                l.ids.insert(id, l.links.len());
                l.links.push(link.clone());
            }
        }
        l.of = vec![None; l.links.len()];
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let groups = found.map_or_else(Vec::new, |f| list(&f["groups"]));
        for g in groups {
            let links = list(&g["links"]);
            let members: Vec<usize> = (links.iter())
                .filter_map(|x| l.ids.get(&link_id(x)).copied())
                .filter(|&i| l.links[i]["state"] == "suspect")
                .collect();
            if members.is_empty() {
                continue;
            }
            for &i in &members {
                l.of[i] = Some(l.groups.len());
            }
            let words = g["words"].as_str().unwrap_or("").to_string();
            l.groups.push(Small {
                id: g["group"].as_str().unwrap_or("").to_string(),
                whole: members.len() == links.len(),
                open: open.contains(&words),
                words,
                members,
                shown: g,
            });
        }
        let mut changed = vec![Vec::new(); l.links.len()];
        for a in found.map_or_else(Vec::new, |f| list(&f["alone"])) {
            if let Some(&i) = l.ids.get(&link_id(&a)) {
                let parts = list(&a["changed"]);
                changed[i] = (parts.iter().filter_map(Value::as_str))
                    .map(str::to_string)
                    .collect();
            }
        }
        l.lay(&changed);
        l
    }

    fn lay(&mut self, changed: &[Vec<String>]) {
        let mut rows = Vec::new();
        if !self.groups.is_empty() {
            rows.push(Line::Section(ONLY_SMALL));
        }
        for (k, g) in self.groups.iter().enumerate() {
            rows.push(Line::Small(k));
            if g.open {
                rows.extend(g.members.iter().copied().map(Line::Link));
            }
        }
        let names: Vec<String> = self.links.iter().map(|l| name_of(&l["target"])).collect();
        let listed: Vec<Listed> = (self.links.iter().enumerate())
            .map(|(i, l)| {
                let t = &l["target"];
                Listed {
                    suspect: l["state"] == "suspect",
                    target: t["id"].as_str().unwrap_or(""),
                    name: &names[i],
                    place: (
                        t["project"].as_str(),
                        t["file"].as_str().unwrap_or(""),
                        t["line"].as_u64().unwrap_or(0),
                    ),
                    changed: &changed[i],
                    grouped: self.of[i].is_some(),
                }
            })
            .collect();
        let others = tyr_core::api::review::groups(&listed);
        if !self.groups.is_empty() && !others.is_empty() {
            rows.push(Line::Section(ONE_BY_ONE));
        }
        for (head, links) in others {
            rows.push(Line::Head(head, links.len()));
            rows.extend(links.into_iter().map(Line::Link));
        }
        self.rows = rows;
    }

    /// The place of the link called `id` ([`link_id`]).
    pub fn place(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }

    /// The group that the link at `i` is in.
    pub fn group_of(&self, i: usize) -> Option<usize> {
        self.of.get(i).copied().flatten()
    }

    pub fn group_named(&self, words: &str) -> Option<usize> {
        self.groups.iter().position(|g| g.words == words)
    }

    pub fn row_of(&self, line: &Line) -> Option<usize> {
        self.rows.iter().position(|r| r == line)
    }

    /// Whether the link or group `id` is in the list.
    pub fn holds(&self, id: &str) -> bool {
        self.place(id).is_some() || self.groups.iter().any(|g| g.id == id)
    }

    /// The rows that can be chosen, in order.
    pub fn stops(&self) -> Vec<Line> {
        (self.rows.iter())
            .filter(|r| matches!(r, Line::Small(_) | Line::Link(_)))
            .cloned()
            .collect()
    }

    /// What shows here what `line` of `old` shows: a link, or its group while that is closed;
    /// of a group that is none any more the first of its links.
    fn same(&self, old: &Rows, line: &Line) -> Option<Line> {
        let link = |i: &usize| {
            let i = self.place(&link_id(&old.links[*i]))?;
            let closed = self.group_of(i).filter(|&k| !self.groups[k].open);
            Some(closed.map_or(Line::Link(i), Line::Small))
        };
        match line {
            Line::Link(i) => link(i),
            Line::Small(k) => {
                let g = &old.groups[*k];
                let named = self.group_named(&g.words).map(Line::Small);
                named.or_else(|| g.members.iter().find_map(link))
            }
            _ => None,
        }
    }

    fn item(&self, i: usize) -> &str {
        self.links[i]["item"]["id"].as_str().unwrap_or("")
    }

    /// What comes after group `k` and its links.
    pub fn after(&self, k: usize) -> Option<Line> {
        let stops = self.stops();
        let at = stops.iter().position(|s| *s == Line::Small(k))?;
        let shown = if self.groups[k].open {
            self.groups[k].members.len()
        } else {
            0
        };
        stops.get(at + shown + 1).cloned()
    }

    /// Where row `at` stands among all links: `412 of 1000`, for a group `1–300 of 1000`.
    pub fn stands(&self, at: &Line) -> Option<String> {
        let n = self.links.len();
        let sizes = self.groups.iter().map(|g| g.members.len());
        let said = match at {
            Line::Small(k) => {
                let before: usize = sizes.take(*k).sum();
                format!("{}–{}", before + 1, before + self.groups[*k].members.len())
            }
            Line::Link(i) => {
                let at = match self.group_of(*i) {
                    Some(k) => {
                        let in_it = self.groups[k].members.iter().position(|m| m == i)?;
                        sizes.take(k).sum::<usize>() + in_it
                    }
                    None => {
                        let links = self.rows.iter().filter_map(|r| match r {
                            Line::Link(i) if self.group_of(*i).is_none() => Some(i),
                            _ => None,
                        });
                        sizes.sum::<usize>() + links.take_while(|l| *l != i).count()
                    }
                };
                (at + 1).to_string()
            }
            _ => return None,
        };
        (n > 1).then(|| format!("{said} of {n}"))
    }
}

/// What was chosen before the list changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Was {
    /// A link, by its [`link_id`].
    pub link: Option<String>,
    /// A group, by its words.
    pub group: Option<String>,
    /// The list it was in, and its place among the [`Rows::stops`] of that.
    pub list: Option<Arc<Rows>>,
    pub at: usize,
    /// The user chose it, or something else, since Review was opened.
    pub touched: bool,
}

/// What is chosen now.
#[derive(Debug, Clone, PartialEq)]
pub struct Settled {
    pub line: Line,
    /// Its group is opened for it.
    pub open: bool,
    /// The focus goes to its item.
    pub take: bool,
}

/// What is chosen in `l`, given what was, the focused item, and whether the user focused it
/// since (`other`): the same link or group. A link in a closed group stays chosen, its group
/// opened, when the user chose it; else its group is chosen. For what is gone the nearest of
/// what stood below it and is still there, by what it is, as headings and a group's row may have
/// gone with it; with none the first row. `None` while the focused item is not known, and for an
/// empty list.
pub fn settle(l: &Rows, was: &Was, focus: &Focus, other: bool) -> Option<Settled> {
    let stops = l.stops();
    let (item, pending) = match focus {
        Focus::None => (None, false),
        Focus::Id(f) => (Some(f.as_str()), false),
        Focus::Pending(n) => (Some(n.as_str()), true),
    };
    let holds = |s: &Line| match (s, item) {
        (Line::Link(i), Some(it)) => l.item(*i) == it,
        (Line::Small(k), Some(it)) => l.groups[*k].members.iter().any(|&i| l.item(i) == it),
        _ => false,
    };
    let of_item = || {
        let shown = |s: &&Line| matches!(s, Line::Small(k) if l.groups[*k].open);
        stops.iter().find(|s| !shown(s) && holds(s)).cloned()
    };
    let to = |line, open, take| Some(Settled { line, open, take });
    if let Some(i) = was.link.as_ref().and_then(|id| l.place(id)) {
        if Some(l.item(i)) != item
            && let Some(first) = of_item()
        {
            return to(first, false, false);
        }
        return match l.group_of(i) {
            Some(k) if !l.groups[k].open && !was.touched => to(Line::Small(k), false, false),
            Some(k) => to(Line::Link(i), !l.groups[k].open, false),
            None => to(Line::Link(i), false, false),
        };
    }
    if let Some(k) = was.group.as_ref().and_then(|w| l.group_named(w)) {
        let first = (other && !holds(&Line::Small(k))).then(of_item).flatten();
        return to(first.unwrap_or(Line::Small(k)), false, false);
    }
    let first = stops.first()?;
    let new = was.link.is_none() && was.group.is_none();
    if (new || other)
        && let Some(first) = of_item()
    {
        return to(first, false, false);
    }
    if pending && new {
        return None;
    }
    let below = was.list.as_ref().and_then(|old| {
        // A group from itself on: its links may stand alone now.
        let from = was.at + usize::from(was.group.is_none());
        let below = old.stops().into_iter().skip(from);
        below.into_iter().find_map(|s| l.same(old, &s))
    });
    to(below.unwrap_or_else(|| first.clone()), false, true)
}

/// What the list tells of what was chosen as it is read again.
#[derive(Debug, PartialEq)]
pub enum News {
    Nothing,
    /// It went by another's write: what stands chosen now was not looked at.
    Gone,
    /// The group chosen has other links or items now.
    Changed,
}

/// Of what `was` chosen, a group with its `id`, in `l`: not news are what the last answer given
/// here was about (`wrote`), the user's `own` narrowing of the list, and the other id that a
/// group gets by what the user did once the groups are read (`awaited`).
pub fn news(
    l: &Rows,
    was: &Was,
    id: Option<&str>,
    wrote: Option<&str>,
    own: bool,
    awaited: bool,
) -> News {
    let mine = wrote.is_some() && (wrote == was.link.as_deref() || wrote == id);
    let there = match (&was.link, &was.group) {
        (Some(link), _) => l.place(link).is_some(),
        (_, Some(words)) => match l.group_named(words) {
            Some(k) if id.is_some_and(|id| l.groups[k].id != id) => {
                return match own || awaited || mine {
                    true => News::Nothing,
                    false => News::Changed,
                };
            }
            k => k.is_some(),
        },
        _ => true,
    };
    match there || own || mine {
        true => News::Nothing,
        false => News::Gone,
    }
}

/// Whether the list is scrolled to the chosen row: another one is chosen, or the row, which
/// was in sight, moved. Else it stays where the user scrolled it.
pub fn scrolls(other: bool, moved: bool, was_in_sight: bool) -> bool {
    other || (moved && was_in_sight)
}

/// The rows drawn of `n` in a list scrolled `top` pixels below the first one and `height` high.
pub fn in_sight(top: f64, height: f64, n: usize) -> (usize, usize) {
    if n <= WHOLE {
        return (0, n);
    }
    let first = (top / ROW_H).max(0.0) as usize / BLOCK;
    let last = ((top + height) / ROW_H).max(0.0) as usize / BLOCK;
    (
        (first.saturating_sub(1) * BLOCK).min(n),
        ((last + 2) * BLOCK).min(n),
    )
}

/// How far a list `height` high, scrolled to `top`, is scrolled for the row `at` pixels from
/// its start to be whole in sight, over its last line, `foot` high: as little as that takes.
pub fn scrolled(top: f64, height: f64, foot: f64, at: f64) -> f64 {
    let lowest = at + ROW_H + foot - height;
    top.max(lowest).min(at)
}

/// The list on the page, and how far its first row is from its start.
fn list() -> Option<(web_sys::HtmlElement, f64)> {
    let rows = crate::keyboard::drawn_one("#review-list .queue")?;
    let list = crate::keyboard::drawn_one("#review-list")?;
    Some((list, f64::from(rows.offset_top())))
}

/// `seen` is what of the `n` rows is in sight now.
fn look(seen: RwSignal<(usize, usize)>, n: usize) {
    // Short lists are not measured: that lays the page out.
    let now = match list().filter(|_| n > WHOLE) {
        Some((l, start)) => in_sight(
            f64::from(l.scroll_top()) - start,
            f64::from(l.client_height()),
            n,
        ),
        None => in_sight(0.0, 0.0, n),
    };
    if seen.try_get_untracked().is_some_and(|s| s != now) {
        seen.set(now);
    }
}

/// The list scrolled so that `row` is in sight; the page, which holds the cards below the
/// list in a narrow window, stays where it is.
fn show(row: usize) {
    let Some((l, start)) = list() else { return };
    let foot = crate::keyboard::drawn_one(".list-place").map_or(0, |f| f.offset_height());
    let top = f64::from(l.scroll_top());
    let at = start + row as f64 * ROW_H;
    let to = scrolled(top, f64::from(l.client_height()), f64::from(foot), at);
    if to != top {
        l.set_scroll_top(to.round() as i32);
    }
}

/// Whether the place of `row` is in sight.
fn is_in_sight(row: usize) -> bool {
    list().is_some_and(|(l, start)| {
        let (top, at) = (f64::from(l.scroll_top()), start + row as f64 * ROW_H);
        at + ROW_H > top && at < top + f64::from(l.client_height())
    })
}

/// What is chosen in the list, and how it is.
#[derive(Clone, Copy)]
pub(super) struct List {
    pub laid: Memo<Option<Arc<Rows>>>,
    /// The link chosen; a chosen group is in the store ([`InReview::small`]).
    pub chosen: RwSignal<Option<Value>>,
    pub was: StoredValue<Was>,
    /// What was chosen went by another's write, and what stands chosen now was not looked at:
    /// no answer is taken for it before one was refused.
    pub moved: StoredValue<bool>,
    /// The link or group last answered about here, by its id.
    pub wrote: StoredValue<Option<String>>,
    /// The rows drawn.
    seen: RwSignal<(usize, usize)>,
}

impl List {
    pub fn new(laid: Memo<Option<Arc<Rows>>>, chosen: RwSignal<Option<Value>>) -> List {
        List {
            laid,
            chosen,
            was: StoredValue::new(Was::default()),
            moved: StoredValue::new(false),
            wrote: StoredValue::new(None),
            seen: RwSignal::new((0, 0)),
        }
    }

    pub fn now(self) -> Option<Arc<Rows>> {
        self.laid.try_get_untracked().flatten()
    }

    /// The row chosen, followed.
    pub fn at(self) -> Option<Line> {
        self.laid.with(|l| {
            let l = l.as_ref()?;
            let small = store().in_review.small;
            let link = self.chosen.with(|c| l.place(&link_id(c.as_ref()?)));
            link.map(Line::Link).or_else(|| {
                let k = small.with(|s| l.group_named(&s.as_ref()?.0));
                k.map(Line::Small)
            })
        })
    }

    /// `line` is chosen, with nothing said of its item.
    pub fn set(self, l: &Arc<Rows>, line: &Line) {
        let at = l.stops().iter().position(|s| s == line).unwrap_or(0);
        let small = store().in_review.small;
        self.was.update_value(|w| {
            (w.list, w.at, w.link, w.group) = (Some(l.clone()), at, None, None);
            match line {
                Line::Link(i) => w.link = Some(link_id(&l.links[*i])),
                Line::Small(k) => w.group = Some(l.groups[*k].words.clone()),
                _ => {}
            }
        });
        let (link, group) = match line {
            Line::Link(i) => (Some(&l.links[*i]), None),
            Line::Small(k) => {
                let g = &l.groups[*k];
                (None, Some((g.words.clone(), g.id.clone())))
            }
            _ => (None, None),
        };
        if small.with_untracked(|s| *s != group) {
            small.set(group);
        }
        // The same link, its title or its items' places read again, stays the one chosen.
        if self.chosen.with_untracked(|c| c.as_ref() != link) {
            self.chosen.set(link.cloned());
        }
    }

    /// The user chooses `line`: its link's item is focused, and the item pane shows it.
    pub fn choose(self, line: &Line) {
        let Some(l) = self.now() else { return };
        if l.row_of(line).is_none() {
            return;
        }
        if let Line::Link(i) = line {
            store().focus_row(l.item(*i));
        }
        self.was.update_value(|w| w.touched = true);
        self.moved.set_value(false);
        store().in_review.own.set_value(false);
        store().in_review.back.set(None);
        self.set(&l, line);
    }

    /// The link called `id` is chosen, pointed at from elsewhere: its group is opened, now or
    /// once it is found.
    pub fn reveal(self, id: &str) {
        let Some(l) = self.now() else { return };
        let Some(i) = l.place(id) else { return };
        store().focus_row(l.item(i));
        self.was.update_value(|w| w.touched = true);
        self.moved.set_value(false);
        self.set(&l, &Line::Link(i));
        if let Some(k) = l.group_of(i) {
            store().in_review.turn(&l.groups[k].words, true);
        }
    }

    /// The links `ids`, whose review was taken back, are in the list again: one is chosen as the
    /// user's, of several the first, which gives way to their closed group once that is found.
    /// Whether one of them is there.
    pub fn back(self, ids: &[String]) -> bool {
        let first = (self.now()).and_then(|l| ids.iter().find(|id| l.place(id).is_some()));
        let Some(id) = first else { return false };
        self.reveal(id);
        if ids.len() > 1 {
            self.was.update_value(|w| w.touched = false);
        }
        true
    }

    /// What is chosen follows the list and the focused item ([`settle`]). The list is read
    /// after the project's items: while they are another project's, so may the list be (Back
    /// into another project).
    pub fn settle(self) {
        let s = store();
        // The query of the list settled last, and the group's id then.
        let last = StoredValue::new(None::<Option<String>>);
        crate::effects::effect(move || {
            let Some(l) = self.laid.get() else { return };
            // A link pointed at is chosen by the one that looks for it, or leads to Browse.
            if matches!(s.pick.get(), Some(Pick::Link { .. }))
                || s.route.with_untracked(|r| r.persp != Persp::Review)
            {
                return;
            }
            let focus = focus();
            if !s.index_here() {
                return;
            }
            let st = s.in_review;
            let small = st.small.get_untracked();
            // Back in Review: the group chosen when it was left.
            if self
                .was
                .with_value(|w| w.link.is_none() && w.group.is_none())
            {
                self.was
                    .update_value(|w| w.group = small.as_ref().map(|g| g.0.clone()));
            }
            let other = st.focus.with_value(|f| f.as_ref() != Some(&focus));
            let query = narrow::query_now();
            // The user's own narrowing changes groups and takes links away.
            let own = st.own.get_value() && last.with_value(|q| q.as_ref() != Some(&query));
            last.set_value(Some(query));
            let was = self.was.get_value();
            let Some(now) = settle(&l, &was, &focus, other) else {
                // Nothing left to review: no pair, no button.
                if l.rows.is_empty() {
                    self.set(&l, &Line::Section(""));
                }
                return;
            };
            st.focus.set_value(Some(focus));
            let wrote = self.wrote.get_value();
            let id = small.as_ref().map(|(_, id)| id.as_str());
            match news(&l, &was, id, wrote.as_deref(), own, st.awaited.get_value()) {
                News::Nothing => {}
                News::Gone => self.moved.set_value(true),
                News::Changed => {
                    s.toast_warn(sentence(tyr_core::api::review::GROUP_CHANGED));
                }
            }
            if wrote.is_some_and(|w| !l.holds(&w)) {
                self.wrote.set_value(None);
            }
            self.set(&l, &now.line);
            if let Line::Link(i) = now.line {
                if now.take {
                    s.follow_row(l.item(i));
                }
                if let Some(k) = l.group_of(i).filter(|_| now.open) {
                    st.turn(&l.groups[k].words, true);
                }
            }
        });
    }

    /// The answer about the link or group `id` was refused: what goes now goes by another's.
    pub fn refused(self, id: &str) {
        self.wrote.try_update_value(|w| {
            if w.as_deref() == Some(id) {
                *w = None;
            }
        });
    }

    /// The next row or the one before, as a click on it does; whether it is another.
    pub fn step(self, down: bool) -> Option<bool> {
        // The list may still be another project's, as for `settle`.
        if !store().index_here() {
            return None;
        }
        let l = self.now()?;
        let stops = l.stops();
        let line = untrack(|| self.at());
        let at = stops.iter().position(|s| Some(s) == line.as_ref());
        let k = stepped(stops.len(), at, down)?;
        self.choose(&stops[k]);
        Some(at != Some(k))
    }

    /// Group `k` is opened, or closed and chosen.
    pub fn turn(self, k: usize, open: bool) {
        let Some(l) = self.now() else { return };
        let Some(g) = l.groups.get(k) else { return };
        // First: a link of a group that closes is not to open it again.
        self.choose(&Line::Small(k));
        store().in_review.turn(&g.words, open);
    }

    /// Group `k` opened at its first link.
    pub fn one_by_one(self, k: usize) {
        let first = self
            .now()
            .and_then(|l| l.groups.get(k)?.members.first().copied());
        self.turn(k, true);
        if let Some(i) = first {
            self.choose(&Line::Link(i));
        }
    }

    /// What `→`, `←` and Enter do in the list; whether they did anything.
    pub fn key(self, key: &str) -> bool {
        let Some(l) = self.now() else { return false };
        let (k, on_group) = match untrack(|| self.at()) {
            Some(Line::Small(k)) => (Some(k), true),
            Some(Line::Link(i)) => (l.group_of(i), false),
            _ => (None, false),
        };
        let Some(k) = k else { return false };
        let open = l.groups[k].open;
        match key {
            "ArrowRight" if on_group && !open => self.turn(k, true),
            "ArrowLeft" if open => self.turn(k, false),
            "Enter" if on_group => self.turn(k, !open),
            _ => return false,
        }
        true
    }

    /// Whether `key` answers nothing for what is chosen in place of what went, which is said.
    pub fn another(self, key: &str) -> bool {
        let moved = self.moved.get_value();
        if moved {
            self.moved.set_value(false);
            let said = sentence(&tyr_core::api::review::another_selected(key));
            store().toast_warn(said);
        }
        moved
    }

    fn count(self) -> usize {
        (self.laid)
            .try_with_untracked(|l| l.as_ref().map_or(0, |l| l.rows.len()))
            .unwrap_or(0)
    }

    /// The chosen row is in sight once it is drawn, and the rows around it are.
    pub fn follow(self) {
        // What was chosen, its row and the window's size then.
        let last = StoredValue::new((None::<String>, None::<usize>, None));
        crate::effects::effect(move || {
            let win = Some(store().panes.win.get());
            let line = self.at();
            let (row, id) = self.laid.with(|l| {
                let (Some(l), Some(line)) = (l, &line) else {
                    return (None, None);
                };
                let id = match line {
                    Line::Link(i) => Some(link_id(&l.links[*i])),
                    Line::Small(k) => Some(l.groups[*k].words.clone()),
                    _ => None,
                };
                (l.row_of(line), id)
            });
            let (was, at, size) = last.get_value();
            let (other, moved) = (was != id || size != win, at != row);
            last.set_value((id, row, win));
            let see = move || {
                if let Some(r) = row
                    && scrolls(other, moved, at.is_some_and(is_in_sight))
                {
                    show(r);
                }
                look(self.seen, self.count());
            };
            set_timeout(see, std::time::Duration::ZERO);
        });
    }

    pub fn scrolled(self) {
        look(self.seen, self.count());
    }

    /// The rows drawn, at their place in a list as high as all of them.
    pub fn view(self) -> AnyView {
        let at = crate::effects::memo(move || {
            let line = self.at();
            self.laid.with(|l| l.as_ref()?.row_of(line.as_ref()?))
        });
        crate::effects::part(move || {
            let l = self.laid.get()?;
            let (from, to) = self.seen.get();
            let to = to.min(l.rows.len());
            let from = from.min(to);
            // A key of a row that has the keyboard has it again.
            let on = crate::keyboard::at().and_then(|e| e.closest("#review-list li").ok()?);
            if let Some(k) = on.and_then(|e| e.get_attribute("data-row")) {
                let chip = format!("#review-list li[data-row=\"{k}\"] .chip");
                crate::keyboard::after(&[&chip, "#review-list"]);
            }
            let rows = (from..to).map(|k| self.row(&l, k, at)).collect_view();
            let place = format!(
                "height: {}px; padding-top: {}px",
                l.rows.len() as f64 * ROW_H,
                from as f64 * ROW_H
            );
            Some(view! { <ul class="queue" style=place>{rows}</ul> }.into_any())
        })
    }

    fn row(self, l: &Rows, k: usize, at: Memo<Option<usize>>) -> AnyView {
        let line = l.rows[k].clone();
        let choose = {
            let line = line.clone();
            Callback::new(move |()| self.choose(&line))
        };
        let head = |head: &str, n: Option<usize>| {
            let (head, title) = (head.to_string(), head.to_string());
            view! { <li class="list-head"><h3 title=title>{head}</h3>{n.map(|n| view! { <span class="count">{n}</span> })}</li> }.into_any()
        };
        let (class, body) = match line {
            Line::Section(words) => return head(words, None),
            Line::Head(words, n) => return head(&words, Some(n)),
            Line::Small(g) => {
                let small = &l.groups[g];
                let open = small.open;
                let (words, title) = (small.words.clone(), small.words.clone());
                let does = if open {
                    "Hide its links (←)"
                } else {
                    "Show its links (→)"
                };
                let sign = if open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                let body = view! {
                    <button class="ghost sm fold" aria-expanded=open.to_string() aria-label=does title=does on:click=move |ev| {
                        ev.stop_propagation();
                        self.turn(g, !open);
                    }>{icon(sign)}</button>
                    <span class="ltitle" title=title>{words}</span>
                    <span class="count">{small.members.len()}</span>
                };
                ("small", body.into_any())
            }
            Line::Link(i) => {
                let link = &l.links[i];
                let title = link["item"]["title"].as_str().unwrap_or("").to_string();
                let within = l.group_of(i).is_some();
                // The heading names a suspect link's target, not an unreviewed one's, nor a
                // group's.
                let to = (within || link["state"] != "suspect").then(|| {
                    view! { "→" {item_chip(name_of(&link["target"]), link["target"]["title"].as_str().unwrap_or("").to_string())} }
                });
                let body = view! {
                    // The keys focus their item and choose the link, as the row does.
                    <span class="keys" on:click=move |_| choose.run(())>
                        {item_chip(name_of(&link["item"]), title.clone())}
                        {to}
                    </span>
                    <span class="ltitle" title=title.clone()>{title.clone()}</span>
                    <span class="ltype">{link["type"].as_str().unwrap_or("").to_string()}</span>
                };
                (if within { "within" } else { "" }, body.into_any())
            }
        };
        view! {
            <li class=class data-row=k class:active=move || at.get() == Some(k) on:click=move |_| choose.run(())>{body}</li>
        }
        .into_any()
    }
}
