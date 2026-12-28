//! The tree pane: every item of the project as a collapsible tree, by trace (items without
//! upstream links at the top, downstream items below them) or by file (directories, files,
//! items in file order). Free of terminal I/O, like the rest of the app state.
//!
//! The top row is this project (`tui/project.rs`), with the items beside it at the same depth;
//! a filter leaves it out. With external projects, the top rows are the projects: this one
//! first, then each external in model order, each with its own tree below it. An external
//! project that is not available is a row that says why.
//!
//! A filter limits the tree to some items (the matches of a query): in trace mode the
//! matches and the items above them, so that each match keeps its context; in file mode the
//! matches and their files. Rows that are only context are marked, and everything leading to
//! a match starts unfolded.
//!
//! Obsolete items are left out unless `show_obsolete` is on; an item whose only upstream
//! items are obsolete then becomes a root.
//!
//! "Unfold all" unfolds every row; "Fold all" folds every row but those leading to the
//! focused item, and there shows only the row on the way, the others of each group behind a
//! row "N more" (`RowKind::More`) that shows them again.
//!
//! The layout "current" shows instead the trace of one item, as the web UI's section
//! Current does, from the same `trace` and the same rows (`tyr_core::api::current`): its
//! upstream items with the roots at the top, the item, its downstream items. It follows
//! the focus when it moves from elsewhere (a search, a link); a row selected in it leaves
//! it as it is, and `.` traces from the focused item.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Weak};

use tyr_core::api::Workspace;
use tyr_core::api::current as cur;
use tyr_core::graph::{ItemRef, Member};
use tyr_core::model::Direction;

use super::app::project_neighbours;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeMode {
    /// Items by trace: roots have no upstream links, children are downstream items.
    Trace,
    /// Items by place: directories, files, and the items in each file.
    Files,
    /// The trace of one item: upstream, the item, downstream.
    Current,
}

