//! Current, the trace of the focused item both UIs show (the web UI's section above the
//! tree, the terminal UI's tree layout "current"): its rows, built from what `trace` gives.
//! Upstream reads as the tree does, the roots at the top and each chain down to the item
//! (chains that start alike merged: an item reached on two chains from one root is shown
//! under it once); then the item; then its downstream items, two levels unfolded, deeper
//! groups folded and read when unfolded, a wide group cut to its first rows and a row
//! "N more" (upstream too). An item with many items directly upstream shows those instead,
//! nearest it and folded, and a wide first level downstream leaves the second folded. Every row but a root and the item names the link between it and the row it
//! hangs under. The UIs read the trace, keep what the user folded ([`Folds`]) and draw
//! [`Built::rows`]; what the rows are is decided here.

use std::collections::{HashMap, HashSet};

use super::ItemSummary;
use super::list::{TraceNode, TraceResult};

/// How many levels of downstream one read gives: at first, and for a group unfolded below
/// them. Upstream is read whole (chains are short).
pub const DOWN_DEPTH: usize = 2;

/// The rows of a group shown before a row "N more", upstream and downstream; an item with
/// more items than this directly upstream shows them folded, nearest it, and a first level
/// downstream of more rows than this leaves the second folded.
pub const WIDE: usize = 20;

/// A linked item of the trace, its children `None` where the read stopped (below the depth
/// read): they are read when its group is unfolded.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub link: String,
    /// The link is written in the item nearer the traced one.
    pub outgoing: bool,
    /// The linked item, `None` for a broken link (`target`, `project`).
    pub item: Option<ItemSummary>,
    pub target: Option<String>,
    pub project: Option<String>,
    /// Already on the way from the traced item: its links are not followed again.
    pub cycle: bool,
    /// `suspect` or `unreviewed`.
    pub review: Option<String>,
    pub children: Option<Vec<Node>>,
}

/// The trace's nodes, `left` levels of them read (`usize::MAX`: all).
pub fn nodes(t: Vec<TraceNode>, left: usize) -> Vec<Node> {
    t.into_iter()
        .map(|n| {
            let ends = n.cycle || n.item.is_none();
            Node {
                children: if left <= 1 && !ends {
                    None
                } else {
                    Some(nodes(n.children, left.saturating_sub(1)))
                },
                link: n.link,
                outgoing: n.outgoing,
                item: n.item,
                target: n.target,
                project: n.project,
                cycle: n.cycle,
                review: n.review,
            }
        })
        .collect()
}

/// The trace of an item as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    /// The project it was read in: an item of another one names it (`ItemSummary::project`).
    pub project: String,
    pub item: ItemSummary,
    pub up: Vec<Node>,
    pub down: Vec<Node>,
}

impl Read {
    pub fn new(project: String, up: TraceResult, down: TraceResult) -> Read {
        Read {
            project,
            item: up.item,
            up: nodes(up.upstream.unwrap_or_default(), usize::MAX),
            down: nodes(down.downstream.unwrap_or_default(), DOWN_DEPTH),
        }
    }
}

/// What a row of the section is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Up,
    /// The item traced.
    Root,
    Down,
}

/// An item's row: what it shows and where it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Its name: the key (else the short id), `PROJECT:KEY` for another project's item
    /// than the one shown; a broken link's target as written.
    pub name: String,
    pub title: String,
    /// The link between it and the row it hangs under: none for a root and the item.
    pub link: Option<String>,
    /// Its project (the one read in for that project's items) and id; `None` for a
    /// broken link.
    pub at: Option<(String, String)>,
    /// What an address names it by in its project: the key, else the id.
    pub item: String,
    pub obsolete: bool,
    pub cycle: bool,
    pub review: Option<String>,
    /// Unfolded or not; `None` with nothing below it.
    pub open: Option<bool>,
    /// The links that place it, in words: "SW-1 refines SYS-1".
    pub about: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Item(Box<Entry>),
    /// The rows of `group` left out of a wide group.
    More {
        group: String,
        n: usize,
    },
    /// The group is being read.
    Reading,
    /// The item has no links.
    NoLinks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurRow {
    /// Its place in the section: unique, kept across reads (folds go by it).
    pub place: String,
    pub depth: usize,
    pub part: Part,
    pub kind: Kind,
}

