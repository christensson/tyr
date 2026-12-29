//! The text of `tyr trace`, a tree of links in both directions.

use super::*;

impl Text for TraceResult {
    fn text(&self, s: &Styles) -> String {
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
        section(&mut out, "Upstream", &self.upstream);
        section(&mut out, "Downstream", &self.downstream);
        out
    }
}

/// → for a link written in the item at hand, ← for one written in the other item.
pub(super) fn arrow(outgoing: bool) -> &'static str {
    if outgoing { "→" } else { "←" }
}

/// A link that leads nowhere, the same in `show` and `trace`: its target as written and
/// why it is not found.
pub(super) fn broken(target: &str, project: Option<&str>, s: &Styles) -> String {
    format!(
        "{} {}",
        s.id(target),
        match project {
            Some(p) => s.warn(&format!("(not found in project {p})")),
            None => s.err("(missing)"),
        }
    )
}

fn tree(out: &mut String, nodes: &[TraceNode], indent: &str, s: &Styles) {
    for (n, node) in nodes.iter().enumerate() {
        let last = n + 1 == nodes.len();
        let arrow = arrow(node.outgoing);
        out.push_str(&format!(
            "{indent}{} {} {arrow} {}{}\n",
            if last { "└─" } else { "├─" },
            s.link(&node.link),
            match &node.item {
                Some(it) => it.one_line(s),
                None => broken(
                    node.target.as_deref().unwrap_or(""),
                    node.project.as_deref(),
                    s
                ),
            },
            if node.cycle {
                format!(" {}", s.warn("(cycle)"))
            } else {
                String::new()
            } + &review_suffix(s, node.review.as_deref())
        ));
        let child_indent = format!("{indent}{}", if last { "   " } else { "│  " });
        tree(out, &node.children, &child_indent, s);
    }
}