impl TreeMode {
    pub fn label(self) -> &'static str {
        match self {
            TreeMode::Trace => "trace",
            TreeMode::Files => "files",
            TreeMode::Current => "current",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A project: this one, and the external ones.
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
    /// A document (a file holding items, or with a `<tyr-doc>`).
    File {
        project: usize,
        path: String,
        items: usize,
    },
    /// After "Fold all": the rows of group `group` left out, `n` of them; in the layout
    /// current, a wide group's rows past its first.
    More {
        group: String,
        n: usize,
    },
    /// A line of the layout current that is no item: a broken link's target, or that the
    /// item has no links.
    Note(String),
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

    /// The document of a file row: its project and path.
    pub fn document(&self) -> Option<(usize, &str)> {
        match &self.kind {
            RowKind::File { project, path, .. } => Some((*project, path)),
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
    /// Rows the user unfolded.
    pub expanded: HashSet<String>,
    /// Rows unfolded only to show the focused item: replaced at every focus revealed, so
    /// that what only an earlier focus unfolded folds again.
    revealed: HashSet<String>,
    pub rows: Vec<Row>,
    pub sel: usize,
    /// The first row in view, kept between frames: the selection moves inside the view
    /// and scrolls it only at its edges.
    pub offset: std::cell::Cell<usize>,
    /// The selection was revealed (`/`, a link, the focus moved elsewhere): out of view, it
    /// is shown a third down, with rows below it, not on the last line.
    pub third: std::cell::Cell<bool>,
    /// Roots of the trace tree of every project, computed on rebuild.
    roots: Vec<ItemRef>,
    filter: Option<Filter>,
    /// Rows the user folded while a filter is on (everything else then starts unfolded),
    /// and this project's row when folded.
    folded: HashSet<String>,
    /// Groups (a parent row's key, or a top level) showing only the row kept by "Fold all".
    trimmed: HashMap<String, String>,
    /// What a row not unfolded or folded by the user is (see [`Fold`]).
    fold: Fold,
    /// Show obsolete items (dimmed); off by default.
    pub show_obsolete: bool,
    /// Items left out: the obsolete ones unless `show_obsolete`. Computed on rebuild.
    hidden: HashSet<ItemRef>,
    /// Row-key prefix of each project: empty without external projects.
    prefixes: Vec<String>,
    /// The layout current's item: its project and id (kept across rescans by id).
    pub current: Option<(usize, String)>,
    /// What the user folded and unfolded in the layout current.
    cur_folds: cur::Folds,
    /// The layout current's read, of a snapshot and an item, and the groups read since.
    cur_read: Option<CurRead>,
}

/// The layout current's read: of which snapshot and item, the trace, the groups read below.
type CurRead = (
    Weak<tyr_core::api::Snapshot>,
    (usize, String),
    cur::Read,
    HashMap<String, Vec<cur::Node>>,
);

/// How a row nobody unfolded or folded is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fold {
    /// Folded; with a filter unfolded (to show the matches).
    Usual,
    /// Unfolded ("Unfold all").
    Open,
    /// Folded, also with a filter ("Fold all").
    Closed,
}

/// The top level of the tree, as a group: the projects, or one project's roots.
const TOP: &str = "";

/// The items a filter shows.
pub struct Filter {
    pub matches: HashSet<ItemRef>,
    /// Matches and every item upstream of one in its project: the trace tree's rows.
    keep: HashSet<ItemRef>,
    /// Projects the filter does not limit (an external one under a scope of paths here).
    pub whole: HashSet<usize>,
    /// Projects where the filter cannot run, and why.
    pub notes: BTreeMap<usize, String>,
    /// It is only the paths tyr was given: the project's row stays.
    pub paths_only: bool,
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
            paths_only: false,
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
            revealed: HashSet::new(),
            rows: Vec::new(),
            sel: 0,
            offset: std::cell::Cell::new(0),
            third: std::cell::Cell::new(false),
            roots: Vec::new(),
            filter: None,
            folded: HashSet::new(),
            trimmed: HashMap::new(),
            fold: Fold::Usual,
            show_obsolete: false,
            hidden: HashSet::new(),
            prefixes: Vec::new(),
            current: None,
            cur_folds: cur::Folds::default(),
            cur_read: None,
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
        // A filter unfolds its matches, also where the user or "Fold all" folded.
        self.folded.clear();
        self.trimmed.clear();
        if self.fold == Fold::Closed {
            self.fold = Fold::Usual;
        }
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

    /// Whether the row `key` is unfolded: by the user, for the focused item, or by a filter
    /// unless the user folded it since, or by "Unfold all". This project's row starts
    /// unfolded.
    fn is_expanded(&self, key: &str) -> bool {
        if self.revealed.contains(key) {
            return true;
        }
        let open = match self.fold {
            Fold::Open => true,
            Fold::Closed => false,
            Fold::Usual => {
                self.filter.is_some()
                    || self
                        .prefixes
                        .first()
                        .is_some_and(|p| !p.is_empty() && key == p.trim_end_matches('/'))
            }
        };
        if open {
            !self.folded.contains(key)
        } else {
            self.expanded.contains(key)
        }
    }

    /// The rows of group `group` shown, by key, with how many are left out: all of them,
    /// unless "Fold all" kept one of them.
    fn trim<T>(&self, group: &str, rows: Vec<T>, key: impl Fn(&T) -> String) -> (Vec<T>, usize) {
        // A row kept that is gone shows the group whole.
        let Some(k) = (self.trimmed.get(group)).filter(|k| rows.iter().any(|r| key(r) == **k))
        else {
            return (rows, 0);
        };
        let n = rows.len();
        let kept: Vec<T> = rows.into_iter().filter(|r| key(r) == *k).collect();
        let hidden = n - kept.len();
        (kept, hidden)
    }

    /// The row "N more" ending a trimmed group.
    fn push_more(&mut self, group: &str, n: usize, depth: usize, guides: &str) {
        if n == 0 {
            return;
        }
        let (own, _) = guide(depth, guides, true);
        self.rows.push(Row {
            key: format!("more:{group}"),
            depth,
            guides: own,
            kind: RowKind::More {
                group: group.to_string(),
                n,
            },
            expandable: false,
            expanded: false,
            context: false,
        });
    }

    /// Select the row with this key, if it is there.
    pub fn select_row(&mut self, key: &str) {
        if let Some(i) = self.rows.iter().position(|r| r.key == key) {
            self.sel = i;
        }
    }

    pub fn selected(&self) -> Option<&Row> {
        self.rows.get(self.sel)
    }

    /// Recompute the rows, keeping the selection on the same row when it still exists.
    pub fn rebuild(&mut self, ws: &Workspace) {
        let keep = self.selected().map(|r| r.key.clone());
        self.rows.clear();
        if self.mode == TreeMode::Current {
            self.push_current(ws);
            self.sel = keep
                .and_then(|k| self.rows.iter().position(|r| r.key == k))
                .or_else(|| self.rows.iter().position(|r| r.key == CUR_ROOT))
                .unwrap_or(0)
                .min(self.rows.len().saturating_sub(1));
            return;
        }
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
        if !several {
            self.push_own(ws);
        }
        let n = w.members.len();
        // Projects left out by "Fold all".
        let mut more = 0;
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
                // Left out by "Fold all", while the project kept is there.
                if self.trimmed.get(TOP).is_some_and(|t| *t != key)
                    && self
                        .prefixes
                        .iter()
                        .any(|p| self.trimmed[TOP] == p.trim_end_matches('/'))
                {
                    more += 1;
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
                    let mut path = Vec::new();
                    let start = format!("{prefix}t:");
                    let (roots, hidden) =
                        self.trim(&start, roots, |r| format!("{start}/{}", node_id(ws, *r)));
                    let count = roots.len();
                    for (j, r) in roots.into_iter().enumerate() {
                        self.push_trace(
                            ws,
                            r,
                            None,
                            &start,
                            depth,
                            &guides,
                            j + 1 == count && hidden == 0,
                            &mut path,
                        );
                    }
                    self.push_more(&start, hidden, depth, &guides);
                }
                TreeMode::Files => {
                    let mut files: BTreeMap<&str, Vec<ItemRef>> = BTreeMap::new();
                    // Every document, also one without items, unless a filter limits
                    // the project: then only the files of its matches.
                    if !self.limits(k) {
                        for d in &m.project.docs {
                            files.insert(d.key.as_str(), Vec::new());
                        }
                    }
                    for (item, it) in m.project.items.iter().enumerate() {
                        let r = ItemRef { project: k, item };
                        if !self.hidden.contains(&r) && self.is_match(r) {
                            files.entry(it.file.as_str()).or_default().push(r);
                        }
                    }
                    let list: Vec<(&str, Vec<ItemRef>)> = files.into_iter().collect();
                    self.push_dir(ws, k, &prefix, "", &list, depth, &guides);
                }
                // Built by `push_current` alone.
                TreeMode::Current => {}
            }
        }
        self.push_more(TOP, more, 0, "");
        self.sel = keep
            .and_then(|k| self.rows.iter().position(|r| r.key == k))
            .unwrap_or(self.sel)
            .min(self.rows.len().saturating_sub(1));
    }

