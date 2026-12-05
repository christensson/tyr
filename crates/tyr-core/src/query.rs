//! CEL queries over items.
//!
//! Variables per item: `id`, `type`, `file`, `line`, `title`, `data`, `key`, `fields` (map),
//! `links` (list of `{type, target}`), and every field name of the model as a top-level
//! variable. Functions: `reaches(ref[, link])`, `reached_by(ref[, link])`, `related(ref)`,
//! `links_to(link)`, `linked_from(link)`. `linked_from` also counts links that the other
//! loaded projects write into the listed one; the path functions stay inside it.
//!
//! All use of the `cel` crate is kept in this module.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::{Result, err};
use cel::extractors::Arguments;
use cel::objects::{Key, Map};
use cel::{Context, Env, ExecutionError, Program, Value};

use crate::graph::{Graph, World, item_key};
use crate::scan::Project;

pub struct Query {
    env: Arc<Env>,
    program: Program,
    source: String,
}

/// Variables every item has.
pub const VARIABLES: [&str; 11] = [
    "id", "type", "file", "line", "title", "text", "data", "key", "fields", "links", "obsolete",
];

/// Names of functions tyr adds to CEL.
pub const FUNCTIONS: [&str; 5] = [
    "reaches",
    "reached_by",
    "related",
    "links_to",
    "linked_from",
];