impl CurRow {
    pub fn entry(&self) -> Option<&Entry> {
        match &self.kind {
            Kind::Item(e) => Some(e),
            _ => None,
        }
    }
}

/// What the user folded and unfolded in the section, by place: upstream and the first
/// level downstream are unfolded unless folded, the rest folded unless unfolded.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folds {
    pub open: HashSet<String>,
    pub folded: HashSet<String>,
    /// Wide groups shown whole ("N more").
    pub whole: HashSet<String>,
}

impl Folds {
    fn is_open(&self, place: &str, by_default: bool) -> bool {
        if by_default {
            !self.folded.contains(place)
        } else {
            self.open.contains(place)
        }
    }

    /// Fold or unfold the row at `place`, unfolded now or not.
    pub fn toggle(&mut self, place: &str, open: bool) {
        if open {
            self.open.remove(place);
            self.folded.insert(place.to_string());
        } else {
            self.folded.remove(place);
            self.open.insert(place.to_string());
        }
    }
}

/// The rows, and the folded-past-the-read groups the user unfolded: `(place, item)` to
/// read with `trace`, the item as the read's project names it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Built {
    pub rows: Vec<CurRow>,
    pub wanted: Vec<(String, String)>,
}

/// A project's name in a row, the same in both UIs: the last part of its id (as `tyr`
/// takes a project's name), or the whole id when another of `known` ends the same.
pub fn project_name<'a>(id: &'a str, known: &[String]) -> &'a str {
    let last = id.rsplit('/').next().unwrap_or(id);
    let ends = |o: &String| o.rsplit('/').next() == Some(last);
    if known.iter().filter(|o| ends(o) && o.as_str() != id).count() == 0 {
        last
    } else {
        id
    }
}

/// An item's name for a row: the key (else the short id), with its project's name
/// ([`project_name`]) before it when that is not `shown`.
pub fn name_of(it: &ItemSummary, project: &str, shown: &str, known: &[String]) -> String {
    let own = (it.key.clone())
        .or_else(|| (!it.short_id.is_empty()).then(|| it.short_id.clone()))
        .unwrap_or_else(|| it.id.chars().take(8).collect());
    if project == shown {
        own
    } else {
        format!("{}:{own}", project_name(project, known))
    }
}

/// What builds the rows: the read, what the user folded, the groups read since, the project
/// shown and the projects known (for their names), and whether an item not yet read below
/// may have items below it.
pub struct Build<'a> {
    pub read: &'a Read,
    pub folds: &'a Folds,
    pub grafts: &'a HashMap<String, Vec<Node>>,
    pub shown: &'a str,
    pub projects: &'a [String],
    pub may_have: &'a dyn Fn(&ItemSummary, &str) -> bool,
}

