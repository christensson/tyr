//! Link graph over the scanned items, and resolution of item references.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::{Result, bail};

use crate::model::Direction;
use crate::scan::{Item, Project};

/// One edge as seen from an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// The item at the other end.
    pub other: usize,
    /// Index of the link in the source item's `links`.
    pub link: usize,
    /// True if the link is written on this item (outgoing).
    pub outgoing: bool,
}

pub struct Graph {
    /// First item with each canonical id.
    pub by_id: HashMap<String, usize>,
    /// The items whose id an earlier item has (the later of two items with one id, which
    /// `check` reports as `duplicate-id`), in order: links to the id reach the first, and
    /// a copy is no coverage rule's subject.
    pub copies: Vec<usize>,
    /// The items whose id another item has too, each with another that has it: for a copy
    /// the first, for the first its first copy.
    shared: HashMap<usize, usize>,
    pub outgoing: Vec<Vec<Edge>>,
    pub incoming: Vec<Vec<Edge>>,
    /// Values of unique fields: (field name, value) -> items.
    pub unique_values: HashMap<String, Vec<usize>>,
    /// The ids sorted, made when first asked for ([`Graph::sorted_ids`]).
    sorted_ids: std::sync::OnceLock<crate::autolink::Ids>,
    /// The items of [`Graph::by_id`] in the order of their ids, made when a prefix is first
    /// looked up ([`Graph::first_with_id`]).
    in_id_order: std::sync::OnceLock<Vec<usize>>,
}