    /// This project's row where it is the only one, above its items: not under a filter, nor
    /// without an item to show, where the tree says that there is none.
    fn push_own(&mut self, ws: &Workspace) {
        if self.filter.as_ref().is_some_and(|f| !f.paths_only) {
            return;
        }
        let items = (0..ws.project().items.len())
            .map(ItemRef::local)
            .filter(|&r| !self.hidden.contains(&r) && self.is_match(r))
            .count();
        if items == 0 {
            return;
        }
        self.rows.push(Row {
            key: OWN_ROW.to_string(),
            depth: 0,
            guides: String::new(),
            kind: RowKind::Project {
                project: 0,
                name: project_name(ws),
                items,
                note: None,
            },
            expandable: false,
            expanded: false,
            context: false,
        });
    }

    /// The layout current's rows: the core's rows of the item's trace, the groups unfolded
    /// below the levels read read as they are unfolded.
    fn push_current(&mut self, ws: &Workspace) {
        let Some(root) = self.current.as_ref().and_then(|(k, id)| find(ws, *k, id)) else {
            return;
        };
        let snap = ws.snapshot();
        let w = snap.world();
        let this = w.ids[0].unwrap_or("").to_string();
        let args = |up: bool, depth: Option<usize>| tyr_core::api::list::TraceArgs {
            item: String::new(),
            up,
            down: !up,
            depth,
            link: Vec::new(),
            obsolete: false,
        };
        let trace = |r: ItemRef, up: bool, depth: Option<usize>| {
            tyr_core::api::list::trace_ref(ws, r, &args(up, depth))
        };
        // Read once per item and snapshot: a fold, `z R` or a redraw reads nothing.
        let key = (root.project, ws.item_ref(root).id.clone());
        let (read, mut grafts) = match self.cur_read.take() {
            Some(c) if c.0.ptr_eq(&Arc::downgrade(snap)) && c.1 == key => (c.2, c.3),
            _ => (
                cur::Read::new(
                    this.clone(),
                    trace(root, true, None),
                    trace(root, false, Some(cur::DOWN_DEPTH)),
                ),
                HashMap::new(),
            ),
        };
        // A ref of the trace's names: this project's by id, another's by its id too.
        let resolve = |project: &str, id: &str| {
            let k = if project == this {
                Some(0)
            } else {
                (1..w.ids.len()).find(|&k| w.ids[k] == Some(project))
            };
            k.and_then(|k| find(ws, k, id))
        };
        let may_have = |it: &tyr_core::api::ItemSummary, project: &str| {
            resolve(project, &it.id)
                .is_some_and(|r| !super::app::neighbours(ws, r, Direction::Down).is_empty())
        };
        let known: Vec<String> = w.ids.iter().flatten().map(|s| s.to_string()).collect();
        let built = loop {
            let b = cur::Build {
                read: &read,
                folds: &self.cur_folds,
                grafts: &grafts,
                shown: &this,
                projects: &known,
                may_have: &may_have,
            }
            .rows();
            if b.wanted.is_empty() {
                break b;
            }
            for (place, item) in b.wanted {
                let (project, id) = item
                    .rsplit_once(':')
                    .unwrap_or((this.as_str(), item.as_str()));
                let kids = resolve(project, id)
                    .map(|r| {
                        trace(r, false, Some(cur::DOWN_DEPTH))
                            .downstream
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();
                grafts.insert(place, cur::nodes(kids, cur::DOWN_DEPTH));
            }
        };
        self.cur_read = Some((Arc::downgrade(snap), key, read, grafts));
        for r in built.rows {
            let key = if r.part == cur::Part::Root {
                CUR_ROOT.to_string()
            } else {
                format!("c:{}", r.place)
            };
            let (kind, open) = match r.kind {
                cur::Kind::Item(e) => match e.at.as_ref().and_then(|(p, id)| resolve(p, id)) {
                    Some(item) => (
                        RowKind::Item {
                            item,
                            link: e.link.clone(),
                            cycle: e.cycle,
                        },
                        e.open,
                    ),
                    None => (RowKind::Note(format!("{} {}", e.name, e.title)), None),
                },
                cur::Kind::More { group, n } => (RowKind::More { group, n }, None),
                cur::Kind::NoLinks => (RowKind::Note("no links to or from it".into()), None),
                cur::Kind::Reading => continue,
            };
            self.rows.push(Row {
                key,
                depth: r.depth,
                guides: String::new(),
                kind,
                expandable: open.is_some(),
                expanded: open == Some(true),
                context: false,
            });
        }
        // Guides as the tree's: each row's to the last row at its depth under its parent.
        let n = self.rows.len();
        let last: Vec<bool> = (0..n)
            .map(|i| {
                let d = self.rows[i].depth;
                !(self.rows[i + 1..].iter().map(|r| r.depth))
                    .take_while(|&e| e >= d && !(e == 0 && d == 0))
                    .any(|e| e == d)
            })
            .collect();
        let mut open: Vec<bool> = Vec::new();
        for (row, &last) in self.rows.iter_mut().zip(&last) {
            let d = row.depth;
            if d == 0 {
                open.clear();
                continue;
            }
            open.truncate(d - 1);
            while open.len() < d - 1 {
                open.push(false);
            }
            let above: String = open.iter().map(|&o| if o { "│ " } else { "  " }).collect();
            row.guides = format!("{above}{}", if last { "└─" } else { "├─" });
            open.push(!last);
        }
    }

    /// Trace from item `r` in the layout current: its own folds, its row selected.
    pub fn trace_from(&mut self, ws: &Workspace, r: ItemRef) {
        self.current = Some((r.project, ws.item_ref(r).id.clone()));
        self.cur_folds = cur::Folds::default();
        self.sel = 0;
        if self.mode == TreeMode::Current {
            self.rebuild(ws);
            self.select_row(CUR_ROOT);
        }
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
            let (children, hidden) =
                self.trim(&key, children, |c| format!("{key}/{}", node_id(ws, c.item)));
            let n = children.len();
            for (k, c) in children.into_iter().enumerate() {
                self.push_trace(
                    ws,
                    c.item,
                    Some(c.link),
                    &key,
                    depth + 1,
                    &below,
                    k + 1 == n && hidden == 0,
                    path,
                );
            }
            self.push_more(&key, hidden, depth + 1, &below);
            path.pop();
        }
    }

    /// Rows for the directory `dir` (with trailing `/`, or empty for the root) of the
    /// project whose keys start with `prefix`, given the files below it with their items.
    #[allow(clippy::too_many_arguments)]
    fn push_dir(
        &mut self,
        ws: &Workspace,
        project: usize,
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
        // "Fold all" may keep one of them.
        let group = format!("{prefix}d:{dir}");
        let all = subdirs.len() + here.len();
        if let Some(t) = self.trimmed.get(&group).cloned() {
            let is_dir = |d: &String| format!("{prefix}d:{d}") == t;
            let is_file = |f: &&(&str, Vec<ItemRef>)| format!("{prefix}f:{}", f.0) == t;
            if subdirs.iter().any(is_dir) || here.iter().any(is_file) {
                subdirs.retain(is_dir);
                here.retain(is_file);
            }
        }
        let n = subdirs.len() + here.len();
        let hidden = all - n;
        let n = n + usize::from(hidden > 0);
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
                self.push_dir(ws, project, prefix, &d, &inner, depth + 1, &below);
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
                    project,
                    path: path.to_string(),
                    items: items.len(),
                },
                expandable: !items.is_empty(),
                expanded,
                context: false,
            });
            if expanded {
                let (items, hidden) = self.trim(&key, items.clone(), |r| {
                    format!("{prefix}i:{path}#{}", node_id(ws, *r))
                });
                let m = items.len();
                for (j, &r) in items.iter().enumerate() {
                    let (own, _) = guide(depth + 1, &below, j + 1 == m && hidden == 0);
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
                self.push_more(&key, hidden, depth + 1, &below);
            }
        }
        self.push_more(&group, hidden, depth, guides);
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
            if self.mode == TreeMode::Current {
                if let Some(place) = key.strip_prefix("c:") {
                    self.cur_folds.toggle(place, !on);
                }
                self.rebuild(ws);
                return;
            }
            self.unfold(&key, on);
            self.trimmed.remove(&key);
            self.rebuild(ws);
        }
    }

    /// On a row "N more": show the rows it stands for. Returns whether it was one.
    pub fn show_more(&mut self, ws: &Workspace) -> bool {
        let Some(RowKind::More { group, .. }) = self.selected().map(|r| &r.kind) else {
            return false;
        };
        // The first row shown again is selected: the user asked for those.
        let (group, depth) = (group.clone(), self.selected().map_or(0, |r| r.depth));
        let before: HashSet<String> = self.rows.iter().map(|r| r.key.clone()).collect();
        let at = self.sel;
        if self.mode == TreeMode::Current {
            self.cur_folds.whole.insert(group);
        } else {
            self.trimmed.remove(&group);
        }
        self.rebuild(ws);
        self.sel = (self.rows.iter())
            .position(|r| r.depth == depth && !before.contains(&r.key))
            .unwrap_or(at.min(self.rows.len().saturating_sub(1)));
        true
    }

    fn unfold(&mut self, key: &str, on: bool) {
        if on {
            self.folded.remove(key);
            self.expanded.insert(key.to_string());
        } else {
            self.folded.insert(key.to_string());
            self.expanded.remove(key);
            self.revealed.remove(key);
        }
    }

    /// `→`: unfold the selected row, or step to its first child when it is unfolded.
    pub fn right(&mut self, ws: &Workspace) {
        if self.show_more(ws) {
            return;
        }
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
        if self.show_more(ws) {
            return;
        }
        if let Some(r) = self.selected()
            && r.expandable
        {
            let on = !r.expanded;
            self.set_expanded(ws, on);
        }
    }

    /// `z m`: by trace, by files, the trace of the focused item (current), and round.
    pub fn switch_mode(&mut self, ws: &Workspace, focus: Option<ItemRef>) {
        self.mode = match self.mode {
            TreeMode::Trace => TreeMode::Files,
            TreeMode::Files => TreeMode::Current,
            TreeMode::Current => TreeMode::Trace,
        };
        self.sel = 0;
        if self.mode == TreeMode::Current {
            match focus {
                Some(f) => self.trace_from(ws, f),
                None => self.rebuild(ws),
            }
            return;
        }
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

    /// Where item `r` is in the tree: each group from the top down (a parent row's key, or a
    /// top level) with its row on the way, the item's row last. By trace along the first
    /// upstream link at each step that leads to a root; `None` when none does.
    fn path(&self, ws: &Workspace, r: ItemRef) -> Option<Vec<(String, String)>> {
        let prefix = self.prefixes.get(r.project).cloned().unwrap_or_default();
        let mut out = Vec::new();
        if !prefix.is_empty() {
            out.push((TOP.to_string(), prefix.trim_end_matches('/').to_string()));
        }
        let mut group;
        match self.mode {
            TreeMode::Trace => {
                let mut chain = vec![r];
                let mut seen = HashSet::from([r]);
                // Back a step where every link upstream goes round in a circle.
                while !self.roots.contains(chain.last()?) {
                    let next = project_neighbours(ws, *chain.last()?, Direction::Up)
                        .into_iter()
                        .map(|e| e.item)
                        .find(|u| self.shows(*u) && seen.insert(*u));
                    match next {
                        Some(u) => chain.push(u),
                        None => drop(chain.pop()),
                    }
                }
                chain.reverse();
                group = format!("{prefix}t:");
                for c in chain {
                    let key = format!("{group}/{}", node_id(ws, c));
                    out.push((group, key.clone()));
                    group = key;
                }
            }
            TreeMode::Files => {
                let file = ws.item_ref(r).file.clone();
                group = format!("{prefix}d:");
                let mut acc = String::new();
                for part in file.split('/').collect::<Vec<_>>().split_last().unwrap().1 {
                    acc.push_str(part);
                    acc.push('/');
                    let key = format!("{prefix}d:{acc}");
                    out.push((group, key.clone()));
                    group = key;
                }
                let key = format!("{prefix}f:{file}");
                out.push((group, key.clone()));
                out.push((key, format!("{prefix}i:{file}#{}", node_id(ws, r))));
            }
            TreeMode::Current => return None,
        }
        Some(out)
    }

    /// The selected row's place, as [`Tree::path`] gives it, when it shows item `r`.
    fn selected_path(&self, r: ItemRef) -> Option<Vec<(String, String)>> {
        let row = self.selected().filter(|x| x.item() == Some(r))?;
        // The rows above it, one per depth, from the top.
        let mut rows = vec![row];
        for x in self.rows[..self.sel].iter().rev() {
            if x.depth < rows.last()?.depth {
                rows.push(x);
            }
        }
        rows.reverse();
        let prefix = self.prefixes.get(r.project).cloned().unwrap_or_default();
        let root = match self.mode {
            TreeMode::Trace => format!("{prefix}t:"),
            TreeMode::Files => format!("{prefix}d:"),
            TreeMode::Current => return None,
        };
        let several = !prefix.is_empty();
        let mut out = Vec::new();
        for (k, x) in rows.iter().enumerate() {
            let group = match (k, several) {
                (0, true) => TOP.to_string(),
                (0, false) | (1, true) => root.clone(),
                _ => rows[k - 1].key.clone(),
            };
            out.push((group, x.key.clone()));
        }
        Some(out)
    }

    /// Unfold the rows leading to item `r` and select it, unfolding its project first and
    /// showing whole a group "Fold all" left it out of; what only an earlier focus unfolded
    /// folds again, what the user unfolded stays. Does nothing when the selected row
    /// already shows `r` (an item can appear under several parents).
    pub fn reveal(&mut self, ws: &Workspace, r: ItemRef) {
        if self.selected().and_then(Row::item) == Some(r) {
            return;
        }
        // The layout current follows a focus moved from elsewhere.
        if self.mode == TreeMode::Current {
            return self.trace_from(ws, r);
        }
        if !self.shows(r) {
            return;
        }
        let Some(path) = self.path(ws, r) else {
            // Not reachable from a root along first links: select it if it is shown, which
            // a trim must not prevent.
            self.trimmed.clear();
            self.rebuild(ws);
            if let Some(p) = self.rows.iter().position(|x| x.item() == Some(r)) {
                self.sel = p;
                self.third.set(true);
            }
            return;
        };
        self.revealed.clear();
        for (k, (group, row)) in path.iter().enumerate() {
            if self.trimmed.get(group).is_some_and(|t| t != row) {
                self.trimmed.remove(group);
            }
            if k + 1 < path.len() {
                self.revealed.insert(row.clone());
            }
        }
        self.select_key(ws, &path);
        self.third.set(true);
    }

    /// The first row to show in a view `h` rows high: the one kept, moved only as far as
    /// the selection needs, or for a selection revealed out of view so that it sits a
    /// third down.
    pub fn view_offset(&self, h: usize) -> usize {
        let (sel, n) = (self.sel, self.rows.len());
        let third = self.third.replace(false);
        let off = self.offset.get().min(n.saturating_sub(h));
        let off = if h == 0 || (sel >= off && sel < off + h) {
            off
        } else if third {
            sel.saturating_sub(h / 3).min(n.saturating_sub(h))
        } else if sel < off {
            sel
        } else {
            sel + 1 - h
        };
        self.offset.set(off);
        off
    }

    /// Rebuild and select the last row of `path`.
    fn select_key(&mut self, ws: &Workspace, path: &[(String, String)]) {
        self.rebuild(ws);
        if let Some((_, target)) = path.last()
            && let Some(p) = self.rows.iter().position(|x| x.key == *target)
        {
            self.sel = p;
        }
    }

    /// "Unfold all": every row unfolded, until the user folds one.
    pub fn unfold_all(&mut self, ws: &Workspace) {
        // The layout current: every row shown unfolded, one level further.
        if self.mode == TreeMode::Current {
            let shut: Vec<String> = (self.rows.iter())
                .filter(|r| r.expandable && !r.expanded)
                .filter_map(|r| r.key.strip_prefix("c:").map(str::to_string))
                .collect();
            for p in shut {
                self.cur_folds.toggle(&p, false);
            }
            return self.rebuild(ws);
        }
        self.fold = Fold::Open;
        self.folded.clear();
        self.trimmed.clear();
        self.rebuild(ws);
    }

    /// "Fold all": every row folded but those leading to item `focus`, and there only the
    /// row on the way shown, the others of each group behind a row "N more"; by files only
    /// in the focused item's file.
    pub fn fold_all(&mut self, ws: &Workspace, focus: Option<ItemRef>) {
        // The layout current: folded as it was first shown.
        if self.mode == TreeMode::Current {
            self.cur_folds = cur::Folds::default();
            self.rebuild(ws);
            return self.select_row(CUR_ROOT);
        }
        self.fold = Fold::Closed;
        self.expanded.clear();
        self.folded.clear();
        self.trimmed.clear();
        // Around the row of the focus selected (an item may be under several parents),
        // else its first place.
        let path = focus
            .filter(|&r| self.shows(r))
            .and_then(|r| self.selected_path(r).or_else(|| self.path(ws, r)))
            .unwrap_or_default();
        self.revealed.clear();
        // By files no project, directory or file goes behind "N more": only the focused
        // item's file shows just its row.
        let listed = self.mode == TreeMode::Files;
        for (k, (group, row)) in path.iter().enumerate() {
            if !listed || k + 1 == path.len() {
                self.trimmed.insert(group.clone(), row.clone());
            }
            if k + 1 < path.len() {
                self.revealed.insert(row.clone());
            }
        }
        self.sel = 0;
        self.select_key(ws, &path);
    }
}