impl Build<'_> {
    fn project_of(&self, n: &Node) -> String {
        (n.item.as_ref().and_then(|i| i.project.clone()))
            .unwrap_or_else(|| self.read.project.clone())
    }

    fn name(&self, n: &Node) -> String {
        match &n.item {
            Some(it) => name_of(it, &self.project_of(n), self.shown, self.projects),
            None => {
                let t: String = n.target.as_deref().unwrap_or("?").chars().take(8).collect();
                match &n.project {
                    Some(p) if p != self.shown => {
                        format!("{}:{t}", project_name(p, self.projects))
                    }
                    _ => t,
                }
            }
        }
    }

    /// What tells the node apart from its siblings in a place.
    fn step(&self, n: &Node) -> String {
        match &n.item {
            Some(it) => match &it.project {
                Some(p) => format!("{p}:{}", it.id),
                None => it.id.clone(),
            },
            None => format!("missing:{}", n.target.as_deref().unwrap_or("")),
        }
    }

    /// The sentence of the link between `near` (nearer the traced item) and `n`.
    fn about(&self, near: &str, n: &Node, far: &str) -> String {
        if n.outgoing {
            format!("{near} {} {far}", n.link)
        } else {
            format!("{far} {} {near}", n.link)
        }
    }

    fn entry(
        &self,
        n: &Node,
        link: Option<String>,
        open: Option<bool>,
        about: Vec<String>,
    ) -> Entry {
        let (title, item, obsolete) = match &n.item {
            Some(it) => (
                it.title.clone(),
                it.key.clone().unwrap_or_else(|| it.id.clone()),
                it.obsolete,
            ),
            None => (
                match &n.project {
                    Some(p) => format!("in {p}, not available"),
                    None => "missing".to_string(),
                },
                String::new(),
                false,
            ),
        };
        Entry {
            name: self.name(n),
            title,
            link,
            at: n
                .item
                .as_ref()
                .map(|it| (self.project_of(n), it.id.clone())),
            item,
            obsolete,
            cycle: n.cycle,
            review: n.review.clone(),
            open,
            about,
        }
    }

    pub fn rows(&self) -> Built {
        let mut out = Built::default();
        // The traced item may be of another project than the one read in.
        let root_project =
            (self.read.item.project.clone()).unwrap_or_else(|| self.read.project.clone());
        let root_name = name_of(&self.read.item, &root_project, self.shown, self.projects);
        self.up(&mut out, &root_name);
        out.rows.push(CurRow {
            place: "i".into(),
            depth: 0,
            part: Part::Root,
            kind: Kind::Item(Box::new(Entry {
                name: root_name.clone(),
                title: self.read.item.title.clone(),
                link: None,
                at: Some((root_project, self.read.item.id.clone())),
                item: (self.read.item.key.clone()).unwrap_or_else(|| self.read.item.id.clone()),
                obsolete: self.read.item.obsolete,
                cycle: false,
                review: None,
                open: None,
                about: Vec::new(),
            })),
        });
        if self.read.up.is_empty() && self.read.down.is_empty() {
            out.rows.push(CurRow {
                place: "none".into(),
                depth: 1,
                part: Part::Down,
                kind: Kind::NoLinks,
            });
        }
        self.down(&mut out, &self.read.down, "d", 1, &root_name);
        out
    }

    /// The first [`WIDE`] of `nodes`, unless group `group` is shown whole.
    fn cut<'n, T>(&self, nodes: &'n [T], group: &str) -> &'n [T] {
        if nodes.len() > WIDE && !self.folds.whole.contains(group) {
            &nodes[..WIDE]
        } else {
            nodes
        }
    }

    /// A row "N more" for the `n` rows of `group` left out, if any.
    fn more(out: &mut Built, group: &str, depth: usize, part: Part, n: usize) {
        if n > 0 {
            out.rows.push(CurRow {
                place: format!("{group}/more"),
                depth,
                part,
                kind: Kind::More {
                    group: group.to_string(),
                    n,
                },
            });
        }
    }

    /// Upstream: each chain from the traced item to a root turned round, the roots at the
    /// top, chains that start alike merged as the tree shows them, a level of more than
    /// [`WIDE`] rows cut. An item with more than [`WIDE`] items directly upstream shows
    /// those instead, nearest it, each folded ([`Build::up_near`]).
    fn up(&self, out: &mut Built, root_name: &str) {
        // Near mode's places (`u/LINK:ITEM/…`) differ from the chains' (`u/ITEM/…`), but
        // "N more" of the top level is `u/more` in both: an item crossing WIDE keeps it.
        if self.read.up.len() > WIDE {
            self.up_near(out, &self.read.up, "u", 0, root_name);
            return;
        }
        // The chains, from a root down to an item the traced one links to.
        let mut chains: Vec<Vec<&Node>> = Vec::new();
        fn walk<'n>(n: &'n Node, path: &mut Vec<&'n Node>, chains: &mut Vec<Vec<&'n Node>>) {
            path.push(n);
            match n.children.as_deref() {
                Some(c) if !c.is_empty() => c.iter().for_each(|k| walk(k, path, chains)),
                _ => chains.push(path.iter().rev().copied().collect()),
            }
            path.pop();
        }
        for n in &self.read.up {
            walk(n, &mut Vec::new(), &mut chains);
        }
        struct Trie<'n> {
            step: String,
            node: &'n Node,
            /// The node of the row above: the link between them is its link.
            above: Option<&'n Node>,
            /// The items the traced one links to, ending a chain here.
            ends: bool,
            kids: Vec<Trie<'n>>,
        }
        let mut top: Vec<Trie> = Vec::new();
        for chain in &chains {
            let mut level = &mut top;
            let mut above: Option<&Node> = None;
            for (k, n) in chain.iter().enumerate() {
                let step = self.step(n);
                let at = match level.iter().position(|t| t.step == step) {
                    Some(at) => at,
                    None => {
                        level.push(Trie {
                            step,
                            node: n,
                            above,
                            ends: false,
                            kids: Vec::new(),
                        });
                        level.len() - 1
                    }
                };
                if k + 1 == chain.len() {
                    level[at].ends = true;
                }
                above = Some(n);
                level = &mut level[at].kids;
            }
        }
        fn emit(b: &Build, t: &Trie, depth: usize, place: &str, root: &str, out: &mut Built) {
            let place = format!("{place}/{}", t.step);
            let name = b.name(t.node);
            // The row above links to this one by the link of the row above's node.
            let link = t.above.map(|a| a.link.clone());
            let mut about: Vec<String> = t
                .above
                .map(|a| b.about(&name, a, &b.name(a)))
                .into_iter()
                .collect();
            if t.ends {
                about.push(b.about(root, t.node, &name));
            }
            let open = (!t.kids.is_empty()).then(|| b.folds.is_open(&place, true));
            out.rows.push(CurRow {
                place: place.clone(),
                depth,
                part: Part::Up,
                kind: Kind::Item(Box::new(b.entry(t.node, link, open, about))),
            });
            if open == Some(true) {
                let kids = b.cut(&t.kids, &place);
                for k in kids {
                    emit(b, k, depth + 1, &place, root, out);
                }
                Build::more(out, &place, depth + 1, Part::Up, t.kids.len() - kids.len());
            }
        }
        let shown = self.cut(&top, "u");
        for t in shown {
            emit(self, t, 0, "u", root_name, out);
        }
        Build::more(out, "u", 0, Part::Up, top.len() - shown.len());
    }

    /// Upstream of an item with many items directly upstream: those items, as `trace --up`
    /// lists them (nearest the item at the top level), each folded, its own upstream items
    /// under it once unfolded; a group of more than [`WIDE`] rows cut.
    fn up_near(&self, out: &mut Built, nodes: &[Node], group: &str, depth: usize, near: &str) {
        let shown = self.cut(nodes, group);
        for n in shown {
            let place = format!("{group}/{}:{}", n.link, self.step(n));
            let name = self.name(n);
            let kids = n.children.as_deref().filter(|k| !k.is_empty());
            let open = kids.map(|_| self.folds.is_open(&place, depth > 0));
            out.rows.push(CurRow {
                place: place.clone(),
                depth,
                part: Part::Up,
                kind: Kind::Item(Box::new(self.entry(
                    n,
                    Some(n.link.clone()),
                    open,
                    vec![self.about(near, n, &name)],
                ))),
            });
            if let (Some(k), Some(true)) = (kids, open) {
                self.up_near(out, k, &place, depth + 1, &name);
            }
        }
        Build::more(out, group, depth, Part::Up, nodes.len() - shown.len());
    }

    /// Downstream: the group `nodes` at `place`, each node a row at `depth`.
    fn down(&self, out: &mut Built, nodes: &[Node], group: &str, depth: usize, above: &str) {
        let shown = self.cut(nodes, group);
        // The second level is unfolded under a first level of at most WIDE rows.
        let open_first = depth == 1 && nodes.len() <= WIDE;
        for n in shown {
            let place = format!("{group}/{}", self.step(n));
            let name = self.name(n);
            let kids = n.children.as_ref().or_else(|| self.grafts.get(&place));
            let has = match kids {
                _ if n.cycle || n.item.is_none() => false,
                Some(k) => !k.is_empty(),
                None => n
                    .item
                    .as_ref()
                    .is_some_and(|it| (self.may_have)(it, &self.project_of(n))),
            };
            let open = has.then(|| self.folds.is_open(&place, open_first));
            let about = vec![self.about(above, n, &name)];
            out.rows.push(CurRow {
                place: place.clone(),
                depth,
                part: Part::Down,
                kind: Kind::Item(Box::new(self.entry(n, Some(n.link.clone()), open, about))),
            });
            if open != Some(true) {
                continue;
            }
            match kids {
                Some(k) => self.down(out, k, &place, depth + 1, &name),
                None => {
                    out.rows.push(CurRow {
                        place: format!("{place}/…"),
                        depth: depth + 1,
                        part: Part::Down,
                        kind: Kind::Reading,
                    });
                    if let Some(it) = &n.item {
                        let item = match &it.project {
                            Some(p) => format!("{p}:{}", it.id),
                            None => it.id.clone(),
                        };
                        out.wanted.push((place.clone(), item));
                    }
                }
            }
        }
        Build::more(out, group, depth, Part::Down, nodes.len() - shown.len());
    }
}

