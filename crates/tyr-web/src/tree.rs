//! The navigator's tree, by trace or by files: which rows it shows. Groups (an item with
//! items below it, a file) start folded, as in the TUI, and are folded by place (an item
//! under two parents is a group in each place); the focused item's path is
//! unfolded wherever it is, until the focus moves on (what the user unfolded stays); a
//! filter unfolds what matches unless the user folded it since.
//! "Fold all" folds everything but the path to the focused item, and on that path shows
//! only the row that leads to it, with a row "N more" for the others.
//!
//! Pure: the navigator (`shell/navigator.rs`) keeps a [`Folds`] per layout and draws these rows.

use std::collections::{HashMap, HashSet};

use crate::state::{Index, Row};

/// The tree's top level, as a group: the roots, or the files.
pub const TOP: &str = "";

/// How deep the trace tree unfolds at most: an item under several parents is in the tree
/// once for each way down to it, so a deep one unfolded whole grows without bounds. A row
/// [`NavKind::Deeper`] says where it ends.
pub const MAX_DEPTH: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct NavRow {
    pub id: String,
    /// Where the row is: by trace the ids from its root down to it (`a/b/c`), by files its
    /// file (`file`, an item `file/id`). An item under several parents is a row in each
    /// place, folded and unfolded in each on its own; a group's place is its row's.
    pub place: String,
    pub depth: usize,
    pub kind: NavKind,
    /// Shown for what is below it, not matching the filter itself.
    pub dim: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NavKind {
    Item {
        has_children: bool,
        open: bool,
    },
    /// A directory by files, `path` ending in `/` (its place and id).
    Dir {
        path: String,
        open: bool,
    },
    File {
        file: String,
        open: bool,
        /// It holds no item shown: nothing to fold.
        empty: bool,
    },
    /// The rows of the group at place `group` left out after "Fold all".
    More {
        group: String,
        n: usize,
    },
    /// The tree ends here ([`MAX_DEPTH`]), with more below item `item` (an id).
    Deeper {
        item: String,
    },
}

/// The place of a row under the group at `group` (its parent's place): by trace the ids
/// from the root, by files the file and the item.
pub fn place_in(group: &str, id: &str) -> String {
    if group == TOP {
        id.to_string()
    } else {
        format!("{group}/{id}")
    }
}

/// How a group is folded when the user has not said: as the tree starts (folded, a filter
/// unfolding what matches), after "Unfold all" (unfolded), or after "Fold all" under a
/// filter (folded).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Start,
    AllOpen,
    AllFolded,
}

/// What the user and the focus unfolded in one layout of the tree, by place (as in the
/// TUI): an item shown under several parents is folded and unfolded in each place alone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folds {
    /// The groups unfolded when nothing else is said.
    pub mode: Mode,
    /// Unfolded by the user.
    pub open: HashSet<String>,
    /// Unfolded for the focused item alone: its path, replaced at every focus move, so
    /// that what only the focus unfolded folds again.
    pub shown: HashSet<String>,
    /// Folded by the user.
    pub folded: HashSet<String>,
    /// Groups showing only one of their rows (by id or file) after "Fold all".
    pub trimmed: HashMap<String, String>,
}

impl Folds {
    pub fn is_open(&self, group: &str, filtering: bool) -> bool {
        self.shown.contains(group)
            || match self.mode {
                Mode::AllOpen => !self.folded.contains(group),
                Mode::AllFolded => self.open.contains(group),
                Mode::Start if filtering => !self.folded.contains(group),
                Mode::Start => self.open.contains(group),
            }
    }

    /// The user folds or unfolds `group`; unfolded, it shows all its rows. A group unfolded
    /// only for the focus becomes the user's: folded, it stays so when the focus moves.
    pub fn toggle(&mut self, group: &str, filtering: bool) {
        if self.is_open(group, filtering) {
            self.open.remove(group);
            self.shown.remove(group);
            self.folded.insert(group.to_string());
        } else if group != TOP {
            self.open.insert(group.to_string());
            self.folded.remove(group);
        }
        self.trimmed.remove(group);
    }

    /// Unfold `group` for the focus alone, until the focus moves (an open document's file).
    /// Whether that changed anything.
    pub fn show(&mut self, group: &str) -> bool {
        group != TOP && self.shown.insert(group.to_string())
    }

    /// Unfold the groups on `path` (from [`path_to`]) for the focus, folding again those
    /// only an earlier focus unfolded, and show the whole of a trimmed one whose row kept
    /// is not the one on the path: the focused item is never hidden. Whether that changed
    /// anything: a path already shown changes nothing, and the tree is not built again.
    pub fn reveal(&mut self, path: &[(String, String)]) -> bool {
        let shown: HashSet<String> = (path.iter())
            .filter(|(g, _)| g != TOP)
            .map(|(g, _)| g.clone())
            .collect();
        let mut changed = shown != self.shown;
        self.shown = shown;
        for (group, row) in path {
            if self.trimmed.get(group).is_some_and(|k| k != row) {
                self.trimmed.remove(group);
                changed = true;
            }
        }
        changed
    }

    /// Every group unfolded, all their rows shown: a mode, not a list of every place.
    pub fn unfold_all(&mut self) {
        self.mode = Mode::AllOpen;
        self.open.clear();
        self.folded.clear();
        self.trimmed.clear();
    }

    /// Every group folded but those on `path`, which show only the row leading to the
    /// focused item; by `files` every directory and file stays listed, folded, only the
    /// focused item's file cut to its row. Under a filter every group
    /// is folded until a filter is started anew ([`Folds::filter_started`]).
    pub fn fold_all(&mut self, path: &[(String, String)], filtering: bool, files: bool) {
        self.mode = if filtering {
            Mode::AllFolded
        } else {
            Mode::Start
        };
        self.open.clear();
        self.folded.clear();
        self.trimmed.clear();
        self.shown.clear();
        for (k, (group, row)) in path.iter().enumerate() {
            self.show(group);
            // By files every directory and file stays listed: only the file's items are cut.
            if !files || k + 1 == path.len() {
                self.trimmed.insert(group.clone(), row.clone());
            }
        }
    }

    /// A filter was typed into an empty filter box: it unfolds what matches, also in
    /// groups the user folded or "Fold all" folded or trimmed before.
    pub fn filter_started(&mut self) {
        if self.mode == Mode::AllFolded {
            self.mode = Mode::Start;
        }
        self.folded.clear();
        self.trimmed.clear();
    }

    /// Show all the rows of `group` again ("N more").
    pub fn untrim(&mut self, group: &str) {
        self.trimmed.remove(group);
    }
}

/// A ready-made filter of the tree, as the TUI's quick filters: the items with a problem,
/// or those changed by an agent or on disk since the user looked (the TUI's "Changed
/// since …" is another: since a version).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    Problems,
    New,
}

impl Quick {
    pub fn name(self) -> &'static str {
        match self {
            Quick::Problems => "Problems",
            Quick::New => "New since you looked",
        }
    }
}

/// The items of `idx` that `names` (ids, keys or id prefixes) name, by id, each once: what
/// a ready-made filter keeps. A set, matched as the tree is built: no query to run.
pub fn quick_set(idx: &Index, names: impl IntoIterator<Item = String>) -> HashSet<String> {
    (names.into_iter())
        .filter_map(|n| idx.find(&n).map(|r| r.id.clone()))
        .collect()
}

/// The trace tree's roots by the rule both UIs share ([`tyr_core::graph::tree_roots`]):
/// items with nothing above them, by the model's order of their types and then in file
/// order (the rows' order), and one for each circle of links. With obsolete items hidden
/// (`!obsolete`) they are not in the tree: an item whose upstream items are all obsolete
/// is a root.
fn roots(idx: &Index, obsolete: bool) -> Vec<usize> {
    // The place of each item's type in the model; the rows are in file order already.
    let types: Vec<usize> = (idx.rows.iter())
        .map(|r| (idx.types.iter().position(|t| *t == r.ty)).unwrap_or(idx.types.len()))
        .collect();
    let mut shown = Vec::with_capacity(types.len());
    for ty in 0..=idx.types.len() {
        for (i, t) in types.iter().enumerate() {
            if *t == ty && (obsolete || !idx.rows[i].obsolete) {
                shown.push(i);
            }
        }
    }
    let ch = idx.children();
    tyr_core::graph::tree_roots(idx.rows.len(), &shown, &|i, each| {
        ch[i].iter().for_each(|&c| each(c));
    })
}