impl Graph {
    pub fn new(project: &Project) -> Graph {
        let items = &project.items;
        let mut by_id = HashMap::new();
        let mut copies = Vec::new();
        let mut shared = HashMap::new();
        for (i, it) in items.iter().enumerate() {
            if !it.id.is_empty() {
                match by_id.entry(it.id.clone()) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(i);
                    }
                    std::collections::hash_map::Entry::Occupied(e) => {
                        copies.push(i);
                        shared.entry(*e.get()).or_insert(i);
                        shared.insert(i, *e.get());
                    }
                }
            }
        }
        let mut outgoing = vec![Vec::new(); items.len()];
        let mut incoming = vec![Vec::new(); items.len()];
        for (i, it) in items.iter().enumerate() {
            for (li, l) in it.links.iter().enumerate() {
                // A link into another project is not an edge of this graph (see `Cross`).
                if !is_local(project, l) {
                    continue;
                }
                if let Some(&t) = by_id.get(&l.target) {
                    outgoing[i].push(Edge {
                        other: t,
                        link: li,
                        outgoing: true,
                    });
                    incoming[t].push(Edge {
                        other: i,
                        link: li,
                        outgoing: false,
                    });
                }
            }
        }
        let mut unique_values: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, it) in items.iter().enumerate() {
            if let Some(def) = project.model.item_type(&it.item_type) {
                for f in def.fields.iter().filter(|f| f.unique) {
                    if let Some(v) = it.fields.get(&f.name) {
                        unique_values.entry(value_text(v)).or_default().push(i);
                    }
                }
            }
        }
        Graph {
            by_id,
            copies,
            shared,
            outgoing,
            incoming,
            unique_values,
            sorted_ids: std::sync::OnceLock::new(),
            in_id_order: std::sync::OnceLock::new(),
        }
    }

    /// Whether item `i` has the id of an earlier item ([`Graph::copies`]).
    pub fn is_copy(&self, i: usize) -> bool {
        self.copies.binary_search(&i).is_ok()
    }

    /// Whether item `i` has an id that another item has too.
    pub fn shares_id(&self, i: usize) -> bool {
        self.shared.contains_key(&i)
    }

    /// Another item with the id of item `i`, the first of them where `i` is not.
    pub fn other_with_id(&self, i: usize) -> Option<usize> {
        self.shared.get(&i).copied()
    }

    /// Whether the id of item `i` stands for it and nothing else: a UUID that no other item
    /// of the project has. What tyr writes for the user to name an item (`check --fix`, a new
    /// link or reference) is such an id: any other would name another item, or none, once
    /// the ids are put right.
    pub fn sound_id(&self, items: &[Item], i: usize) -> bool {
        !self.shares_id(i) && uuid::Uuid::parse_str(&items[i].id).is_ok()
    }

    /// Whether `key` names another item than `me`: it is a unique value or the id of one, or,
    /// written in hex digits, the start of an id.
    pub fn names_another(&self, items: &[Item], key: &str, me: usize) -> bool {
        #[cfg(test)]
        crate::growth::step();
        let hex = key.len() >= 4 && key.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        let ids = self.by_id.get(key).filter(|&&i| i != me).is_some();
        let values = (self.unique_values.get(key)).is_some_and(|v| v.iter().any(|&i| i != me));
        let starts = hex.then(|| key.to_lowercase());
        let start = |s: String| {
            let holds = |(i, it): (usize, &Item)| i != me && it.id.starts_with(&s);
            items.iter().enumerate().any(holds)
        };
        ids || values || starts.is_some_and(start)
    }

    /// The item `id` (or a unique prefix) means where it is only read or shown: the first,
    /// where several have it. A key or a short id is found without a look at every item: a
    /// report asks it for each of its findings.
    pub fn first_with_id(&self, items: &[Item], id: &str) -> Option<usize> {
        if let Some(&i) = self.by_id.get(id) {
            #[cfg(test)]
            crate::growth::step();
            return Some(i);
        }
        if id.len() >= 8 {
            let ordered = self.in_id_order.get_or_init(|| {
                let mut all: Vec<usize> = self.by_id.values().copied().collect();
                all.sort_unstable_by(|&a, &b| items[a].id.cmp(&items[b].id));
                all
            });
            let at = ordered.partition_point(|&i| {
                #[cfg(test)]
                crate::growth::step();
                items[i].id.as_str() < id
            });
            let mut found = (ordered[at..].iter()).take_while(|&&i| items[i].id.starts_with(id));
            if let (Some(&i), None) = (found.next(), found.next()) {
                return Some(i);
            }
        }
        self.resolve(items, id).ok()
    }

    /// The refusal of item `i` by its id, when several items have it: the id names none of
    /// them, and an edit finds the first in the file.
    pub fn shared_id(&self, items: &[Item], i: usize) -> Option<crate::Error> {
        if self.copies.is_empty() {
            return None;
        }
        let id = &items[i].id;
        let holders: Vec<String> = (items.iter().filter(|it| it.id == *id))
            .map(Item::location)
            .collect();
        (!id.is_empty() && holders.len() > 1).then(|| {
            crate::err!(
                Ambiguous,
                "'{}' is the id of {} items: {} (see `tyr check`)",
                items[i].short_id(),
                holders.len(),
                holders.join(", ")
            )
        })
    }

    /// The items' ids, sorted for telling an id or a short id in text (autolinks skip
    /// them); made once, when first asked for.
    pub fn sorted_ids(&self) -> &crate::autolink::Ids {
        (self.sorted_ids)
            .get_or_init(|| crate::autolink::Ids::new(self.by_id.keys().map(String::as_str)))
    }

    /// The link (type name) behind an edge seen from item `from`.
    pub fn link_type<'a>(&self, items: &'a [Item], from: usize, e: &Edge) -> &'a str {
        let src = if e.outgoing { from } else { e.other };
        &items[src].links[e.link].link_type
    }

    /// Edges of `i` in a given direction, judged per link type by the model.
    pub fn neighbours(&self, project: &Project, i: usize, dir: Direction) -> Vec<Edge> {
        let items = &project.items;
        let mut out = Vec::new();
        for e in self.outgoing[i].iter().chain(self.incoming[i].iter()) {
            let (src, dst) = if e.outgoing {
                (i, e.other)
            } else {
                (e.other, i)
            };
            let link = &items[src].links[e.link];
            let d = project.model.direction(
                &link.link_type,
                &items[src].item_type,
                &items[dst].item_type,
            );
            // An outgoing link points in its declared direction; an incoming one points back.
            let edge_dir = if e.outgoing { d } else { flip(d) };
            if edge_dir == dir {
                out.push(*e);
            }
        }
        out
    }

    /// Is `target` reachable from `start` by following outgoing links (optionally of one type)?
    pub fn reaches(&self, items: &[Item], start: usize, target: usize, link: Option<&str>) -> bool {
        self.search(items, start, target, link, true)
    }

    /// Is `start` reachable from `source`, i.e. does `source` reach `start`?
    pub fn reached_by(
        &self,
        items: &[Item],
        start: usize,
        source: usize,
        link: Option<&str>,
    ) -> bool {
        self.search(items, start, source, link, false)
    }

    fn search(
        &self,
        items: &[Item],
        start: usize,
        goal: usize,
        link: Option<&str>,
        forward: bool,
    ) -> bool {
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(n) = queue.pop_front() {
            let edges = if forward {
                &self.outgoing[n]
            } else {
                &self.incoming[n]
            };
            for e in edges {
                if link.is_some_and(|l| self.link_type(items, n, e) != l) {
                    continue;
                }
                if e.other == goal {
                    return true;
                }
                if seen.insert(e.other) {
                    queue.push_back(e.other);
                }
            }
        }
        false
    }

    /// The key (or other unique value) that `reference`, which names no item, was probably
    /// meant to be: the same but for upper and lower case, else at most two letters away.
    /// One with another number is another item, not a slip, and is never offered.
    pub fn near(&self, reference: &str) -> Option<&str> {
        let digits = |s: &str| -> Vec<char> { s.chars().filter(char::is_ascii_digit).collect() };
        let (number, long) = (digits(reference), reference.chars().count());
        let mut keys: Vec<&str> = (self.unique_values.keys())
            .map(String::as_str)
            .filter(|k| k.chars().count().abs_diff(long) <= 2 && digits(k) == number)
            .collect();
        keys.sort_unstable();
        crate::diagnostic::did_you_mean(reference, &keys)
    }

    /// Resolve a reference given on the command line: full id, value of a unique field, or a
    /// unique id prefix; an id that several items have is refused ([`Graph::shared_id`]).
    pub fn resolve(&self, items: &[Item], reference: &str) -> Result<usize> {
        let r = reference.trim();
        if r.is_empty() {
            bail!(InvalidInput, "empty item reference");
        }
        let canon = crate::scan::canonical_id(r);
        let one = |i: usize| self.shared_id(items, i).map_or(Ok(i), Err);
        if let Some(&i) = self.by_id.get(&canon) {
            return one(i);
        }
        if let Some(v) = self.unique_values.get(r) {
            #[cfg(test)]
            crate::growth::step();
            if v.len() == 1 {
                return Ok(v[0]);
            }
            bail!(
                Ambiguous,
                "'{r}' is used by {} items: {}",
                v.len(),
                v.iter()
                    .map(|&i| describe(&items[i]))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let lower = r.to_lowercase();
        let matches: Vec<usize> = self
            .by_id
            .iter()
            .filter(|(id, _)| {
                #[cfg(test)]
                crate::growth::step();
                id.starts_with(&lower) || id.replace('-', "").starts_with(&lower)
            })
            .map(|(_, &i)| i)
            .collect();
        match matches.len() {
            0 => bail!(
                NotFound,
                "no item matches '{r}'{}",
                (self.near(r)).map_or(String::new(), |k| format!("; did you mean '{k}'?"))
            ),
            1 => one(matches[0]),
            n => {
                let mut m = matches;
                m.sort();
                bail!(
                    Ambiguous,
                    "'{r}' matches {n} items; give more characters: {}",
                    m.iter()
                        .take(10)
                        .map(|&i| describe(&items[i]))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        }
    }
}

/// Whether a link stays inside its project: it names no project, or its own.
pub fn is_local(project: &Project, link: &crate::scan::Link) -> bool {
    match &link.project {
        None => true,
        Some(p) => project.model.id.as_deref() == Some(p.as_str()),
    }
}

/// An item of the opened project or of one of its externals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemRef {
    /// 0 for the opened project, `k` for its external number `k - 1`.
    pub project: usize,
    /// Index in that project's items.
    pub item: usize,
}

/// An index into the opened project's items.
impl From<usize> for ItemRef {
    fn from(item: usize) -> ItemRef {
        ItemRef::local(item)
    }
}

impl ItemRef {
    pub fn local(item: usize) -> ItemRef {
        ItemRef { project: 0, item }
    }
    pub fn is_local(&self) -> bool {
        self.project == 0
    }
}

/// One loaded project of a [`World`].
#[derive(Clone, Copy)]
pub struct Member<'a> {
    /// Shared, so that a query can hold it while it runs; so is the graph.
    pub project: &'a std::sync::Arc<Project>,
    pub graph: &'a std::sync::Arc<Graph>,
}

/// Links that cross from one project into another.
#[derive(Debug, Default)]
pub struct Cross {
    /// For each source item: (index of the link in its `links`, the target).
    pub outgoing: HashMap<ItemRef, Vec<(usize, ItemRef)>>,
    /// For each target item: (the source, index of the link in the source's `links`).
    pub incoming: HashMap<ItemRef, Vec<(ItemRef, usize)>>,
}

impl Cross {
    /// `ids[k]` and `members[k]` describe project `k` (0: the opened one); a project that
    /// is not loaded is `None`.
    pub fn new(ids: &[Option<&str>], members: &[Option<Member>]) -> Cross {
        let mut cross = Cross::default();
        for (k, m) in members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (i, it) in m.project.items.iter().enumerate() {
                for (li, l) in it.links.iter().enumerate() {
                    if is_local(m.project, l) {
                        continue;
                    }
                    let Some(p) = ids.iter().position(|id| *id == l.project.as_deref()) else {
                        continue;
                    };
                    let Some(&t) = members[p].and_then(|pm| pm.graph.by_id.get(&l.target)) else {
                        continue;
                    };
                    let (src, dst) = (
                        ItemRef {
                            project: k,
                            item: i,
                        },
                        ItemRef {
                            project: p,
                            item: t,
                        },
                    );
                    cross.outgoing.entry(src).or_default().push((li, dst));
                    cross.incoming.entry(dst).or_default().push((src, li));
                }
            }
        }
        cross
    }
}

