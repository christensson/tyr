//! What a query reads, found without running it: the names it uses and the strings it
//! compares a field with, so that a mistyped field or value of an enum is told when the
//! query is read. A query that names neither runs all the same and only finds nothing.

use std::collections::BTreeSet;

use cel::IdedExpr;
use cel::common::ast::{EntryExpr, Expr, LiteralValue, operators};

use super::{DOC_VARIABLES, Query, VARIABLES};
use crate::diagnostic::suggestion;
use crate::model::{FieldKind, ItemType};

/// A field a query reads: of the item (`asil`, `fields.asil`) or of its document
/// (`doc.status`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Item(String),
    Doc(String),
}

/// What a query reads.
#[derive(Debug, Default, PartialEq)]
pub struct Reads {
    /// Its variables and the item's fields, those of a macro (`exists(m, …)`) left out.
    pub names: BTreeSet<String>,
    /// The fields it reads as `fields.NAME`.
    pub in_fields: BTreeSet<String>,
    /// Those it only asks for, `has(fields.NAME)`, which never fails for want of a value.
    pub asked: BTreeSet<String>,
    /// The keys of `doc` it reads.
    pub doc: BTreeSet<String>,
    /// The strings it compares a field with: `==`, `!=`, `in`; not the empty one, which
    /// asks whether there is a value.
    pub compared: BTreeSet<(Place, String)>,
}

impl Reads {
    /// The item's fields whose value it reads, by name or in `fields`.
    pub fn fields(&self) -> impl Iterator<Item = &String> {
        (self.names.iter())
            .filter(|n| !VARIABLES.contains(&n.as_str()))
            .chain(&self.in_fields)
    }
}

/// The variables of the macros around an expression, each with the field its values are
/// of, when it goes over a field of several values.
type Bound<'a> = Vec<(&'a str, Option<Place>)>;

impl Query {
    /// What it reads.
    pub fn reads_of(&self) -> Reads {
        let mut out = Reads::default();
        walk(self.program.expression(), &mut Vec::new(), &mut out);
        out
    }

    /// The first name it reads that is neither a variable nor a field of any of `types`
    /// (for `doc`, of any of `docs`), or value it compares an enum field with that none of
    /// them has, in words with the likely one; `None` when it can match.
    pub fn mistake(&self, types: &[&ItemType], docs: &[&ItemType]) -> Option<String> {
        let reads = self.reads_of();
        let of = |ts: &[&ItemType]| -> Vec<String> {
            let names: BTreeSet<&str> = (ts.iter())
                .flat_map(|t| t.fields.iter().map(|f| f.name.as_str()))
                .collect();
            names.into_iter().map(str::to_string).collect()
        };
        let unknown = |name: &str, known: &[String], whose: &str, variables: &[&str]| {
            let mut all: Vec<&str> = known.iter().map(String::as_str).collect();
            let fields = match all.is_empty() {
                true => "none".to_string(),
                false => all.join(", "),
            };
            all.extend(variables);
            format!(
                "'{name}' is no field of {whose} (fields: {fields}){}",
                suggestion(name, &all)
            )
        };
        let (own, own_doc) = (of(types), of(docs));
        let whose = (types.iter().map(|t| t.name.as_str()))
            .collect::<Vec<_>>()
            .join(" or ");
        for n in &reads.names {
            if !VARIABLES.contains(&n.as_str()) && !own.contains(n) {
                return Some(unknown(n, &own, &whose, &VARIABLES));
            }
        }
        if let Some(n) = (reads.in_fields.iter().chain(&reads.asked)).find(|n| !own.contains(n)) {
            return Some(unknown(n, &own, &whose, &[]));
        }
        for n in &reads.doc {
            if !DOC_VARIABLES.contains(&n.as_str()) && !own_doc.contains(n) {
                return Some(unknown(n, &own_doc, "documents", &DOC_VARIABLES));
            }
        }
        for (place, value) in &reads.compared {
            let (name, ts) = match place {
                Place::Item(n) => (n, types),
                Place::Doc(n) => (n, docs),
            };
            let mut values: Vec<&str> = Vec::new();
            let mut fixed = false;
            for f in ts.iter().filter_map(|t| t.field(name)) {
                let FieldKind::Enum(v) = &f.kind else {
                    // Free text in one of the types: any value may be there.
                    fixed = false;
                    break;
                };
                fixed = true;
                for v in v {
                    if !values.contains(&v.as_str()) {
                        values.push(v);
                    }
                }
            }
            if fixed && !values.contains(&value.as_str()) {
                return Some(format!(
                    "'{value}' is no value of {name} ({}){}",
                    values.join(", "),
                    suggestion(value, &values)
                ));
            }
        }
        None
    }
}