impl Query {
    pub fn compile(source: &str) -> Result<Query> {
        let env = Arc::new(Env::stdlib());
        let program = env
            .compile(source)
            .map_err(|e| err!(InvalidInput, "invalid query: {e}"))?;
        Ok(Query {
            env,
            program,
            source: source.to_string(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Indices of the matching items of project `k` of the world (0: the opened one), whose
    /// graph is `graph`, in project order. Evaluation errors for an item (such as a field it does not have) mean it
    /// does not match. Errors that happen for every item and are not about missing data are
    /// reported, since they point at a broken query.
    pub fn filter(
        &self,
        world: &World,
        k: usize,
        graph: &Arc<Graph>,
        candidates: &[usize],
    ) -> Result<Vec<usize>> {
        let project = world
            .member(k)
            .ok_or_else(|| err!(Internal, "query over a project that is not loaded"))?
            .project;
        let shared = Arc::new(Shared::new(project, graph.clone(), world, k));
        let field_names: BTreeSet<&str> = project
            .model
            .items
            .iter()
            .flat_map(|i| i.fields.iter().map(|f| f.name.as_str()))
            .collect();
        let mut out = Vec::new();
        let mut first_error: Option<String> = None;
        let mut errors = 0;
        for &i in candidates {
            let it = &project.items[i];
            let mut ctx = Context::with_env(self.env.clone());
            ctx.add_variable_from_value("id", it.id.clone());
            ctx.add_variable_from_value("type", it.item_type.clone());
            ctx.add_variable_from_value("file", it.file.clone());
            ctx.add_variable_from_value("line", it.line as i64);
            ctx.add_variable_from_value("title", it.title.clone());
            ctx.add_variable_from_value("text", it.data.clone());
            ctx.add_variable_from_value("data", it.data.clone());
            ctx.add_variable_from_value("obsolete", it.obsolete);
            ctx.add_variable_from_value("key", item_key(project, it).unwrap_or_default());
            let mut fields: HashMap<Key, Value> = HashMap::new();
            for (k, v) in &it.fields {
                fields.insert(Key::String(Arc::new(k.clone())), json_to_cel(v));
            }
            ctx.add_variable_from_value("fields", Value::Map(Map::from(fields)));
            for name in &field_names {
                if FUNCTIONS.contains(name) {
                    continue;
                }
                if let Some(v) = it.fields.get(*name) {
                    ctx.add_variable_from_value(name.to_string(), json_to_cel(v));
                }
            }
            let links: Vec<Value> = it
                .links
                .iter()
                .map(|l| {
                    let mut m: HashMap<Key, Value> = HashMap::new();
                    m.insert(
                        Key::String(Arc::new("type".into())),
                        l.link_type.clone().into(),
                    );
                    m.insert(
                        Key::String(Arc::new("target".into())),
                        l.target.clone().into(),
                    );
                    Value::Map(Map::from(m))
                })
                .collect();
            ctx.add_variable_from_value("links", Value::List(Arc::new(links)));
            add_functions(&mut ctx, shared.clone(), i)?;

            match self.program.execute(&ctx) {
                Ok(Value::Bool(true)) => out.push(i),
                Ok(Value::Bool(false)) => {}
                Ok(other) => {
                    return Err(err!(
                        InvalidInput,
                        "the query must evaluate to true or false, but gave {other:?}"
                    ));
                }
                Err(ExecutionError::UndeclaredReference(name)) => {
                    // A model field this item lacks: no match. Anything else is a typo.
                    if !field_names.contains(name.as_str()) {
                        let mut known: Vec<&str> = VARIABLES.to_vec();
                        known.extend(field_names.iter().filter(|f| !VARIABLES.contains(f)));
                        return Err(err!(
                            InvalidInput,
                            "unknown variable '{name}' in query (variables: {}; functions: {}, and on strings contains, startsWith, endsWith, matches (a regular expression; (?i) ignores case), size)",
                            known.join(", "),
                            FUNCTIONS.join(", ")
                        ));
                    }
                }
                Err(ExecutionError::NoSuchKey(_)) => {} // e.g. fields.x on an item without x
                Err(e @ ExecutionError::FunctionError { .. }) => {
                    // A bad argument to a tyr function (e.g. an unknown reference) is the same
                    // for every item: report it.
                    return Err(err!(InvalidInput, "query failed: {e}"));
                }
                Err(e) => {
                    // Type errors and the like. Report them when no item could be evaluated,
                    // since the query is then most likely wrong rather than the data.
                    errors += 1;
                    if first_error.is_none() {
                        first_error = Some(e.to_string());
                    }
                }
            }
        }
        if errors > 0 && errors == candidates.len() {
            return Err(err!(
                InvalidInput,
                "query failed for every item: {}",
                first_error.unwrap_or_default()
            ));
        }
        Ok(out)
    }
}

/// Graph data shared by all item contexts of one query run.
struct Shared {
    graph: Arc<Graph>,
    items: Vec<crate::scan::Item>,
    /// For each item, the types of the links other projects write into it.
    incoming_from_others: HashMap<usize, Vec<String>>,
    /// Resolved references, so each reference is resolved once.
    cache: std::sync::Mutex<HashMap<String, Result<usize, String>>>,
}

impl Shared {
    fn new(project: &Project, graph: Arc<Graph>, world: &World, k: usize) -> Shared {
        let mut incoming_from_others: HashMap<usize, Vec<String>> = HashMap::new();
        for (dst, sources) in &world.cross.incoming {
            if dst.project != k {
                continue;
            }
            for &(src, li) in sources {
                let link = &world.item(src).links[li];
                incoming_from_others
                    .entry(dst.item)
                    .or_default()
                    .push(link.link_type.clone());
            }
        }
        Shared {
            graph,
            items: project.items.clone(),
            incoming_from_others,
            cache: Default::default(),
        }
    }

    fn resolve(&self, r: &str) -> Result<usize, ExecutionError> {
        let mut cache = self.cache.lock().unwrap();
        let res = cache
            .entry(r.to_string())
            .or_insert_with(|| {
                self.graph
                    .resolve(&self.items, r)
                    .map_err(|e| e.to_string())
            })
            .clone();
        res.map_err(|e| ExecutionError::function_error("reference", e))
    }
}

fn str_arg(args: &[Value], i: usize, f: &str) -> Result<Option<String>, ExecutionError> {
    match args.get(i) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.to_string())),
        Some(other) => Err(ExecutionError::function_error(
            f,
            format!("argument {} must be a string, not {other:?}", i + 1),
        )),
    }
}

fn arity(args: &[Value], f: &str, min: usize, max: usize) -> Result<(), ExecutionError> {
    if args.len() < min || args.len() > max {
        return Err(ExecutionError::function_error(
            f,
            if min == max {
                format!("takes {min} argument(s), got {}", args.len())
            } else {
                format!("takes {min} to {max} arguments, got {}", args.len())
            },
        ));
    }
    Ok(())
}

fn add_functions(ctx: &mut Context, s: Arc<Shared>, me: usize) -> Result<()> {
    let decl = |e: cel::DeclarationError| err!(Internal, "{e:?}");
    {
        let s = s.clone();
        ctx.add_function(
            "reaches",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "reaches", 1, 2)?;
                let target = s.resolve(&str_arg(&a, 0, "reaches")?.unwrap_or_default())?;
                let link = str_arg(&a, 1, "reaches")?;
                Ok(s.graph.reaches(&s.items, me, target, link.as_deref()))
            },
        )
        .map_err(decl)?;
    }
    {
        let s = s.clone();
        ctx.add_function(
            "reached_by",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "reached_by", 1, 2)?;
                let source = s.resolve(&str_arg(&a, 0, "reached_by")?.unwrap_or_default())?;
                let link = str_arg(&a, 1, "reached_by")?;
                Ok(s.graph.reached_by(&s.items, me, source, link.as_deref()))
            },
        )
        .map_err(decl)?;
    }
    {
        let s = s.clone();
        ctx.add_function(
            "related",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "related", 1, 1)?;
                let other = s.resolve(&str_arg(&a, 0, "related")?.unwrap_or_default())?;
                Ok(s.graph.outgoing[me]
                    .iter()
                    .chain(s.graph.incoming[me].iter())
                    .any(|e| e.other == other))
            },
        )
        .map_err(decl)?;
    }
    {
        let s = s.clone();
        ctx.add_function(
            "links_to",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "links_to", 1, 1)?;
                let link = str_arg(&a, 0, "links_to")?.unwrap_or_default();
                Ok(s.items[me].links.iter().any(|l| l.link_type == link))
            },
        )
        .map_err(decl)?;
    }
    {
        let s = s.clone();
        ctx.add_function(
            "linked_from",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "linked_from", 1, 1)?;
                let link = str_arg(&a, 0, "linked_from")?.unwrap_or_default();
                Ok(s.graph.incoming[me]
                    .iter()
                    .any(|e| s.graph.link_type(&s.items, me, e) == link)
                    || s.incoming_from_others
                        .get(&me)
                        .is_some_and(|types| types.contains(&link)))
            },
        )
        .map_err(decl)?;
    }
    Ok(())
}