/// The key of this project's row where it is the only project.
const OWN_ROW: &str = "p:";

/// The key of the layout current's row of its item.
pub const CUR_ROOT: &str = "c:i";

/// Item `id` of project `k`.
fn find(ws: &Workspace, k: usize, id: &str) -> Option<ItemRef> {
    let snap = ws.snapshot();
    let w = snap.world();
    let m = w.member(k)?;
    // By its id also where another item has it too.
    let item = m.graph.first_with_id(&m.project.items, id)?;
    Some(ItemRef { project: k, item })
}

/// This project's name: its model's name, else its directory's.
pub fn project_name(ws: &Workspace) -> String {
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

/// The trace tree's roots in project `k` ([`tyr_core::graph::tree_roots`]): the items shown
/// with no upstream link in it, in model type order then file order, and one for each
/// circle of links, so that every item is in the tree.
fn trace_roots(m: Member, k: usize, hidden: &HashSet<ItemRef>) -> Vec<ItemRef> {
    let p = m.project;
    let local = |item| ItemRef { project: k, item };
    let mut shown: Vec<(usize, &str, usize, usize)> = (p.items.iter().enumerate())
        .filter(|(i, _)| !hidden.contains(&local(*i)))
        .map(|(i, it)| {
            let ty = (p.model.items.iter()).position(|d| d.name == it.item_type);
            (ty.unwrap_or(usize::MAX), it.file.as_str(), it.line, i)
        })
        .collect();
    shown.sort_unstable();
    let shown: Vec<usize> = shown.into_iter().map(|(.., i)| i).collect();
    let down = |i: usize, each: &mut dyn FnMut(usize)| {
        for e in m.graph.neighbours(p, i, Direction::Down) {
            each(e.other);
        }
    };
    (tyr_core::graph::tree_roots(p.items.len(), &shown, &down).into_iter())
        .map(local)
        .collect()
}