/// An edge between two items of a [`World`], seen from one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldEdge {
    pub other: ItemRef,
    /// The item the link is written on, and the link's index there.
    pub source: ItemRef,
    pub link: usize,
    /// True if the link is written on the item the edge is seen from.
    pub outgoing: bool,
}

/// The opened project together with its external projects: what links may reach.
pub struct World<'a> {
    /// Project ids; `ids[0]` is the opened project's, if it has one.
    pub ids: Vec<Option<&'a str>>,
    pub members: Vec<Option<Member<'a>>>,
    /// Why a project that is not loaded is unavailable.
    pub problems: Vec<Option<&'a str>>,
    /// The version the opened project's model names of a loaded project, and what the copy
    /// is against it (ADR 0058).
    pub versions: Vec<Option<&'a crate::api::version::named::NamedVersion>>,
    pub cross: &'a Cross,
    /// Where the answers of queries are kept for this state; none for a world made on its
    /// own, whose queries run each time.
    pub queries: Option<&'a crate::query::Memo>,
}

impl<'a> World<'a> {
    /// A project on its own, with no externals.
    pub fn single(
        project: &'a std::sync::Arc<Project>,
        graph: &'a std::sync::Arc<Graph>,
    ) -> World<'a> {
        static NONE: std::sync::OnceLock<Cross> = std::sync::OnceLock::new();
        World {
            ids: vec![project.model.id.as_deref()],
            members: vec![Some(Member { project, graph })],
            problems: vec![None],
            versions: vec![None],
            cross: NONE.get_or_init(Cross::default),
            queries: None,
        }
    }

    /// The opened project.
    pub fn own(&self) -> Member<'a> {
        self.members[0].expect("the opened project is loaded")
    }

    /// The project with this id, if it is part of the world (loaded or not).
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|i| *i == Some(id))
    }

    /// Whether the copy of project `k` is another version than the model names, as far as
    /// can be told ([`NamedVersion::first_get_it`]): `external-version-differs` says so once.
    ///
    /// [`NamedVersion::first_get_it`]: crate::api::version::named::NamedVersion::first_get_it
    pub fn other_version(&self, k: usize) -> bool {
        (self.versions.get(k).copied().flatten()).is_some_and(|v| v.first_get_it())
    }

    /// Whether the copy of project `k` is not known to be the version the model names: another
    /// one, or not compared. What is counted by it may be otherwise in that version.
    pub fn version_in_doubt(&self, k: usize) -> bool {
        (self.versions.get(k).copied().flatten())
            .is_some_and(|v| v.copy != crate::api::version::named::CopyIs::Same)
    }

    pub fn member(&self, k: usize) -> Option<Member<'a>> {
        self.members.get(k).copied().flatten()
    }

    pub fn item(&self, r: ItemRef) -> &'a Item {
        &self.members[r.project]
            .expect("a ref to a loaded project")
            .project
            .items[r.item]
    }

    /// The type of `r` as the model of project `seen_from` names it.
    pub fn type_name(&self, r: ItemRef, seen_from: usize) -> String {
        let t = &self.item(r).item_type;
        if r.project == seen_from {
            t.clone()
        } else {
            crate::model::qualified(self.ids[r.project].unwrap_or(""), t)
        }
    }

    pub fn link(&self, e: &WorldEdge) -> &'a crate::scan::Link {
        &self.item(e.source).links[e.link]
    }

    /// Every edge of `r`: inside its project and across projects.
    pub fn edges(&self, r: ItemRef) -> Vec<WorldEdge> {
        let mut out = Vec::new();
        if let Some(m) = self.member(r.project) {
            for e in &m.graph.outgoing[r.item] {
                out.push(WorldEdge {
                    other: ItemRef {
                        project: r.project,
                        item: e.other,
                    },
                    source: r,
                    link: e.link,
                    outgoing: true,
                });
            }
            for e in &m.graph.incoming[r.item] {
                let src = ItemRef {
                    project: r.project,
                    item: e.other,
                };
                out.push(WorldEdge {
                    other: src,
                    source: src,
                    link: e.link,
                    outgoing: false,
                });
            }
        }
        for &(link, other) in self.cross.outgoing.get(&r).into_iter().flatten() {
            out.push(WorldEdge {
                other,
                source: r,
                link,
                outgoing: true,
            });
        }
        for &(src, link) in self.cross.incoming.get(&r).into_iter().flatten() {
            out.push(WorldEdge {
                other: src,
                source: src,
                link,
                outgoing: false,
            });
        }
        out
    }

    /// The direction of an edge seen from the item it was listed for, judged by the model
    /// of the project the link is written in.
    pub fn direction(&self, from: ItemRef, e: &WorldEdge) -> Direction {
        let (src, dst) = if e.outgoing {
            (from, e.other)
        } else {
            (e.other, from)
        };
        let model = &self.members[src.project].expect("loaded").project.model;
        let d = model.direction(
            &self.link(e).link_type,
            &self.item(src).item_type,
            &self.type_name(dst, src.project),
        );
        if e.outgoing { d } else { flip(d) }
    }

    /// Edges of `r` in a direction, inside its project and across projects.
    pub fn neighbours(&self, r: ItemRef, dir: Direction) -> Vec<WorldEdge> {
        self.edges(r)
            .into_iter()
            .filter(|e| self.direction(r, e) == dir)
            .collect()
    }
}