fn json_to_cel(v: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .unwrap_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0))),
        J::String(s) => s.clone().into(),
        J::Array(a) => Value::List(Arc::new(a.iter().map(json_to_cel).collect())),
        J::Object(o) => {
            let m: HashMap<Key, Value> = o
                .iter()
                .map(|(k, v)| (Key::String(Arc::new(k.clone())), json_to_cel(v)))
                .collect();
            Value::Map(Map::from(m))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn project() -> (tempfile::TempDir, Project) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: sys\n  - name: sw\n    fields:\n      - {name: asil, type: {type: enum, values: [A, B, C, D]}}\n      - {name: prio, type: int}\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\nlinks:\n  - {name: refines, from: sw, to: sys}\n  - {name: relates}\n",
        )
        .unwrap();
        let s = "11111111-1111-4111-8111-111111111111";
        let w1 = "22222222-2222-4222-8222-222222222222";
        let w2 = "33333333-3333-4333-8333-333333333333";
        std::fs::write(
            d.path().join("r.md"),
            format!(
                "<tyr-item id=\"{s}\" type=\"sys\">\nBrake system\n</tyr-item>\n\
                 <tyr-item id=\"{w1}\" type=\"sw\" asil=\"C\" prio=\"3\" key=\"R-1\">\nBrake latency\n<tyr-link type=\"refines\" target=\"{s}\"/>\n</tyr-item>\n\
                 <tyr-item id=\"{w2}\" type=\"sw\" asil=\"A\">\nLogging\n<tyr-link type=\"relates\" target=\"{w1}\"/>\n</tyr-item>\n"
            ),
        )
        .unwrap();
        let m = Model::discover(d.path()).unwrap();
        let p = Project::scan(m);
        (d, p)
    }

    fn run(p: &Project, q: &str) -> Result<Vec<String>> {
        let g = Arc::new(Graph::new(p));
        let all: Vec<usize> = (0..p.items.len()).collect();
        Ok(Query::compile(q)?
            .filter(&World::single(p, &g), 0, &g, &all)?
            .into_iter()
            .map(|i| p.items[i].title.clone())
            .collect())
    }

    /// <tyr-item id="38811b5b-20bd-4f02-bc92-0f4a30d6993e" type="unittest">
    /// CEL queries over properties, typed fields and link functions; errors for typos.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"/>
    /// </tyr-item>
    #[test]
    fn queries() {
        let (_d, p) = project();
        assert_eq!(
            run(&p, r#"type == "sw""#).unwrap(),
            ["Brake latency", "Logging"]
        );
        assert_eq!(run(&p, r#"asil in ["C", "D"]"#).unwrap(), ["Brake latency"]);
        assert_eq!(
            run(&p, "has(fields.prio) && prio >= 3").unwrap(),
            ["Brake latency"]
        );
        assert_eq!(run(&p, r#"data.contains("Log")"#).unwrap(), ["Logging"]);
        assert_eq!(
            run(&p, r#"links.exists(l, l.type == "refines")"#).unwrap(),
            ["Brake latency"]
        );
        assert_eq!(
            run(&p, r#"reaches("11111111")"#).unwrap(),
            ["Brake latency", "Logging"]
        );
        assert_eq!(
            run(&p, r#"reaches("11111111", "refines")"#).unwrap(),
            ["Brake latency"]
        );
        assert_eq!(run(&p, r#"reached_by("R-1")"#).unwrap(), ["Brake system"]);
        assert_eq!(
            run(&p, r#"related("R-1")"#).unwrap(),
            ["Brake system", "Logging"]
        );
        assert_eq!(
            run(&p, r#"type == "sys" && linked_from("refines")"#).unwrap(),
            ["Brake system"]
        );
        assert_eq!(run(&p, r#"key == "R-1""#).unwrap(), ["Brake latency"]);
        assert!(run(&p, r#"reaches("nope")"#).is_err());
        assert!(run(&p, "type ==").is_err());
        assert!(run(&p, "1 + 1").is_err());
        // A field some items lack: those items do not match.
        assert_eq!(run(&p, "prio > 1").unwrap(), ["Brake latency"]);
        // A name that is neither a built-in variable nor a model field is an error.
        let e = run(&p, r#"typ == "sw""#).unwrap_err().to_string();
        assert!(e.contains("unknown variable 'typ'"), "{e}");
        // A type error on every item is reported.
        assert!(run(&p, r#"title > 1"#).is_err());
    }
}
