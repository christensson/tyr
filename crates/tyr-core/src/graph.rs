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
    pub outgoing: Vec<Vec<Edge>>,
    pub incoming: Vec<Vec<Edge>>,
    /// Values of unique fields: (field name, value) -> items.
    pub unique_values: HashMap<String, Vec<usize>>,
}

impl Graph {
    pub fn new(project: &Project) -> Graph {
        let items = &project.items;
        let mut by_id = HashMap::new();
        for (i, it) in items.iter().enumerate() {
            if !it.id.is_empty() {
                by_id.entry(it.id.clone()).or_insert(i);
            }
        }
        let mut outgoing = vec![Vec::new(); items.len()];
        let mut incoming = vec![Vec::new(); items.len()];
        for (i, it) in items.iter().enumerate() {
            for (li, l) in it.links.iter().enumerate() {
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
            outgoing,
            incoming,
            unique_values,
        }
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

    /// Resolve a reference given on the command line: full id, value of a unique field, or a
    /// unique id prefix.
    pub fn resolve(&self, items: &[Item], reference: &str) -> Result<usize> {
        let r = reference.trim();
        if r.is_empty() {
            bail!(InvalidInput, "empty item reference");
        }
        let canon = crate::scan::canonical_id(r);
        if let Some(&i) = self.by_id.get(&canon) {
            return Ok(i);
        }
        if let Some(v) = self.unique_values.get(r) {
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
            .filter(|(id, _)| id.starts_with(&lower) || id.replace('-', "").starts_with(&lower))
            .map(|(_, &i)| i)
            .collect();
        match matches.len() {
            0 => bail!(NotFound, "no item matches '{r}'"),
            1 => Ok(matches[0]),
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
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Value of the first unique field an item has, used as its human-readable key.
pub fn item_key(project: &Project, it: &Item) -> Option<String> {
    let def = project.model.item_type(&it.item_type)?;
    def.fields
        .iter()
        .filter(|f| f.unique)
        .find_map(|f| it.fields.get(&f.name).map(value_text))
}
