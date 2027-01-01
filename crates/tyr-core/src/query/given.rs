//! What `has(…)` and `"…" in fields` ask: whether a value is given. A field of several values
//! that is not set reads as `[]` (ADR 0014), so that `"uk" in market` is false and no error,
//! but the empty list is no value. So where a query asks, it asks maps of what is given alone,
//! and everywhere else it reads `fields` and `doc` as they are.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use cel::common::ast::{EntryExpr, Expr, operators};
use cel::objects::{Key, Map};
use cel::{Context, IdedExpr, Value};

use super::DOC_KEYS;
use crate::scan::Document;

/// The maps of what is given, under names that no query can write.
const FIELDS: &str = "fields given";
const DOC: &str = "doc given";

/// A query that asks whether a value is given: how it is run, and which maps it needs.
pub(super) struct Asks {
    pub(super) program: IdedExpr,
    fields: bool,
    doc: bool,
}

/// `e` with the maps of what is given wherever it asks whether there is a value; `None` where
/// it asks nowhere.
pub(super) fn asks(e: &IdedExpr) -> Option<Asks> {
    let mut asks = Asks {
        program: e.clone(),
        fields: false,
        doc: false,
    };
    let mut program = std::mem::take(&mut asks.program);
    asks.walk(&mut program, &mut Vec::new());
    asks.program = program;
    (asks.fields || asks.doc).then_some(asks)
}

impl Asks {
    /// Point `fields`, `doc` or `doc.fields`, which is asked for a name, at the map of what is
    /// given; a variable of a macro that has the name is another thing.
    fn point(&mut self, e: &mut IdedExpr, bound: &[String]) -> bool {
        let free = |n: &str| !bound.iter().any(|b| b == n);
        match &mut e.expr {
            Expr::Ident(n) if n == "fields" && free(n) => {
                *n = FIELDS.into();
                self.fields = true;
            }
            Expr::Ident(n) if n == "doc" && free(n) => {
                *n = DOC.into();
                self.doc = true;
            }
            Expr::Select(s) if !s.test && s.field == "fields" => {
                let doc = matches!(&s.operand.expr, Expr::Ident(n) if n == "doc");
                return doc && self.point(&mut s.operand, bound);
            }
            _ => return false,
        }
        true
    }

    fn walk(&mut self, e: &mut IdedExpr, bound: &mut Vec<String>) {
        match &mut e.expr {
            Expr::Select(s) => {
                if !s.test || !self.point(&mut s.operand, bound) {
                    self.walk(&mut s.operand, bound);
                }
            }
            Expr::Call(c) => {
                if c.func_name == operators::IN
                    && let Some(x) = c.args.last_mut()
                {
                    self.point(x, bound);
                }
                for x in c.target.iter_mut().map(|t| &mut **t).chain(&mut c.args) {
                    self.walk(x, bound);
                }
            }
            Expr::Comprehension(c) => {
                self.walk(&mut c.iter_range, bound);
                self.walk(&mut c.accu_init, bound);
                let n = bound.len();
                bound.push(c.iter_var.clone());
                bound.extend(c.iter_var2.clone());
                bound.push(c.accu_var.clone());
                for x in [&mut c.loop_cond, &mut c.loop_step, &mut c.result] {
                    self.walk(x, bound);
                }
                bound.truncate(n);
            }
            Expr::List(l) => l.elements.iter_mut().for_each(|x| self.walk(x, bound)),
            Expr::Map(m) => {
                for en in &mut m.entries {
                    if let EntryExpr::MapEntry(me) = &mut en.expr {
                        self.walk(&mut me.key, bound);
                        self.walk(&mut me.value, bound);
                    }
                }
            }
            _ => {}
        }
    }

    /// Add the maps it needs: of `fields`, and of the item's document, kept in `docs` by its
    /// place since many items share it.
    pub(super) fn add(
        &self,
        ctx: &mut Context,
        fields: &BTreeMap<String, serde_json::Value>,
        doc: Option<(usize, &Document)>,
        docs: &mut HashMap<usize, Value>,
    ) {
        if self.fields {
            ctx.add_variable_from_value(FIELDS, Value::Map(Map::from(given(fields))));
        }
        if let Some((i, doc)) = doc.filter(|_| self.doc) {
            let map = docs.entry(i).or_insert_with(|| of_doc(doc));
            ctx.add_variable_from_value(DOC, map.clone());
        }
    }
}