/// Calls back with each item directly below the one given ([`tree_roots`]).
pub type Below<'a> = dyn Fn(usize, &mut dyn FnMut(usize)) + 'a;

/// The roots of a trace tree of the items `shown`, given in the order the tree lists them
/// (each an index below `n`), for the trees of both UIs: those no shown item has below it
/// (`down` calls back with each item directly below one), then the first of each circle of
/// links that none of these reaches, so that every item shown is in the tree. An item that
/// only hangs below a circle is no root, and a link from an item to itself does not count.
pub fn tree_roots(n: usize, shown: &[usize], down: &Below) -> Vec<usize> {
    let mut is_shown = vec![false; n];
    for &i in shown {
        is_shown[i] = true;
    }
    let mut has_up = vec![false; n];
    for &i in shown {
        down(i, &mut |c| has_up[c] |= c != i);
    }
    let reach = |seen: &mut Vec<bool>, from: usize| {
        seen[from] = true;
        let mut stack = vec![from];
        while let Some(i) = stack.pop() {
            down(i, &mut |c| {
                if is_shown[c] && !seen[c] {
                    seen[c] = true;
                    stack.push(c);
                }
            });
        }
    };
    let mut order: Vec<usize> = shown.iter().copied().filter(|&i| !has_up[i]).collect();
    let tops = order.len();
    order.extend_from_slice(shown);
    let mut roots = Vec::new();
    let mut seen = vec![false; n];
    for i in order {
        if !seen[i] {
            roots.push(i);
            reach(&mut seen, i);
        }
    }
    // More than those with nothing above them: circles, and what hangs below one. Of these
    // none reaches one taken after it, so going back over them leaves out those that only
    // hang below a later one.
    if roots.len() > tops + 1 {
        let (mut below, mut first) = (vec![false; n], vec![false; n]);
        for &i in roots.iter().rev() {
            if !below[i] {
                first[i] = true;
                reach(&mut below, i);
            }
        }
        roots.retain(|&i| first[i]);
    }
    roots
}

