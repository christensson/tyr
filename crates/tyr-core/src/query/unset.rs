//! Items that a query leaves out for want of a value though its words read as if it found them:
//! `status != "rejected"` fails on an item without a status, which then does not match. Told of
//! the queries of a selection, where such an item leaves the project's gates unseen (ADR 0047).

use std::collections::BTreeSet;

use cel::IdedExpr;
use cel::common::ast::{Expr, operators};

use super::names::{Place, one_place, text};
use super::{Given, Query};
use crate::graph::{ItemRef, World};

/// `X != "VALUE"` in a query: what is read, as it is written, and the comparison.
struct Differs {
    place: Place,
    read: String,
    words: String,
}

impl Query {
    /// Of the items of project `k` that `asked` holds for: those the query does not match since
    /// it fails for want of a value, and matches with that value `null`, in words, with what
    /// takes them in; `None` when there are none. `null` is unlike every value and equal to none,
    /// so `status == "approved"` leaves no such item out, and `!has(fields.status)` takes them in.
    pub(crate) fn unset(
        &self,
        world: &World,
        k: usize,
        asked: &dyn Fn(ItemRef) -> bool,
    ) -> Option<String> {
        let m = world.member(k)?;
        let reads = self.reads_of();
        let with_obsolete = crate::api::list::mentions_obsolete(self.source());
        // An item with all that the query reads does not fail for want of any of it.
        let lacks = |i: usize| {
            let it = &m.project.items[i];
            let doc = m.project.docs.get(it.doc);
            reads.fields().any(|f| !it.fields.contains_key(f))
                || (reads.doc.iter()).any(|f| doc.is_none_or(|d| d.value(f).is_none()))
        };
        let candidates: Vec<usize> = (0..m.project.items.len())
            .filter(|&i| with_obsolete || !m.project.items[i].obsolete)
            .filter(|&item| lacks(item) && asked(ItemRef { project: k, item }))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let mut missing = BTreeSet::new();
        let found = self
            .filter_with(
                world,
                k,
                m.graph,
                &candidates,
                Given::Read,
                Some(&mut missing),
            )
            .ok()?
            .0;
        (!found.is_empty()).then(|| self.words(found.len(), &missing))
    }

    fn words(&self, n: usize, missing: &BTreeSet<Place>) -> String {
        let names: Vec<String> = missing.iter().map(name).collect();
        let without: Vec<String> = (names.iter())
            .map(|n| match n.starts_with(['a', 'e', 'i', 'o', 'u']) {
                true => format!("an {n}"),
                false => format!("a {n}"),
            })
            .collect();
        let (items, are, they, them) = match n {
            1 => ("item", "is", "it", "it"),
            _ => ("items", "are", "they", "them"),
        };
        let were = if n == 1 { "was" } else { "were" };
        let head = format!(
            "{n} {items} without {} {are} not found",
            without.join(" or ")
        );
        // What to write is sure where each value is read once, and compared by `!=`.
        let mut all = Vec::new();
        differs(self.program.expression(), &mut all);
        let once: Option<Vec<&Differs>> = (missing.iter())
            .map(|p| {
                (all.iter().find(|d| d.place == *p))
                    .filter(|_| times(self.program.expression(), p) == 1)
            })
            .collect();
        match once {
            Some(once) => {
                let words: Vec<&str> = once.iter().map(|d| d.words.as_str()).collect();
                let take = |d: &Differs| format!("(!has({}) || {})", d.read, d.words);
                // Each in its place: the query may join them by `&&` or by `||`.
                let take = match once.as_slice() {
                    [d] => take(d),
                    all => {
                        let each: Vec<String> = (all.iter())
                            .map(|d| format!("{} for {}", take(d), d.words))
                            .collect();
                        format!("write {}", each.join(", and "))
                    }
                };
                let reads = if once.len() == 1 { "reads" } else { "read" };
                format!(
                    "{head}, though {} {reads} as if {they} {were}. To take {them} in: {take}",
                    words.join(" and ")
                )
            }
            None => {
                let has: Vec<String> = (missing.iter())
                    .map(|p| format!("!has({})", asked_for(p)))
                    .collect();
                format!(
                    "{head}, though the query reads as if {they} {were}. To take {them} in, ask for {them} too: {} || …",
                    has.join(" || ")
                )
            }
        }
    }
}