/// The field `e` reads, if it is one, or the field a macro's variable takes its values of.
fn place(e: &IdedExpr, bound: &Bound) -> Option<Place> {
    let of = |operand: &IdedExpr, name: &str| match &operand.expr {
        Expr::Ident(o) if bound.iter().any(|(b, _)| b == o) => None,
        Expr::Ident(o) if o == "fields" => Some(Place::Item(name.to_string())),
        Expr::Ident(o) if o == "doc" => Some(Place::Doc(name.to_string())),
        // `doc.fields.NAME`.
        Expr::Select(s) if s.field == "fields" => {
            matches!(&s.operand.expr, Expr::Ident(o) if o == "doc")
                .then(|| Place::Doc(name.to_string()))
        }
        _ => None,
    };
    match &e.expr {
        Expr::Ident(n) => match bound.iter().rev().find(|(b, _)| b == n) {
            Some((_, p)) => p.clone(),
            None if VARIABLES.contains(&n.as_str()) => None,
            None => Some(Place::Item(n.clone())),
        },
        Expr::Select(s) => of(&s.operand, &s.field),
        Expr::Call(c) if c.func_name == operators::INDEX => match (c.args.first(), c.args.get(1)) {
            (Some(o), Some(i)) => of(o, text(i)?),
            _ => None,
        },
        _ => None,
    }
}

/// A string written in the query.
fn text(e: &IdedExpr) -> Option<&str> {
    match &e.expr {
        Expr::Literal(LiteralValue::String(s)) => Some(s.inner()),
        _ => None,
    }
}

/// The strings `e` is, or lists.
fn texts(e: &IdedExpr) -> Vec<&str> {
    match &e.expr {
        Expr::List(l) => l.elements.iter().filter_map(text).collect(),
        _ => text(e).into_iter().collect(),
    }
}