/// Why item `i` is a root of the trace tree though something is above it, for its row's
/// tooltip.
pub fn root_note(idx: &Index, obsolete: bool, i: usize) -> Option<&'static str> {
    let mut note = None;
    for (p, ch) in idx.children().iter().enumerate() {
        if p != i && ch.contains(&i) {
            if obsolete || !idx.rows[p].obsolete {
                return Some("Its upstream links go round in a circle: shown as a root");
            }
            note = Some(
                "Its upstream items are obsolete: shown as a root while obsolete items are hidden",
            );
        }
    }
    note
}

/// Where item `id` is in a layout: each group from the top down with its row that leads
/// to it, `(group, row)`; for the trace tree its first place in the tree's order, through
/// obsolete items only when they are shown (`obsolete`). To an item only deeper than the
/// tree unfolds, the path to a row it ends at above the item. Empty when it is not in the
/// tree.
pub fn path_to(idx: &Index, files: bool, obsolete: bool, id: &str) -> Vec<(String, String)> {
    let Some(row) = idx.find(id) else {
        return Vec::new();
    };
    if files {
        // Its directories, its file, the item.
        let mut group = TOP.to_string();
        let mut out = Vec::new();
        for d in dirs_of(&row.file).chain([row.file.as_str()]) {
            out.push((std::mem::replace(&mut group, d.to_string()), d.to_string()));
        }
        out.push((group, idx.found_by(row).to_string()));
        return out;
    }
    let Some(target) = idx.rows.iter().position(|r| std::ptr::eq(r, row)) else {
        return Vec::new();
    };
    if !obsolete && idx.rows[target].obsolete {
        return Vec::new();
    }
    let ch = idx.children();
    // How far below each item the target is at least; MAX: not on a way to it.
    let mut up = vec![Vec::new(); ch.len()];
    for (p, c) in ch.iter().enumerate() {
        if obsolete || !idx.rows[p].obsolete {
            c.iter().for_each(|&c| up[c].push(p));
        }
    }
    let mut far = vec![usize::MAX; ch.len()];
    far[target] = 0;
    let mut next = vec![target];
    let mut at = 0;
    while let Some(&i) = next.get(at) {
        at += 1;
        for &p in &up[i] {
            if far[p] == usize::MAX {
                far[p] = far[i] + 1;
                next.push(p);
            }
        }
    }
    /// Whether the way from `i` leads to the target; `end`: the first way cut by the depth.
    /// Once there is one, only ways short enough are tried: all of them can be millions.
    fn find(
        i: usize,
        target: usize,
        ch: &[Vec<usize>],
        far: &[usize],
        stack: &mut Vec<usize>,
        end: &mut Vec<usize>,
    ) -> bool {
        if far[i] == usize::MAX
            || stack.contains(&i)
            || (!end.is_empty() && stack.len() + far[i] > MAX_DEPTH)
        {
            return false;
        }
        if stack.len() > MAX_DEPTH {
            end.clone_from(stack);
            return false;
        }
        stack.push(i);
        if i == target || (ch[i].iter()).any(|&c| find(c, target, ch, far, stack, end)) {
            return true;
        }
        stack.pop();
        false
    }
    let (mut stack, mut end) = (Vec::new(), Vec::new());
    let found =
        (roots(idx, obsolete).into_iter()).any(|r| find(r, target, ch, &far, &mut stack, &mut end));
    let way = if found { stack } else { end };
    let ids: Vec<String> = (way.iter())
        .map(|&i| idx.found_by(&idx.rows[i]).to_string())
        .collect();
    path_of_chain(&ids)
}

/// The groups of a chain of rows from the top down, each with its row on the way:
/// `(place of the group, row)`, the first group the top level.
fn path_of_chain(chain: &[String]) -> Vec<(String, String)> {
    let mut group = TOP.to_string();
    let mut out = Vec::with_capacity(chain.len());
    for id in chain {
        let next = place_in(&group, id);
        out.push((std::mem::replace(&mut group, next), id.clone()));
    }
    out
}

/// The place of row `at` of `rows`: each group from the top down with its row on the way,
/// as [`path_to`] gives it, but for this very row (an item shown under several parents is
/// a row under each).
pub fn path_of_row(rows: &[NavRow], at: usize) -> Vec<(String, String)> {
    let Some(row) = rows.get(at) else {
        return Vec::new();
    };
    let mut chain = vec![row];
    let mut depth = row.depth;
    for r in rows[..at].iter().rev() {
        if depth == 0 {
            break;
        }
        if r.depth < depth {
            chain.push(r);
            depth = r.depth;
        }
    }
    chain.reverse();
    // Each row's group is the place of the row above it (by files a directory's or a
    // file's path).
    let groups = std::iter::once(TOP.to_string()).chain(chain.iter().map(|r| r.place.clone()));
    groups.zip(chain.iter().map(|r| r.id.clone())).collect()
}

/// The row of item `id` the tree keeps: the one at place `kept` (from [`path_of_row`],
/// the row clicked or stepped to) when it is still shown, else the item's first row; for
/// an item deeper than the tree unfolds, the row that says so at the end of `kept`, the
/// path to it.
pub fn place_of(rows: &[NavRow], kept: Option<&[(String, String)]>, id: &str) -> Option<usize> {
    let last = kept.and_then(<[_]>::last);
    let place = last.map_or(String::new(), |(g, x)| place_in(g, x));
    let (mut first, mut end) = (None, None);
    for (i, r) in rows.iter().enumerate() {
        match &r.kind {
            NavKind::Item { .. } if r.id == id => {
                if r.place == place {
                    return Some(i);
                }
                first = first.or(Some(i));
            }
            NavKind::Deeper { .. } if r.place.strip_prefix(DEEPER) == Some(place.as_str()) => {
                end = Some(i);
            }
            _ => {}
        }
    }
    first.or(end)
}

/// What the place of a row [`NavKind::Deeper`] starts with, before that of the row above it.
const DEEPER: &str = "deeper:";

/// Whether place `kept` is shown among `rows`.
pub fn keeps(rows: &[NavRow], kept: &[(String, String)]) -> bool {
    kept.last().is_some_and(|(g, id)| {
        let want = place_in(g, id);
        rows.iter()
            .any(|r| r.place == want && matches!(r.kind, NavKind::Item { .. }))
    })
}

/// The item row ↓ (`down`) or ↑ goes to from row `at`: the next item row or the one
/// before, as [`crate::views::stepped`] steps a list; `at` may be a row between items.
pub fn step_rows(rows: &[NavRow], at: Option<usize>, down: bool) -> Option<usize> {
    let items: Vec<usize> = (rows.iter().enumerate())
        .filter(|(_, r)| matches!(r.kind, NavKind::Item { .. }))
        .map(|(i, _)| i)
        .collect();
    let pos = at.and_then(|a| {
        // The item row at `a`, or the last one above it, which ↑ from between them goes to.
        let k = items.iter().rposition(|&i| i <= a)?;
        Some(k + usize::from(items[k] != a && !down))
    });
    match pos {
        Some(k) if k == items.len() => items.last().copied(),
        _ => crate::views::stepped(items.len(), pos, down).map(|k| items[k]),
    }
}

/// What a key does in the tree, from [`key_step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Go to row `n` (an item row focuses its item, as ↑ ↓ do everywhere).
    To(usize),
    /// Fold or unfold row `n`'s group.
    Toggle(usize),
    /// Choose row `n`: focus its item, open its file, show the rows "N more" hides, or
    /// the trace of the item the tree ends at.
    Choose(usize),
}