/// The names in `fields` that have a value, each true: only whether it is there is asked.
fn given(fields: &BTreeMap<String, serde_json::Value>) -> HashMap<Key, Value> {
    (fields.iter())
        .filter(|(_, v)| v.as_array().is_none_or(|l| !l.is_empty()))
        .map(|(k, _)| (Key::String(Arc::new(k.clone())), Value::Bool(true)))
        .collect()
}

/// What of `doc` in a query is given.
fn of_doc(doc: &Document) -> Value {
    let fields = given(&doc.fields);
    let mut all = fields.clone();
    for name in DOC_KEYS {
        if name != "fields" && doc.value(name).is_some() {
            all.insert(Key::String(Arc::new(name.into())), Value::Bool(true));
        }
    }
    let name = Key::String(Arc::new("fields".into()));
    all.insert(name, Value::Map(Map::from(fields)));
    Value::Map(Map::from(all))
}

#[cfg(test)]
mod tests {
    use crate::api::list::{ListArgs, list};
    use crate::api::{Access, Workspace};

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: string}\n",
        "      - {name: needs, type: string, multiple: true}\n",
        "      - {name: runs-on, type: string, multiple: true}\n",
        "  - {name: note, fields: [{name: key, type: string, unique: true}]}\n",
        "documents:\n  fields:\n",
        "    - {name: needs, type: string, multiple: true}\n",
        "    - {name: owner, type: string}\n",
    );

    /// A: everything given; B: nothing; C: lists written empty; N: of a type without the
    /// fields. A stands in a document with values, B, C and N in one without.
    fn project() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let item = |n: u8, ty: &str, key: &str, more: &str| {
            format!(
                "<tyr-item id=\"{n:08x}-1111-4111-8111-111111111111\" type=\"{ty}\" key=\"{key}\"{more}>\nT.\n</tyr-item>\n\n"
            )
        };
        let a = item(
            1,
            "req",
            "A",
            " status=\"new\" needs=\"rain, sun\" runs-on=\"linux\"",
        );
        let bcn = item(2, "req", "B", "")
            + &item(3, "req", "C", " needs=\",\" runs-on=\",\"")
            + &item(4, "note", "N", "");
        let doc = "<tyr-doc needs=\"rain\" owner=\"us\"/>\n\n";
        for (file, text) in [
            ("tyr-model.yaml", MODEL.to_string()),
            ("given.md", doc.to_string() + &a),
            ("not.md", bcn),
        ] {
            std::fs::write(d.path().join(file), text).unwrap();
        }
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        (d, ws)
    }

    fn found(ws: &Workspace, q: &str, docs: bool) -> String {
        let args = ListArgs {
            query: Some(q.into()),
            types: docs.then(|| "tyr-doc".to_string()).into_iter().collect(),
            ..Default::default()
        };
        let r = list(ws, &args).unwrap_or_else(|e| panic!("{q}: {e}"));
        let keys = r.items.into_iter().filter_map(|i| i.summary.key);
        keys.collect::<Vec<_>>().join(" ")
    }

    /// <tyr-item id="8a9a7331-8fee-459d-8fcf-da4ed011140e" type="unittest">
    /// `has(fields.X)` and `"X" in fields` are true only of an item with a value, also for a
    /// field of several values that is not set or written empty, for a name that CEL cannot
    /// write, for `doc`, `doc.fields` and documents, and inside a macro; what reads the field
    /// goes on with the empty list, so the ways to ask for a value without `has` answer as
    /// they did. A variable of a macro called `fields` or `doc`, and the words in a text, are
    /// not asked for a value, and a field of one value answers as before.
    /// <tyr-link type="verifies" target="5b3c7569-7b97-4016-a6d8-5ff9ee343ffc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_list_without_values_is_not_given() {
        let (_d, ws) = project();
        for (q, want) in [
            ("has(fields.needs)", "A"),
            ("!has(fields.needs)", "B C N"),
            ("\"needs\" in fields", "A"),
            ("!(\"runs-on\" in fields) && type == \"req\"", "B C"),
            ("has(doc.needs)", "A"),
            ("has(doc.fields.needs) && \"needs\" in doc.fields", "A"),
            ("!(\"needs\" in doc)", "B C N"),
            ("has(doc.title) || has(doc.fields)", "A B C N"),
            ("[\"needs\", \"status\"].exists(f, f in fields)", "A"),
            (
                "links.exists(l, true) || [1].all(x, has(fields.needs))",
                "A",
            ),
            // The ways around it, and what reads the list.
            ("size(needs) > 0", "A"),
            ("has(fields.needs) && size(needs) > 0", "A"),
            ("has(fields.needs) && size(fields.needs) > 0", "A"),
            ("type == \"req\" && size(needs) == 0", "B C"),
            ("type == \"req\" && !(\"rain\" in needs)", "B C"),
            ("!has(fields.needs) || !(\"rain\" in needs)", "B C N"),
            ("fields[\"runs-on\"].size() == 0", "B C"),
            ("size(needs + doc.needs) == 3", "A"),
            (
                "has(fields.needs) ? \"sun\" in needs : type == \"note\"",
                "A N",
            ),
            // Another `fields` or `doc`, and a text.
            (
                "[{\"needs\": []}].exists(fields, has(fields.needs))",
                "A B C N",
            ),
            (
                "[{\"needs\": []}].exists(fields, \"needs\" in fields && !has(doc.needs))",
                "B C N",
            ),
            (
                "[{\"x\": 1}].exists(doc, has(doc.x)) && !has(fields.needs)",
                "B C N",
            ),
            (
                "[{\"fields\": {\"needs\": 1}}].exists(d, has(d.fields.needs))",
                "A B C N",
            ),
            ("\"has(fields.needs)\" != \"fields given\"", "A B C N"),
            // A field of one value.
            ("has(fields.status)", "A"),
            ("has(fields.status) && status == \"new\"", "A"),
            ("!(\"status\" in fields)", "B C N"),
            ("has(doc.owner) && doc.owner == \"us\"", "A"),
        ] {
            assert_eq!(found(&ws, q, false), want, "{q}");
        }
        for (q, want) in [
            ("has(fields.needs)", "given.md"),
            ("!(\"needs\" in fields)", "not.md"),
            ("size(needs) == 0", "not.md"),
            ("has(fields.owner)", "given.md"),
        ] {
            assert_eq!(found(&ws, q, true), want, "{q}");
        }
    }

    /// <tyr-item id="5b656811-f1e5-4d86-bdb6-ee2b073b31e0" type="unittest">
    /// A query that asks whether a value is given keeps the limit on its steps and can ask a
    /// selection, and a rule's query, which reads no empty list, answers the same as a list
    /// does for what is given.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn asking_for_a_value_keeps_the_rest_of_the_query() {
        let (d, ws) = project();
        let snap = ws.snapshot();
        let w = snap.world();
        let all: Vec<usize> = (0..ws.project().items.len()).collect();
        let many = format!("[{}]", vec!["1"; 300].join(", "));
        let q = format!("has(fields.needs) && {many}.all(a, {many}.all(b, {many}.all(c, true)))");
        let args = ListArgs {
            query: Some(q),
            ..Default::default()
        };
        let e = list(&ws, &args).unwrap_err();
        assert!(e.message.contains("too many steps"), "{e}");
        for q in [
            "has(fields.needs)",
            "!has(fields.needs)",
            "\"needs\" in doc",
            "!has(fields.status)",
            "has(fields.needs) && !(\"rain\" in needs)",
        ] {
            let c = super::super::Query::compile(q).unwrap();
            let graph = w.own().graph;
            let of_rule = c.filter_with_values(&w, 0, graph, &all).unwrap().0;
            assert_eq!(of_rule, c.filter(&w, 0, graph, &all).unwrap(), "{q}");
        }
        // A selection beside it.
        let model = MODEL.replace(
            "documents:\n",
            "  - {name: scope, selection: true}\ndocuments:\n",
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let scope = "<tyr-item id=\"00000009-1111-4111-8111-111111111111\" type=\"scope\">\nS.\n\n<tyr-list>\n<tyr-query q='has(fields.needs) || key == \"B\"'/>\n</tyr-list>\n</tyr-item>\n";
        std::fs::write(d.path().join("scope.md"), scope).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        assert_eq!(found(&ws, "selected(\"scope\")", false), "A B");
        let q = "!has(fields.needs) && selected(\"scope\")";
        assert_eq!(found(&ws, q, false), "B");
    }
}
