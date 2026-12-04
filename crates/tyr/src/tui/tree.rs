//! The tree pane: every item of the project as a collapsible tree, by trace (items without
//! upstream links at the top, downstream items below them) or by file (directories, files,
//! items in file order). Free of terminal I/O, like the rest of the app state.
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
use tyr_core::model::Direction;

use super::app::local_neighbours;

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
    Item {
        item: usize,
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
    /// Stable across rescans: built from item ids and paths, not indices.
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
    pub fn item(&self) -> Option<usize> {
        match self.kind {
            RowKind::Item { item, .. } => Some(item),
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
    /// Roots of the trace tree, computed on rebuild.
    roots: Vec<usize>,
    filter: Option<Filter>,
    /// Rows the user folded while a filter is on (everything else then starts unfolded).
    folded: HashSet<String>,
    /// Show obsolete items (dimmed); off by default.
    pub show_obsolete: bool,
    /// Items left out: the obsolete ones unless `show_obsolete`. Computed on rebuild.
    hidden: HashSet<usize>,
}

/// The items a filter shows.
struct Filter {
    matches: HashSet<usize>,
    /// Matches and every item upstream of one: the trace tree's rows.
    keep: HashSet<usize>,
}

/// A stable name for an item in keys: its id, or its place when it has none.
fn node_id(ws: &Workspace, i: usize) -> String {
    let it = ws.item(i);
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
        }
    }

    /// Limit the tree to `matches` and their context, or show everything again (`None`).
    pub fn set_filter(&mut self, ws: &Workspace, matches: Option<HashSet<usize>>) {
        self.filter = matches.map(|matches| {
            let mut keep = matches.clone();
            let mut stack: Vec<usize> = matches.iter().copied().collect();
            while let Some(i) = stack.pop() {
                for e in ws.graph().neighbours(ws.project(), i, Direction::Up) {
                    if (self.show_obsolete || !ws.item(e.other).obsolete) && keep.insert(e.other) {
                        stack.push(e.other);
                    }
                }
            }
            Filter { matches, keep }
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

    /// Whether item `i` matches the filter (every item does without one).
    pub fn is_match(&self, i: usize) -> bool {
        self.filter.as_ref().is_none_or(|f| f.matches.contains(&i))
    }

    pub fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    /// Number of items the filter matches.
    pub fn match_count(&self) -> Option<usize> {
        self.filter.as_ref().map(|f| f.matches.len())
    }

    fn shows(&self, i: usize) -> bool {
        !self.hidden.contains(&i) && self.filter.as_ref().is_none_or(|f| f.keep.contains(&i))
    }

    /// Show or hide obsolete items.
    pub fn set_show_obsolete(&mut self, ws: &Workspace, on: bool) {
        self.show_obsolete = on;
        self.rebuild(ws);
    }

    fn is_context(&self, i: usize) -> bool {
        self.filter
            .as_ref()
            .is_some_and(|f| !f.matches.contains(&i))
    }

    /// Whether the row `key` is unfolded: by the user, or by a filter unless the user folded
    /// it since.
    fn is_expanded(&self, key: &str) -> bool {
        if self.filter.is_some() {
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
        self.hidden = if self.show_obsolete {
            HashSet::new()
        } else {
            (0..ws.project().items.len())
                .filter(|&i| ws.item(i).obsolete)
                .collect()
        };
        match self.mode {
            TreeMode::Trace => {
                self.roots = trace_roots(ws, &self.hidden);
                let roots: Vec<usize> = self
                    .roots
                    .iter()
                    .copied()
                    .filter(|&r| self.shows(r))
                    .collect();
                let n = roots.len();
                let mut path = Vec::new();
                for (k, r) in roots.into_iter().enumerate() {
                    self.push_trace(ws, r, None, "t:", 0, "", k + 1 == n, &mut path);
                }
            }
            TreeMode::Files => {
                let mut files: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
                for (i, it) in ws.project().items.iter().enumerate() {
                    if !self.hidden.contains(&i)
                        && self.filter.as_ref().is_none_or(|f| f.matches.contains(&i))
                    {
                        files.entry(it.file.as_str()).or_default().push(i);
                    }
                }
                let list: Vec<(&str, Vec<usize>)> = files.into_iter().collect();
                self.push_dir(ws, "", &list, 0, "");
            }
        }
        self.sel = keep
            .and_then(|k| self.rows.iter().position(|r| r.key == k))
            .unwrap_or(self.sel)
            .min(self.rows.len().saturating_sub(1));
    }

    #[allow(clippy::too_many_arguments)]
    fn push_trace(
        &mut self,
        ws: &Workspace,
        i: usize,
        link: Option<String>,
        prefix: &str,
        depth: usize,
        guides: &str,
        last: bool,
        path: &mut Vec<usize>,
    ) {
        let key = format!("{prefix}/{}", node_id(ws, i));
        let mut children = local_neighbours(ws, i, Direction::Down);
        children.retain(|c| self.shows(c.item));
        let cycle = path.contains(&i);
        let expandable = !children.is_empty() && !cycle;
        let expanded = expandable && self.is_expanded(&key);
        let (own, below) = guide(depth, guides, last);
        self.rows.push(Row {
            key: key.clone(),
            depth,
            guides: own,
            kind: RowKind::Item {
                item: i,
                link,
                cycle,
            },
            expandable,
            expanded,
            context: self.is_context(i),
        });
        if expanded {
            path.push(i);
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

    /// Rows for the directory `dir` (with trailing `/`, or empty for the root), given the
    /// files below it with their items.
    fn push_dir(
        &mut self,
        ws: &Workspace,
        dir: &str,
        files: &[(&str, Vec<usize>)],
        depth: usize,
        guides: &str,
    ) {
        // Children: subdirectories first, then files, each sorted by name.
        let mut subdirs: Vec<String> = Vec::new();
        let mut here: Vec<&(&str, Vec<usize>)> = Vec::new();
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
            let key = format!("d:{d}");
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
                let inner: Vec<(&str, Vec<usize>)> = files
                    .iter()
                    .filter(|f| f.0.starts_with(&d))
                    .cloned()
                    .collect();
                self.push_dir(ws, &d, &inner, depth + 1, &below);
            }
        }
        for (path, items) in here {
            k += 1;
            let key = format!("f:{path}");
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
                for (j, &i) in items.iter().enumerate() {
                    let (own, _) = guide(depth + 1, &below, j + 1 == m);
                    self.rows.push(Row {
                        key: format!("i:{path}#{}", node_id(ws, i)),
                        depth: depth + 1,
                        guides: own,
                        kind: RowKind::Item {
                            item: i,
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
            if on {
                self.folded.remove(&key);
                self.expanded.insert(key);
            } else {
                self.folded.insert(key.clone());
                self.expanded.remove(&key);
            }
            self.rebuild(ws);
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

    pub fn switch_mode(&mut self, ws: &Workspace, focus: Option<usize>) {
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

    /// Unfold the rows leading to item `i` and select it. Does nothing when the selected row
    /// already shows `i` (an item can appear under several parents).
    pub fn reveal(&mut self, ws: &Workspace, i: usize) {
        if self.selected().and_then(Row::item) == Some(i) || !self.shows(i) {
            return;
        }
        let target = match self.mode {
            TreeMode::Trace => {
                // Walk up to a root along the first upstream link at each step.
                let mut chain = vec![i];
                let mut cur = i;
                while !self.roots.contains(&cur) {
                    let next = local_neighbours(ws, cur, Direction::Up)
                        .into_iter()
                        .map(|e| e.item)
                        .find(|&u| !chain.contains(&u) && self.shows(u));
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
                    if let Some(p) = self.rows.iter().position(|r| r.item() == Some(i)) {
                        self.sel = p;
                    }
                    return;
                }
                chain.reverse();
                let mut key = "t:".to_string();
                for (k, &c) in chain.iter().enumerate() {
                    key = format!("{key}/{}", node_id(ws, c));
                    if k + 1 < chain.len() {
                        self.folded.remove(&key);
                        self.expanded.insert(key.clone());
                    }
                }
                key
            }
            TreeMode::Files => {
                let file = ws.item(i).file.clone();
                let mut acc = String::new();
                for part in file.split('/').collect::<Vec<_>>().split_last().unwrap().1 {
                    acc.push_str(part);
                    acc.push('/');
                    self.folded.remove(&format!("d:{acc}"));
                    self.expanded.insert(format!("d:{acc}"));
                }
                self.folded.remove(&format!("f:{file}"));
                self.expanded.insert(format!("f:{file}"));
                format!("i:{file}#{}", node_id(ws, i))
            }
        };
        self.rebuild(ws);
        if let Some(p) = self.rows.iter().position(|r| r.key == target) {
            self.sel = p;
        }
    }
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

/// Items with no upstream link, in model type order then file order, followed by items
/// that cannot be reached from those (upstream cycles), so every item is in the tree.
fn trace_roots(ws: &Workspace, hidden: &HashSet<usize>) -> Vec<usize> {
    let p = ws.project();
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
    let shown = |i: usize| !hidden.contains(&i);
    let mut roots: Vec<usize> = (0..p.items.len())
        .filter(|&i| {
            shown(i)
                && !ws
                    .graph()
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
        for e in ws.graph().neighbours(p, i, Direction::Down) {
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
            for e in ws.graph().neighbours(p, j, Direction::Down) {
                if shown(e.other) && seen.insert(e.other) {
                    stack.push(e.other);
                }
            }
        }
    }
    roots
}