/// The row of the traced item.
pub fn root_row(rows: &[CurRow]) -> Option<usize> {
    rows.iter().position(|r| r.part == Part::Root)
}

/// The row ↑ ↓ go to from `at`: the next one (or the one before) that can be chosen.
pub fn step(rows: &[CurRow], at: Option<usize>, down: bool) -> Option<usize> {
    let can: Vec<usize> = (rows.iter().enumerate())
        .filter(|(_, r)| matches!(r.kind, Kind::Item(_) | Kind::More { .. }))
        .map(|(i, _)| i)
        .collect();
    let pos = at.and_then(|a| can.iter().position(|&i| i == a));
    if can.is_empty() {
        return None;
    }
    let k = match pos {
        Some(p) if down => (p + 1).min(can.len() - 1),
        Some(p) => p.saturating_sub(1),
        None => 0,
    };
    Some(can[k])
}

/// The row `at` hangs under (← on a folded row): the nearest one above it at a lesser
/// depth, in its part (a root's is none; a downstream row of the first level, the item).
pub fn parent(rows: &[CurRow], at: usize) -> Option<usize> {
    let r = rows.get(at)?;
    if r.depth == 0 {
        // An item directly upstream shown nearest the traced one (`up_near`, a link of
        // its own) hangs under it, below.
        let near = r.part == Part::Up && r.entry().is_some_and(|e| e.link.is_some());
        return near.then(|| root_row(rows)).flatten();
    }
    (0..at).rev().find(|&i| {
        let x = &rows[i];
        x.depth < r.depth && (x.part == r.part || (r.part == Part::Down && x.part == Part::Root))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, key: &str, project: Option<&str>) -> ItemSummary {
        ItemSummary {
            id: format!("{id}-0000-4000-8000-000000000000"),
            short_id: id.into(),
            key: Some(key.into()),
            item_type: "req".into(),
            title: format!("{key} title"),
            file: "a.md".into(),
            line: 1,
            end_line: 0,
            obsolete: false,
            project: project.map(str::to_string),
        }
    }

    fn node(link: &str, it: ItemSummary, outgoing: bool, children: Vec<TraceNode>) -> TraceNode {
        TraceNode {
            link: link.into(),
            outgoing,
            item: Some(it),
            missing: false,
            target: None,
            project: None,
            cycle: false,
            review: None,
            children,
        }
    }

    fn names(b: &Built) -> Vec<String> {
        (b.rows.iter())
            .map(|r| {
                let pad = "  ".repeat(r.depth);
                let mark = match r.part {
                    Part::Up => "↑",
                    Part::Root => "●",
                    Part::Down => "↓",
                };
                match &r.kind {
                    Kind::Item(e) => {
                        let link = e
                            .link
                            .as_deref()
                            .map(|l| format!("{l} "))
                            .unwrap_or_default();
                        let fold = match e.open {
                            Some(true) => "v ",
                            Some(false) => "> ",
                            None => "",
                        };
                        format!("{mark}{pad}{fold}{link}{}", e.name)
                    }
                    Kind::More { n, .. } => format!("{mark}{pad}{n} more"),
                    Kind::Reading => format!("{mark}{pad}Reading"),
                    Kind::NoLinks => format!("{mark}{pad}No links"),
                }
            })
            .collect()
    }

    /// SW-1 refines SYS-1 and SYS-2, both refining STK-1, and SYS-2 refines STK-2 too; SW-1
    /// is verified by TEST-1 and TEST-2, and TEST-1 by a check of another project.
    fn read() -> Read {
        let stk1 = || node("refines", item("aaaaaaa1", "STK-1", None), true, vec![]);
        let up = vec![
            node(
                "refines",
                item("bbbbbbb1", "SYS-1", None),
                true,
                vec![stk1()],
            ),
            node(
                "refines",
                item("bbbbbbb2", "SYS-2", None),
                true,
                vec![
                    stk1(),
                    node("refines", item("aaaaaaa2", "STK-2", None), true, vec![]),
                ],
            ),
        ];
        let deep = node("verifies", item("eeeeeee1", "DEEP-1", None), false, vec![]);
        let down = vec![
            node(
                "verifies",
                item("ccccccc1", "TEST-1", None),
                false,
                vec![node(
                    "checks",
                    item("ddddddd1", "CHK-1", Some("other")),
                    false,
                    vec![deep],
                )],
            ),
            node("verifies", item("ccccccc2", "TEST-2", None), false, vec![]),
        ];
        let at = |nodes: Vec<TraceNode>, up: bool| TraceResult {
            item: item("fffffff1", "SW-1", None),
            upstream: up.then(|| nodes.clone()),
            downstream: (!up).then_some(nodes),
        };
        Read::new("here".into(), at(up, true), at(down, false))
    }

    fn build(read: &Read, folds: &Folds, grafts: &HashMap<String, Vec<Node>>) -> Built {
        Build {
            read,
            folds,
            grafts,
            shown: "here",
            projects: &[],
            may_have: &|_, _| true,
        }
        .rows()
    }

    /// <tyr-item id="257ec251-232c-4cce-bfb2-fd52b1504047" type="unittest">
    /// Current shows the trace as `trace` reads it: upstream with the roots at the top and
    /// each chain down to the item, chains from one root merged, each row but a root's
    /// naming the link to the row it hangs under; the item; downstream unfolded two levels,
    /// a group past the levels read folded and, once unfolded, read (said "Reading" and
    /// asked for by its item, another project's as PROJECT:ID) and shown from what was
    /// read; another project's item named PROJECT:KEY; a wide group cut to its first rows
    /// and "N more", which shows it whole; and an item without links says so.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn current_rows_follow_trace() {
        let r = read();
        let mut folds = Folds::default();
        let mut grafts = HashMap::new();
        let b = build(&r, &folds, &grafts);
        assert_eq!(
            names(&b),
            [
                "↑v STK-1",
                "↑  refines SYS-1",
                "↑  refines SYS-2",
                "↑v STK-2",
                "↑  refines SYS-2",
                "●SW-1",
                "↓  v verifies TEST-1",
                "↓    > checks other:CHK-1",
                "↓  verifies TEST-2",
            ]
        );
        assert!(b.wanted.is_empty());
        // The link sentences: the row above, and for a chain's end the traced item.
        let sys1 = b.rows[1].entry().unwrap();
        assert_eq!(sys1.about, ["SYS-1 refines STK-1", "SW-1 refines SYS-1"]);
        let test1 = b.rows[6].entry().unwrap();
        assert_eq!(test1.about, ["TEST-1 verifies SW-1"]);
        // CHK-1 was read without what is below it: unfolded, it is read.
        let chk = b.rows[7].place.clone();
        folds.toggle(&chk, false);
        let b = build(&r, &folds, &grafts);
        assert_eq!(
            names(&b)[7..9],
            ["↓    v checks other:CHK-1", "↓      Reading"]
        );
        assert_eq!(
            b.wanted,
            [(
                chk.clone(),
                "other:ddddddd1-0000-4000-8000-000000000000".to_string()
            )]
        );
        grafts.insert(
            chk.clone(),
            nodes(
                vec![node(
                    "verifies",
                    item("eeeeeee1", "DEEP-1", None),
                    false,
                    vec![],
                )],
                DOWN_DEPTH,
            ),
        );
        let b = build(&r, &folds, &grafts);
        assert_eq!(names(&b)[8], "↓      verifies DEEP-1");
        assert!(b.wanted.is_empty());
        // Folding a group of the first level hides what is below it.
        let test1 = b.rows[6].place.clone();
        folds.toggle(&test1, true);
        assert_eq!(
            names(&build(&r, &folds, &grafts))[6],
            "↓  > verifies TEST-1"
        );
        // A wide group: its first rows and "N more".
        let mut wide = r.clone();
        wide.down = nodes(
            (0..WIDE + 5)
                .map(|k| {
                    node(
                        "verifies",
                        item(&format!("{k:08}"), &format!("T-{k}"), None),
                        false,
                        vec![],
                    )
                })
                .collect(),
            DOWN_DEPTH,
        );
        let b = build(&wide, &Folds::default(), &grafts);
        assert_eq!(names(&b).last().unwrap(), "↓  5 more");
        let mut f = Folds::default();
        f.whole.insert("d".into());
        assert_eq!(build(&wide, &f, &grafts).rows.len(), b.rows.len() - 1 + 5);
        // No links.
        let mut lone = r.clone();
        (lone.up, lone.down) = (Vec::new(), Vec::new());
        assert_eq!(names(&build(&lone, &f, &grafts)), ["●SW-1", "↓  No links"]);
        // Shown in the other project: this one's items are named with it.
        let b = Build {
            read: &r,
            folds: &Folds::default(),
            grafts: &grafts,
            shown: "other",
            projects: &[],
            may_have: &|_, _| true,
        }
        .rows();
        assert_eq!(
            names(&b)[5..8],
            [
                "●here:SW-1",
                "↓  v verifies here:TEST-1",
                "↓    > checks CHK-1"
            ]
        );
    }

    /// `n` items `PREFIX-k` linked by `link`, each with `kids(k)` below it.
    fn many(
        n: usize,
        prefix: &str,
        link: &str,
        kids: impl Fn(usize) -> Vec<TraceNode>,
    ) -> Vec<TraceNode> {
        (0..n)
            .map(|k| {
                let id = format!("{prefix}{k:08}");
                node(
                    link,
                    item(&id, &format!("{prefix}-{k}"), None),
                    true,
                    kids(k),
                )
            })
            .collect()
    }

    /// <tyr-item id="d80de3d6-dfaf-44a0-a2fd-d700c628ca34" type="unittest">
    /// An item with more than 20 items directly upstream shows those, nearest it and each
    /// folded, the first 20 and "N more", instead of every chain to the roots (300 parents:
    /// 21 rows above the item, not thousands); unfolded, a parent shows its own upstream
    /// under it. A level of more than 20 rows upstream is cut to its first 20 and "N more".
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wide_upstream_is_cut() {
        let goal = || {
            vec![node(
                "refines",
                item("90000001", "GOAL-1", None),
                true,
                vec![],
            )]
        };
        let up = many(300, "SW", "verifies", |_| {
            vec![node(
                "refines",
                item("a0000001", "SYS-1", None),
                true,
                goal(),
            )]
        });
        let at = |up: Vec<TraceNode>| TraceResult {
            item: item("fffffff1", "TEST-1", None),
            upstream: Some(up),
            downstream: None,
        };
        let empty = TraceResult {
            item: item("fffffff1", "TEST-1", None),
            upstream: None,
            downstream: Some(Vec::new()),
        };
        let r = Read::new("here".into(), at(up), empty.clone());
        let mut folds = Folds::default();
        let b = build(&r, &folds, &HashMap::new());
        let n = names(&b);
        assert_eq!(b.rows.len(), 22);
        assert_eq!(n[..2], ["↑> verifies SW-0", "↑> verifies SW-1"]);
        assert_eq!(n[20..], ["↑280 more", "●TEST-1"]);
        assert_eq!(b.rows[0].entry().unwrap().about, ["TEST-1 verifies SW-0"]);
        // Unfolded: SW-0's chain under it.
        folds.toggle(&b.rows[0].place.clone(), false);
        let b = build(&r, &folds, &HashMap::new());
        assert_eq!(
            names(&b)[..4],
            [
                "↑v verifies SW-0",
                "↑  v refines SYS-1",
                "↑    refines GOAL-1",
                "↑> verifies SW-1"
            ]
        );
        assert_eq!(parent(&b.rows, 2), Some(1));
        assert_eq!(parent(&b.rows, 0), root_row(&b.rows));
        // "N more" shows them all.
        folds.whole.insert("u".into());
        assert_eq!(build(&r, &folds, &HashMap::new()).rows.len(), 300 + 2 + 1);
        // 10 parents with 3 roots each: the roots' level is cut.
        let up = many(10, "SYS", "refines", |k| {
            many(3, &format!("STK{k}"), "refines", |_| vec![])
        });
        let r = Read::new("here".into(), at(up), empty);
        let n = names(&build(&r, &Folds::default(), &HashMap::new()));
        assert_eq!(n.iter().filter(|r| !r.starts_with("↑ ")).count(), 22);
        assert!(n.contains(&"↑10 more".to_string()));
    }

    /// <tyr-item id="fb5aa4b4-e3ac-413c-84ea-bba05d86bb84" type="unittest">
    /// A first level downstream of more than 20 rows shows them folded (GOAL-1 with 300
    /// items below it: 20 rows and "280 more", not each with its own below); a narrower one
    /// unfolds the second level.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wide_first_level_keeps_second_folded() {
        let below = |n: usize| {
            many(n, "STK", "refines", |k| {
                many(2, &format!("SYS{k}"), "refines", |_| vec![])
            })
        };
        let at = |down: Vec<TraceNode>| {
            let r = TraceResult {
                item: item("90000001", "GOAL-1", None),
                upstream: Some(Vec::new()),
                downstream: Some(down),
            };
            Read::new("here".into(), r.clone(), r)
        };
        let b = build(&at(below(300)), &Folds::default(), &HashMap::new());
        let n = names(&b);
        assert_eq!(b.rows.len(), 22);
        assert_eq!(n[1], "↓  > refines STK-0");
        assert_eq!(n[21], "↓  280 more");
        let b = build(&at(below(20)), &Folds::default(), &HashMap::new());
        assert_eq!(b.rows.len(), 1 + 20 * 3);
        assert_eq!(names(&b)[1], "↓  v refines STK-0");
    }

    /// <tyr-item id="21e4cb58-cd73-497e-bc5c-52003f9867e5" type="unittest">
    /// Another project's item is named alike in both UIs, by its project's name as `tyr`
    /// takes it: the last part of its id, or the whole id when another project known ends
    /// the same (CHK-1 of example.com/other is other:CHK-1).
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn other_projects_are_named_alike() {
        let known = [
            "example.com/here",
            "example.com/other",
            "b.example.com/regs",
        ]
        .map(str::to_string);
        assert_eq!(project_name("example.com/other", &known), "other");
        assert_eq!(project_name("plain", &known), "plain");
        let twice = [
            "a.example.com/regs".to_string(),
            "b.example.com/regs".to_string(),
        ];
        assert_eq!(
            project_name("a.example.com/regs", &twice),
            "a.example.com/regs"
        );
        let mut r = read();
        let it = |n: &mut TraceNode| {
            if let Some(i) = n.item.as_mut() {
                i.project = Some("example.com/other".into());
            }
        };
        let mut down = vec![node(
            "checks",
            item("ddddddd1", "CHK-1", None),
            false,
            vec![],
        )];
        down.iter_mut().for_each(it);
        r.down = nodes(down, DOWN_DEPTH);
        let b = Build {
            read: &r,
            folds: &Folds::default(),
            grafts: &HashMap::new(),
            shown: "here",
            projects: &known,
            may_have: &|_, _| true,
        }
        .rows();
        assert_eq!(names(&b).last().unwrap(), "↓  checks other:CHK-1");
    }

    /// <tyr-item id="f1ffd98e-d8ab-4d49-9df2-439d27b6b30f" type="unittest">
    /// ↑ ↓ in Current step over the rows that can be chosen (items and "N more"), ← goes to
    /// the row a row hangs under (the item for the first level downstream, none for a
    /// root), and the item's row is where the section starts.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn current_keys_step_its_rows() {
        let r = read();
        let b = build(&r, &Folds::default(), &HashMap::new());
        assert_eq!(root_row(&b.rows), Some(5));
        assert_eq!(step(&b.rows, Some(5), true), Some(6));
        assert_eq!(step(&b.rows, Some(5), false), Some(4));
        assert_eq!(step(&b.rows, None, true), Some(0));
        assert_eq!(parent(&b.rows, 6), Some(5));
        assert_eq!(parent(&b.rows, 7), Some(6));
        assert_eq!(parent(&b.rows, 1), Some(0));
        assert_eq!(parent(&b.rows, 0), None);
    }
}
