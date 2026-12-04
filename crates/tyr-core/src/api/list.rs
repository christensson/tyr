//! Read commands: `tyr list`, `tyr show`, `tyr trace`.

use std::collections::{BTreeMap, HashSet};

use crate::{Result, bail};
use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace, split_field};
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
    /// Include each item's fields, text and outgoing links, so that one call gives a client
    /// everything (`show` adds incoming links).
    #[serde(default)]
    pub full: bool,
    /// Only items in these files or directories (or matching these globs), relative to the
    /// current directory (for MCP: the project root).
    #[serde(default)]
    pub paths: Vec<String>,
    /// Include obsolete items (left out by default, unless the query uses `obsolete`).
    #[serde(default)]
    pub obsolete: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ListResult {
    pub items: Vec<ListItem>,
    /// The paths that limited the list, project-relative, when any did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ListItem {
    #[serde(flatten)]
    pub summary: ItemSummary,
    /// Present with `full`.
    #[serde(flatten)]
    pub detail: Option<ItemDetail>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ItemDetail {
    pub fields: BTreeMap<String, serde_json::Value>,
    pub data: String,
    pub links: Vec<LinkRef>,
}

/// A link as written: its type and target id.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkRef {
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
}

pub fn list(ws: &Workspace, args: &ListArgs) -> Result<ListResult> {
    let p = &ws.project();
    for t in &args.types {
        if p.model.item_type(t).is_none() {
            bail!(
                InvalidInput,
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
        Some(r) => Some(ws.resolve(r)?),
        None => None,
    };
    let scope = Scope::resolve(ws, &args.paths)?;
    let query = args.query.as_deref().filter(|q| !q.trim().is_empty());
    let with_obsolete = args.obsolete || query.is_some_and(mentions_obsolete);
    let mut candidates: Vec<usize> = (0..p.items.len())
        .filter(|&i| {
            let it = &p.items[i];
            (with_obsolete || !it.obsolete)
                && scope.contains(&it.file)
                && (args.types.is_empty() || args.types.contains(&it.item_type))
                && fields.iter().all(|(k, v)| match (it.fields.get(k), v) {
                    (Some(have), Some(want)) => value_text(have) == *want,
                    (Some(_), None) => true,
                    (None, _) => false,
                })
                && linked.is_none_or(|l| {
                    ws.graph().outgoing[i]
                        .iter()
                        .chain(ws.graph().incoming[i].iter())
                        .any(|e| e.other == l)
                })
        })
        .collect();
    if let Some(q) = query {
        candidates = Query::compile(q)?.filter(p, ws.graph(), &candidates)?;
    }
    Ok(ListResult {
        scope: (!scope.is_all()).then(|| scope.labels().to_vec()),
        items: candidates
            .into_iter()
            .map(|i| {
                let it = ws.item(i);
                ListItem {
                    summary: ws.summary(i),
                    detail: args.full.then(|| ItemDetail {
                        fields: it.fields.clone(),
                        data: it.data.clone(),
                        links: it
                            .links
                            .iter()
                            .map(|l| LinkRef {
                                link_type: l.link_type.clone(),
                                target: l.target.clone(),
                            })
                            .collect(),
                    }),
                }
            })
            .collect(),
    })
}

/// Whether a CEL query uses the `obsolete` variable (then it decides about obsolete items).
pub fn mentions_obsolete(query: &str) -> bool {
    let b = query.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    query.match_indices("obsolete").any(|(i, m)| {
        (i == 0 || !ident(b[i - 1]) && b[i - 1] != b'.' && b[i - 1] != b'"' && b[i - 1] != b'\'')
            && b.get(i + m.len()).is_none_or(|&c| !ident(c))
    })
}

// ---------------------------------------------------------------------------------------------
// show

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ShowArgs {
    /// Item id, unique id prefix, or value of a unique field such as a requirement key.
    pub item: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkView {
    #[serde(rename = "type")]
    pub link_type: String,
    /// The linked item, or `None` if the target does not exist.
    pub item: Option<ItemSummary>,
    /// Target id as written (for dangling links).
    pub target: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ShowResult {
    #[serde(flatten)]
    pub summary: ItemSummary,
    pub fields: BTreeMap<String, serde_json::Value>,
    pub data: String,
    pub links_out: Vec<LinkView>,
    pub links_in: Vec<LinkView>,
}

pub fn show(ws: &Workspace, args: &ShowArgs) -> Result<ShowResult> {
    let i = ws.resolve(&args.item)?;
    Ok(show_index(ws, i))
}

pub fn show_index(ws: &Workspace, i: usize) -> ShowResult {
    let it = ws.item(i);
    let g = &ws.graph();
    let links_out = it
        .links
        .iter()
        .map(|l| LinkView {
            link_type: l.link_type.clone(),
            item: g.by_id.get(&l.target).map(|&t| ws.summary(t)),
            target: l.target.clone(),
        })
        .collect();
    let links_in = g.incoming[i]
        .iter()
        .map(|e| LinkView {
            link_type: g.link_type(&ws.project().items, i, e).to_string(),
            item: Some(ws.summary(e.other)),
            target: it.id.clone(),
        })
        .collect();
    ShowResult {
        summary: ws.summary(i),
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
    /// Also follow links to obsolete items (left out by default).
    #[serde(default)]
    pub obsolete: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct TraceResult {
    pub item: ItemSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Vec<TraceNode>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downstream: Option<Vec<TraceNode>>,
}

pub fn trace(ws: &Workspace, args: &TraceArgs) -> Result<TraceResult> {
    let i = ws.resolve(&args.item)?;
    for l in &args.link {
        if !ws.project().model.has_link(l) {
            bail!(InvalidInput, "unknown link type '{l}'");
        }
    }
    let (up, down) = match (args.up, args.down) {
        (false, false) => (true, true),
        other => other,
    };
    let walk = |dir| {
        let mut path = HashSet::from([i]);
        walk(ws, i, dir, args, 1, &mut path)
    };
    Ok(TraceResult {
        item: ws.summary(i),
        upstream: up.then(|| walk(Direction::Up)),
        downstream: down.then(|| walk(Direction::Down)),
    })
}

fn walk(
    ws: &Workspace,
    i: usize,
    dir: Direction,
    args: &TraceArgs,
    depth: usize,
    path: &mut HashSet<usize>,
) -> Vec<TraceNode> {
    if args.depth.is_some_and(|d| depth > d) {
        return Vec::new();
    }
    let items = &ws.project().items;
    let mut edges: Vec<Edge> = ws.graph().neighbours(ws.project(), i, dir);
    edges.sort_by_key(|e| (items[e.other].file.clone(), items[e.other].line));
    let mut out = Vec::new();
    for e in edges {
        let link = ws.graph().link_type(items, i, &e).to_string();
        if !args.link.is_empty() && !args.link.contains(&link) {
            continue;
        }
        if items[e.other].obsolete && !args.obsolete {
            continue;
        }
        let cycle = path.contains(&e.other);
        let children = if cycle {
            Vec::new()
        } else {
            path.insert(e.other);
            let c = walk(ws, e.other, dir, args, depth + 1, path);
            path.remove(&e.other);
            c
        };
        out.push(TraceNode {
            link,
            outgoing: e.outgoing,
            item: ws.summary(e.other),
            cycle,
            children,
        });
    }
    out
}
