//! Read commands: `tyr list`, `tyr show`, `tyr trace`.

use std::collections::{BTreeMap, HashSet};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Session, Styles, split_field, terminal_width, truncate};
use crate::graph::{Edge, value_text};
use crate::model::Direction;
use crate::query::Query;

// ---------------------------------------------------------------------------------------------
// list

#[derive(Debug, Clone, Default, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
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

impl ListResult {
    pub fn text(&self, s: &Styles) -> String {
        let rows = &self.items;
        let width = |t: &str| t.chars().count();
        let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(width(t)));
        let kw = rows
            .iter()
            .map(|r| r.key.as_deref().map_or(0, width))
            .max()
            .unwrap_or(0);
        let tw = rows.iter().map(|r| width(&r.item_type)).max().unwrap_or(0);
        let iw = rows.iter().map(|r| width(&r.short_id)).max().unwrap_or(0);
        let lw = rows
            .iter()
            .map(|r| width(&format!("{}:{}", r.file, r.line)))
            .max()
            .unwrap_or(0);
        // Columns: id, key, type, title, location. Only the title is cut to fit a terminal.
        let fixed = iw + 2 + if kw > 0 { kw + 2 } else { 0 } + tw + 2 + 2 + lw;
        let title_w = terminal_width().map(|w| w.saturating_sub(fixed).max(20));
        let mut out = String::new();
        for r in rows {
            let loc = format!("{}:{}", r.file, r.line);
            let key = if kw > 0 {
                let k = r.key.as_deref().unwrap_or("");
                format!("{}{}  ", s.key(k), pad(k, kw))
            } else {
                String::new()
            };
            let title = match title_w {
                Some(w) => {
                    let t = truncate(&r.title, w);
                    format!("{t}{}", pad(&t, w))
                }
                None => r.title.clone(),
            };
            out.push_str(&format!(
                "{}{}  {key}{}{}  {title}  {}\n",
                s.id(&r.short_id),
                pad(&r.short_id, iw),
                s.ty(&r.item_type),
                pad(&r.item_type, tw),
                s.dim(&loc),
            ));
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// show

#[derive(Debug, Clone, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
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

impl ShowResult {
    pub fn text(&self, s: &Styles) -> String {
        let m = &self.summary;
        let mut out = String::new();
        if let Some(k) = &m.key {
            out.push_str(&format!("{}  ", s.key(k)));
        }
        out.push_str(&format!("{}  {}\n", s.id(&m.id), s.ty(&m.item_type)));
        out.push_str(&format!("{}\n", s.dim(&format!("{}:{}", m.file, m.line))));
        if !self.fields.is_empty() {
            let w = self.fields.keys().map(|k| k.len()).max().unwrap_or(0);
            for (k, v) in &self.fields {
                out.push_str(&format!(
                    "  {k}:{} {}\n",
                    " ".repeat(w - k.len()),
                    value_text(v)
                ));
            }
        }
        out.push('\n');
        for l in self.data.lines() {
            out.push_str(&format!("    {l}\n"));
        }
        let section = |out: &mut String, title: &str, links: &[LinkView], arrow: &str| {
            if links.is_empty() {
                return;
            }
            out.push_str(&format!("\n{}\n", s.bold(title)));
            for l in links {
                match &l.item {
                    Some(it) => out.push_str(&format!(
                        "  {} {arrow} {}  {}\n",
                        s.link(&l.link_type),
                        it.one_line(s),
                        s.dim(&format!("{}:{}", it.file, it.line))
                    )),
                    None => out.push_str(&format!(
                        "  {} {arrow} {} {}\n",
                        s.link(&l.link_type),
                        s.id(&l.target),
                        s.err("(missing)")
                    )),
                }
            }
        };
        section(&mut out, "Links out", &self.links_out, "→");
        section(&mut out, "Links in", &self.links_in, "←");
        out
    }
}

// ---------------------------------------------------------------------------------------------
// trace

#[derive(Debug, Clone, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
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

impl TraceResult {
    pub fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{}  {}\n",
            self.item.one_line(s),
            s.dim(&format!("{}:{}", self.item.file, self.item.line))
        ));
        let section = |out: &mut String, name: &str, nodes: &Option<Vec<TraceNode>>| {
            if let Some(nodes) = nodes {
                out.push_str(&format!("{}\n", s.bold(name)));
                if nodes.is_empty() {
                    out.push_str(&format!("  {}\n", s.dim("(none)")));
                }
                tree(out, nodes, "", s);
            }
        };
        section(&mut out, "upstream", &self.upstream);
        section(&mut out, "downstream", &self.downstream);
        out
    }
}

fn tree(out: &mut String, nodes: &[TraceNode], indent: &str, s: &Styles) {
    for (n, node) in nodes.iter().enumerate() {
        let last = n + 1 == nodes.len();
        let arrow = if node.outgoing { "→" } else { "←" };
        out.push_str(&format!(
            "{indent}{} {} {arrow} {}{}\n",
            if last { "└─" } else { "├─" },
            s.link(&node.link),
            node.item.one_line(s),
            if node.cycle {
                format!(" {}", s.warn("(cycle)"))
            } else {
                String::new()
            }
        ));
        let child_indent = format!("{indent}{}", if last { "   " } else { "│  " });
        tree(out, &node.children, &child_indent, s);
    }
}