fn walk<'a>(e: &'a IdedExpr, bound: &mut Bound<'a>, out: &mut Reads) {
    // `fields.NAME`, `doc.NAME`, also by index.
    if !matches!(&e.expr, Expr::Ident(_)) {
        match place(e, bound) {
            Some(Place::Item(n)) if matches!(&e.expr, Expr::Select(s) if s.test) => {
                out.asked.insert(n);
            }
            Some(Place::Item(n)) => {
                out.in_fields.insert(n);
            }
            Some(Place::Doc(n)) if n != "fields" => {
                out.doc.insert(n);
            }
            _ => {}
        }
    }
    match &e.expr {
        Expr::Ident(n) if !bound.iter().any(|(b, _)| b == n) => {
            out.names.insert(n.clone());
        }
        Expr::Call(c) => {
            if c.target.is_none()
                && let (Some(a), Some(b)) = (c.args.first(), c.args.get(1))
                && [operators::EQUALS, operators::NOT_EQUALS, operators::IN]
                    .contains(&c.func_name.as_str())
            {
                for (field, value) in [(a, b), (b, a)] {
                    if let Some(p) = place(field, bound) {
                        for v in texts(value).into_iter().filter(|v| !v.is_empty()) {
                            out.compared.insert((p.clone(), v.to_string()));
                        }
                    }
                }
            }
            for x in c.target.iter().map(|t| &**t).chain(&c.args) {
                walk(x, bound, out);
            }
        }
        Expr::Comprehension(c) => {
            walk(&c.iter_range, bound, out);
            walk(&c.accu_init, bound, out);
            let n = bound.len();
            bound.push((&c.iter_var, place(&c.iter_range, bound)));
            if let Some(v) = &c.iter_var2 {
                bound.push((v, None));
            }
            bound.push((&c.accu_var, None));
            for x in [&c.loop_cond, &c.loop_step, &c.result] {
                walk(x, bound, out);
            }
            bound.truncate(n);
        }
        Expr::List(l) => l.elements.iter().for_each(|x| walk(x, bound, out)),
        Expr::Map(m) => {
            for en in &m.entries {
                if let EntryExpr::MapEntry(me) = &en.expr {
                    walk(&me.key, bound, out);
                    walk(&me.value, bound, out);
                }
            }
        }
        Expr::Select(s) => walk(&s.operand, bound, out),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn model() -> Model {
        let text = concat!(
            "items:\n",
            "  - name: req\n",
            "    fields:\n",
            "      - {name: verified_by, type: {type: enum, values: [test, review]}}\n",
            "      - {name: kinds, type: {type: enum, values: [test, review]}, multiple: true}\n",
            "      - {name: note, type: string}\n",
            "  - name: rule\n",
            "    fields:\n",
            "      - {name: note, type: {type: enum, values: [short]}}\n",
            "documents:\n",
            "  fields: [{name: state, type: {type: enum, values: [draft, released]}}]\n",
        );
        let root = std::path::Path::new("/proj");
        Model::from_str(text, root, &root.join("tyr-model.yaml")).unwrap()
    }

    fn mistake(q: &str) -> Option<String> {
        let m = model();
        let types: Vec<&ItemType> = m.items.iter().collect();
        Query::compile(q).unwrap().mistake(&types, &[&m.documents])
    }

    /// <tyr-item id="aced00aa-5c1e-4786-9c7a-a24c21eae561" type="unittest">
    /// A query's mistakes are told with the likely name: a field no type has, a value an
    /// enum field does not have, also through `fields`, `doc`, `in` and `exists`; a macro's
    /// variable, free text and the query's own variables are none.
    /// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
    /// </tyr-item>
    #[test]
    fn mistakes_are_named() {
        for (q, want) in [
            (
                "verifed_by == \"test\"",
                "'verifed_by' is no field of req or rule",
            ),
            (
                "fields[\"kidns\"] == \"x\"",
                "'kidns' is no field of req or rule",
            ),
            ("has(fields.verifed_by)", "'verifed_by' is no field"),
            ("doc.stat == \"draft\"", "'stat' is no field of documents"),
            ("verified_by == \"reveiw\"", "did you mean 'review'?"),
            (
                "\"reveiw\" != fields.verified_by",
                "'reveiw' is no value of verified_by",
            ),
            (
                "verified_by in [\"test\", \"tset\"]",
                "'tset' is no value of verified_by",
            ),
            (
                "kinds.exists(k, k == \"tset\")",
                "'tset' is no value of kinds",
            ),
            (
                "doc.fields.state == \"drat\"",
                "'drat' is no value of state (draft, released)",
            ),
        ] {
            let m = mistake(q).unwrap_or_else(|| panic!("nothing on {q}"));
            assert!(m.contains(want), "{q}: {m}");
        }
        for q in [
            "verified_by == \"review\" && size(note) > 0",
            "!(\"test\" in kinds)",
            "kinds.exists(k, k in [\"test\", \"review\"])",
            "type == \"anything\" && title.contains(\"any\")",
            "verified_by != \"\" && verified_by in [\"review\", \"\"]",
            "has(fields.verified_by)",
            // Free text in one of the types.
            "note == \"long\"",
            "doc.state == \"draft\"",
        ] {
            assert_eq!(mistake(q), None, "{q}");
        }
    }
}
