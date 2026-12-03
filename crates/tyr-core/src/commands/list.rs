//! Read commands: `tyr list`, `tyr show`, `tyr trace`.

use std::collections::{BTreeMap, HashSet};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Session, split_field};
use crate::graph::{Edge, value_text};
use crate::model::Direction;
use crate::query::Query;

// ---------------------------------------------------------------------------------------------
// list

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ListArgs {
    /// CEL expression, e.g. `type == "sw_req" && asil in ["C", "D"]` or
    /// `reaches("REQ-SYS-1", "refines")`.
    #[serde(default)]
    pub query: Option<String>,
    /// Only items of these types.
    #[serde(default, rename = "type")]
    pub types: Vec<String>,
    /// Only items with this field (`name`) or field value (`name=value`). All must match.
    #[serde(default)]
    pub field: Vec<String>,
    /// Only items with a direct link, in either direction, to this item (id, id prefix or
    /// unique field value).
    #[serde(default)]
    pub linked_to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListResult {
    pub items: Vec<ItemSummary>,
}

pub fn list(session: &Session, args: &ListArgs) -> Result<ListResult> {
    let p = &session.project;
    for t in &args.types {
        if p.model.item_type(t).is_none() {
            bail!(
                "unknown item type '{t}' (the model defines: {})",
                p.model
                    .items
                    .iter()
                    .map(|i| i.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let fields: Vec<(String, Option<String>)> = args
        .field
        .iter()
        .map(|f| match split_field(f) {
            Ok((k, v)) => (k, Some(v)),
            Err(_) => (f.trim().to_string(), None),
        })
        .collect();
    let linked = match &args.linked_to {
        Some(r) => Some(session.resolve(r)?),
        None => None,
    };
    let mut candidates: Vec<usize> = (0..p.items.len())
        .filter(|&i| {
            let it = &p.items[i];
            (args.types.is_empty() || args.types.contains(&it.item_type))
                && fields.iter().all(|(k, v)| match (it.fields.get(k), v) {
                    (Some(have), Some(want)) => value_text(have) == *want,
                    (Some(_), None) => true,
                    (None, _) => false,
                })
                && linked.is_none_or(|l| {
                    session.graph.outgoing[i]
                        .iter()
                        .chain(session.graph.incoming[i].iter())
                        .any(|e| e.other == l)
                })
        })
        .collect();
    if let Some(q) = args.query.as_deref().filter(|q| !q.trim().is_empty()) {
        candidates = Query::compile(q)?.filter(p, &session.graph, &candidates)?;
    }
    Ok(ListResult {
        items: candidates.into_iter().map(|i| session.summary(i)).collect(),
    })
}

// ---------------------------------------------------------------------------------------------
// show

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ShowArgs {
    /// Item id, unique id prefix, or value of a unique field such as a requirement key.
    pub item: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    #[serde(rename = "type")]
    pub link_type: String,
    /// The linked item, or `None` if the target does not exist.
    pub item: Option<ItemSummary>,
    /// Target id as written (for dangling links).
    pub target: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShowResult {
    #[serde(flatten)]
    pub summary: ItemSummary,
    pub fields: BTreeMap<String, serde_json::Value>,
    pub data: String,
    pub links_out: Vec<LinkView>,
    pub links_in: Vec<LinkView>,
}

pub fn show(session: &Session, args: &ShowArgs) -> Result<ShowResult> {
    let i = session.resolve(&args.item)?;
    Ok(show_index(session, i))
}

pub fn show_index(session: &Session, i: usize) -> ShowResult {
    let it = session.item(i);
    let g = &session.graph;
    let links_out = it
        .links
        .iter()
        .map(|l| LinkView {
            link_type: l.link_type.clone(),
            item: g.by_id.get(&l.target).map(|&t| session.summary(t)),
            target: l.target.clone(),
        })
        .collect();
    let links_in = g.incoming[i]
        .iter()
        .map(|e| LinkView {
            link_type: g.link_type(&session.project.items, i, e).to_string(),
            item: Some(session.summary(e.other)),
            target: it.id.clone(),
        })
        .collect();
    ShowResult {
        summary: session.summary(i),
        fields: it.fields.clone(),
        data: it.data.clone(),
        links_out,
        links_in,
    }
}

// ---------------------------------------------------------------------------------------------
// trace

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct TraceArgs {
    /// Item id, unique id prefix, or value of a unique field.
    pub item: String,
    /// Only follow upstream links.
    #[serde(default)]
    pub up: bool,
    /// Only follow downstream links.
    #[serde(default)]
    pub down: bool,
    /// Maximum depth (unlimited when not given).
    #[serde(default)]
    pub depth: Option<usize>,
    /// Only follow these link types.
    #[serde(default)]
    pub link: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceNode {
    pub link: String,
    /// True if the link is written on the parent node (parent → child).
    pub outgoing: bool,
    pub item: ItemSummary,
    /// The item already appears on the path to this node; its links are not followed again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cycle: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TraceNode>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceResult {
    pub item: ItemSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Vec<TraceNode>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downstream: Option<Vec<TraceNode>>,
}

pub fn trace(session: &Session, args: &TraceArgs) -> Result<TraceResult> {
    let i = session.resolve(&args.item)?;
    for l in &args.link {
        if !session.project.model.has_link(l) {
            bail!("unknown link type '{l}'");
        }
    }
    let (up, down) = match (args.up, args.down) {
        (false, false) => (true, true),
        other => other,
    };
    let walk = |dir| {
        let mut path = HashSet::from([i]);
        walk(session, i, dir, args, 1, &mut path)
    };
    Ok(TraceResult {
        item: session.summary(i),
        upstream: up.then(|| walk(Direction::Up)),
        downstream: down.then(|| walk(Direction::Down)),
    })
}

fn walk(
    session: &Session,
    i: usize,
    dir: Direction,
    args: &TraceArgs,
    depth: usize,
    path: &mut HashSet<usize>,
) -> Vec<TraceNode> {
    if args.depth.is_some_and(|d| depth > d) {
        return Vec::new();
    }
    let items = &session.project.items;
    let mut edges: Vec<Edge> = session.graph.neighbours(&session.project, i, dir);
    edges.sort_by_key(|e| (items[e.other].file.clone(), items[e.other].line));
    let mut out = Vec::new();
    for e in edges {
        let link = session.graph.link_type(items, i, &e).to_string();
        if !args.link.is_empty() && !args.link.contains(&link) {
            continue;
        }
        let cycle = path.contains(&e.other);
        let children = if cycle {
            Vec::new()
        } else {
            path.insert(e.other);
            let c = walk(session, e.other, dir, args, depth + 1, path);
            path.remove(&e.other);
            c
        };
        out.push(TraceNode {
            link,
            outgoing: e.outgoing,
            item: session.summary(e.other),
            cycle,
            children,
        });
    }
    out
}