/// The step key `key` makes from row `at` of `rows` (`page` rows to a page), as the TUI's
/// tree and Current: ↑ ↓ (j k) and Home End, PageUp PageDown; → unfolds a folded group or
/// goes to its first row, ← folds an unfolded one or goes to the row above it; Enter
/// chooses the row, Space folds or unfolds a group (chooses any other row). `None`: the
/// key is not the tree's.
pub fn key_step(rows: &[NavRow], at: Option<usize>, key: &str, page: usize) -> Option<Step> {
    let last = rows.len().checked_sub(1)?;
    let at = at.filter(|&a| a <= last);
    // Whether row `a` is a group, and whether it is open.
    let group = |a: usize| match &rows[a].kind {
        NavKind::Item { has_children, open } => has_children.then_some(*open),
        NavKind::File { open, empty, .. } => (!empty).then_some(*open),
        NavKind::Dir { open, .. } => Some(*open),
        NavKind::More { .. } | NavKind::Deeper { .. } => None,
    };
    let to = |n: usize| Some(Step::To(n));
    match (key, at) {
        ("ArrowDown" | "j", None) | ("Home", _) => to(0),
        ("ArrowUp" | "k", None) | ("End", _) => to(last),
        ("ArrowDown" | "j", Some(a)) => to((a + 1).min(last)),
        ("ArrowUp" | "k", Some(a)) => to(a.saturating_sub(1)),
        ("PageDown", a) => to(a.map_or(0, |a| (a + page.max(1)).min(last))),
        ("PageUp", a) => to(a.map_or(0, |a| a.saturating_sub(page.max(1)))),
        ("ArrowRight", Some(a)) => match group(a) {
            Some(false) => Some(Step::Toggle(a)),
            Some(true) if a < last && rows[a + 1].depth > rows[a].depth => to(a + 1),
            _ => None,
        },
        ("ArrowLeft", Some(a)) => match group(a) {
            Some(true) => Some(Step::Toggle(a)),
            _ => (0..a)
                .rev()
                .find(|&p| rows[p].depth < rows[a].depth)
                .map(Step::To),
        },
        // A directory has nothing to choose: Enter folds or unfolds it too.
        ("Enter", Some(a)) if matches!(rows[a].kind, NavKind::Dir { .. }) => Some(Step::Toggle(a)),
        ("Enter", Some(a)) => Some(Step::Choose(a)),
        (" ", Some(a)) => Some(if group(a).is_some() {
            Step::Toggle(a)
        } else {
            Step::Choose(a)
        }),
        _ => None,
    }
}

/// What the tree shows of the items: `matches` (a filter, or everything) and whether
/// obsolete items are shown (hidden, they are not in the tree: an item whose upstream
/// items are all obsolete is a root); `filtering` when a filter is given.
pub struct Shown<'a> {
    pub files: bool,
    pub filtering: bool,
    pub matches: &'a dyn Fn(&Row) -> bool,
    pub obsolete: bool,
}

/// The rows of `children` of `group` that are shown: all, or after "Fold all" the one kept
/// and a row "N more".
fn trimmed<T>(
    folds: &Folds,
    group: &str,
    children: Vec<T>,
    id: impl Fn(&T) -> String,
) -> (Vec<T>, usize) {
    match folds.trimmed.get(group) {
        Some(k) if children.iter().any(|c| &id(c) == k) => {
            let n = children.len() - 1;
            (children.into_iter().filter(|c| &id(c) == k).collect(), n)
        }
        _ => (children, 0),
    }
}

/// After "Fold all", a row for the `n` rows of `group` left out, if any.
fn more(out: &mut Vec<NavRow>, group: &str, depth: usize, n: usize) {
    if n > 0 {
        out.push(NavRow {
            id: format!("more:{group}"),
            place: format!("more:{group}"),
            depth,
            kind: NavKind::More {
                group: group.to_string(),
                n,
            },
            dim: true,
        });
    }
}

/// The rows by files of directory `dir` (`""` the top, else ending in `/`), as the TUI
/// shows them: its subdirectories first, then its files, each by name; `files` are the
/// files below it with their items, sorted by path. Every directory and file stays listed;
/// only a file's items may be cut after "Fold all".
fn files_in(
    idx: &Index,
    folds: &Folds,
    filtering: bool,
    dir: &str,
    files: &[(&str, Vec<usize>)],
    depth: usize,
    out: &mut Vec<NavRow>,
) {
    let mut subdirs: Vec<(&str, usize, usize)> = Vec::new();
    let mut here = Vec::new();
    for (k, (f, _)) in files.iter().enumerate() {
        let rest = &f[dir.len()..];
        match rest.find('/') {
            Some(p) => {
                let d = &f[..dir.len() + p + 1];
                match subdirs.last_mut() {
                    Some((last, _, end)) if *last == d => *end = k + 1,
                    _ => subdirs.push((d, k, k + 1)),
                }
            }
            None => here.push(k),
        }
    }
    for (d, from, to) in subdirs {
        let open = folds.is_open(d, filtering);
        out.push(NavRow {
            id: d.to_string(),
            place: d.to_string(),
            depth,
            kind: NavKind::Dir {
                path: d.to_string(),
                open,
            },
            dim: false,
        });
        if open {
            files_in(idx, folds, filtering, d, &files[from..to], depth + 1, out);
        }
    }
    for k in here {
        let (file, items) = &files[k];
        let open = folds.is_open(file, filtering);
        out.push(NavRow {
            id: file.to_string(),
            place: file.to_string(),
            depth,
            kind: NavKind::File {
                file: file.to_string(),
                open,
                empty: items.is_empty(),
            },
            dim: false,
        });
        if open {
            let id = |&i: &usize| idx.found_by(&idx.rows[i]).to_string();
            let (items, n) = trimmed(folds, file, items.clone(), id);
            for i in items {
                out.push(NavRow {
                    id: id(&i),
                    place: place_in(file, &id(&i)),
                    depth: depth + 1,
                    kind: NavKind::Item {
                        has_children: false,
                        open: false,
                    },
                    dim: false,
                });
            }
            more(out, file, depth + 1, n);
        }
    }
}

/// The directories file `file` is in, from the top down, each ending in `/`.
pub fn dirs_of(file: &str) -> impl Iterator<Item = &str> {
    file.match_indices('/').map(|(i, _)| &file[..=i])
}