/// `p` as a query names it.
pub(super) fn name(p: &Place) -> String {
    match p {
        Place::Item(n) => n.clone(),
        Place::Doc(n) => format!("doc.{n}"),
    }
}

/// `p` as `has` takes it.
fn asked_for(p: &Place) -> String {
    match p {
        Place::Item(n) => format!("fields.{n}"),
        Place::Doc(n) => format!("doc.{n}"),
    }
}

/// That `p` has a value, as a query asks it.
pub(super) fn given(p: &Place) -> String {
    format!("has({})", asked_for(p))
}

/// The comparisons of a field with a string by `!=` in `e`, those in a macro left out.
fn differs(e: &IdedExpr, out: &mut Vec<Differs>) {
    let Expr::Call(c) = &e.expr else { return };
    if c.func_name == operators::NOT_EQUALS
        && let [a, b] = c.args.as_slice()
    {
        for (field, value) in [(a, b), (b, a)] {
            if let ([place], Some(v)) = (one_place(field, &Vec::new()).as_slice(), text(value)) {
                let read = asked_for(place);
                let written = match &field.expr {
                    Expr::Ident(n) => n.clone(),
                    _ => read.clone(),
                };
                out.push(Differs {
                    place: place.clone(),
                    words: format!("{written} != {}", serde_json::Value::from(v)),
                    read,
                });
            }
        }
    }
    c.args.iter().for_each(|x| differs(x, out));
}

/// How often `e` reads `p`.
fn times(e: &IdedExpr, p: &Place) -> usize {
    if one_place(e, &Vec::new()).first() == Some(p) {
        return 1;
    }
    let of = |x: &IdedExpr| times(x, p);
    match &e.expr {
        Expr::Call(c) => {
            c.target.iter().map(|t| of(t)).sum::<usize>() + c.args.iter().map(of).sum::<usize>()
        }
        Expr::Comprehension(c) => [
            &c.iter_range,
            &c.accu_init,
            &c.loop_cond,
            &c.loop_step,
            &c.result,
        ]
        .iter()
        .map(|x| of(x))
        .sum(),
        Expr::List(l) => l.elements.iter().map(of).sum(),
        Expr::Select(s) => of(&s.operand),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Access, Workspace};

    const MODEL: &str = "\
files:
  - {name: markdown, tags: hidden}
field_types:
  - {name: level, type: enum, values: [low, high]}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true}
      - {name: status, type: {type: enum, values: [draft, rejected]}}
      - {name: asil, type: level}
      - {name: size, type: int}
      - {name: kinds, type: level, multiple: true}
  - name: test
    fields: [{name: key, type: string, unique: true}]
documents:
  fields: [{name: state, type: level}]
