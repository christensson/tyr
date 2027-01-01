//! The links whose review stands, each with the commit that recorded it: what both UIs show of
//! an item, or of the project, when they are asked. Nothing is read before, since it reads the
//! history.

use serde::Serialize;

use super::current_marks;
use crate::Result;
use crate::api::history::{Mark, recorded};
use crate::api::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::review::LinkReview;

/// How many links are named; the rest are counted.
pub const SHOWN: usize = 200;

/// What both UIs offer: a section of the item pane, an action.
pub const REVIEWED: &str = "Reviewed links";
/// What Review offers where nothing waits.
pub const SHOW: &str = "Show reviewed links";
/// While the history is read.
pub const READING: &str = "Reading when links were reviewed…";
/// What stands with the links: what a commit does not say.
pub const NOT_WHO: &str = "The commit that recorded each review: it doesn't say who judged.";

/// The links whose review stands, of an item or of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Reviewed {
    /// How many there are, in words, and how many are written in an item changed since.
    pub heading: String,
    /// The first [`SHOWN`]: an item's own, then those to it.
    pub links: Vec<ReviewedLink>,
    /// `and 40 more: …`, when not all are named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewedLink {
    /// The item the link is written in.
    pub item: ItemSummary,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: ItemSummary,
    /// `recorded 2026-12-20 in 9aef1fec, one of 30 links`, or why that is not known. Never a
    /// name.
    pub when: String,
    /// The link goes to the item asked about: a row then names the item it is written in.
    pub to_it: bool,
}

/// The links of `item` and those to it whose review stands; without one, those of the project.
pub fn reviewed(ws: &Workspace, item: Option<&str>) -> Result<Reviewed> {
    let me = item.map(|i| ws.resolve_any(i)).transpose()?;
    let mut marks = match me {
        Some(me) => around(ws, me),
        None => current_marks(ws, 0..ws.project().items.len(), None, None),
    };
    let n = marks.len();
    marks.truncate(SHOWN);
    let found = recorded(ws, None, &marks)?;
    let changed = (found.iter().filter(|r| !r.changed_since.is_empty())).count();
    let links = (marks.iter().zip(found))
        .map(|(m, r)| ReviewedLink {
            item: ws.summary_ref(m.item),
            link_type: ws.item_ref(m.item).links[m.link].link_type.clone(),
            target: ws.summary_ref(m.target),
            when: r.when(),
            to_it: me.is_some_and(|me| m.item != me),
        })
        .collect();
    let heading = heading(n, marks.len(), changed);
    Ok(Reviewed {
        heading,
        links,
        more: (n > SHOWN).then(|| {
            crate::hint!(
                "and {} more: `{} report --section reviews` lists all of the project",
                n - SHOWN,
                super::tyr_here(ws)
            )
        }),
    })
}

/// `186 reviewed links, 94 of items changed since`: of `n` links, `read` of which were looked
/// for in the history, `changed` are written in an item that changed since its review.
fn heading(n: usize, read: usize, changed: usize) -> String {
    let links = match n {
        0 => return "No review recorded that still stands".to_string(),
        1 => "1 reviewed link".to_string(),
        n => format!("{n} reviewed links"),
    };
    match changed {
        0 => links,
        _ if n == 1 => format!("{links}, of an item changed since"),
        1 if read == n => format!("{links}, 1 of an item changed since"),
        k if read == n => format!("{links}, {k} of items changed since"),
        1 => format!("{links}; of the first {read}, 1 of an item changed since"),
        k => format!("{links}; of the first {read}, {k} of items changed since"),
    }
}

/// Whether the item `me` has a link, or one to it is, whose review stands: whether there is
/// anything to ask for.
pub fn any(ws: &Workspace, me: ItemRef) -> bool {
    let w = ws.snapshot().world();
    let listed = crate::users::Listed::new(&w);
    (w.edges(me).iter())
        .filter(|e| e.outgoing || listed.sees(e.other.project))
        .any(|e| crate::review::edge_review(&w, me, e) == Some(LinkReview::Current))
}

