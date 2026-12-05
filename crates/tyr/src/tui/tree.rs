//! The tree pane: every item of the project as a collapsible tree, by trace (items without
//! upstream links at the top, downstream items below them) or by file (directories, files,
//! items in file order). Free of terminal I/O, like the rest of the app state.
//!
//! With external projects, the top rows are the projects: this one first, then each
//! external in model order, each with its own tree below it. An external project that is
//! not available is a row that says why.
//!
//! A filter limits the tree to some items (the matches of a query): in trace mode the
//! matches and the items above them, so that each match keeps its context; in file mode the
//! matches and their files. Rows that are only context are marked, and everything leading to
//! a match starts unfolded.
//!
//! Obsolete items are left out unless `show_obsolete` is on; an item whose only upstream
//! items are obsolete then becomes a root.

use std::collections::{BTreeMap, HashSet};

use tyr_core::api::Workspace;
use tyr_core::graph::{ItemRef, Member};
use tyr_core::model::Direction;

use super::app::project_neighbours;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeMode {
    /// Items by trace: roots have no upstream links, children are downstream items.
    Trace,
    /// Items by place: directories, files, and the items in each file.
    Files,
}

impl TreeMode {
    pub fn label(self) -> &'static str {
        match self {
            TreeMode::Trace => "trace",
            TreeMode::Files => "files",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A project, shown when there are external ones.
    Project {
        /// 0 for this project, `k` for external `k - 1`.
        project: usize,
        /// Its id, or for this project without one its name.
        name: String,
        /// How many items it shows (with a filter: how many match).
        items: usize,
        /// Why it shows no items: not available, or the filter cannot run there.
        note: Option<String>,
    },
    Item {
        item: ItemRef,
        /// The link that leads here from the parent row (trace mode).
        link: Option<String>,
        /// The item is already on the path above: shown, but not expandable.
        cycle: bool,
    },
    Dir(String),
    File {
        path: String,
        items: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Row {
    /// Stable across rescans: built from project ids, item ids and paths, not indices.
    pub key: String,
    pub depth: usize,
    /// Tree guides drawn before the row (`│  `, `├─`, `└─`).
    pub guides: String,
    pub kind: RowKind,
    pub expandable: bool,
    pub expanded: bool,
    /// Shown only as context for a filter's matches below it.
    pub context: bool,
}

impl Row {
    pub fn item(&self) -> Option<ItemRef> {
        match self.kind {
            RowKind::Item { item, .. } => Some(item),
            _ => None,
        }
    }

    /// The project row's project, for a project row.
    pub fn project(&self) -> Option<usize> {
        match self.kind {
            RowKind::Project { project, .. } => Some(project),
            _ => None,
        }
    }
}

pub struct Tree {
    pub visible: bool,
    pub mode: TreeMode,
    pub expanded: HashSet<String>,
    pub rows: Vec<Row>,
    pub sel: usize,
    /// Roots of the trace tree of every project, computed on rebuild.
    roots: Vec<ItemRef>,
    filter: Option<Filter>,
    /// Rows the user folded while a filter is on (everything else then starts unfolded),
    /// and this project's row when folded.
    folded: HashSet<String>,
    /// Show obsolete items (dimmed); off by default.
    pub show_obsolete: bool,
    /// Items left out: the obsolete ones unless `show_obsolete`. Computed on rebuild.
    hidden: HashSet<ItemRef>,
    /// Row-key prefix of each project: empty without external projects.
    prefixes: Vec<String>,
}

/// The items a filter shows.
pub struct Filter {
    pub matches: HashSet<ItemRef>,
    /// Matches and every item upstream of one in its project: the trace tree's rows.
    keep: HashSet<ItemRef>,
    /// Projects the filter does not limit (an external one under a scope of paths here).
    pub whole: HashSet<usize>,
    /// Projects where the filter cannot run, and why.
    pub notes: BTreeMap<usize, String>,
}

impl Filter {
    pub fn new(
        matches: HashSet<ItemRef>,
        whole: HashSet<usize>,
        notes: BTreeMap<usize, String>,
    ) -> Filter {
        Filter {
            matches,
            keep: HashSet::new(),
            whole,
            notes,
        }
    }
}

/// A stable name for an item in keys: its id, or its place when it has none.
fn node_id(ws: &Workspace, r: ItemRef) -> String {
    let it = ws.item_ref(r);
    if it.id.is_empty() {
        format!("{}:{}", it.file, it.line)
    } else {
        it.id.clone()
    }
}

impl Tree {
    pub fn new() -> Tree {
        Tree {
            visible: true,
            mode: TreeMode::Trace,
            expanded: HashSet::new(),
            rows: Vec::new(),
            sel: 0,
            roots: Vec::new(),
            filter: None,
            folded: HashSet::new(),
            show_obsolete: false,
            hidden: HashSet::new(),
            prefixes: Vec::new(),
        }
    }

    /// Limit the tree to a filter's matches and their context, or show everything again
    /// (`None`).
    pub fn set_filter(&mut self, ws: &Workspace, filter: Option<Filter>) {
        self.filter = filter.map(|mut f| {
            let mut keep = f.matches.clone();
            let mut stack: Vec<ItemRef> = f.matches.iter().copied().collect();
            while let Some(r) = stack.pop() {
                for e in project_neighbours(ws, r, Direction::Up) {
                    if (self.show_obsolete || !ws.item_ref(e.item).obsolete) && keep.insert(e.item)
                    {
                        stack.push(e.item);
                    }
                }
            }
            f.keep = keep;
            f
        });
        self.folded.clear();
        self.sel = 0;
        self.rebuild(ws);
        // Start on the first match rather than on context.
        if let Some(p) = self
            .rows
            .iter()
            .position(|r| r.item().is_some() && !r.context)
        {
            self.sel = p;
        }
    }

    /// Whether item `r` matches the filter (every item does without one).
    pub fn is_match(&self, r: ItemRef) -> bool {
        self.filter
            .as_ref()
            .is_none_or(|f| f.whole.contains(&r.project) || f.matches.contains(&r))
    }

    pub fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    /// Whether the filter limits project `k` (not under a scope of paths alone, which leaves
    /// other projects whole).
    pub fn limits(&self, k: usize) -> bool {
        self.filter.as_ref().is_some_and(|f| !f.whole.contains(&k))
    }

    /// Number of items the filter matches.
    pub fn match_count(&self) -> Option<usize> {
        self.filter.as_ref().map(|f| f.matches.len())
    }

    fn shows(&self, r: ItemRef) -> bool {
        !self.hidden.contains(&r)
            && self
                .filter
                .as_ref()
                .is_none_or(|f| f.whole.contains(&r.project) || f.keep.contains(&r))
    }

    /// Show or hide obsolete items.
    pub fn set_show_obsolete(&mut self, ws: &Workspace, on: bool) {
        self.show_obsolete = on;
        self.rebuild(ws);
    }

    fn is_context(&self, r: ItemRef) -> bool {
        !self.is_match(r)
    }

    /// Whether the row `key` is unfolded: by the user, or by a filter unless the user folded
    /// it since. This project's row starts unfolded.
    fn is_expanded(&self, key: &str) -> bool {
        if self.filter.is_some()
            || self
                .prefixes
                .first()
                .is_some_and(|p| !p.is_empty() && key == p.trim_end_matches('/'))
        {
            !self.folded.contains(key)
        } else {
            self.expanded.contains(key)
        }
    }

    pub fn selected(&self) -> Option<&Row> {
        self.rows.get(self.sel)
    }

    /// Recompute the rows, keeping the selection on the same row when it still exists.
    pub fn rebuild(&mut self, ws: &Workspace) {
        let keep = self.selected().map(|r| r.key.clone());
        self.rows.clear();
        let snap = ws.snapshot();
        let w = snap.world();
        let several = w.members.len() > 1;
        self.prefixes = (0..w.members.len())
            .map(|k| {
                if several {
                    format!(
                        "p:{}/",
                        w.ids[k]
                            .map(str::to_string)
                            .unwrap_or_else(|| k.to_string())
                    )
                } else {
                    String::new()
                }
            })
            .collect();
        self.hidden = if self.show_obsolete {
            HashSet::new()
        } else {
            (0..w.members.len())
                .filter_map(|k| w.member(k).map(|m| (k, m)))
                .flat_map(|(k, m)| {
                    m.project
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| it.obsolete)
                        .map(move |(item, _)| ItemRef { project: k, item })
                })
                .collect()
        };
        self.roots = (0..w.members.len())
            .filter_map(|k| w.member(k).map(|m| trace_roots(m, k, &self.hidden)))
            .flatten()
            .collect();
        let n = w.members.len();
        for k in 0..n {
            let prefix = self.prefixes[k].clone();
            let mut depth = 0;
            let guides = String::new();
            if several {
                let key = prefix.trim_end_matches('/').to_string();
                let name = w.ids[k]
                    .map(str::to_string)
                    .or_else(|| (k == 0).then(|| project_name(ws)))
                    .unwrap_or_default();
                let note = match w.member(k) {
                    None => Some(format!(
                        "not available: {}",
                        w.problems[k].unwrap_or("not found")
                    )),
                    Some(_) => self.filter.as_ref().and_then(|f| f.notes.get(&k).cloned()),
                };
                let items = match (w.member(k), &self.filter) {
                    (None, _) => 0,
                    (Some(_), Some(f)) if !f.whole.contains(&k) => {
                        f.matches.iter().filter(|r| r.project == k).count()
                    }
                    (Some(m), _) => (0..m.project.items.len())
                        .filter(|&item| !self.hidden.contains(&ItemRef { project: k, item }))
                        .count(),
                };
                // Under a filter, a project with nothing to show and nothing to say is left
                // out, so that a filter that matches nothing says so.
                if self.filter.is_some() && note.is_none() && items == 0 {
                    continue;
                }
                let expandable = note.is_none() && self.has_rows(w.member(k), k);
                let expanded = expandable && self.is_expanded(&key);
                self.rows.push(Row {
                    key,
                    depth: 0,
                    guides: String::new(),
                    kind: RowKind::Project {
                        project: k,
                        name,
                        items,
                        note,
                    },
                    expandable,
                    expanded,
                    context: false,
                });
                if !expanded {
                    continue;
                }
                depth = 1;
            }
            let Some(m) = w.member(k) else { continue };
            match self.mode {
                TreeMode::Trace => {
                    let roots: Vec<ItemRef> = self
                        .roots
                        .iter()
                        .copied()
                        .filter(|r| r.project == k && self.shows(*r))
                        .collect();
                    let count = roots.len();
                    let mut path = Vec::new();
                    let start = format!("{prefix}t:");
                    for (j, r) in roots.into_iter().enumerate() {
                        self.push_trace(
                            ws,
                            r,
                            None,
                            &start,
                            depth,
                            &guides,
                            j + 1 == count,
                            &mut path,
                        );
                    }
                }
                TreeMode::Files => {
                    let mut files: BTreeMap<&str, Vec<ItemRef>> = BTreeMap::new();
                    for (item, it) in m.project.items.iter().enumerate() {
                        let r = ItemRef { project: k, item };
                        if !self.hidden.contains(&r) && self.is_match(r) {
                            files.entry(it.file.as_str()).or_default().push(r);
                        }
                    }
                    let list: Vec<(&str, Vec<ItemRef>)> = files.into_iter().collect();
                    self.push_dir(ws, &prefix, "", &list, depth, &guides);
                }
            }
        }
        self.sel = keep
            .and_then(|k| self.rows.iter().position(|r| r.key == k))
            .unwrap_or(self.sel)
            .min(self.rows.len().saturating_sub(1));
    }

    /// Whether a project has any row to show below it (it may match nothing).
    fn has_rows(&self, m: Option<Member>, k: usize) -> bool {
        m.is_some_and(|m| {
            (0..m.project.items.len()).any(|item| self.shows(ItemRef { project: k, item }))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn push_trace(
        &mut self,
        ws: &Workspace,
        r: ItemRef,
        link: Option<String>,
        prefix: &str,
        depth: usize,
        guides: &str,
        last: bool,
        path: &mut Vec<ItemRef>,
    ) {
        let key = format!("{prefix}/{}", node_id(ws, r));
        let mut children = project_neighbours(ws, r, Direction::Down);
        children.retain(|c| self.shows(c.item));
        let cycle = path.contains(&r);
        let expandable = !children.is_empty() && !cycle;
        let expanded = expandable && self.is_expanded(&key);
        let (own, below) = guide(depth, guides, last);
        self.rows.push(Row {
            key: key.clone(),
            depth,
            guides: own,
            kind: RowKind::Item {
                item: r,
                link,
                cycle,
            },
            expandable,
            expanded,
            context: self.is_context(r),
        });
        if expanded {
            path.push(r);
            let n = children.len();
            for (k, c) in children.into_iter().enumerate() {
                self.push_trace(
                    ws,
                    c.item,
                    Some(c.link),
                    &key,
                    depth + 1,
                    &below,
                    k + 1 == n,
                    path,
                );
            }
            path.pop();
        }
    }

    /// Rows for the directory `dir` (with trailing `/`, or empty for the root) of the
    /// project whose keys start with `prefix`, given the files below it with their items.
    fn push_dir(
        &mut self,
        ws: &Workspace,
        prefix: &str,
        dir: &str,
        files: &[(&str, Vec<ItemRef>)],
        depth: usize,
        guides: &str,
    ) {
        // Children: subdirectories first, then files, each sorted by name.
        let mut subdirs: Vec<String> = Vec::new();
        let mut here: Vec<&(&str, Vec<ItemRef>)> = Vec::new();
        for f in files {
            let rest = &f.0[dir.len()..];
            match rest.find('/') {
                Some(p) => {
                    let d = format!("{dir}{}", &rest[..=p]);
                    if subdirs.last() != Some(&d) {
                        subdirs.push(d);
                    }
                }
                None => here.push(f),
            }
        }
        let n = subdirs.len() + here.len();
        let mut k = 0;
        for d in subdirs {
            k += 1;
            let key = format!("{prefix}d:{d}");
            let expanded = self.is_expanded(&key);
            let (own, below) = guide(depth, guides, k == n);
            self.rows.push(Row {
                key,
                depth,
                guides: own,
                kind: RowKind::Dir(d.clone()),
                expandable: true,
                expanded,
                context: false,
            });
            if expanded {
                let inner: Vec<(&str, Vec<ItemRef>)> = files
                    .iter()
                    .filter(|f| f.0.starts_with(&d))
                    .cloned()
                    .collect();
                self.push_dir(ws, prefix, &d, &inner, depth + 1, &below);
            }
        }
        for (path, items) in here {
            k += 1;
            let key = format!("{prefix}f:{path}");
            let expanded = self.is_expanded(&key);
            let (own, below) = guide(depth, guides, k == n);
            self.rows.push(Row {
                key: key.clone(),
                depth,
                guides: own,
                kind: RowKind::File {
                    path: path.to_string(),
                    items: items.len(),
                },
                expandable: !items.is_empty(),
                expanded,
                context: false,
            });
            if expanded {
                let m = items.len();
                for (j, &r) in items.iter().enumerate() {
                    let (own, _) = guide(depth + 1, &below, j + 1 == m);
                    self.rows.push(Row {
                        key: format!("{prefix}i:{path}#{}", node_id(ws, r)),
                        depth: depth + 1,
                        guides: own,
                        kind: RowKind::Item {
                            item: r,
                            link: None,
                            cycle: false,
                        },
                        expandable: false,
                        expanded: false,
                        context: false,
                    });
                }
            }
        }
    }

    pub fn up(&mut self, n: usize) {
        self.sel = self.sel.saturating_sub(n);
    }

    pub fn down(&mut self, n: usize) {
        self.sel = (self.sel + n).min(self.rows.len().saturating_sub(1));
    }

    pub fn first(&mut self) {
        self.sel = 0;
    }

    pub fn last(&mut self) {
        self.sel = self.rows.len().saturating_sub(1);
    }

    fn set_expanded(&mut self, ws: &Workspace, on: bool) {
        if let Some(r) = self.selected() {
            let key = r.key.clone();
            self.unfold(&key, on);
            self.rebuild(ws);
        }
    }

    fn unfold(&mut self, key: &str, on: bool) {
        if on {
            self.folded.remove(key);
            self.expanded.insert(key.to_string());
        } else {
            self.folded.insert(key.to_string());
            self.expanded.remove(key);
        }
    }

    /// `→`: unfold the selected row, or step to its first child when it is unfolded.
    pub fn right(&mut self, ws: &Workspace) {
        let Some(r) = self.selected() else { return };
        if !r.expandable {
            return;
        }
        if r.expanded {
            self.down(1);
        } else {
            self.set_expanded(ws, true);
        }
    }

    /// `←`: fold the selected row, or step to its parent when it is folded.
    pub fn left(&mut self, ws: &Workspace) {
        let Some(r) = self.selected() else { return };
        if r.expanded {
            self.set_expanded(ws, false);
            return;
        }
        let depth = r.depth;
        if depth == 0 {
            return;
        }
        if let Some(p) = self.rows[..self.sel].iter().rposition(|x| x.depth < depth) {
            self.sel = p;
        }
    }

    /// `Enter` / `Space`: fold or unfold.
    pub fn toggle(&mut self, ws: &Workspace) {
        if let Some(r) = self.selected()
            && r.expandable
        {
            let on = !r.expanded;
            self.set_expanded(ws, on);
        }
    }

    pub fn switch_mode(&mut self, ws: &Workspace, focus: Option<ItemRef>) {
        self.mode = match self.mode {
            TreeMode::Trace => TreeMode::Files,
            TreeMode::Files => TreeMode::Trace,
        };
        self.sel = 0;
        self.rebuild(ws);
        if let Some(f) = focus {
            self.reveal(ws, f);
        }
    }

    /// Select the row of project `k`, when the tree shows projects.
    pub fn select_project(&mut self, k: usize) -> bool {
        match self.rows.iter().position(|r| r.project() == Some(k)) {
            Some(p) => {
                self.sel = p;
                true
            }
            None => false,
        }
    }

    /// Unfold the rows leading to item `r` and select it, unfolding its project first. Does
    /// nothing when the selected row already shows `r` (an item can appear under several
    /// parents).
    pub fn reveal(&mut self, ws: &Workspace, r: ItemRef) {
        if self.selected().and_then(Row::item) == Some(r) || !self.shows(r) {
            return;
        }
        let prefix = self.prefixes.get(r.project).cloned().unwrap_or_default();
        if !prefix.is_empty() {
            self.unfold(prefix.trim_end_matches('/'), true);
        }
        let target = match self.mode {
            TreeMode::Trace => {
                // Walk up to a root along the first upstream link at each step.
                let mut chain = vec![r];
                let mut cur = r;
                while !self.roots.contains(&cur) {
                    let next = project_neighbours(ws, cur, Direction::Up)
                        .into_iter()
                        .map(|e| e.item)
                        .find(|u| !chain.contains(u) && self.shows(*u));
                    match next {
                        Some(u) => {
                            chain.push(u);
                            cur = u;
                        }
                        None => break,
                    }
                }
                if !self.roots.contains(&cur) {
                    // Not reachable from a root along first links: select it if it is shown.
                    self.rebuild(ws);
                    if let Some(p) = self.rows.iter().position(|x| x.item() == Some(r)) {
                        self.sel = p;
                    }
                    return;
                }
                chain.reverse();
                let mut key = format!("{prefix}t:");
                for (k, &c) in chain.iter().enumerate() {
                    key = format!("{key}/{}", node_id(ws, c));
                    if k + 1 < chain.len() {
                        self.unfold(&key, true);
                    }
                }
                key
            }
            TreeMode::Files => {
                let file = ws.item_ref(r).file.clone();
                let mut acc = String::new();
                for part in file.split('/').collect::<Vec<_>>().split_last().unwrap().1 {
                    acc.push_str(part);
                    acc.push('/');
                    self.unfold(&format!("{prefix}d:{acc}"), true);
                }
                self.unfold(&format!("{prefix}f:{file}"), true);
                format!("{prefix}i:{file}#{}", node_id(ws, r))
            }
        };
        self.rebuild(ws);
        if let Some(p) = self.rows.iter().position(|x| x.key == target) {
            self.sel = p;
        }
    }
}

/// This project's name for its row: its model's name, else its directory's.
fn project_name(ws: &Workspace) -> String {
    let m = &ws.project().model;
    m.name.clone().unwrap_or_else(|| {
        m.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

/// Guides for a row at `depth` under ancestors drawn as `guides`: (this row's prefix, the
/// prefix its children continue with).
fn guide(depth: usize, guides: &str, last: bool) -> (String, String) {
    if depth == 0 {
        return (String::new(), String::new());
    }
    let own = format!("{guides}{}", if last { "└─" } else { "├─" });
    let below = format!("{guides}{}", if last { "  " } else { "│ " });
    (own, below)
}

/// Items of project `k` with no upstream link in it, in model type order then file order,
/// followed by items that cannot be reached from those (upstream cycles), so every item is
/// in the tree.
fn trace_roots(m: Member, k: usize, hidden: &HashSet<ItemRef>) -> Vec<ItemRef> {
    let p = m.project;
    let order = |i: usize| {
        let it = &p.items[i];
        let t = p
            .model
            .items
            .iter()
            .position(|d| d.name == it.item_type)
            .unwrap_or(usize::MAX);
        (t, it.file.clone(), it.line)
    };
    let shown = |i: usize| {
        !hidden.contains(&ItemRef {
            project: k,
            item: i,
        })
    };
    let mut roots: Vec<usize> = (0..p.items.len())
        .filter(|&i| {
            shown(i)
                && !m
                    .graph
                    .neighbours(p, i, Direction::Up)
                    .iter()
                    .any(|e| shown(e.other))
        })
        .collect();
    roots.sort_by_key(|&i| order(i));
    // Everything reachable downstream from the roots.
    let mut seen: HashSet<usize> = roots.iter().copied().collect();
    let mut stack = roots.clone();
    while let Some(i) = stack.pop() {
        for e in m.graph.neighbours(p, i, Direction::Down) {
            if shown(e.other) && seen.insert(e.other) {
                stack.push(e.other);
            }
        }
    }
    let mut rest: Vec<usize> = (0..p.items.len())
        .filter(|&i| shown(i) && !seen.contains(&i))
        .collect();
    rest.sort_by_key(|&i| order(i));
    // One root per unreachable cycle is enough: add them one at a time.
    for i in rest {
        if seen.contains(&i) {
            continue;
        }
        roots.push(i);
        seen.insert(i);
        let mut stack = vec![i];
        while let Some(j) = stack.pop() {
            for e in m.graph.neighbours(p, j, Direction::Down) {
                if shown(e.other) && seen.insert(e.other) {
                    stack.push(e.other);
                }
            }
        }
    }
    roots
        .into_iter()
        .map(|item| ItemRef { project: k, item })
        .collect()
}