/// The rows of the tree.
pub fn nav_rows(idx: &Index, shown: &Shown, folds: &Folds) -> Vec<NavRow> {
    let m = |r: &Row| (shown.obsolete || !r.obsolete) && (shown.matches)(r);
    let mut out = Vec::new();
    if shown.files {
        let mut by_file: Vec<(&str, Vec<usize>)> = Vec::new();
        let mut order: Vec<usize> = (0..idx.rows.len()).collect();
        crate::sort::by(&mut order, |a, b| {
            (idx.rows[*a].file.as_str(), idx.rows[*a].line)
                .cmp(&(idx.rows[*b].file.as_str(), idx.rows[*b].line))
        });
        for i in order {
            let r = &idx.rows[i];
            if !m(r) {
                continue;
            }
            match by_file.last_mut() {
                Some((f, v)) if *f == r.file => v.push(i),
                _ => by_file.push((&r.file, vec![i])),
            }
        }
        // Every document, also one without items, unless a filter is on.
        if !shown.filtering {
            for d in &idx.docs {
                if let Err(at) = by_file.binary_search_by(|(f, _)| (*f).cmp(d.as_str())) {
                    by_file.insert(at, (d, Vec::new()));
                }
            }
        }
        files_in(idx, folds, shown.filtering, TOP, &by_file, 0, &mut out);
        return out;
    }
    let children = idx.children();
    // Which items match or have a match below them (cycles cut).
    let n = idx.rows.len();
    let mut keep = vec![None::<bool>; n];
    fn walk(
        i: usize,
        idx: &Index,
        ch: &[Vec<usize>],
        m: &dyn Fn(&Row) -> bool,
        obsolete: bool,
        keep: &mut Vec<Option<bool>>,
        stack: &mut Vec<usize>,
    ) -> bool {
        if let Some(k) = keep[i] {
            return k;
        }
        if stack.contains(&i) || (!obsolete && idx.rows[i].obsolete) {
            return false;
        }
        stack.push(i);
        let mut k = m(&idx.rows[i]);
        for &c in &ch[i] {
            k |= walk(c, idx, ch, m, obsolete, keep, stack);
        }
        stack.pop();
        keep[i] = Some(k);
        k
    }
    let roots = roots(idx, shown.obsolete);
    let mut stack = Vec::new();
    for &r in &roots {
        walk(r, idx, children, &m, shown.obsolete, &mut keep, &mut stack);
    }
    struct Walk<'a> {
        idx: &'a Index,
        ch: &'a [Vec<usize>],
        keep: &'a [Option<bool>],
        m: &'a dyn Fn(&Row) -> bool,
        folds: &'a Folds,
        filtering: bool,
    }
    fn emit(
        w: &Walk,
        i: usize,
        depth: usize,
        above: &str,
        path: &mut Vec<usize>,
        out: &mut Vec<NavRow>,
    ) {
        let r = &w.idx.rows[i];
        let kids: Vec<usize> = (w.ch[i].iter().copied())
            .filter(|c| w.keep[*c] == Some(true) && *c != i && !path.contains(c))
            .collect();
        let id = w.idx.found_by(r);
        let place = place_in(above, id);
        let open = w.folds.is_open(&place, w.filtering) && depth < MAX_DEPTH;
        out.push(NavRow {
            id: id.to_string(),
            place: place.clone(),
            depth,
            kind: NavKind::Item {
                // Past the deepest level shown: nothing to unfold.
                has_children: !kids.is_empty() && depth < MAX_DEPTH,
                open,
            },
            dim: !(w.m)(r),
        });
        if depth == MAX_DEPTH && !kids.is_empty() {
            out.push(NavRow {
                id: format!("{DEEPER}{place}"),
                place: format!("{DEEPER}{place}"),
                depth: depth + 1,
                kind: NavKind::Deeper {
                    item: id.to_string(),
                },
                dim: true,
            });
        }
        if open {
            let (kids, n) = trimmed(w.folds, &place, kids, |&c| {
                w.idx.found_by(&w.idx.rows[c]).to_string()
            });
            path.push(i);
            for c in kids {
                emit(w, c, depth + 1, &place, path, out);
            }
            path.pop();
            more(out, &place, depth + 1, n);
        }
    }
    let w = Walk {
        idx,
        ch: children,
        keep: &keep,
        m: &m,
        folds,
        filtering: shown.filtering,
    };
    let roots: Vec<usize> = roots
        .into_iter()
        .filter(|&r| keep[r] == Some(true))
        .collect();
    let (roots, hidden) = trimmed(folds, TOP, roots, |&r| idx.rows[r].id.clone());
    let mut path = Vec::new();
    for r in roots {
        emit(&w, r, 0, TOP, &mut path, &mut out);
    }
    more(&mut out, TOP, 0, hidden);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// STK-1 ← SYS-1 ← SW-1, SW-2; SYS-2 under STK-1 too; STK-2 alone. Files: a.md holds
    /// the STK and SYS items, b.md the SW items.
    fn index() -> Index {
        let row = |id: &str, file: &str, line: usize, up: Option<&str>| -> Row {
            let links: Vec<(&str, &str)> = up.map(|t| ("refines", t)).into_iter().collect();
            let mut r = Row::test(id, id, file, line, &links);
            r.title = Some("t".into());
            r
        };
        Index::new(
            vec![
                row("STK-1", "a.md", 1, None),
                row("STK-2", "a.md", 2, None),
                row("SYS-1", "a.md", 3, Some("STK-1")),
                row("SYS-2", "a.md", 4, Some("STK-1")),
                row("SW-1", "b.md", 1, Some("SYS-1")),
                row("SW-2", "b.md", 2, Some("SYS-1")),
            ],
            Default::default(),
            1,
        )
    }

    fn names(rows: &[NavRow]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                let pad = "  ".repeat(r.depth);
                match &r.kind {
                    NavKind::More { n, .. } => format!("{pad}{n} more"),
                    NavKind::Deeper { item } => format!("{pad}below {item}"),
                    _ => format!("{pad}{}", r.id),
                }
            })
            .collect()
    }

    fn rows(idx: &Index, files: bool, filter: Option<&str>, folds: &Folds) -> Vec<String> {
        let f = filter.unwrap_or("");
        let matches = move |r: &Row| r.id.contains(f);
        let shown = Shown {
            files,
            filtering: filter.is_some(),
            matches: &matches,
            obsolete: true,
        };
        names(&nav_rows(idx, &shown, folds))
    }

    /// <tyr-item id="c95dd478-e0f5-4fd6-8430-2eaeccc3aa22" type="unittest">
    /// Of two items with one id each has a row of its own in both trees, found by its key where
    /// its id finds the earlier one, and only the row of the one focused is the focus's; an item
    /// with an id of its own is found by it, and so is the later one without a key.
    /// <tyr-link type="verifies" target="01d3d017-7030-4914-92ed-b18fc00fa541"></tyr-link>
    /// </tyr-item>
    #[test]
    fn two_items_with_one_id_are_two_rows() {
        let row = |id: &str, key: &str, file: &str, title: &str| {
            let mut r = Row::test(id, key, file, 1, &[]);
            r.title = Some(title.into());
            r
        };
        let mut nameless = row("x", "", "d.md", "No key");
        nameless.key = None;
        let rows = vec![
            row("x", "R-2", "b.md", "The copy"),
            row("x", "R-1", "a.md", "The first"),
            row("y", "R-3", "c.md", "Another"),
            nameless,
        ];
        let idx = Index::new(rows, Default::default(), 1);
        let title = |name: &str| idx.find(name).and_then(|r| r.title.clone()).unwrap();
        assert_eq!(title("x"), "The first");
        assert_eq!(
            (title("R-2"), title("R-1")),
            ("The copy".into(), "The first".into())
        );
        // Neither is taken for the other when the files are read again.
        assert_eq!(idx.renamed_from(&idx, "R-2"), None);
        assert_eq!(idx.renamed_from(&idx, "R-1"), None);
        let mut folds = Folds::default();
        folds.unfold_all();
        for files in [false, true] {
            let shown = Shown {
                files,
                filtering: false,
                matches: &|_| true,
                obsolete: false,
            };
            let rows = nav_rows(&idx, &shown, &folds);
            let items: Vec<&NavRow> = (rows.iter())
                .filter(|r| matches!(r.kind, NavKind::Item { .. }))
                .collect();
            let ids: Vec<&str> = items.iter().map(|r| r.id.as_str()).collect();
            assert_eq!(ids, ["x", "R-2", "y", "x"], "files: {files}");
            let path = path_to(&idx, files, false, "R-2");
            assert_eq!(path.last().unwrap().1, "R-2");
            let at = place_of(&rows, Some(&path), "R-2").unwrap();
            assert_eq!(title(&rows[at].id), "The copy");
            assert_ne!(place_of(&rows, None, "x"), Some(at));
            let next = step_rows(&rows, Some(at), true).unwrap();
            assert_eq!(rows[next].id, "y");
        }
    }

    /// <tyr-item id="cd1f6130-8328-4e92-a345-1101043ec703" type="unittest">
    /// The trace tree's roots come by the model's order of their types, then in file
    /// order, not by name, as in the TUI: STK-24 before STK-23 when the file has it so.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn roots_in_type_then_file_order() {
        let typed = |id: &str, ty: &str, line: usize| {
            let mut r = Row::test(id, id, "a.md", line, &[]);
            r.ty = ty.into();
            r
        };
        let mut idx = Index::new(
            vec![
                typed("SW-1", "sw", 1),
                typed("STK-24", "stk", 2),
                typed("STK-23", "stk", 3),
            ],
            Default::default(),
            1,
        );
        idx.types = vec!["stk".into(), "sw".into()];
        let names: Vec<String> = roots(&idx, true)
            .iter()
            .map(|&i| idx.rows[i].id.clone())
            .collect();
        assert_eq!(names, ["STK-24", "STK-23", "SW-1"]);
    }

    /// <tyr-item id="f871dbcf-9b04-489c-b12f-3f2b31f3d06c" type="unittest">
    /// An item here with the id of another project's item keeps its place in the trace tree
    /// when it or another item links to that one: nothing is above or below it for that link.
    /// <tyr-link type="verifies" target="01d3d017-7030-4914-92ed-b18fc00fa541"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_projects_item_with_an_id_of_one_here_is_not_it() {
        let rows = |project: Option<&str>| {
            let mut one = Row::test("ID-1", "REQ-1", "a.md", 1, &[("refines", "ID-2")]);
            let mut two = Row::test("ID-2", "REQ-2", "a.md", 2, &[("refines", "ID-1")]);
            for l in one.links.iter_mut().chain(&mut two.links) {
                l.project = project.map(str::to_string);
            }
            Index::new(vec![one, two], Default::default(), 1)
        };
        let of = |idx: &Index| -> Vec<Vec<usize>> { idx.children().to_vec() };
        let there = rows(Some("demo/lamp"));
        assert_eq!(roots(&there, true), [0, 1]);
        assert_eq!(of(&there), [vec![], Vec::<usize>::new()]);
        assert!(there.is_root(0) && there.is_root(1));
        assert_eq!(there.up(&there.rows[0]), Vec::<usize>::new());
        assert_eq!(of(&rows(None)), [[1], [0]]);
    }

    /// <tyr-item id="66644fbf-a066-41aa-960d-63fd811d1fb2" type="unittest">
    /// Items that link in a circle are in the trace tree, with obsolete items shown and
    /// hidden: the first of the circle is a root, its tooltip saying why, and the path to
    /// each goes through it; an obsolete item above the circle holds it while it is shown.
    /// <tyr-link type="verifies" target="01d3d017-7030-4914-92ed-b18fc00fa541"></tyr-link>
    /// </tyr-item>
    #[test]
    fn circles_are_in_the_tree() {
        let row = |id: &str, line: usize, up: &[&str]| {
            let links: Vec<(&str, &str)> = up.iter().map(|t| ("refines", *t)).collect();
            Row::test(id, id, "a.md", line, &links)
        };
        let mut old = row("OLD-1", 4, &[]);
        old.obsolete = true;
        let idx = Index::new(
            vec![
                row("REQ-1", 1, &["REQ-2"]),
                row("REQ-2", 2, &["REQ-1"]),
                row("REQ-3", 3, &[]),
                old,
                row("REQ-5", 5, &["OLD-1", "REQ-6"]),
                row("REQ-6", 6, &["REQ-5"]),
            ],
            Default::default(),
            1,
        );
        let all = |_: &Row| true;
        let mut f = Folds::default();
        f.unfold_all();
        let tree = |obsolete: bool| {
            let shown = Shown {
                files: false,
                filtering: false,
                matches: &all,
                obsolete,
            };
            names(&nav_rows(&idx, &shown, &f))
        };
        assert_eq!(
            tree(true),
            ["REQ-3", "OLD-1", "  REQ-5", "    REQ-6", "REQ-1", "  REQ-2"]
        );
        assert_eq!(
            tree(false),
            ["REQ-3", "REQ-1", "  REQ-2", "REQ-5", "  REQ-6"]
        );
        let path = |obsolete: bool, id: &str| -> Vec<String> {
            (path_to(&idx, false, obsolete, id).into_iter())
                .map(|(_, row)| row)
                .collect()
        };
        assert_eq!(path(true, "REQ-2"), ["REQ-1", "REQ-2"]);
        assert_eq!(path(true, "REQ-6"), ["OLD-1", "REQ-5", "REQ-6"]);
        assert_eq!(path(false, "REQ-6"), ["REQ-5", "REQ-6"]);
        let note = |obsolete: bool, i: usize| root_note(&idx, obsolete, i).unwrap_or("");
        assert!(note(true, 0).contains("in a circle"));
        assert!(note(false, 4).contains("in a circle"));
        assert_eq!(note(true, 2), "");
    }

    /// <tyr-item id="852b192d-2f07-423a-b470-cbaa64040eb9" type="unittest">
    /// A chain of 14 items: the tree unfolds 13 levels, and a row below the last says that
    /// there is more, also under a filter that only the 14th matches; a chain of 13 has no
    /// such row. The path to the 14th leads to the row the tree ends at, and that to one
    /// reached by a shorter way too leads there; the row stands for the 14th when the keys
    /// step on. Among millions of ways the path is found at once.
    /// <tyr-link type="verifies" target="01d3d017-7030-4914-92ed-b18fc00fa541"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_chain_says_where_the_tree_ends() {
        let id = |n: usize| format!("R-{n:02}");
        let chain = |n: usize, short: bool| {
            let row = |k: usize| {
                let up = id(k.max(2) - 1);
                let mut links = vec![("refines", up.as_str())];
                if k == 1 {
                    links.clear();
                } else if short && k == 14 {
                    links.push(("refines", "R-02"));
                }
                Row::test(&id(k), &id(k), "a.md", k, &links)
            };
            Index::new((1..=n).map(row).collect(), Default::default(), 1)
        };
        let mut open = Folds::default();
        open.unfold_all();
        let whole = rows(&chain(14, false), false, None, &open);
        assert_eq!(whole.len(), 14);
        assert_eq!(whole[12].trim(), "R-13");
        assert_eq!(whole[13], format!("{}below R-13", "  ".repeat(13)));
        let filtered = rows(&chain(14, false), false, Some("R-14"), &Folds::default());
        assert_eq!(filtered, whole);
        assert_eq!(rows(&chain(13, false), false, None, &open), whole[..13]);
        let way = |idx: &Index, to: usize| {
            let path = path_to(idx, false, true, &id(to));
            (path.len(), path.last().unwrap().1.clone())
        };
        assert_eq!(way(&chain(14, false), 13), (13, id(13)));
        assert_eq!(way(&chain(14, false), 14), (13, id(13)));
        assert_eq!(way(&chain(14, true), 14), (3, id(14)));
        // The 14th hidden as obsolete is not in the tree, and has no path.
        let mut old = chain(14, false);
        old.rows[13].obsolete = true;
        assert!(path_to(&old, false, false, &id(14)).is_empty());
        // Revealed, the row that says so is there.
        let mut f = Folds::default();
        f.reveal(&path_to(&chain(14, false), false, true, "R-14"));
        assert_eq!(rows(&chain(14, false), false, None, &f), whole);
        // 14 layers of 6 items, each below all of the layer before.
        let name = |layer: usize, k: usize| format!("L{layer:02}-{k}");
        let layers = Index::new(
            (0..14 * 6)
                .map(|n| {
                    let up: Vec<String> = match n / 6 {
                        0 => Vec::new(),
                        l => (0..6).map(|k| name(l - 1, k)).collect(),
                    };
                    let links: Vec<_> = up.iter().map(|u| ("refines", u.as_str())).collect();
                    let id = name(n / 6, n % 6);
                    Row::test(&id, &id, "a.md", n + 1, &links)
                })
                .collect(),
            Default::default(),
            1,
        );
        assert_eq!(path_to(&layers, false, true, &name(13, 0)).len(), 13);
        // Enter and Space choose that row: it is no group.
        let all = |_: &Row| true;
        let shown = Shown {
            files: false,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let built = nav_rows(&chain(14, false), &shown, &open);
        // It is the 14th's row, for the keys and the scrolling: ↑ goes to the 13th item.
        let kept = path_to(&chain(14, false), false, true, &id(14));
        assert_eq!(place_of(&built, Some(&kept), &id(14)), Some(13));
        assert_eq!(step_rows(&built, Some(13), false), Some(12));
        assert_eq!(step_rows(&built, Some(13), true), Some(12));
        for key in ["Enter", " "] {
            assert_eq!(key_step(&built, Some(13), key, 9), Some(Step::Choose(13)));
        }
        assert_eq!(key_step(&built, Some(13), "ArrowRight", 9), None);
        assert_eq!(
            key_step(&built, Some(13), "ArrowLeft", 9),
            Some(Step::To(12))
        );
    }

    /// <tyr-item id="3b7e1c94-6d2a-4f58-8e03-a95c4d1b7f62" type="unittest">
    /// The tree starts folded; the path to an item unfolds in either layout (by trace its
    /// first place); a filter unfolds what matches unless the user folded it; "Fold all"
    /// folds all but the path to the focused item and shows there only the row leading to
    /// it with "N more", which shows the others again; moving the focus to a row hidden so
    /// shows its group whole; by files every file stays listed, folded, the focused item's
    /// file showing only its row; a filter started later unfolds its matches again;
    /// "Unfold all" unfolds everything.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_folds_around_the_focus() {
        let idx = index();
        let mut f = Folds::default();
        // Folded: the roots only.
        assert_eq!(rows(&idx, false, None, &f), ["STK-1", "STK-2"]);
        assert_eq!(rows(&idx, true, None, &f), ["a.md", "b.md"]);
        // The path to SW-2 by trace, and by files.
        let path = path_to(&idx, false, true, "SW-2");
        assert_eq!(
            path,
            [("", "STK-1"), ("STK-1", "SYS-1"), ("STK-1/SYS-1", "SW-2")]
                .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        f.reveal(&path);
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  SYS-2", "STK-2"
            ]
        );
        let mut g = Folds::default();
        g.reveal(&path_to(&idx, true, true, "SW-2"));
        assert_eq!(
            rows(&idx, true, None, &g),
            ["a.md", "b.md", "  SW-1", "  SW-2"]
        );
        // A filter unfolds what matches, unless the user folded it.
        let mut h = Folds::default();
        assert_eq!(
            rows(&idx, false, Some("SW-1"), &h),
            ["STK-1", "  SYS-1", "    SW-1"]
        );
        h.toggle("STK-1/SYS-1", true);
        assert_eq!(rows(&idx, false, Some("SW-1"), &h), ["STK-1", "  SYS-1"]);
        // Fold all around SW-2: the path only, with what else is there.
        f.fold_all(&path, false, false);
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1",
                "  SYS-1",
                "    SW-2",
                "    1 more",
                "  1 more",
                "1 more"
            ]
        );
        g.fold_all(&path_to(&idx, true, true, "SW-2"), false, true);
        assert_eq!(
            rows(&idx, true, None, &g),
            ["a.md", "b.md", "  SW-2", "  1 more"]
        );
        // The focus moves to SW-1, hidden: its group shows whole again.
        f.reveal(&path_to(&idx, false, true, "SW-1"));
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  1 more", "1 more"
            ]
        );
        // "N more" shows the rest.
        f.untrim(TOP);
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  1 more", "STK-2"
            ]
        );
        // Without a focus everything folds; unfold all shows everything.
        f.fold_all(&path, false, false);
        f.filter_started();
        assert_eq!(
            rows(&idx, false, Some("SW-1"), &f),
            ["STK-1", "  SYS-1", "    SW-1"]
        );
        f.fold_all(&[], false, false);
        assert_eq!(rows(&idx, false, None, &f), ["STK-1", "STK-2"]);
        // A filter typed after that unfolds what matches; one folded under the filter stays
        // folded until a filter starts anew.
        assert_eq!(
            rows(&idx, false, Some("SW-1"), &f),
            ["STK-1", "  SYS-1", "    SW-1"]
        );
        f.fold_all(&[], true, false);
        assert_eq!(rows(&idx, false, Some("SW-1"), &f), ["STK-1"]);
        f.filter_started();
        assert_eq!(
            rows(&idx, false, Some("SW-1"), &f),
            ["STK-1", "  SYS-1", "    SW-1"]
        );
        f.unfold_all();
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  SYS-2", "STK-2"
            ]
        );
    }

    /// <tyr-item id="fe4aa41d-c19c-44b9-9299-a5e7fa60e89b" type="unittest">
    /// What only the focus unfolded folds again when the focus moves on, with or without a
    /// filter; a group the user unfolded stays unfolded, and one the user folded while the
    /// focus had it unfolded stays folded.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn focus_path_folds_again() {
        let idx = index();
        let mut f = Folds::default();
        f.reveal(&path_to(&idx, false, true, "SW-2"));
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  SYS-2", "STK-2"
            ]
        );
        // The focus moves to STK-2: SYS-1 and STK-1 fold again.
        f.reveal(&path_to(&idx, false, true, "STK-2"));
        assert_eq!(rows(&idx, false, None, &f), ["STK-1", "STK-2"]);
        // STK-1 unfolded by the user stays when the focus moves through SYS-1 and on.
        f.toggle("STK-1", false);
        f.reveal(&path_to(&idx, false, true, "SW-1"));
        f.reveal(&path_to(&idx, false, true, "STK-2"));
        assert_eq!(
            rows(&idx, false, None, &f),
            ["STK-1", "  SYS-1", "  SYS-2", "STK-2"]
        );
        // Folded by the user while only the focus had it unfolded: stays folded.
        f.reveal(&path_to(&idx, false, true, "SW-1"));
        f.toggle("STK-1/SYS-1", false);
        assert_eq!(
            rows(&idx, false, None, &f),
            ["STK-1", "  SYS-1", "  SYS-2", "STK-2"]
        );
        f.reveal(&path_to(&idx, false, true, "STK-2"));
        assert_eq!(
            rows(&idx, false, None, &f),
            ["STK-1", "  SYS-1", "  SYS-2", "STK-2"]
        );
        // The focus revealed inside a group the user folded unfolds it, for that focus.
        f.reveal(&path_to(&idx, false, true, "SW-2"));
        assert!(rows(&idx, false, None, &f).contains(&"    SW-2".to_string()));
        // By files: a file unfolded for the focus folds again.
        let mut g = Folds::default();
        g.reveal(&path_to(&idx, true, true, "SW-2"));
        g.reveal(&path_to(&idx, true, true, "STK-1"));
        assert_eq!(
            rows(&idx, true, None, &g),
            ["a.md", "  STK-1", "  STK-2", "  SYS-1", "  SYS-2", "b.md"]
        );
    }

    /// <tyr-item id="39901e12-4674-4884-a62d-c4ff6dc8af24" type="unittest">
    /// Revealing a path already shown changes nothing, so the tree is not built again for
    /// a step to a row in view; another path, a group trimmed off the path, or an open
    /// document's file not yet shown is a change.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reveal_of_a_shown_path_changes_nothing() {
        let idx = index();
        let mut f = Folds::default();
        let sw2 = path_to(&idx, false, true, "SW-2");
        assert!(f.reveal(&sw2));
        assert!(!f.reveal(&sw2));
        // SW-1 has the same groups above it.
        assert!(!f.reveal(&path_to(&idx, false, true, "SW-1")));
        assert!(f.reveal(&path_to(&idx, false, true, "STK-2")));
        f.fold_all(&sw2, false, false);
        assert!(!f.reveal(&sw2));
        // SW-1 was trimmed away under SYS-1: its group shows whole again.
        assert!(f.reveal(&path_to(&idx, false, true, "SW-1")));
        assert!(f.show("b.md"));
        assert!(!f.show("b.md"));
        assert!(!f.show(TOP));
    }

    /// <tyr-item id="478bd6d6-74ce-41f0-b9b2-6e32ad7be8bd" type="unittest">
    /// A ready-made filter (Problems, New since you looked) is the set of items it keeps, by id, each
    /// once, what is not in the project left out, and counted so: the tree is filtered by
    /// it as it is built, with no query written or run.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quick_filter_is_a_set() {
        let idx = index();
        let named = ["SW-2", "SW-2", "SYS-1", "gone"].map(String::from);
        let set = quick_set(&idx, named);
        assert_eq!(set.len(), 2);
        let matches = |r: &Row| set.contains(&r.id);
        let shown = Shown {
            files: false,
            filtering: true,
            matches: &matches,
            obsolete: true,
        };
        assert_eq!(
            names(&nav_rows(&idx, &shown, &Folds::default())),
            ["STK-1", "  SYS-1", "    SW-2"]
        );
        assert_eq!(Quick::Problems.name(), "Problems");
        assert_eq!(Quick::New.name(), "New since you looked");
        let shell = crate::shell::SOURCE;
        assert!(!shell.contains("id in ["));
        assert!(shell.contains("Quick::Problems => s.problems"));
    }

    /// <tyr-item id="db26d952-6091-462b-b972-d004e3efb698" type="unittest">
    /// A row clicked is kept where it is: an item under two parents chosen at its second
    /// place keeps that place, ↑ ↓ step from it, and only once that row is folded away is
    /// the item's first place the one shown.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_keeps_the_row_clicked() {
        let row = |id: &str, line: usize, up: &[&str]| {
            let links: Vec<(&str, &str)> = up.iter().map(|t| ("refines", *t)).collect();
            Row::test(id, id, "a.md", line, &links)
        };
        let idx = Index::new(
            vec![
                row("STK-1", 1, &[]),
                row("STK-2", 2, &[]),
                row("SYS-1", 3, &["STK-1"]),
                row("SYS-2", 4, &["STK-1"]),
                row("SW-1", 5, &["SYS-1"]),
                row("SW-2", 6, &["SYS-1", "SYS-2"]),
            ],
            Default::default(),
            1,
        );
        let all = |_: &Row| true;
        let shown = Shown {
            files: false,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let mut f = Folds::default();
        f.unfold_all();
        let rows = nav_rows(&idx, &shown, &f);
        assert_eq!(
            names(&rows),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  SYS-2", "    SW-2", "STK-2"
            ]
        );
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let second = path_of_row(&rows, 5);
        assert_eq!(
            second,
            [
                pair("", "STK-1"),
                pair("STK-1", "SYS-2"),
                pair("STK-1/SYS-2", "SW-2")
            ]
        );
        assert_eq!(path_of_row(&rows, 3), path_to(&idx, false, true, "SW-2"));
        // The place kept, else the first.
        assert_eq!(place_of(&rows, Some(&second), "SW-2"), Some(5));
        assert!(keeps(&rows, &second));
        assert_eq!(place_of(&rows, None, "SW-2"), Some(3));
        assert_eq!(place_of(&rows, Some(&second), "SW-1"), Some(2));
        // ↑ ↓ from the row kept.
        assert_eq!(step_rows(&rows, Some(5), false), Some(4));
        assert_eq!(step_rows(&rows, Some(5), true), Some(6));
        assert_eq!(step_rows(&rows, Some(6), true), Some(6));
        assert_eq!(step_rows(&rows, None, true), Some(0));
        // Folded away: the first place.
        f.toggle("STK-1/SYS-2", false);
        let rows = nav_rows(&idx, &shown, &f);
        assert!(!keeps(&rows, &second));
        assert_eq!(place_of(&rows, Some(&second), "SW-2"), Some(3));
    }

    /// STK-1 ← SYS-1, SYS-2; SW-2 under both SYS-1 and SYS-2, TEST-1 under SW-2.
    fn two_places() -> Index {
        let row = |id: &str, line: usize, up: &[&str]| {
            let links: Vec<(&str, &str)> = up.iter().map(|t| ("refines", *t)).collect();
            Row::test(id, id, "a.md", line, &links)
        };
        Index::new(
            vec![
                row("STK-1", 1, &[]),
                row("SYS-1", 2, &["STK-1"]),
                row("SYS-2", 3, &["STK-1"]),
                row("SW-2", 4, &["SYS-1", "SYS-2"]),
                row("TEST-1", 5, &["SW-2"]),
            ],
            Default::default(),
            1,
        )
    }

    /// <tyr-item id="e2a9762a-4daf-40fd-ab58-2142127a5b9a" type="unittest">
    /// An item under several parents is folded and unfolded in each place alone, as in the
    /// TUI: SW-2 unfolded under SYS-2 leaves its row under SYS-1 folded, so nothing above
    /// the row clicked moves; the focus revealed at one place unfolds that place only.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn folds_are_kept_by_place() {
        let idx = two_places();
        let mut f = Folds::default();
        f.toggle("STK-1", false);
        f.toggle("STK-1/SYS-1", false);
        f.toggle("STK-1/SYS-2", false);
        assert_eq!(
            rows(&idx, false, None, &f),
            ["STK-1", "  SYS-1", "    SW-2", "  SYS-2", "    SW-2"]
        );
        // Unfold SW-2 under SYS-2: the rows above it stay as they are.
        f.toggle("STK-1/SYS-2/SW-2", false);
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1",
                "  SYS-1",
                "    SW-2",
                "  SYS-2",
                "    SW-2",
                "      TEST-1"
            ]
        );
        // The focus on TEST-1 reveals its first place only.
        let mut g = Folds::default();
        g.reveal(&path_to(&idx, false, true, "TEST-1"));
        assert_eq!(
            rows(&idx, false, None, &g),
            ["STK-1", "  SYS-1", "    SW-2", "      TEST-1", "  SYS-2"]
        );
        let all = |_: &Row| true;
        let shown = Shown {
            files: false,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let built = nav_rows(&idx, &shown, &g);
        assert_eq!(built[2].place, "STK-1/SYS-1/SW-2");
        assert_eq!(built[4].place, "STK-1/SYS-2");
    }

    /// <tyr-item id="c5d952c8-61d3-4ca5-a24c-b76a42af7da7" type="unittest">
    /// The tree's keys, as the TUI's tree and Current: ↑ ↓ j k step every row, Home End
    /// and the page keys jump; → unfolds a folded group or goes to its first row, ←
    /// folds an unfolded one or goes to the row above it; Enter chooses, Space folds a
    /// group and chooses any other row; other keys are not the tree's.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn keys_step_fold_and_go_up() {
        let idx = index();
        let all = |_: &Row| true;
        let shown = Shown {
            files: false,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let mut f = Folds::default();
        f.unfold_all();
        let rows = nav_rows(&idx, &shown, &f);
        assert_eq!(
            names(&rows),
            [
                "STK-1", "  SYS-1", "    SW-1", "    SW-2", "  SYS-2", "STK-2"
            ]
        );
        let k = |at: Option<usize>, key: &str| key_step(&rows, at, key, 3);
        assert_eq!(k(None, "j"), Some(Step::To(0)));
        assert_eq!(k(Some(1), "ArrowDown"), Some(Step::To(2)));
        assert_eq!(k(Some(5), "j"), Some(Step::To(5)));
        assert_eq!(k(Some(0), "k"), Some(Step::To(0)));
        assert_eq!(k(Some(3), "Home"), Some(Step::To(0)));
        assert_eq!(k(Some(0), "End"), Some(Step::To(5)));
        assert_eq!(k(Some(1), "PageDown"), Some(Step::To(4)));
        assert_eq!(k(Some(4), "PageUp"), Some(Step::To(1)));
        // → on an unfolded group goes in, ← folds it; on a leaf ← goes up.
        assert_eq!(k(Some(1), "ArrowRight"), Some(Step::To(2)));
        assert_eq!(k(Some(1), "ArrowLeft"), Some(Step::Toggle(1)));
        assert_eq!(k(Some(3), "ArrowLeft"), Some(Step::To(1)));
        assert_eq!(k(Some(3), "ArrowRight"), None);
        assert_eq!(k(Some(0), "ArrowLeft"), Some(Step::Toggle(0)));
        assert_eq!(k(Some(5), "ArrowLeft"), None);
        // SYS-2 has nothing below it.
        assert_eq!(k(Some(4), "ArrowRight"), None);
        assert_eq!(k(Some(2), "Enter"), Some(Step::Choose(2)));
        assert_eq!(k(Some(2), " "), Some(Step::Choose(2)));
        assert_eq!(k(Some(1), " "), Some(Step::Toggle(1)));
        assert_eq!(k(Some(1), "x"), None);
        // A folded group: → unfolds it.
        f.toggle("STK-1/SYS-1", false);
        let rows = nav_rows(&idx, &shown, &f);
        assert_eq!(
            key_step(&rows, Some(1), "ArrowRight", 3),
            Some(Step::Toggle(1))
        );
        assert_eq!(key_step(&[], None, "j", 3), None);
    }

    /// SW-1 in docs/a.md, SW-2 and SW-3 in docs/sub/b.md, SW-4 in top.md, SW-5 in
    /// docs/z.md.
    fn in_dirs() -> Index {
        let row = |id: &str, file: &str, line: usize| Row::test(id, id, file, line, &[]);
        Index::new(
            vec![
                row("SW-1", "docs/a.md", 1),
                row("SW-2", "docs/sub/b.md", 1),
                row("SW-3", "docs/sub/b.md", 2),
                row("SW-4", "top.md", 1),
                row("SW-5", "docs/z.md", 1),
            ],
            Default::default(),
            1,
        )
    }

    /// <tyr-item id="3058ddde-9673-4282-beb2-ed2a23719ef1" type="unittest">
    /// By files the documents sit in their directories, as the TUI shows them: a
    /// directory's subdirectories first, then its files, each by name, all folded at
    /// first; the focus revealed unfolds its directories and file, and ← from a file goes
    /// to its directory.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn files_by_directory() {
        let idx = in_dirs();
        let mut f = Folds::default();
        assert_eq!(rows(&idx, true, None, &f), ["docs/", "top.md"]);
        f.unfold_all();
        assert_eq!(
            rows(&idx, true, None, &f),
            [
                "docs/",
                "  docs/sub/",
                "    docs/sub/b.md",
                "      SW-2",
                "      SW-3",
                "  docs/a.md",
                "    SW-1",
                "  docs/z.md",
                "    SW-5",
                "top.md",
                "  SW-4"
            ]
        );
        let path = path_to(&idx, true, true, "SW-3");
        assert_eq!(
            path,
            [
                ("", "docs/"),
                ("docs/", "docs/sub/"),
                ("docs/sub/", "docs/sub/b.md"),
                ("docs/sub/b.md", "SW-3")
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        let mut g = Folds::default();
        g.reveal(&path);
        assert_eq!(
            rows(&idx, true, None, &g),
            [
                "docs/",
                "  docs/sub/",
                "    docs/sub/b.md",
                "      SW-2",
                "      SW-3",
                "  docs/a.md",
                "  docs/z.md",
                "top.md"
            ]
        );
        let all = |_: &Row| true;
        let shown = Shown {
            files: true,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let built = nav_rows(&idx, &shown, &g);
        assert_eq!(path_of_row(&built, 4), path);
        assert_eq!(
            key_step(&built, Some(2), "ArrowLeft", 5),
            Some(Step::Toggle(2))
        );
        assert_eq!(key_step(&built, Some(5), "ArrowLeft", 5), Some(Step::To(0)));
        assert_eq!(key_step(&built, Some(0), "Enter", 5), Some(Step::Toggle(0)));
        // A filter: only what matches, its directories unfolded.
        assert_eq!(
            rows(&idx, true, Some("SW-5"), &Folds::default()),
            ["docs/", "  docs/z.md", "    SW-5"]
        );
    }

    /// <tyr-item id="4d4e2abc-97d5-4dba-a746-3e3716f94cd3" type="unittest">
    /// "Fold all" by files keeps every directory and file listed, folded, and cuts only
    /// the focused item's file to its row and "N more".
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fold_all_keeps_directories() {
        let idx = in_dirs();
        let mut f = Folds::default();
        f.fold_all(&path_to(&idx, true, true, "SW-3"), false, true);
        assert_eq!(
            rows(&idx, true, None, &f),
            [
                "docs/",
                "  docs/sub/",
                "    docs/sub/b.md",
                "      SW-3",
                "      1 more",
                "  docs/a.md",
                "  docs/z.md",
                "top.md"
            ]
        );
    }

    /// <tyr-item id="cfae9714-1c7f-4cb1-85f0-22344f4ae4d3" type="unittest">
    /// With obsolete items hidden they are not in the tree, as in the TUI: SYS-1, whose
    /// only upstream item STK-1 is obsolete, is a root, SYS-3 stays under STK-2 alone, and
    /// the path to SW-1 starts at SYS-1; shown, STK-1 is the root above them again.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn obsolete_parents_hidden_leave_roots() {
        let row = |id: &str, line: usize, up: &[&str]| {
            let links: Vec<(&str, &str)> = up.iter().map(|t| ("refines", *t)).collect();
            Row::test(id, id, "a.md", line, &links)
        };
        let mut stk1 = row("STK-1", 1, &[]);
        stk1.obsolete = true;
        let idx = Index::new(
            vec![
                stk1,
                row("STK-2", 2, &[]),
                row("SYS-1", 3, &["STK-1"]),
                row("SYS-2", 4, &["STK-2"]),
                row("SYS-3", 5, &["STK-1", "STK-2"]),
                row("SW-1", 6, &["SYS-1"]),
            ],
            Default::default(),
            1,
        );
        let all = |_: &Row| true;
        let mut f = Folds::default();
        f.unfold_all();
        let built = |obsolete: bool| {
            let shown = Shown {
                files: false,
                filtering: false,
                matches: &all,
                obsolete,
            };
            names(&nav_rows(&idx, &shown, &f))
        };
        assert_eq!(
            built(false),
            ["STK-2", "  SYS-2", "  SYS-3", "SYS-1", "  SW-1"]
        );
        assert_eq!(
            path_to(&idx, false, false, "SW-1"),
            [("", "SYS-1"), ("SYS-1", "SW-1")].map(|(a, b)| (a.to_string(), b.to_string()))
        );
        assert_eq!(
            built(true),
            [
                "STK-1", "  SYS-1", "    SW-1", "  SYS-3", "STK-2", "  SYS-2", "  SYS-3"
            ]
        );
        assert_eq!(path_to(&idx, false, true, "SW-1").len(), 3);
    }

    /// <tyr-item id="28e95cd7-4807-42c8-a99a-e3966a7bde0b" type="unittest">
    /// "Unfold all" is a mode, not a list of every place: every group is unfolded, one the
    /// user folds stays folded, "Fold all" ends the mode, and under a filter "Fold all"
    /// folds every group until a filter is started anew.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unfold_all_is_a_mode() {
        let idx = two_places();
        let mut f = Folds::default();
        f.unfold_all();
        assert_eq!(f.mode, Mode::AllOpen);
        assert!(f.open.is_empty());
        assert_eq!(rows(&idx, false, None, &f).len(), 7);
        f.toggle("STK-1/SYS-1/SW-2", false);
        assert_eq!(
            rows(&idx, false, None, &f),
            [
                "STK-1",
                "  SYS-1",
                "    SW-2",
                "  SYS-2",
                "    SW-2",
                "      TEST-1"
            ]
        );
        f.fold_all(&[], false, false);
        assert_eq!(f.mode, Mode::Start);
        assert_eq!(rows(&idx, false, None, &f), ["STK-1"]);
        f.fold_all(&[], true, false);
        assert_eq!(rows(&idx, false, Some("TEST"), &f), ["STK-1"]);
        f.filter_started();
        assert_eq!(rows(&idx, false, Some("TEST"), &f).len(), 7);
    }

    /// <tyr-item id="dd16ff29-304a-4d15-a2fe-ea67bed0a9f7" type="unittest">
    /// The tree by files lists a document without items, with nothing to fold; a filter
    /// leaves it out.
    /// <tyr-link type="verifies" target="e72c5cf6-4170-4602-a52a-011b97346c04"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_lists_documents_without_items() {
        let mut idx = index();
        idx.docs = vec!["a.md".into(), "b.md".into(), "c.md".into()];
        let f = Folds::default();
        assert_eq!(rows(&idx, true, None, &f), ["a.md", "b.md", "c.md"]);
        let all = |_: &Row| true;
        let shown = Shown {
            files: true,
            filtering: false,
            matches: &all,
            obsolete: true,
        };
        let empty: Vec<bool> = (nav_rows(&idx, &shown, &f).iter())
            .filter_map(|r| match r.kind {
                NavKind::File { empty, .. } => Some(empty),
                _ => None,
            })
            .collect();
        assert_eq!(empty, [false, false, true]);
        assert_eq!(rows(&idx, true, Some("SW-1"), &f), ["b.md", "  SW-1"]);
    }
}