/// The current links that `item` has, then those to it, also from other projects that this one
/// lists, in the order `show` has them.
fn around(ws: &Workspace, me: ItemRef) -> Vec<Mark> {
    let w = ws.snapshot().world();
    let listed = crate::users::Listed::new(&w);
    let mut edges: Vec<_> = (w.edges(me).into_iter())
        .filter(|e| e.outgoing || listed.sees(e.other.project))
        .filter(|e| crate::review::edge_review(&w, me, e) == Some(LinkReview::Current))
        .collect();
    edges.sort_by_key(|e| {
        let it = w.item(e.other);
        let ty = w.link(e).link_type.as_str();
        let place = (e.other.project, it.file.as_str(), it.line);
        (!e.outgoing, e.outgoing.then_some(e.link), ty, place, e.link)
    });
    let mut marks: Vec<Mark> = (edges.iter())
        .map(|e| match e.outgoing {
            true => Mark {
                item: me,
                link: e.link,
                target: e.other,
            },
            false => Mark {
                item: e.other,
                link: e.link,
                target: me,
            },
        })
        .collect();
    marks.dedup();
    marks
}

#[cfg(test)]
mod tests {
    use super::super::same::tests::{commit, open, write};
    use super::*;
    use crate::vcs::testing::{git, has_git};

    const MODEL: &str = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n  - name: test\n    fields: [{name: key, type: string, unique: true}]\nlinks:\n  - {name: refines, from: req, to: req, review: true}\n  - {name: verifies, from: test, to: req, review: true}\n  - {name: uses, from: req, to: req}\n";

    fn id(n: usize) -> String {
        format!("{n:08}-1111-4111-8111-111111111111")
    }

    fn item(n: usize, ty: &str, key: &str, links: &[(&str, usize)]) -> String {
        let links: String = (links.iter())
            .map(|(ty, to)| format!("<tyr-link type=\"{ty}\" target=\"{}\"/>\n", id(*to)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n{links}Text of {key}.\n</tyr-item>\n\n",
            id(n)
        )
    }

    fn review(dir: &std::path::Path, item: &str) {
        let args = super::super::ReviewArgs {
            items: vec![item.to_string()],
            ..Default::default()
        };
        super::super::run(&mut open(dir), &args).unwrap();
    }

    /// <tyr-item id="ce25f1d1-ff36-44b1-b390-12af1beed1c2" type="unittest">
    /// Asked about an item, both UIs show its own links whose review stands and then those to
    /// it, each with the day and commit that recorded it and never a name, or why it is not
    /// known; asked about none, those of the project. A link that waits, one of a type not
    /// reviewed and one from an obsolete item are not among them. Without version control the
    /// links are there without a commit.
    /// <tyr-link type="verifies" target="cbaa4231-c517-4365-84c4-499cccd8a92a"></tyr-link>
    /// <tyr-link type="verifies" target="f512d460-0fd0-446e-a338-31acd8d7ab81"></tyr-link>
    /// </tyr-item>
    #[test]
    fn asked_when_links_were_reviewed() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write(p, "tyr-model.yaml", MODEL);
        let reqs = item(1, "req", "S-1", &[])
            + &item(2, "req", "R-1", &[("refines", 1), ("uses", 1)])
            + &item(3, "req", "R-2", &[("refines", 1)]);
        write(p, "r.md", &reqs);
        let tests = item(4, "test", "T-1", &[("verifies", 2)])
            + &item(5, "test", "T-2", &[("verifies", 2)])
            + &item(6, "test", "T-3", &[("verifies", 2)])
            + &item(7, "test", "T-4", &[("verifies", 2)]);
        write(p, "t.md", &tests);
        git(p, &["init", "-q"]);
        for i in ["R-1", "T-1", "T-4"] {
            review(p, i);
        }
        commit(p, "Judged by Zoe Zebra");
        review(p, "T-2");
        let text = std::fs::read_to_string(p.join("t.md")).unwrap();
        let text = text.replace("key=\"T-4\"", "key=\"T-4\" obsolete=\"true\"");
        write(p, "t.md", &text);

        let rows = |item: Option<&str>| -> Vec<String> {
            let r = reviewed(&open(p), item).unwrap();
            let json = serde_json::to_string(&r).unwrap();
            assert!(
                !json.contains("author") && !json.contains("Zebra"),
                "{json}"
            );
            assert_eq!(r.more, None);
            let words = |l: &ReviewedLink| {
                assert_eq!(l.to_it, item.is_some_and(|i| l.item.name() != i));
                format!(
                    "{} {} {}: {}",
                    l.item.name(),
                    l.link_type,
                    l.target.name(),
                    l.when
                )
            };
            r.links.iter().map(words).collect()
        };
        let last = open(p).vcs().unwrap().show("HEAD").unwrap().commit;
        let at = format!(
            "recorded {} in {}, one of 3 links, with the item",
            &last.date[..10],
            &last.id[..8]
        );
        let none = "when is not known: it is not in the last commit yet";
        let (r1, t1) = (
            format!("R-1 refines S-1: {at}"),
            format!("T-1 verifies R-1: {at}"),
        );
        let t2 = format!("T-2 verifies R-1: {none}");
        assert_eq!(rows(Some("R-1")), [r1.clone(), t1.clone(), t2.clone()]);
        assert_eq!(rows(Some("S-1")), std::slice::from_ref(&r1));
        assert_eq!(rows(None), [r1, t1, t2]);
        let ws = open(p);
        let stands = |k: &str| any(&ws, ws.resolve_any(k).unwrap());
        assert!(stands("R-1") && stands("S-1") && stands("T-2"));
        assert!(!stands("R-2") && !stands("T-3") && !stands("T-4"));
        assert_eq!(rows(Some("R-2")), Vec::<String>::new());
        let r = reviewed(&ws, Some("T-3")).unwrap();
        assert_eq!(r.heading, "No review recorded that still stands");

        write(p, "tyr-model.yaml", &MODEL.replace("vcs: git\n", ""));
        let all = rows(Some("S-1"));
        assert_eq!(
            all,
            ["R-1 refines S-1: when is not known: no version control"]
        );
    }

