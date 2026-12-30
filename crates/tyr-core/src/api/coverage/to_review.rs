//! The links a coverage counts whose review is waited for: the trace is there, whether it is
//! right nobody has said since. No [`super::Doubts`]: `tyr coverage --strict` accepts them, and
//! `tyr check --strict` fails on each.

use std::collections::HashSet;

use crate::api::Workspace;
use crate::api::scope::Scope;
use crate::check::Coverage;
use crate::graph::ItemRef;
use crate::review::{LinkReview, edge_review};

/// `n` links to review among those counted, in words, the same in every front end; `None` for
/// none.
pub fn to_review_line(n: usize) -> Option<String> {
    let what = match n {
        0 => return None,
        1 => "1 of the links counted here is suspect or has no review recorded",
        _ => "of the links counted here are suspect or have no review recorded",
    };
    let count = if n == 1 {
        String::new()
    } else {
        format!("{n} ")
    };
    Some(format!("{count}{what} (`tyr review --list`)"))
}

/// How many links of this project's items that the rules `found` count, over `scope` and
/// `types`, are suspect or have no review recorded: each once, also when two rules count it.
pub(super) fn count(ws: &Workspace, scope: &Scope, types: &[String], found: &[Coverage]) -> usize {
    let w = ws.snapshot().world();
    let model = &w.own().project.model;
    if model.reviewed_types().is_empty() {
        return 0;
    }
    // The items that need no link: their links are not counted.
    let excepted: Vec<HashSet<ItemRef>> = (found.iter())
        .map(|c| (c.not_needed.iter().flat_map(|n| &n.subjects).copied()).collect())
        .collect();
    let is_subject = |k: usize, r: ItemRef| {
        let c = &found[k];
        let Some(m) = w.member(r.project) else {
            return false;
        };
        let it = &m.project.items[r.item];
        let ty = w.type_name(r, 0);
        let kept = match r.is_local() {
            true => scope.contains(&it.file) && (types.is_empty() || types.contains(&ty)),
            // As the rules count them: with neither paths nor types.
            false => scope.is_all() && types.is_empty(),
        };
        kept && !it.obsolete
            && !m.graph.is_copy(r.item)
            && (c.item_types == ["any"] || c.item_types.contains(&ty))
            && !excepted[k].contains(&r)
    };
    let counted = |from: ItemRef, link: &str, to: ItemRef| {
        let allowed = || {
            let (from, to) = (w.type_name(from, 0), w.type_name(to, 0));
            (model.links.iter()).any(|l| l.name == link && l.allows_from(&from) && l.allows_to(&to))
        };
        found.iter().enumerate().any(|(k, c)| {
            (c.link == link || c.any_of.iter().any(|a| a == link))
                && is_subject(k, if c.incoming { to } else { from })
        }) && allowed()
    };
    let mut n = 0;
    for i in 0..w.own().project.items.len() {
        let from = ItemRef::local(i);
        if w.own().graph.is_copy(i) {
            continue;
        }
        for e in w.edges(from).iter().filter(|e| e.outgoing) {
            let link = &w.link(e).link_type;
            let open = || edge_review(&w, from, e).is_some_and(|r| r != LinkReview::Current);
            let of_a_rule = model.reviewed_type(link)
                && !w.item(e.other).obsolete
                && counted(from, link, e.other);
            n += usize::from(of_a_rule && open());
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::cases::{case_names, cases_dir};
    use crate::api::coverage::{CoverageArgs, CoverageResult, run};
    use crate::api::{Access, review};

    /// <tyr-item id="c3f8a6b1-7d20-4e95-b4c8-59e1d07f3a26" type="unittest">
    /// The links to review that a coverage counts: a suspect one and one with no review
    /// recorded, each once though two rules count it, and none that no rule shown counts, by its
    /// type, its paths, an exception of the rule or an obsolete end, nor one that is reviewed or
    /// of a type that is not. They change neither a rule's numbers nor whether the coverage is
    /// complete.
    /// <tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_to_review_that_count() {
        let d = tempfile::tempdir().unwrap();
        let model = concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: req\n    fields: [{name: kind, type: string}]\n  - name: test\n",
            "links:\n",
            "  - name: verifies\n    from: test\n    to: req\n    review: true\n",
            "    require_outgoing: true\n    require_incoming:\n",
            "      except: [{items: 'kind == \"plan\"', reason: \"By a review.\"}]\n",
            "  - {name: relates, from: req, to: req, review: true}\n",
            "  - {name: uses, from: test, to: req, require_outgoing: warn}\n",
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
        let item = |n: usize, attrs: &str, links: &str| {
            format!(
                "<tyr-item id=\"{}\" {attrs}>\n### I{n}\n\n{links}</tyr-item>\n\n",
                id(n)
            )
        };
        let link = |ty: &str, to: usize, more: &str| {
            format!("<tyr-link type=\"{ty}\" target=\"{}\"{more}/>\n", id(to))
        };
        let old = " reviewed=\"v2:sha256:0000000000000000\"";
        let uses = link("uses", 1, "");
        let test = |n: usize, links: String| item(n, "type=\"test\"", &(links + &uses));
        let reqs = [
            item(1, "type=\"req\"", ""),
            item(2, "type=\"req\"", &link("relates", 1, "")),
            item(3, "type=\"req\" kind=\"plan\"", ""),
            item(4, "type=\"req\" obsolete=\"true\"", ""),
            item(5, "type=\"req\"", ""),
        ];
        let tests = [
            test(11, link("verifies", 1, "")),
            test(12, link("verifies", 2, old)),
            test(13, link("verifies", 5, "")),
        ];
        std::fs::write(d.path().join("r.md"), reqs.concat()).unwrap();
        std::fs::write(d.path().join("t.md"), tests.concat()).unwrap();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let args = review::ReviewArgs {
            items: vec![id(13)],
            ..Default::default()
        };
        review::run(&mut ws, &args).unwrap();
        let of = |ws: &Workspace, args: CoverageArgs| run(ws, &args).unwrap();
        let all = of(&ws, CoverageArgs::default());
        assert_eq!(all.to_review, 2, "each once, over both rules of verifies");
        assert!(all.complete(), "no doubt that --strict fails on");
        let only = |name: &str| CoverageArgs {
            rules: vec![name.into()],
            ..Default::default()
        };
        assert_eq!(of(&ws, only("uses")).to_review, 0);
        assert_eq!(of(&ws, only("verifies")).to_review, 2);
        let types = CoverageArgs {
            types: vec!["req".into()],
            ..Default::default()
        };
        assert_eq!(of(&ws, types).to_review, 2);
        for (path, n) in [("r.md", 2), ("t.md", 2)] {
            let args = CoverageArgs {
                paths: vec![path.into()],
                ..Default::default()
            };
            assert_eq!(of(&ws, args).to_review, n, "{path}");
        }
        // Of an excepted item no rule from its side counts one; from the test's side, it does.
        let more = [&tests[..], &[test(14, link("verifies", 3, ""))]].concat();
        std::fs::write(d.path().join("t.md"), more.concat()).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let incoming = of(
            &ws,
            CoverageArgs {
                types: vec!["req".into()],
                ..Default::default()
            },
        );
        // The review of 13 is gone with the text written over it: 11, 12 and 13.
        assert_eq!(incoming.to_review, 3);
        assert_eq!(of(&ws, CoverageArgs::default()).to_review, 4);
    }

    /// <tyr-item id="d8b1f4e7-2c6a-4390-a5d7-06f3c9e8b142" type="unittest">
    /// In every validation case the links to review that `coverage` counts are at most those
    /// `review --list` lists, none where the model reviews no link, and the number is no part of
    /// the result then. The line that says it is in the words of the check.
    /// <tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_more_than_review_lists() {
        let (mut some, mut none) = (0, 0);
        for case in case_names() {
            // Some cases hold a model that cannot be read.
            let Ok(mut ws) = Workspace::open(&cases_dir().join(&case), Access::ReadOnly) else {
                continue;
            };
            let Ok(r): crate::Result<CoverageResult> = run(&ws, &CoverageArgs::default()) else {
                continue;
            };
            if ws.project().model.reviewed_types().is_empty() {
                assert_eq!(r.to_review, 0, "{case}");
            } else {
                let args = review::ReviewArgs {
                    list: true,
                    ..Default::default()
                };
                let listed = review::run(&mut ws, &args).unwrap().links.len();
                assert!(r.to_review <= listed, "{case}: {} {listed}", r.to_review);
            }
            let v = serde_json::to_value(&r).unwrap();
            assert_eq!(v.get("to_review").is_some(), r.to_review > 0, "{case}");
            some += usize::from(r.to_review > 0);
            none += usize::from(r.to_review == 0);
        }
        assert!(some > 0 && none > 0);
        assert_eq!(to_review_line(0), None);
        assert_eq!(
            to_review_line(1).unwrap(),
            "1 of the links counted here is suspect or has no review recorded (`tyr review --list`)"
        );
        assert_eq!(
            to_review_line(2).unwrap(),
            "2 of the links counted here are suspect or have no review recorded (`tyr review --list`)"
        );
    }
}