pub fn flip(d: Direction) -> Direction {
    match d {
        Direction::Up => Direction::Down,
        Direction::Down => Direction::Up,
    }
}

fn describe(it: &Item) -> String {
    format!("{} ({}, {})", it.short_id(), it.item_type, it.location())
}

/// A field value as plain text (strings without quotes).
pub fn value_text(v: &serde_json::Value) -> String {
    if let Some(link) = crate::model::WebLink::from_json(v) {
        return link.text();
    }
    match v {
        serde_json::Value::String(s) => s.clone(),
        // A multiple field, as it is written.
        serde_json::Value::Array(a) => a.iter().map(value_text).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// An item's human-readable key: its field `key` (always unique), else the first unique
/// field it has.
pub fn item_key(project: &Project, it: &Item) -> Option<String> {
    key_in(&project.model, it)
}

/// [`item_key`] by the model alone.
pub fn key_in(model: &crate::model::Model, it: &Item) -> Option<String> {
    let def = model.item_type(&it.item_type)?;
    if let Some(v) = it.fields.get("key").filter(|_| def.field("key").is_some()) {
        return Some(value_text(v));
    }
    def.fields
        .iter()
        .filter(|f| f.unique)
        .find_map(|f| it.fields.get(&f.name).map(value_text))
}

/// The built-in property `key`: the item's key, else its short id. A key stands in for the
/// id wherever an item is named, shown or selected.
pub fn key_or_short(project: &Project, it: &Item) -> String {
    item_key(project, it).unwrap_or_else(|| it.short_id().to_string())
}

/// [`key_or_short`], but the short id when another item of the project has the same key
/// (a duplicate that `check` reports): a name that finds one item.
pub fn unique_name(project: &Project, graph: &Graph, it: &Item) -> String {
    match item_key(project, it) {
        Some(k) if graph.unique_values.get(&k).is_none_or(|v| v.len() < 2) => k,
        _ => it.short_id().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="a55a26ce-0fcf-4086-b84d-4ca7e3f8eab1" type="unittest">
    /// The item a name means where it is only shown: by its id, the first where two have it;
    /// by a prefix of 8 or more characters that one id has, before a key that reads the
    /// same; by its key, also one shorter than 8; nothing for a prefix two ids have, a key
    /// two items have and a name nobody has.
    /// <tyr-link type="verifies" target="396137ba-c69b-4aed-b86a-7c9e4dab008b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_find_their_item() {
        let d = tempfile::tempdir().unwrap();
        let ids = [
            ("aaaaaaaa-0000-4000-8000-000000000001", "K-1"),
            ("aaaaaaaa-0000-4000-8000-000000000002", "bbbbbbbb"),
            ("bbbbbbbb-0000-4000-8000-000000000003", "LONG-KEY-3"),
            ("cccccccc-0000-4000-8000-000000000004", "twice"),
            ("dddddddd-0000-4000-8000-000000000005", "twice"),
            ("dddddddd-0000-4000-8000-000000000005", "K-6"),
        ];
        let text: String = (ids.iter())
            .map(|(id, key)| {
                format!("<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\">\nText.\n</tyr-item>\n\n")
            })
            .collect();
        let model =
            "items:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n";
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
        let find = |name: &str| ws.graph().first_with_id(&ws.project().items, name);
        for (name, want) in [
            (ids[1].0, Some(1)),
            ("aaaaaaaa-0000-4000-8000-000000000002", Some(1)),
            ("aaaaaaaa", None),
            ("aaaaaaaa-0000-4000-8000-00000000000", None),
            ("K-1", Some(0)),
            ("bbbbbbbb", Some(2)),
            ("LONG-KEY-3", Some(2)),
            ("cccccccc", Some(3)),
            ("dddddddd", Some(4)),
            (ids[5].0, Some(4)),
            ("K-6", Some(5)),
            ("twice", None),
            ("zzzzzzzz-nobody", None),
        ] {
            assert_eq!(find(name), want, "{name}");
        }
    }

    /// <tyr-item id="c244bba1-6246-447f-bbf5-18215edc49d4" type="unittest">
    /// The roots of a trace tree, over small graphs: items with nothing shown above them,
    /// then the first of each circle of links nothing else reaches, in the order given; an
    /// item or a circle that hangs below a circle is no root, wherever it is listed, nor
    /// does a link to itself keep an item from being one; every item shown is reached.
    /// <tyr-link type="verifies" target="01d3d017-7030-4914-92ed-b18fc00fa541"></tyr-link>
    /// <tyr-link type="verifies" target="d72195a8-d16e-4ef7-bab2-9fb273c2708c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_roots_reach_every_item() {
        // What is shown, in order; the links (above, below); the roots.
        type Case<'a> = (&'a [usize], &'a [(usize, usize)], &'a [usize]);
        let cases: &[Case] = &[
            (&[], &[], &[]),
            (&[0, 1, 2], &[(0, 1), (1, 2)], &[0]),
            // Two that refine each other, in either order, and below an ordinary root.
            (&[0, 1], &[(0, 1), (1, 0)], &[0]),
            (&[1, 0], &[(0, 1), (1, 0)], &[1]),
            (&[0, 1, 2], &[(0, 1), (1, 2), (2, 1)], &[0]),
            // The ordinary roots come first.
            (&[0, 1, 2], &[(0, 1), (1, 0)], &[2, 0]),
            // An item below a circle and listed before it; a circle below another.
            (&[0, 1, 2], &[(1, 2), (2, 1), (2, 0)], &[1]),
            (
                &[0, 1, 2, 3],
                &[(0, 1), (1, 0), (2, 3), (3, 2), (2, 0)],
                &[2],
            ),
            (&[0, 1, 2, 3], &[(0, 1), (1, 0), (2, 3), (3, 2)], &[0, 2]),
            (&[0, 1], &[(0, 0), (0, 1)], &[0]),
            // The item above a circle hidden, and one of the circle hidden.
            (&[1, 2], &[(0, 1), (1, 2), (2, 1)], &[1]),
            (&[0, 2], &[(0, 1), (1, 2), (2, 0)], &[2]),
        ];
        for (shown, links, want) in cases {
            let down = |i: usize, each: &mut dyn FnMut(usize)| {
                (links.iter().filter(|(a, _)| *a == i)).for_each(|(_, b)| each(*b));
            };
            let roots = tree_roots(4, shown, &down);
            assert_eq!(&roots, want, "{shown:?} {links:?}");
            let mut reached = roots.clone();
            let mut at = 0;
            while at < reached.len() {
                down(reached[at], &mut |c| {
                    if shown.contains(&c) && !reached.contains(&c) {
                        reached.push(c);
                    }
                });
                at += 1;
            }
            assert_eq!(reached.len(), shown.len(), "{shown:?} {links:?}");
        }
    }
}