    /// <tyr-item id="d0ae4ebe-e182-4131-b68d-1b0b109269f7" type="unittest">
    /// At most 200 links are named, with how many more there are and the command that lists
    /// them all.
    /// <tyr-link type="verifies" target="cbaa4231-c517-4365-84c4-499cccd8a92a"></tyr-link>
    /// <tyr-link type="verifies" target="f512d460-0fd0-446e-a338-31acd8d7ab81"></tyr-link>
    /// </tyr-item>
    #[test]
    fn asked_of_many_links() {
        for shown in [SHOWN, SHOWN + 4] {
            let d = tempfile::tempdir().unwrap();
            let p = d.path();
            write(p, "tyr-model.yaml", &MODEL.replace("vcs: git\n", ""));
            let all: String = (0..shown)
                .map(|n| item(n + 2, "test", &format!("T-{n}"), &[("verifies", 1)]))
                .collect();
            write(p, "r.md", &(item(1, "req", "R-1", &[]) + &all));
            review(p, ".");
            for item in [None, Some("R-1")] {
                let r = reviewed(&open(p), item).unwrap();
                assert_eq!(r.heading, format!("{shown} reviewed links"));
                assert_eq!(r.links.len(), SHOWN);
                let more = "and 4 more: `tyr report --section reviews` lists all of the project";
                assert_eq!(r.more.as_deref(), (shown > SHOWN).then_some(more));
            }
        }
    }

    /// <tyr-item id="f9a224f3-8383-4e49-98a9-bd2ee7b4661e" type="unittest">
    /// The list's heading counts the links written in an item that changed since its review, of
    /// those looked for, and the row says what changed.
    /// <tyr-link type="verifies" target="cbaa4231-c517-4365-84c4-499cccd8a92a"></tyr-link>
    /// <tyr-link type="verifies" target="f512d460-0fd0-446e-a338-31acd8d7ab81"></tyr-link>
    /// </tyr-item>
    #[test]
    fn heading_counts_items_changed_since() {
        for (of, want) in [
            ((0, 0, 0), "No review recorded that still stands"),
            ((1, 1, 0), "1 reviewed link"),
            ((1, 1, 1), "1 reviewed link, of an item changed since"),
            ((9, 9, 1), "9 reviewed links, 1 of an item changed since"),
            (
                (186, 186, 94),
                "186 reviewed links, 94 of items changed since",
            ),
            (
                (342, 200, 94),
                "342 reviewed links; of the first 200, 94 of items changed since",
            ),
        ] {
            assert_eq!(heading(of.0, of.1, of.2), want);
        }
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write(p, "tyr-model.yaml", MODEL);
        let all = item(1, "req", "R-1", &[])
            + &item(2, "test", "T-1", &[("verifies", 1)])
            + &item(3, "test", "T-2", &[("verifies", 1)]);
        write(p, "r.md", &all);
        git(p, &["init", "-q"]);
        review(p, ".");
        commit(p, "one");
        let text = std::fs::read_to_string(p.join("r.md")).unwrap();
        write(p, "r.md", &text.replace("Text of T-1.", "Another."));
        let r = reviewed(&open(p), Some("R-1")).unwrap();
        assert_eq!(r.heading, "2 reviewed links, 1 of an item changed since");
        let since = "; T-1 changed since (text)";
        assert!(r.links[0].when.ends_with(since), "{}", r.links[0].when);
        assert!(!r.links[1].when.contains("since"), "{}", r.links[1].when);
    }
}