";

    /// What is said of `q` over the items of `ws` but the one with the key `but`.
    fn said(ws: &Workspace, q: &str, but: &str) -> Option<String> {
        let snap = ws.snapshot();
        let w = snap.world();
        let key = |r: ItemRef| crate::graph::key_or_short(w.own().project, w.item(r));
        Query::compile(q).unwrap().unset(&w, 0, &|r| key(r) != but)
    }

    /// <tyr-item id="2b6f8d14-9e35-4c7a-b021-d47e5a9c3f86" type="unittest">
    /// Exactly the items count on which a query fails for want of a value and which it finds with
    /// `null` there: of `!=`, of `!( == )`, by the variable, `fields` and `doc`, of two values one
    /// after the other. None of `==`, of a comparison by size, of a value that a macro or another
    /// condition refuses, of a rejected item, of one that another query selects, of an obsolete
    /// one, of a list of values, nor of a query that asks with `has`. What it says to write takes
    /// all of them in.
    /// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_left_out_for_want_of_a_value() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        std::fs::write(top.join("tyr-model.yaml"), MODEL).unwrap();
        let mut text = String::new();
        for (n, ty, more) in [
            (1, "req", " status=\"draft\" asil=\"low\""),
            (2, "req", " asil=\"low\""),
            (3, "req", ""),
            (4, "req", " status=\"rejected\""),
            (5, "req", " obsolete=\"true\""),
            (6, "test", ""),
        ] {
            text += &format!(
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000{n}\" type=\"{ty}\" key=\"R-{n}\"{more}>\nR{n}\n</tyr-item>\n\n"
            );
        }
        std::fs::write(top.join("a.md"), text).unwrap();
        let ws = Workspace::open(&top, Access::ReadOnly).unwrap();
        for (q, n, what, takes) in [
            (
                "type == \"req\" && status != \"rejected\"",
                2,
                "without a status are not found, though status != \"rejected\" reads as if they were.",
                "(!has(fields.status) || status != \"rejected\")",
            ),
            (
                "type == \"req\" && \"rejected\" != fields.status",
                2,
                "though fields.status != \"rejected\" reads",
                "(!has(fields.status) || fields.status != \"rejected\")",
            ),
            (
                "type == \"req\" && status != \"rejected\" && asil != \"high\"",
                2,
                "without an asil or a status are not found",
                "write (!has(fields.asil) || asil != \"high\") for asil != \"high\", and (!has(fields.status) || status != \"rejected\") for status != \"rejected\"",
            ),
            (
                "type == \"req\" && (status != \"rejected\" || asil != \"low\")",
                3,
                "though asil != \"low\" and status != \"rejected\" read as if they were",
                "write (!has(fields.asil) || asil != \"low\") for asil != \"low\", and (!has(fields.status) || status != \"rejected\") for status != \"rejected\"",
            ),
            (
                "type == \"req\" && doc.state != \"high\"",
                4,
                "without a doc.state are",
                "(!has(doc.state) || doc.state != \"high\")",
            ),
            (
                "type == \"req\" && !(status == \"rejected\")",
                2,
                "though the query reads as if they were",
                "",
            ),
            (
                "type == \"req\" && status != \"rejected\" && !(status in [\"draft\"])",
                2,
                "though the query reads",
                "",
            ),
        ] {
            let note = said(&ws, q, "").unwrap_or_else(|| panic!("{q}"));
            assert!(note.starts_with(&format!("{n} items ")), "{q}: {note}");
            assert!(note.contains(what), "{q}: {note}");
            assert!(note.contains(takes), "{q}: {note}");
            if !takes.is_empty() {
                let mended = match takes.strip_prefix("write ") {
                    None => format!("type == \"req\" && {takes}"),
                    Some(each) => each.split(", and ").fold(q.to_string(), |q, one| {
                        let (to, from) = one.split_once(" for ").unwrap();
                        q.replace(from, to)
                    }),
                };
                let snap = ws.snapshot();
                let w = snap.world();
                let find = |q: &str| {
                    let q = Query::compile(q).unwrap();
                    let all: Vec<usize> = vec![0, 1, 2, 3, 5];
                    q.filter(&w, 0, w.own().graph, &all).unwrap().len()
                };
                assert_eq!(find(&mended), find(q) + n, "{mended}");
                assert_eq!(said(&ws, &mended, ""), None, "{mended}");
            }
        }
        let status = "type == \"req\" && status != \"rejected\"";
        let note = said(&ws, status, "R-3").unwrap();
        assert!(
            note.starts_with("1 item without a status is not found"),
            "{note}"
        );
        assert!(
            note.contains("reads as if it was. To take it in: "),
            "{note}"
        );
        for q in [
            "type == \"req\" && status == \"draft\"",
            "type == \"req\" && (status == \"draft\" || asil == \"low\")",
            "type == \"req\" && size > 3",
            "type == \"req\" && !has(fields.status)",
            "has(fields.status) && status != \"rejected\"",
            "type == \"req\" && !(\"high\" in kinds)",
            "type == \"test\"",
            "key == \"R-1\" && status != \"rejected\"",
        ] {
            assert_eq!(said(&ws, q, ""), None, "{q}");
        }
    }
}
