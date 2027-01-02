//! CEL queries over items.
//!
//! Variables per item: `id`, `type`, `file`, `line`, `title`, `data`, `key` (else the short
//! id), `fields` (map),
//! `links` (list of `{type, target}`), and every field name of the model as a top-level
//! variable. Functions: `reaches(ref[, link])`, `reached_by(ref[, link])`, `related(ref)`,
//! `links_to(link)`, `linked_from(link)`. `linked_from` also counts links written
//! into the project asked in the opened project and in those its model lists, never in one that only
//! another project lists; a link from an obsolete item it never counts. A reference may name an item of another project (a library's
//! key); `reaches`, `reached_by` and `related` then follow the links between the two projects,
//! the paths staying inside the one asked.
//!
//! All use of the `cel` crate is kept in this module.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::{Result, err};
use cel::extractors::Arguments;
use cel::objects::{Key, Map};
use cel::{Context, Env, ExecutionError, Program, Value};

use crate::graph::{Graph, ItemRef, World, key_or_short};
use crate::model::{FieldDef, ItemType};
use crate::scan::Project;
use crate::users::Listed;

mod given;
mod steps;
mod unset;
use steps::Steps;
pub(crate) use steps::refused_value;
mod names;
mod order;
pub use names::{Dropped, Never, Refusal, field_refusal, field_refusal_over};
pub(crate) use order::Fields;
use order::Ordered;
mod selection;
pub use names::{Place, Reads};
pub(crate) use selection::refused_unknown;
pub(crate) use selection::words as change_words;
pub use selection::{Changes, Waits};
pub use selection::{Selecting, Selections, Unknown, calls_selected, unknown_type};

/// Whether `e` says that a query has no answer about any item, rather than that something is
/// wrong with it: it takes too many steps, or asks a selection that is not known. What asked it
/// is to decide nothing then.
pub(crate) fn no_answer(e: &crate::Error) -> bool {
    steps::refused(e) || refused_unknown(e)
}

/// What the queries over the projects of one state find and share, kept by the snapshot
/// (ADR 0005): a query may read every project of it, and a rescan keeps the graphs of the
/// projects that did not change, so none of it is kept by a graph. A world made on its own
/// keeps nothing ([`World::queries`]).
///
/// It holds no project and no graph, neither a copy nor the shared one (ADR 0056): each
/// workspace of a server keeps one for every project its queries ask, and a snapshot read back
/// the same goes on with the one of the snapshot before, whose projects would stay with it.
#[derive(Default)]
pub struct Memo {
    /// By project (as the world counts them), query and whether sorted by key: the
    /// matching items in project order or by key, or why the query fails.
    pub(crate) answers: std::sync::Mutex<Answers>,
    /// By project: what every query over it shares.
    prepared: std::sync::Mutex<HashMap<usize, Arc<Prepared>>>,
    /// The opened project's selections, once a query asked (ADR 0047).
    selections: std::sync::Mutex<Option<Arc<Selections>>>,
}

/// The answers of queries, by project, query and whether sorted by key.
type Answers = HashMap<(usize, String, bool), std::result::Result<Arc<Vec<usize>>, String>>;

/// What every query over one project of a world shares, whatever it asks, each made when a
/// query first needs it.
#[derive(Default)]
struct Prepared {
    /// For tyr's functions.
    links: std::sync::OnceLock<Arc<Links>>,
    /// Each document's map, for the items' `doc`.
    docs: std::sync::OnceLock<Vec<Value>>,
}

impl Prepared {
    /// Project `k`'s, kept by the world's memo when it has one.
    fn of(world: &World, k: usize) -> Arc<Prepared> {
        let Some(memo) = world.queries else {
            return Default::default();
        };
        let mut kept = memo.prepared.lock().unwrap_or_else(|e| e.into_inner());
        kept.entry(k).or_default().clone()
    }

    fn docs(&self, project: &Project) -> &[Value] {
        self.docs.get_or_init(|| {
            (project.docs.iter())
                .map(|d| doc_map(d, Some(&project.model.documents)))
                .collect()
        })
    }
}

pub struct Query {
    env: Arc<Env>,
    program: Program,
    /// How it is run where it asks whether a value is given ([`given`]).
    asks: Option<given::Asks>,
    source: String,
    /// It compares by order, which each type's fields say ([`order`]).
    by_order: bool,
}

/// Variables every item has.
pub const VARIABLES: [&str; 12] = [
    "id", "type", "file", "line", "title", "text", "data", "key", "fields", "links", "obsolete",
    "doc",
];

/// Variables every document has (beside its fields).
pub const DOC_VARIABLES: [&str; 9] = [
    "id", "type", "file", "line", "title", "key", "name", "dir", "fields",
];

/// What `doc` holds for an item beside the document's fields.
const DOC_KEYS: [&str; 7] = ["id", "type", "key", "name", "dir", "title", "fields"];

/// A document's fields as CEL values; an unset multiple field of `def` is `[]`, as for
/// items. Without `def` one without values is missing.
fn doc_fields(doc: &crate::scan::Document, def: Option<&ItemType>) -> HashMap<Key, Value> {
    let mut fields: HashMap<Key, Value> = HashMap::new();
    let empty = |v: &serde_json::Value| v.as_array().is_some_and(|l| l.is_empty());
    for (k, v) in (doc.fields.iter()).filter(|(_, v)| def.is_some() || !empty(v)) {
        fields.insert(Key::String(Arc::new(k.clone())), json_to_cel(v));
    }
    let fields_of = def.map(|d| d.fields.as_slice()).unwrap_or_default();
    for f in fields_of.iter().filter(|f| f.multiple) {
        if !doc.fields.contains_key(&f.name) {
            fields.insert(
                Key::String(Arc::new(f.name.clone())),
                Value::List(Arc::new(Vec::new())),
            );
        }
    }
    fields
}

/// A document as a CEL map: `id`, `type`, `key`, `name`, `dir`, `title` and its fields
/// (also under `fields`), as an item's `doc` gives it.
fn doc_map(doc: &crate::scan::Document, def: Option<&ItemType>) -> Value {
    let mut m: HashMap<Key, Value> = HashMap::new();
    let fields = doc_fields(doc, def);
    for (k, v) in &fields {
        m.insert(k.clone(), v.clone());
    }
    for name in DOC_KEYS.into_iter().filter(|n| *n != "fields") {
        if let Some(v) = doc.value(name) {
            m.insert(Key::String(Arc::new(name.into())), json_to_cel(&v));
        }
    }
    m.insert(
        Key::String(Arc::new("fields".into())),
        Value::Map(Map::from(fields)),
    );
    Value::Map(Map::from(m))
}

/// What a query is given to run with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    /// What it reads; an unset field of several values is `[]`.
    Read,
    /// The same, an unset field of several values missing.
    Values,
    /// As `Read`, a name the project lacks being one another project has.
    Across,
    /// Every variable and function, and nothing kept: a check that what is left out or
    /// kept changes no answer.
    #[cfg(test)]
    Everything,
}

/// Those of `fields` that hold several values wherever they are: a comparison of one
/// with a single value is a mistake CEL would answer with a silent false. A name that is
/// single in some item type (a shared field type) can be compared.
fn multiple_fields<'a>(fields: impl Iterator<Item = &'a FieldDef>) -> BTreeSet<&'a str> {
    let (mut several, mut one) = (BTreeSet::new(), BTreeSet::new());
    for f in fields {
        match f.multiple {
            true => several.insert(f.name.as_str()),
            false => one.insert(f.name.as_str()),
        };
    }
    several.retain(|n| !one.contains(n));
    several
}

/// Names of functions tyr adds to CEL.
pub const FUNCTIONS: [&str; 6] = [
    "reaches",
    "reached_by",
    "related",
    "links_to",
    "linked_from",
    "selected",
];

/// How a search box reads what was typed: nothing, words for titles, keys, text and
/// fields (`list`'s `search`), or a CEL query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryMode {
    Empty,
    Text,
    Cel,
}

/// Whether `text` is meant as a query or as words: a query has an operator (`==`, `!=`,
/// `<=`, `>=`, `<`, `>` between spaces, `&&`, `||`, `in [`), a quote, a call (`size(`,
/// `title.contains(`) or is a negated name (`!obsolete`), or is `obsolete`. Words with
/// brackets or a dash (`Brake (front)`, `STK-5`) stay words. The search boxes of both UIs
/// decide by this, and so does the filter of the web UI's tree, which also takes a
/// comparison without spaces (`risk>3`) for a query.
pub fn classify(text: &str) -> QueryMode {
    let t = text.trim();
    if t.is_empty() {
        return QueryMode::Empty;
    }
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let operator = [
        "==", "!=", "<=", ">=", "&&", "||", "\"", "'", " < ", " > ", " in [",
    ]
    .iter()
    .any(|o| t.contains(o));
    // A call: a name right before `(`, which words seldom have (`size(x)`, `a.b(`).
    let chars: Vec<char> = t.chars().collect();
    let call = chars
        .windows(2)
        .any(|w| ident(w[0]) && w[1] == '(' && !w[0].is_ascii_digit());
    let negated = t.strip_prefix('!').is_some_and(|r| {
        let r = r.trim_start();
        !r.is_empty() && r.chars().all(|c| ident(c) || c == '.')
    });
    if operator || call || negated || t == "obsolete" {
        QueryMode::Cel
    } else {
        QueryMode::Text
    }
}

/// The words of a search, lower-cased.
pub fn search_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether a search returns to an earlier one, for the search views to choose again the
/// items that one had chosen: the same text, or (words) each
/// word now part of a word then, as when words typed after it are deleted again. A query
/// returns only as the same text.
pub fn returns_to(now: &str, then: &str, query: bool) -> bool {
    let (now, then) = (search_words(now), search_words(then));
    if now.is_empty() {
        return false;
    }
    if query {
        return now == then;
    }
    now.iter()
        .all(|w| then.iter().any(|t| t.contains(w.as_str())))
}

/// Whether every one of `words` (from [`search_words`]) occurs in the title or the key, in
/// any case: what the web UI matches as it is typed, in the index it holds.
pub fn words_match(words: &[String], key: Option<&str>, title: &str) -> bool {
    let title = title.to_lowercase();
    let key = key.map(str::to_lowercase).unwrap_or_default();
    words
        .iter()
        .all(|w| title.contains(w.as_str()) || key.contains(w.as_str()))
}

/// How well `words` (from [`search_words`]) match an item, in any case: `Some(0)` when
/// every word occurs in the title or the key, `Some(1)` when every word occurs in the
/// title, the key or the text as read (`text`, called only then), `Some(2)` when some word
/// occurs in one of the text `fields` alone (name and value, read only when the text lacks
/// a word), `None` otherwise. With rank 2 come the names of the fields that hold a word
/// nothing else has. What `list`'s `search` and the search views match, the first rank
/// listed first.
pub fn words_rank<'a>(
    words: &[String],
    key: Option<&str>,
    title: &str,
    text: impl FnOnce() -> String,
    fields: impl FnOnce() -> Vec<(&'a str, String)>,
) -> Option<(u8, Vec<&'a str>)> {
    let title = title.to_lowercase();
    let key = key.map(str::to_lowercase).unwrap_or_default();
    let mut missing: Vec<&String> = (words.iter())
        .filter(|w| !title.contains(w.as_str()) && !key.contains(w.as_str()))
        .collect();
    if missing.is_empty() {
        return Some((0, Vec::new()));
    }
    let text = text().to_lowercase();
    missing.retain(|w| !text.contains(w.as_str()));
    if missing.is_empty() {
        return Some((1, Vec::new()));
    }
    let mut found = vec![false; missing.len()];
    let mut names = Vec::new();
    for (name, value) in fields() {
        let value = value.to_lowercase();
        let mut holds = false;
        for (found, w) in found.iter_mut().zip(&missing) {
            if value.contains(w.as_str()) {
                *found = true;
                holds = true;
            }
        }
        if holds {
            names.push(name);
        }
    }
    found.iter().all(|f| *f).then_some((2, names))
}

/// How many of the matches of words hold one in fields alone, after their number; empty
/// for none.
pub fn in_fields_only(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} in fields only"),
    }
}

/// Whether `source` is a query by CEL's grammar, as [`Query::compile`] decides it,
/// without the interpreter (but for `[,]` and `{,}`, which only this refuses, and nesting
/// deeper than about 96 levels, which only `Query::compile` refuses): the web UI checks what is typed in the search box with it,
/// which keeps `Env::stdlib` (its functions) and the ANTLR parser out of the browser's
/// wasm, 436 KB of 3.7 MB. The server runs the query with [`Query::compile`].
///
/// Caveat: `cel::parser::PrattParser` is `#[doc(hidden)]`, behind cel's feature
/// `parser_pratt`, a parser still being written upstream; a cel release may change or
/// remove it. The test `syntax_check_agrees_with_compile` fails when it accepts or
/// refuses otherwise than [`Query::compile`], and cel's version is pinned (workspace
/// `Cargo.toml`) so that a bump is deliberate. If it goes, use the public
/// `cel::parser::Parser::new().enable_optional_syntax(true)` here (ANTLR without
/// `Env::stdlib`: 107 KB saved instead of 436 KB).
pub fn check_syntax(source: &str) -> Result<()> {
    cel::parser::PrattParser::new()
        // As `Env::stdlib`, which allows `a.?b`, `a[?b]`, `[?a]` and `{?k: v}`; its
        // macros are the standard ones, the parser's default.
        .enable_optional_syntax(true)
        .parse(source)
        .map(|_| ())
        .map_err(|e| not_a_query(source, e))
}

/// The name that `source` gives `has` alone, as in `has(status)`, which is no query: what is
/// quoted left out, and a variable of a macro (`links.exists(l, has(l))`), which is no field.
fn has_a_bare_name(source: &str) -> Option<&str> {
    static HAS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#""(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\bhas\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)"#,
        )
        .expect("valid pattern")
    });
    let name = (HAS.captures_iter(source)).find_map(|c| c.get(1))?.as_str();
    let macros = ["all", "exists", "exists_one", "filter", "map"];
    let variable = macros.iter().any(|m| {
        source.split(&format!(".{m}(")).skip(1).any(|rest| {
            (rest.trim_start().strip_prefix(name)).is_some_and(|r| r.trim_start().starts_with(','))
        })
    });
    (!variable && !VARIABLES.contains(&name)).then_some(name)
}

/// That `source` is no query by the grammar: what `e` says of it, but for the usual slips, a
/// single `=` and `has` of a bare name, how equality and that are written.
fn not_a_query(source: &str, e: impl std::fmt::Display) -> crate::Error {
    let bytes = source.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let single = (0..bytes.len()).any(|i| {
        let c = bytes[i];
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == b'\\' => escaped = true,
            Some(q) if q == c => quote = None,
            Some(_) => {}
            None if matches!(c, b'"' | b'\'') => quote = Some(c),
            None => {
                let before = i.checked_sub(1).map(|j| bytes[j]);
                return c == b'='
                    && !matches!(before, Some(b'=' | b'!' | b'<' | b'>'))
                    && bytes.get(i + 1) != Some(&b'=');
            }
        }
        false
    });
    match single {
        true => err!(
            InvalidInput,
            "invalid query: equality is written `==`, not `=`"
        ),
        false => {
            let e = e.to_string();
            // `has` takes `a.b` only: a field is asked for by `fields`.
            if !e.contains("argument to has()") {
                return err!(InvalidInput, "invalid query: {e}");
            }
            match has_a_bare_name(source) {
                Some(name) => err!(
                    InvalidInput,
                    "invalid query: whether a field has a value is asked by \
                     `has(fields.{name})`, not `has({name})`"
                ),
                None => err!(
                    InvalidInput,
                    "invalid query: `has()` takes a field of something, such as \
                     `has(fields.status)` or `has(doc.status)`"
                ),
            }
        }
    }
}

/// The words a query that failed was probably meant to search for: it is nothing but words
/// (`frost`, `"frost sensor"`), with no comparison, call or field.
pub(crate) fn only_words(source: &str) -> Option<&str> {
    let s = source.trim();
    let bare = (['"', '\''].iter())
        .find_map(|q| s.strip_prefix(*q)?.strip_suffix(*q))
        .unwrap_or(s);
    let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == ' ';
    (!bare.trim().is_empty() && bare.chars().all(word)).then_some(bare)
}

impl Query {
    pub fn compile(source: &str) -> Result<Query> {
        let env = Arc::new(Env::stdlib());
        let program = env.compile(source).map_err(|e| not_a_query(source, e))?;
        let asks = given::asks(program.expression());
        Ok(Query {
            by_order: order::compares(program.expression()),
            env,
            program,
            asks,
            source: source.to_string(),
        })
    }

    /// What it evaluates to in `ctx`, which has its variables, and the maps and lists it asks;
    /// `ordered`: as it runs over the type of what is asked.
    fn execute(
        &self,
        ctx: &Context,
        ordered: Option<&Ordered>,
    ) -> std::result::Result<Value, ExecutionError> {
        match (ordered, &self.asks) {
            (Some(o), _) => ctx.resolve(&o.program),
            (None, Some(a)) => ctx.resolve(&a.program),
            (None, None) => self.program.execute(ctx),
        }
    }

    /// How it runs over what has `fields`, where it compares an enum field of them by order.
    fn ordered(&self, fields: Fields, others: &[Fields]) -> Option<Ordered> {
        let e = match &self.asks {
            Some(a) => &a.program,
            None => self.program.expression(),
        };
        (self.by_order)
            .then(|| Ordered::of(e, fields, others))
            .flatten()
    }

    /// Whether the query reads the variable `name` (such as `text`).
    pub fn reads(&self, name: &str) -> bool {
        self.program.references().has_variable(name)
    }

    /// Whether the query calls the function `name` (such as `selected`).
    pub fn calls(&self, name: &str) -> bool {
        self.program.references().has_function(name)
    }

    /// Whether the query may look at lists element by element, all that counts as steps
    /// ([`steps`]), or ask a selection whose queries may: by its words, so also when one
    /// stands in a string.
    pub(crate) fn loops(&self) -> bool {
        (["all", "exists", "filter", "map", "selected"].iter()).any(|w| self.source.contains(w))
    }

    /// The selection types the query names in `selected("TYPE")`, as written; `None` for
    /// an argument that is no string literal.
    pub fn selected_names(&self) -> Vec<Option<String>> {
        let mut out = Vec::new();
        selection::selected_names(self.program.expression(), &mut out);
        out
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
        Ok(self
            .filter_with(world, k, graph, candidates, Given::Read, None)?
            .0)
    }

    /// [`Query::filter`], where a field of several values that is not set is missing, as one
    /// of a single value is, instead of an empty list: `!("test" in kinds)` does not match an
    /// item without `kinds`. For a rule that lets the items it matches off something (ADR
    /// 0049): one without a value is not let off by a query that reads the field. Each item
    /// is judged by itself, so that the answer for one never depends on the others: a query
    /// that fails on an item does not match it, and what failed first is told beside the
    /// matches, also on a single item. A field this project lacks altogether (the rule spans several) has no value.
    pub fn filter_with_values(
        &self,
        world: &World,
        k: usize,
        graph: &Arc<Graph>,
        candidates: &[usize],
    ) -> Result<(Vec<usize>, Option<Failed>)> {
        let (found, problem, on_one) =
            self.filter_with(world, k, graph, candidates, Given::Values, None)?;
        let failed = |message, of_a_value| Failed {
            message,
            of_a_value,
        };
        let problem = problem.map(|m| failed(m, false));
        Ok((found, problem.or_else(|| on_one.map(|m| failed(m, true)))))
    }

    /// [`Query::filter`] over one of several projects whose items are asked together, the
    /// names checked over all of them ([`Query::refusal_over`]): an item of a project that
    /// lacks a field does not match a query that needs it. Beside the matches, what failed
    /// first on an item that has what the query reads: such an item does not match either,
    /// which is no answer about it.
    pub fn filter_across(
        &self,
        world: &World,
        k: usize,
        graph: &Arc<Graph>,
        candidates: &[usize],
    ) -> Result<(Vec<usize>, Option<String>)> {
        let (found, problem, _) =
            self.filter_with(world, k, graph, candidates, Given::Across, None)?;
        Ok((found, problem))
    }

    /// Refuse a field of several values treated as one (`market == "eu"`) in a query over
    /// items of `types`.
    pub fn check_multiple<'a>(&self, types: impl Iterator<Item = &'a ItemType>) -> Result<()> {
        let multiple = multiple_fields(types.flat_map(|t| t.fields.iter()));
        match multiple.is_empty() {
            true => Ok(()),
            false => check_lists(self.program.expression(), &multiple),
        }
    }

    /// [`Query::filter`], with what `given` says. With `missing`, the items that match only when
    /// a value they lack is `null`, and there what was missing ([`Query::unset`]).
    fn filter_with(
        &self,
        world: &World,
        k: usize,
        graph: &Arc<Graph>,
        candidates: &[usize],
        given: Given,
        mut missing: Option<&mut BTreeSet<Place>>,
    ) -> Result<(Vec<usize>, Option<String>, Option<String>)> {
        #[cfg(test)]
        let everything = given == Given::Everything;
        #[cfg(not(test))]
        let everything = false;
        let project = world
            .member(k)
            .ok_or_else(|| err!(Internal, "query over a project that is not loaded"))?
            .project;
        // `graph` is the world's for project `k`: what is kept is kept by `k`.
        debug_assert!(world.member(k).is_some_and(|m| Arc::ptr_eq(m.graph, graph)));
        let prepared = match everything {
            true => Default::default(),
            false => Prepared::of(world, k),
        };
        let field_names: BTreeSet<&str> = project
            .model
            .items
            .iter()
            .flat_map(|i| i.fields.iter().map(|f| f.name.as_str()))
            .collect();
        self.check_multiple(project.model.items.iter())?;
        if let Some(m) = self.yes_or_no_misused() {
            return Err(err!(InvalidInput, "{m}"));
        }
        // Only what the program reads is given to it (an unread variable or function cannot
        // change its answer); `text` as read, for one, costs a pass over every item's text.
        let refs = self.program.references();
        let reads = |name: &str| everything || refs.has_variable(name);
        let [
            id,
            ty,
            file,
            line,
            title,
            text,
            data,
            key,
            fields_var,
            links_var,
            obsolete,
            doc,
        ] = VARIABLES.map(reads);
        let read_fields: Vec<&str> = (field_names.iter().copied())
            .filter(|name| !FUNCTIONS.contains(name) && reads(name))
            .collect();
        let calls = everything || FUNCTIONS.iter().any(|f| refs.has_function(f));
        let asked = calls.then(|| Asked::new(world, k, &prepared));
        let docs = match doc {
            true => prepared.docs(project),
            false => &[],
        };
        // The opened project's selections, for `selected`: a type that is none of them is
        // refused before any item is read, so that `!selected("typo")` never matches all.
        let selections = match everything || refs.has_function("selected") {
            false => None,
            true => match Selections::of(world) {
                Ok(s) => Some(s),
                Err(_) if !refs.has_function("selected") => None,
                Err(e) => return Err(err!(InvalidInput, "query failed: {e}")),
            },
        };
        if let Some(s) = &selections {
            for ty in self.selected_names().into_iter().flatten() {
                if let Err(e) = s.contains(
                    &ty,
                    ItemRef {
                        project: k,
                        item: 0,
                    },
                ) {
                    return Err(err!(InvalidInput, "query failed: selected: {e}"));
                }
            }
            // Nor is a selection that is not known the empty one.
            for ty in self.selected_names() {
                if let Some(e) = s.refused(world, ty.as_deref(), k) {
                    return Err(err!(InvalidInput, "{e}"));
                }
            }
        }
        let mut out = Vec::new();
        let mut first_error: Option<String> = None;
        // The same with its item: a value the query cannot take, such as text of a number.
        let mut on_one: Option<String> = None;
        let mut errors = 0;
        // With `Given::Values`: what failed first, with its item.
        let mut problem: Option<String> = None;
        // With `Given::Values`: the maps of the documents met.
        let mut values: HashMap<usize, Value> = HashMap::new();
        // And what the query may ask of each.
        let mut given_docs: HashMap<usize, Value> = HashMap::new();
        // A list without values (`kinds=","`) is no value where unset ones are missing.
        let has_value = |v: &serde_json::Value| {
            given != Given::Values || v.as_array().is_none_or(|l| !l.is_empty())
        };
        let steps = Steps::of_query(candidates.len());
        let in_maps = match missing.is_some() {
            true => self.reads_of(),
            false => Reads::default(),
        };
        // By type, each made for its first item.
        let mut ordered: HashMap<&str, Option<Ordered>> = HashMap::new();
        let types: Vec<Fields> = (project.model.items.iter().filter(|_| self.by_order))
            .map(|t| Fields {
                own: &t.fields,
                doc: &project.model.documents.fields,
            })
            .collect();
        for &i in candidates {
            crate::stop::here();
            #[cfg(test)]
            crate::growth::step();
            let it = &project.items[i];
            let mut fails = |e: String| {
                problem.get_or_insert_with(|| format!("{e} (on {})", key_or_short(project, it)));
            };
            let mut ctx = Context::with_env(self.env.clone());
            ctx.set_interrupt(&steps);
            if id {
                ctx.add_variable_from_value("id", it.id.clone());
            }
            if ty {
                ctx.add_variable_from_value("type", it.item_type.clone());
            }
            if file {
                ctx.add_variable_from_value("file", it.file.clone());
            }
            if line {
                ctx.add_variable_from_value("line", it.line as i64);
            }
            if title {
                ctx.add_variable_from_value("title", it.title.clone());
            }
            // As read: references as their text, without tags, ids or link addresses;
            // `data` is the text as written.
            if text {
                ctx.add_variable_from_value("text", crate::refs::as_read(&it.data).into_owned());
            }
            if data {
                ctx.add_variable_from_value("data", it.data.clone());
            }
            if obsolete {
                ctx.add_variable_from_value("obsolete", it.obsolete);
            }
            if key {
                ctx.add_variable_from_value("key", key_or_short(project, it));
            }
            if let Some(asks) = &self.asks {
                let doc = project.docs.get(it.doc).map(|d| (it.doc, d));
                asks.add(&mut ctx, &it.fields, doc, &mut given_docs);
            }
            // For `missing`: `fields` and `doc` as given.
            let mut maps: (HashMap<Key, Value>, HashMap<Key, Value>) = Default::default();
            if doc && let Some(doc) = docs.get(it.doc) {
                let doc = match given {
                    Given::Values => (values.entry(it.doc))
                        .or_insert_with(|| doc_map(&project.docs[it.doc], None))
                        .clone(),
                    _ => doc.clone(),
                };
                if let (Some(_), Value::Map(m)) = (&missing, &doc) {
                    maps.1.clone_from(&m.map);
                }
                ctx.add_variable_from_value("doc", doc);
            }
            // A multiple field that is not set is an empty list, so that `"uk" in market`
            // is false rather than an error.
            let mut empty: Vec<&str> = Vec::new();
            if fields_var || !read_fields.is_empty() {
                let mut fields: HashMap<Key, Value> = HashMap::new();
                if fields_var {
                    for (k, v) in it.fields.iter().filter(|(_, v)| has_value(v)) {
                        fields.insert(Key::String(Arc::new(k.clone())), json_to_cel(v));
                    }
                }
                if given != Given::Values
                    && let Some(def) = project.model.item_type(&it.item_type)
                {
                    for f in def.fields.iter().filter(|f| f.multiple) {
                        if !it.fields.contains_key(&f.name) {
                            if fields_var {
                                fields.insert(
                                    Key::String(Arc::new(f.name.clone())),
                                    Value::List(Arc::new(Vec::new())),
                                );
                            }
                            empty.push(&f.name);
                        }
                    }
                }
                if fields_var {
                    if missing.is_some() {
                        maps.0.clone_from(&fields);
                    }
                    ctx.add_variable_from_value("fields", Value::Map(Map::from(fields)));
                }
            }
            for name in &read_fields {
                if let Some(v) = it.fields.get(*name).filter(|v| has_value(v)) {
                    ctx.add_variable_from_value(name.to_string(), json_to_cel(v));
                } else if empty.contains(name) {
                    ctx.add_variable_from_value(
                        name.to_string(),
                        Value::List(Arc::new(Vec::new())),
                    );
                }
            }
            if links_var {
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
            }
            if let Some(asked) = &asked {
                add_functions(&mut ctx, asked.clone(), i)?;
            }
            if let Some(sel) = &selections {
                add_selected(
                    &mut ctx,
                    sel.clone(),
                    ItemRef {
                        project: k,
                        item: i,
                    },
                )?;
            }

            let ordered = match self.by_order {
                false => None,
                true => (ordered.entry(&it.item_type))
                    .or_insert_with(|| {
                        let def = project.model.item_type(&it.item_type);
                        let fields = Fields {
                            own: def.map_or(&[], |d| &d.fields),
                            doc: &project.model.documents.fields,
                        };
                        self.ordered(fields, &types)
                    })
                    .as_ref(),
            };
            if let Some(o) = ordered {
                o.add(&mut ctx);
            }

            let mut answer = self.execute(&ctx, ordered);
            if let Some(missing) = &mut missing {
                let mut nulls: BTreeSet<Place> = BTreeSet::new();
                // A value at a time, as the query comes to need it.
                loop {
                    let null = |map: &mut HashMap<Key, Value>, name: &Arc<String>| {
                        map.insert(Key::String(name.clone()), Value::Null).is_none()
                    };
                    let place = match &answer {
                        Err(ExecutionError::UndeclaredReference(name))
                            if field_names.contains(name.as_str()) =>
                        {
                            ctx.add_variable_from_value(name.to_string(), Value::Null);
                            Place::Item(name.to_string())
                        }
                        Err(ExecutionError::NoSuchKey(name)) => {
                            let key = Key::String(name.clone());
                            if in_maps.in_fields.contains(name.as_str())
                                && !maps.0.contains_key(&key)
                            {
                                null(&mut maps.0, name);
                                let fields = Value::Map(Map::from(maps.0.clone()));
                                ctx.add_variable_from_value("fields", fields);
                                Place::Item(name.to_string())
                            } else if in_maps.doc.contains(name.as_str()) && null(&mut maps.1, name)
                            {
                                let doc = Value::Map(Map::from(maps.1.clone()));
                                ctx.add_variable_from_value("doc", doc);
                                Place::Doc(name.to_string())
                            } else {
                                break;
                            }
                        }
                        _ => break,
                    };
                    nulls.insert(place);
                    answer = self.execute(&ctx, ordered);
                }
                match answer {
                    Ok(Value::Bool(true)) if !nulls.is_empty() => {
                        out.push(i);
                        missing.extend(nulls);
                    }
                    Err(ExecutionError::Interrupted) => return Err(steps.refusal()),
                    _ => {}
                }
                continue;
            }
            match answer {
                Ok(Value::Bool(true)) => out.push(i),
                Ok(Value::Bool(false)) => {}
                Ok(other) => {
                    let e = err!(
                        InvalidInput,
                        "the query must evaluate to true or false, but gave {other:?}"
                    );
                    if given != Given::Values {
                        return Err(e);
                    }
                    fails(e.to_string());
                }
                // Not an answer about this item: none is given at all, whatever `given` says.
                Err(ExecutionError::Interrupted) => return Err(steps.refusal()),
                // A field of another project the rule or query spans: no value here.
                Err(ExecutionError::UndeclaredReference(name))
                    if matches!(given, Given::Values | Given::Across)
                        && refs.has_variable(name.as_str()) => {}
                Err(ExecutionError::UndeclaredReference(name)) => {
                    // A model field this item lacks: no match. Anything else is a typo.
                    if !field_names.contains(name.as_str()) {
                        let types: Vec<&ItemType> = project.model.items.iter().collect();
                        let (e, known) = unknown_variable(&name, &types, false);
                        return Err(err!(InvalidInput, "{e}{known}"));
                    }
                }
                Err(ExecutionError::NoSuchKey(_)) => {} // e.g. fields.x on an item without x
                Err(e @ ExecutionError::FunctionError { .. }) => {
                    // A bad argument to a tyr function (e.g. an unknown reference) is the same
                    // for every item: report it.
                    let e = err!(InvalidInput, "query failed: {e}");
                    if given != Given::Values {
                        return Err(e);
                    }
                    fails(e.to_string());
                }
                Err(e) => {
                    // Type errors and the like. Report them when no item could be evaluated,
                    // since the query is then most likely wrong rather than the data.
                    errors += 1;
                    if given == Given::Across {
                        fails(e.to_string());
                    }
                    if first_error.is_none() {
                        first_error = Some(e.to_string());
                        on_one = Some(format!("{e} (on {})", key_or_short(project, it)));
                    }
                }
            }
        }
        if errors > 0 && errors == candidates.len() {
            let e = err!(
                InvalidInput,
                "query failed for every item: {}",
                first_error.unwrap_or_default()
            );
            if !matches!(given, Given::Values | Given::Across) {
                return Err(e);
            }
            problem.get_or_insert_with(|| e.to_string());
        }
        Ok((out, problem, on_one))
    }
}

/// Why a rule's query has no answer about an item ([`Query::filter_with_values`]).
pub struct Failed {
    pub message: String,
    /// Of the value that an item has, not of the query itself: it answers for others.
    pub of_a_value: bool,
}

impl Query {
    /// Indices of the documents of `project` among `candidates` that match, in order. As
    /// for items, an error for one document means no match, and an error for every one is
    /// reported.
    pub fn filter_docs(&self, project: &Project, candidates: &[usize]) -> Result<Vec<usize>> {
        let def = &project.model.documents;
        let field_names: BTreeSet<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
        let multiple: BTreeSet<&str> = (def.fields.iter())
            .filter(|f| f.multiple)
            .map(|f| f.name.as_str())
            .collect();
        if !multiple.is_empty() {
            check_lists(self.program.expression(), &multiple)?;
        }
        let mut out = Vec::new();
        let mut first_error: Option<String> = None;
        let mut errors = 0;
        let steps = Steps::of_query(candidates.len());
        let ordered = self.ordered(
            Fields {
                own: &def.fields,
                doc: &[],
            },
            &[],
        );
        for &i in candidates {
            crate::stop::here();
            let doc = &project.docs[i];
            let mut ctx = Context::with_env(self.env.clone());
            ctx.set_interrupt(&steps);
            for name in ["id", "type", "file", "title", "key", "name", "dir"] {
                if let Some(v) = doc.value(name) {
                    ctx.add_variable_from_value(name, json_to_cel(&v));
                }
            }
            ctx.add_variable_from_value("line", doc.line as i64);
            let fields = doc_fields(doc, Some(def));
            for (k, v) in &fields {
                if let Key::String(name) = k
                    && !DOC_VARIABLES.contains(&name.as_str())
                {
                    ctx.add_variable_from_value(name.to_string(), v.clone());
                }
            }
            ctx.add_variable_from_value("fields", Value::Map(Map::from(fields)));
            if let Some(asks) = &self.asks {
                asks.add(&mut ctx, &doc.fields, None, &mut HashMap::new());
            }
            if let Some(o) = &ordered {
                o.add(&mut ctx);
            }
            match self.execute(&ctx, ordered.as_ref()) {
                Ok(Value::Bool(true)) => out.push(i),
                Ok(Value::Bool(false)) => {}
                Ok(other) => {
                    return Err(err!(
                        InvalidInput,
                        "the query must evaluate to true or false, but gave {other:?}"
                    ));
                }
                Err(ExecutionError::Interrupted) => return Err(steps.refusal()),
                Err(ExecutionError::UndeclaredReference(name)) => {
                    if !field_names.contains(name.as_str()) {
                        let (e, known) = unknown_variable(&name, &[def], true);
                        return Err(err!(InvalidInput, "{e}{known}"));
                    }
                }
                Err(ExecutionError::NoSuchKey(_)) => {}
                Err(e) => {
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
                "query failed for every document: {}",
                first_error.unwrap_or_default()
            ));
        }
        Ok(out)
    }
}

/// That a query over items of `types` (`docs`: over documents) reads the variable `name`,
/// which there is not; and, apart, those there are.
fn unknown_variable(name: &str, types: &[&ItemType], docs: bool) -> (String, String) {
    let variables: &[&str] = if docs { &DOC_VARIABLES } else { &VARIABLES };
    let mut known: Vec<&str> = variables.to_vec();
    let fields: BTreeSet<&str> = (types.iter())
        .flat_map(|t| t.fields.iter().map(|f| f.name.as_str()))
        .filter(|f| docs || !variables.contains(f))
        .collect();
    known.extend(fields);
    let near = crate::diagnostic::suggestion(name, &known);
    let known = known.join(", ");
    match docs {
        true => (
            format!("unknown variable '{name}' in a query of documents{near}"),
            format!(" (variables: {known})"),
        ),
        false => (
            format!("unknown variable '{name}' in query{near}"),
            format!(
                " (variables: {known}; functions: {}, and on strings contains, startsWith, endsWith, matches (a regular expression; (?i) ignores case), size; on lists (multiple fields, links) in, size, exists, all, filter, map)",
                FUNCTIONS.join(", ")
            ),
        ),
    }
}

/// Refuse what treats a multiple field (`market`, `fields.market`) as one value: `==`,
/// `!=` and ordering against it, and string functions called on it. The message names the
/// list form.
fn check_lists(e: &cel::IdedExpr, multiple: &BTreeSet<&str>) -> Result<()> {
    use cel::common::ast::{EntryExpr, Expr, operators};
    let list_field = |e: &cel::IdedExpr| -> Option<String> {
        match &e.expr {
            Expr::Ident(n) if multiple.contains(n.as_str()) => Some(n.clone()),
            Expr::Select(s) if !s.test && multiple.contains(s.field.as_str()) => {
                matches!(&s.operand.expr, Expr::Ident(f) if f == "fields")
                    .then(|| format!("fields.{}", s.field))
            }
            _ => None,
        }
    };
    fn shown(e: &cel::IdedExpr) -> String {
        match &e.expr {
            Expr::Literal(cel::common::ast::LiteralValue::String(s)) => {
                format!("\"{}\"", s.inner())
            }
            Expr::List(l) => format!(
                "[{}]",
                l.elements.iter().map(shown).collect::<Vec<_>>().join(", ")
            ),
            _ => "VALUE".into(),
        }
    }
    match &e.expr {
        Expr::Call(c) => {
            let (a, b) = (c.args.first(), c.args.get(1));
            let pair = match (a, b) {
                (Some(a), Some(b)) => match (list_field(a), list_field(b)) {
                    (Some(n), None) => Some((n, b)),
                    (None, Some(n)) => Some((n, a)),
                    _ => None,
                },
                _ => None,
            };
            // `market in ["eu", "uk"]` asks whether the list is an element of the other.
            if c.target.is_none()
                && c.func_name == operators::IN
                && let Some(name) = a.and_then(list_field)
            {
                let v = b.map(shown).unwrap_or_default();
                return Err(err!(
                    InvalidInput,
                    "{name} holds several values: use {name}.exists(m, m in {v})"
                ));
            }
            // A comparison with a list (`market == ["eu"]`) compares lists, as meant.
            if c.target.is_none()
                && let Some((name, other)) = pair
                && !matches!(other.expr, Expr::List(_))
            {
                let v = shown(other);
                match c.func_name.as_str() {
                    operators::EQUALS => {
                        return Err(err!(
                            InvalidInput,
                            "{name} holds several values: use {v} in {name}"
                        ));
                    }
                    operators::NOT_EQUALS => {
                        return Err(err!(
                            InvalidInput,
                            "{name} holds several values: use !({v} in {name})"
                        ));
                    }
                    operators::LESS
                    | operators::LESS_EQUALS
                    | operators::GREATER
                    | operators::GREATER_EQUALS => {
                        return Err(err!(
                            InvalidInput,
                            "{name} holds several values: compare each with {name}.exists(m, m {} {v})",
                            &c.func_name[1..c.func_name.len() - 1]
                        ));
                    }
                    _ => {}
                }
            }
            if let Some(t) = &c.target
                && let Some(name) = list_field(t)
                && [
                    "contains",
                    "startsWith",
                    "endsWith",
                    "matches",
                    "lowerAscii",
                    "upperAscii",
                    "trim",
                ]
                .contains(&c.func_name.as_str())
            {
                let arg = c.args.first().map(shown).unwrap_or_default();
                return Err(err!(
                    InvalidInput,
                    "{name} holds several values: use {name}.exists(m, m.{}({arg}))",
                    c.func_name
                ));
            }
            if let Some(t) = &c.target {
                check_lists(t, multiple)?;
            }
            for a in &c.args {
                check_lists(a, multiple)?;
            }
        }
        Expr::Comprehension(c) => {
            for x in [
                &c.iter_range,
                &c.accu_init,
                &c.loop_cond,
                &c.loop_step,
                &c.result,
            ] {
                check_lists(x, multiple)?;
            }
        }
        Expr::List(l) => {
            for x in &l.elements {
                check_lists(x, multiple)?;
            }
        }
        Expr::Map(m) => {
            for en in &m.entries {
                if let EntryExpr::MapEntry(me) = &en.expr {
                    check_lists(&me.key, multiple)?;
                    check_lists(&me.value, multiple)?;
                }
            }
        }
        Expr::Select(s) => check_lists(&s.operand, multiple)?,
        _ => {}
    }
    Ok(())
}

/// An item a reference names: of the listed project, or of another loaded one.
#[derive(Debug, Clone, Copy)]
enum Target {
    Here(usize),
    Elsewhere(ItemRef),
}

/// What names another loaded project in a reference.
struct OtherProject {
    k: usize,
    id: Option<String>,
    /// The opened model lists it, or it is the opened one. Its items are meant first.
    listed: bool,
}

/// The links between one project of a state and the others, as every query over it reads them,
/// and what it resolved. A link of another project counts when the opened model lists that
/// project ([`Listed`]): what another customer of a product writes, or whether it is there,
/// changes no answer here.
struct Links {
    /// For each item, the links it writes into other projects: (type, target).
    cross_out: HashMap<usize, Vec<(String, ItemRef)>>,
    /// For each item, the links other projects write into it: (type, source).
    cross_in: HashMap<usize, Vec<(String, ItemRef)>>,
    /// The sources of `cross_in` that are obsolete: `linked_from` does not count them, the
    /// functions that follow the trace do.
    retired: HashSet<ItemRef>,
    others: Vec<OtherProject>,
    /// Resolved references, so each reference is resolved once.
    cache: std::sync::Mutex<HashMap<String, Result<Target, String>>>,
}

/// What tyr's functions read while a query over one project runs: the projects as the state
/// asked holds them, shared with it, and only for as long as the query runs.
struct Asked {
    project: Arc<Project>,
    graph: Arc<Graph>,
    links: Arc<Links>,
    /// The graph of each of [`Links::others`].
    others: Vec<Arc<Graph>>,
}

impl Asked {
    /// Project `k` of the world, which is loaded.
    fn new(world: &World, k: usize, prepared: &Prepared) -> Arc<Asked> {
        let of = |k| world.member(k).expect("a loaded project");
        let asked = of(k);
        let links = (prepared.links)
            .get_or_init(|| Arc::new(Links::new(asked.project, world, k)))
            .clone();
        let others = (links.others.iter())
            .map(|o| of(o.k).graph.clone())
            .collect();
        Arc::new(Asked {
            project: asked.project.clone(),
            graph: asked.graph.clone(),
            links,
            others,
        })
    }
}

impl Links {
    fn new(project: &Project, world: &World, k: usize) -> Links {
        let listed = Listed::new(world);
        let mut cross_in: HashMap<usize, Vec<(String, ItemRef)>> = HashMap::new();
        let mut retired = HashSet::new();
        for (dst, sources) in &world.cross.incoming {
            if dst.project != k {
                continue;
            }
            for &(src, li) in sources.iter().filter(|(src, _)| listed.sees(src.project)) {
                let from = world.item(src);
                if from.obsolete {
                    retired.insert(src);
                }
                let link = &from.links[li];
                cross_in
                    .entry(dst.item)
                    .or_default()
                    .push((link.link_type.clone(), src));
            }
        }
        let mut cross_out: HashMap<usize, Vec<(String, ItemRef)>> = HashMap::new();
        for (src, targets) in &world.cross.outgoing {
            if src.project != k {
                continue;
            }
            for &(li, t) in targets {
                cross_out
                    .entry(src.item)
                    .or_default()
                    .push((project.items[src.item].links[li].link_type.clone(), t));
            }
        }
        // One that is not listed is known here only where a link that counts leads into it, as
        // from a product into a supplier of its own.
        let led_into: HashSet<usize> = (world.cross.outgoing.iter())
            .filter(|(src, _)| src.project == k || listed.sees(src.project))
            .flat_map(|(_, to)| to.iter().map(|(_, t)| t.project))
            .collect();
        let others = (0..world.members.len())
            .filter(|&j| j != k && (listed.sees(j) || led_into.contains(&j)))
            .filter(|&j| world.member(j).is_some())
            .map(|j| OtherProject {
                k: j,
                id: world.ids[j].map(str::to_string),
                listed: listed.sees(j),
            })
            .collect();
        Links {
            cross_out,
            cross_in,
            retired,
            others,
            cache: Default::default(),
        }
    }
}

impl Asked {
    fn items(&self) -> &[crate::scan::Item] {
        &self.project.items
    }

    /// An item of the project asked, or else of another one the opened model lists, or else of
    /// one such a project links into (`PROJECT:REF` names the project), so that a query can
    /// name a library's item by its key.
    fn resolve(&self, r: &str) -> Result<Target, ExecutionError> {
        let mut cache = self.links.cache.lock().unwrap_or_else(|e| e.into_inner());
        let res = cache
            .entry(r.to_string())
            .or_insert_with(|| self.resolve_uncached(r.trim()))
            .clone();
        res.map_err(|e| ExecutionError::function_error("reference", e))
    }

    fn resolve_uncached(&self, r: &str) -> Result<Target, String> {
        let here = match self.graph.resolve(self.items(), r) {
            Ok(i) => return Ok(Target::Here(i)),
            Err(e) if e.kind == crate::ErrorKind::NotFound => e.to_string(),
            Err(e) => return Err(e.to_string()),
        };
        let named = |o: &OtherProject, p: &str| {
            o.id.as_deref()
                .is_some_and(|id| id == p || id.rsplit('/').next() == Some(p))
        };
        let (only, r) = match r.rsplit_once(':') {
            Some((p, rest)) if self.links.others.iter().any(|o| named(o, p)) => (Some(p), rest),
            _ => (None, r),
        };
        let canon = crate::scan::canonical_id(r);
        let lower = r.to_lowercase();
        let hits = |graph: &Graph| -> Vec<usize> {
            if let Some(&i) = graph.by_id.get(&canon) {
                vec![i]
            } else if let Some(v) = graph.unique_values.get(r) {
                v.clone()
            } else {
                (graph.by_id.iter())
                    .filter(|(id, _)| {
                        id.starts_with(&lower) || id.replace('-', "").starts_with(&lower)
                    })
                    .map(|(_, &i)| i)
                    .collect()
            }
        };
        let of = |listed: bool| -> Vec<ItemRef> {
            (self.links.others.iter().zip(&self.others))
                .filter(|(o, _)| o.listed == listed && only.is_none_or(|p| named(o, p)))
                .flat_map(|(o, graph)| {
                    (hits(graph).into_iter()).map(|item| ItemRef { project: o.k, item })
                })
                .collect()
        };
        let mut found = of(true);
        if found.is_empty() {
            found = of(false);
        }
        match found.as_slice() {
            [] => Err(here),
            [one] => Ok(Target::Elsewhere(*one)),
            _ => Err(format!(
                "'{r}' matches several items of other projects; write PROJECT:{r}"
            )),
        }
    }

    /// Whether `from` reaches `to` inside the listed project (or is it), along links of
    /// type `link` when given.
    fn reaches_here(&self, from: usize, to: usize, link: Option<&str>) -> bool {
        from == to || self.graph.reaches(self.items(), from, to, link)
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

fn add_functions(ctx: &mut Context, s: Arc<Asked>, me: usize) -> Result<()> {
    let decl = |e: cel::DeclarationError| err!(Internal, "{e:?}");
    {
        let s = s.clone();
        ctx.add_function(
            "reaches",
            move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
                arity(&a, "reaches", 1, 2)?;
                let target = s.resolve(&str_arg(&a, 0, "reaches")?.unwrap_or_default())?;
                let link = str_arg(&a, 1, "reaches")?;
                let link = link.as_deref();
                Ok(match target {
                    Target::Here(t) => s.graph.reaches(s.items(), me, t, link),
                    // Through an item here that links into the other project.
                    Target::Elsewhere(t) => s.links.cross_out.iter().any(|(&m, out)| {
                        out.iter()
                            .any(|(lt, to)| *to == t && link.is_none_or(|l| l == lt))
                            && s.reaches_here(me, m, link)
                    }),
                })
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
                let link = link.as_deref();
                Ok(match source {
                    Target::Here(src) => s.graph.reached_by(s.items(), me, src, link),
                    Target::Elsewhere(src) => s.links.cross_in.iter().any(|(&m, ins)| {
                        ins.iter()
                            .any(|(lt, from)| *from == src && link.is_none_or(|l| l == lt))
                            && s.reaches_here(m, me, link)
                    }),
                })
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
                Ok(match other {
                    Target::Here(o) => s.graph.outgoing[me]
                        .iter()
                        .chain(s.graph.incoming[me].iter())
                        .any(|e| e.other == o),
                    Target::Elsewhere(o) => s
                        .links
                        .cross_out
                        .get(&me)
                        .into_iter()
                        .chain(s.links.cross_in.get(&me))
                        .flatten()
                        .any(|(_, x)| *x == o),
                })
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
                Ok(s.items()[me].links.iter().any(|l| l.link_type == link))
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
                // One from an obsolete item counts for nothing, as in coverage (ADR 0047).
                let here = s.graph.incoming[me].iter().any(|e| {
                    !s.items()[e.other].obsolete && s.graph.link_type(s.items(), me, e) == link
                });
                Ok(here
                    || (s.links.cross_in.get(&me)).is_some_and(|ins| {
                        (ins.iter()).any(|(lt, src)| *lt == link && !s.links.retired.contains(src))
                    }))
            },
        )
        .map_err(decl)?;
    }
    Ok(())
}

/// `selected("TYPE")`: whether the item is in the selection of an item of TYPE of the
/// opened project (ADR 0047).
fn add_selected(ctx: &mut Context, s: Arc<Selections>, me: ItemRef) -> Result<()> {
    ctx.add_function(
        "selected",
        move |Arguments(a): Arguments| -> Result<bool, ExecutionError> {
            arity(&a, "selected", 1, 1)?;
            let ty = str_arg(&a, 0, "selected")?.unwrap_or_default();
            s.contains(&ty, me)
                .map_err(|e| ExecutionError::function_error("selected", e))
        },
    )
    .map_err(|e| err!(Internal, "{e:?}"))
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

/// [`json_to_cel`], with every integer given as a decimal: a derived field's hole that
/// computes in decimals (ADR 0026), since CEL refuses to mix the two.
fn json_to_cel_float(v: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Number(n) => Value::Float(n.as_f64().unwrap_or(0.0)),
        J::Array(a) => Value::List(Arc::new(a.iter().map(json_to_cel_float).collect())),
        J::Object(o) => {
            let m: HashMap<Key, Value> = o
                .iter()
                .map(|(k, v)| (Key::String(Arc::new(k.clone())), json_to_cel_float(v)))
                .collect();
            Value::Map(Map::from(m))
        }
        other => json_to_cel(other),
    }
}

/// A CEL value as a field value; `None` for null.
fn cel_to_json(v: &Value) -> std::result::Result<Option<serde_json::Value>, String> {
    use serde_json::Value as J;
    Ok(Some(match v {
        Value::Null => return Ok(None),
        Value::Bool(b) => J::Bool(*b),
        Value::Int(i) => J::from(*i),
        Value::UInt(u) => J::from(*u),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(J::Number)
            .ok_or_else(|| format!("gives {f}, not a number"))?,
        Value::String(s) => J::String(s.to_string()),
        Value::List(l) => J::Array(
            l.iter()
                .map(|v| cel_to_json(v).map(|v| v.unwrap_or(J::Null)))
                .collect::<std::result::Result<_, _>>()?,
        ),
        other => return Err(format!("gives {other:?}, which a field cannot hold")),
    }))
}

/// Integer literals written as decimals (`2` → `2.0`), outside strings: the source of a
/// hole that computes in decimals.
fn decimal_literals(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 8);
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            // Whole characters: a string may hold any text (`"större"`).
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            if c == b'\\' {
                if let Some(next) = src[i..].chars().next() {
                    out.push(next);
                    i += next.len_utf8();
                }
            } else if c == q {
                quote = None;
            }
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = Some(c);
            out.push(c as char);
            i += 1;
            continue;
        }
        let word = |x: u8| x.is_ascii_alphanumeric() || x == b'_' || x == b'.';
        if c.is_ascii_digit() && (i == 0 || !word(b[i - 1])) {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            out.push_str(&src[start..i]);
            if i >= b.len() || !(word(b[i])) {
                out.push_str(".0");
            }
            continue;
        }
        // Copy one character (sources are UTF-8: copy whole characters).
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Whether a CEL source writes a decimal literal (`0.5`), outside strings.
pub fn has_decimal_literal(src: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q && prev != '\\' {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '.'
            && prev.is_ascii_digit()
            && chars.peek().is_some_and(char::is_ascii_digit)
        {
            return true;
        }
        prev = c;
    }
    false
}

/// A CEL expression that gives a value: a hole of a derived field (ADR 0026), compiled
/// once when the model is read and run once per item and scan.
pub struct ValueExpr {
    env: Arc<Env>,
    program: Program,
    /// The variables it reads, such as `sequence` or `doc`.
    pub vars: Vec<String>,
    /// It calls `pad`.
    pad: bool,
    /// It computes in decimals: integers are given to it as decimals and its integer
    /// literals were written as decimals.
    pub decimals: bool,
    /// How it runs where it compares an enum field by order ([`ValueExpr::over`]).
    ordered: Option<Box<Ordered>>,
}

impl std::fmt::Debug for ValueExpr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ValueExpr")
            .field("vars", &self.vars)
            .field("decimals", &self.decimals)
            .finish()
    }
}

/// `pad(value, width)`: the value as text, zeros added on the left up to `width`
/// characters (after a leading minus).
pub fn pad_text(s: &str, width: usize) -> String {
    let (sign, digits) = match s.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", s),
    };
    let n = digits.chars().count();
    if n >= width {
        return s.to_string();
    }
    format!("{sign}{}{digits}", "0".repeat(width - n))
}

/// A field value as the text a template writes: a number plainly, a list joined with
/// `, `.
pub fn template_text(v: &serde_json::Value) -> String {
    use serde_json::Value as J;
    match v {
        J::String(s) => s.clone(),
        J::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.to_string(),
            (None, Some(f)) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            (None, Some(f)) => f.to_string(),
            _ => n.to_string(),
        },
        J::Bool(b) => b.to_string(),
        J::Array(a) => a.iter().map(template_text).collect::<Vec<_>>().join(", "),
        J::Null => String::new(),
        J::Object(_) => v.to_string(),
    }
}

impl ValueExpr {
    /// Compile `source`; `decimals` makes it compute in decimals.
    pub fn compile(source: &str, decimals: bool) -> std::result::Result<ValueExpr, String> {
        let env = Arc::new(Env::stdlib());
        let written = if decimals {
            decimal_literals(source)
        } else {
            source.to_string()
        };
        let program = env.compile(&written).map_err(|e| e.to_string())?;
        let refs = program.references();
        let mut vars: Vec<String> = refs.variables().iter().map(|v| v.to_string()).collect();
        vars.sort();
        vars.dedup();
        let pad = refs.has_function("pad");
        Ok(ValueExpr {
            env,
            program,
            vars,
            pad,
            decimals,
            ordered: None,
        })
    }

    /// The same over what has `fields`, whose enums it compares by the order of their values;
    /// `others` are those of the other types its values may be of.
    pub(crate) fn over(mut self, fields: Fields, others: &[Fields]) -> ValueExpr {
        self.ordered = Ordered::of(self.program.expression(), fields, others).map(Box::new);
        self
    }

    /// Run it with the variables `get` gives (`doc` as an object). `Ok(None)`: a variable it
    /// reads has no value, so neither has the field.
    pub fn eval(
        &self,
        get: &dyn Fn(&str) -> Option<serde_json::Value>,
    ) -> std::result::Result<Option<serde_json::Value>, String> {
        let steps = Steps::of_value();
        let mut ctx = Context::with_env(self.env.clone());
        ctx.set_interrupt(&steps);
        for name in &self.vars {
            let Some(v) = get(name) else {
                return Ok(None);
            };
            let v = if self.decimals {
                json_to_cel_float(&v)
            } else {
                json_to_cel(&v)
            };
            ctx.add_variable_from_value(name.clone(), v);
        }
        if self.pad {
            ctx.add_function(
                "pad",
                |Arguments(a): Arguments| -> std::result::Result<Value, ExecutionError> {
                    arity(&a, "pad", 2, 2)?;
                    let width = match &a[1] {
                        Value::Int(i) => usize::try_from(*i).unwrap_or(0),
                        Value::UInt(u) => *u as usize,
                        Value::Float(f) => *f as usize,
                        _ => {
                            return Err(ExecutionError::function_error(
                                "pad",
                                "the width must be a number",
                            ));
                        }
                    };
                    let text = match &a[0] {
                        Value::String(s) => s.to_string(),
                        Value::Int(i) => i.to_string(),
                        Value::UInt(u) => u.to_string(),
                        Value::Float(f) => template_text(&serde_json::json!(f)),
                        other => format!("{other:?}"),
                    };
                    Ok(Value::from(pad_text(&text, width)))
                },
            )
            .map_err(|e| format!("{e:?}"))?;
        }
        let value = match &self.ordered {
            Some(o) => {
                o.add(&mut ctx);
                ctx.resolve(&o.program)
            }
            None => self.program.execute(&ctx),
        };
        match value {
            Ok(v) => cel_to_json(&v),
            Err(ExecutionError::Interrupted) => {
                Err(format!("{} {}", steps::TOO_MANY_OF_A_VALUE, steps.why()))
            }
            Err(ExecutionError::UndeclaredReference(_) | ExecutionError::NoSuchKey(_)) => Ok(None),
            Err(ExecutionError::DivisionByZero(_) | ExecutionError::RemainderByZero(_)) => {
                Err("division by zero".into())
            }
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {

    /// <tyr-item id="2daf1b07-63d3-4294-ab86-792c749201e7" type="unittest">
    /// A hole that computes in decimals writes its whole numbers as decimals, but never
    /// inside a string, which keeps any text as it is (`"större"`), escapes too.
    /// <tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"></tyr-link>
    /// </tyr-item>
    #[test]
    fn decimal_holes_keep_their_strings() {
        assert_eq!(
            decimal_literals(r#"x * 2 > 3 ? "större 1" : 'mindre \' 2'"#),
            r#"x * 2.0 > 3.0 ? "större 1" : 'mindre \' 2'"#
        );
        let e = ValueExpr::compile(r#"x * 2 > 3 ? "större" : "mindre""#, true).unwrap();
        let v = e
            .eval(&|n: &str| (n == "x").then(|| serde_json::json!(2)))
            .unwrap();
        assert_eq!(v, Some(serde_json::json!("större")));
    }
    use super::*;
    use crate::model::Model;

    fn project() -> (tempfile::TempDir, Arc<Project>) {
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
        let p = Arc::new(Project::scan(m));
        (d, p)
    }

    /// <tyr-item id="8e3f1c52-6a7d-4b09-b1e4-9c2d5a7f3e10" type="unittest">
    /// What is typed in a search box is read as words unless it has an operator, a quote,
    /// a call or a negation, or is `obsolete`; words match title, key, text or text fields in
    /// any case, every word, spread over them as they may be: those all in the title or key
    /// ranked first, then with the text, then with fields, naming the fields that hold what
    /// nothing else has. The text is read only when needed, the fields after it.
    /// <tyr-link type="verifies" target="a5e954e1-4558-4af6-8578-3abbad9956e8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_or_query() {
        use QueryMode::*;
        for (text, mode) in [
            ("", Empty),
            ("   ", Empty),
            ("brake pressure", Text),
            ("STK-5", Text),
            ("Brake (front)", Text),
            ("v1.2 release", Text),
            ("lights in the cabin", Text),
            ("type == \"sw-req\"", Cel),
            ("asil != 'A'", Cel),
            ("prio >= 2", Cel),
            ("prio > 2", Cel),
            ("asil in [\"C\", \"D\"]", Cel),
            ("title.contains(\"x\")", Cel),
            ("size(tags) == 0", Cel),
            ("reaches(\"SYS-1\")", Cel),
            ("obsolete", Cel),
            ("!obsolete", Cel),
            ("a && b", Cel),
        ] {
            assert_eq!(classify(text), mode, "{text:?}");
        }
        let w = search_words("Brake  LAT");
        assert_eq!(w, ["brake", "lat"]);
        assert!(words_match(&w, Some("R-1"), "Brake latency"));
        assert!(!words_match(&w, Some("R-1"), "Brake system"));
        assert!(words_match(&search_words("r-1"), Some("R-1"), "x"));
        assert!(words_match(&[], None, "anything"));
        let no_text = || -> String { panic!("the text is read only when needed") };
        let unread = || -> Vec<(&str, String)> { panic!("the fields are read only when needed") };
        assert_eq!(
            words_rank(&w, Some("R-1"), "Brake latency", no_text, unread),
            Some((0, vec![]))
        );
        let text = || "The latency of the pedal".to_string();
        let rank = |title: &str, words: &str| {
            let fields = || {
                vec![
                    ("source", "Mail of the BRAKE team".to_string()),
                    ("note", "a brake, at 20 °C".to_string()),
                ]
            };
            words_rank(&search_words(words), Some("R-1"), title, text, fields)
        };
        assert_eq!(
            words_rank(&w, Some("R-1"), "Brake system", text, unread),
            Some((1, vec![]))
        );
        // A word in the title, one in the text, the last in fields: which.
        assert_eq!(
            rank("Pedal", "pedal lat brake"),
            Some((2, vec!["source", "note"]))
        );
        assert_eq!(rank("Brake", "brake °c"), Some((2, vec!["note"])));
        assert_eq!(rank("Brake", "mail °c"), Some((2, vec!["source", "note"])));
        assert_eq!(rank("Brake", "mail gone"), None);
        assert_eq!(in_fields_only(0), "");
        assert_eq!(in_fields_only(7), ", 7 in fields only");
    }

    fn run(p: &Arc<Project>, q: &str) -> Result<Vec<String>> {
        let g = Arc::new(Graph::new(p));
        let all: Vec<usize> = (0..p.items.len()).collect();
        Ok(Query::compile(q)?
            .filter(&World::single(p, &g), 0, &g, &all)?
            .into_iter()
            .map(|i| p.items[i].title.clone())
            .collect())
    }

    /// The keys of the items that `q` finds among `items`, each `(key, attributes, links to)`.
    fn keys(items: &[(&str, &str, &[&str])], q: &str) -> String {
        let d = tempfile::tempdir().unwrap();
        let id = |k: &str| {
            let n = items.iter().position(|i| i.0 == k).unwrap();
            format!("{n:08x}-1111-4111-8111-111111111111")
        };
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            concat!(
                "files:\n  - {name: markdown, tags: hidden}\n",
                "items:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n",
                "links:\n  - {name: verifies, from: req, to: req}\n",
                "  - {name: reviews, from: req, to: req}\n",
            ),
        )
        .unwrap();
        let text: String = (items.iter())
            .map(|(key, more, to)| {
                let to: String = (to.iter())
                    .map(|t| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(t)))
                    .collect();
                let id = id(key);
                format!("<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\"{more}>\nT.\n{to}</tyr-item>\n\n")
            })
            .collect();
        std::fs::write(d.path().join("a.md"), text).unwrap();
        let ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
        let args = crate::api::list::ListArgs {
            query: Some(q.into()),
            ..Default::default()
        };
        let found = crate::api::list::list(&ws, &args).unwrap_or_else(|e| panic!("{q}: {e}"));
        let keys = found.items.into_iter().filter_map(|i| i.summary.key);
        keys.collect::<Vec<_>>().join(" ")
    }

    /// <tyr-item id="fe87088c-4644-437a-9381-6d31f5ff4f1f" type="unittest">
    /// `linked_from` does not count a link from an obsolete item, also with `!`, and counts one
    /// from another item beside it. An obsolete item that is asked itself answers as any other,
    /// and `links_to`, `reaches`, `reached_by` and `related` follow every link that is written.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn linked_from_leaves_out_obsolete_items() {
        let gone = " obsolete=\"true\"";
        let items: &[(&str, &str, &[&str])] = &[
            ("R-1", "", &[]),
            ("R-2", "", &[]),
            ("R-3", "", &[]),
            ("R-4", gone, &[]),
            ("T-1", "", &["R-1", "R-4"]),
            ("T-2", gone, &["R-1", "R-2"]),
        ];
        for (q, want) in [
            ("linked_from(\"verifies\")", "R-1"),
            ("!linked_from(\"verifies\") && key != \"T-1\"", "R-2 R-3"),
            ("obsolete && linked_from(\"verifies\")", "R-4"),
            ("!linked_from(\"reviews\") && key == \"R-1\"", "R-1"),
            (
                "links_to(\"verifies\") && (obsolete || !obsolete)",
                "T-1 T-2",
            ),
            ("reached_by(\"T-2\")", "R-1 R-2"),
            ("related(\"T-2\")", "R-1 R-2"),
            ("obsolete && reaches(\"R-2\", \"verifies\")", "T-2"),
        ] {
            assert_eq!(keys(items, q), want, "{q}");
        }
    }

    /// <tyr-item id="16d0c375-b002-4bac-ba5c-16429b3b0c69" type="unittest">
    /// `key` is the field `key`, else the first unique field, else the short id; a field
    /// called `key` must be unique.
    /// <tyr-link type="verifies" target="3c7ee04c-2ee6-4c6e-836f-025198756b9c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn key_stands_in_for_the_id() {
        let (_d, p) = project();
        let keys = |q: &str| {
            let g = Arc::new(Graph::new(&p));
            let all: Vec<usize> = (0..p.items.len()).collect();
            Query::compile(q)
                .unwrap()
                .filter(&World::single(&p, &g), 0, &g, &all)
                .unwrap()
                .into_iter()
                .map(|i| key_or_short(&p, &p.items[i]))
                .collect::<Vec<_>>()
        };
        // Without a key, an item's key is its short id, in a query too.
        assert_eq!(keys(r#"type == "sw""#), ["R-1", "33333333"]);
        assert_eq!(keys(r#"key == "33333333""#), ["33333333"]);
        assert_eq!(keys(r#"key.startsWith("R-")"#), ["R-1"]);

        // The field `key` wins over an earlier unique field.
        let d = tempfile::tempdir().unwrap();
        let model = "items:\n  - name: a\n    fields:\n      - {name: code, type: string, unique: true}\n      - {name: key, type: string, unique: true}\n";
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            d.path().join("r.md"),
            "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"a\" code=\"C-1\" key=\"K-1\">\nA\n</tyr-item>\n",
        )
        .unwrap();
        let q = Project::scan(Model::discover(d.path()).unwrap());
        assert_eq!(key_or_short(&q, &q.items[0]), "K-1");

        // A field called `key` that is not unique is refused.
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            model.replace("key, type: string, unique: true", "key, type: string"),
        )
        .unwrap();
        let e = Model::discover(d.path()).unwrap_err().to_string();
        assert!(
            e.contains("a field named 'key' is the item's key: add unique: true"),
            "{e}"
        );
    }

    /// <tyr-item id="38811b5b-20bd-4f02-bc92-0f4a30d6993e" type="unittest">
    /// CEL queries over properties, typed fields and link functions; errors for typos.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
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

    /// <tyr-item id="f0989107-8f27-4208-adb0-935e2e721223" type="unittest">
    /// A query's answer is the same whether it is given only the variables and functions
    /// it reads and what the snapshot built once, or everything built for it alone: for a
    /// corpus over every variable, function and error (fields named as a variable and
    /// multiple fields left unset among them), each query of the examples, over the
    /// opened project and an external one, cold and from what is kept; and a list's
    /// rows, sorted by key or not and cut at its limit, are those of that answer.
    /// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn query_answers_do_not_depend_on_what_is_built_once() {
        let corpus = [
            r#"type == "sw""#,
            r#"asil in ["C", "D"]"#,
            "has(fields.prio) && prio >= 3",
            "has(fields.status) && status != \"approved\"",
            r#"data.contains("Log") || text.contains("pedal")"#,
            r#"title.contains("Brake") && key.startsWith("R")"#,
            r#"id.startsWith("1") || file.endsWith(".md") && line > 3"#,
            "obsolete",
            "!obsolete && size(links) > 0",
            r#"doc.title.contains("brake") || doc.key.endsWith(".md")"#,
            r#"has(doc.owner) && doc.owner == "Brake team""#,
            "has(fields.market) || has(doc.market) && !has(fields.status)",
            r#"links.exists(l, l.type == "refines")"#,
            r#"links.exists(id, id.type == "verifies")"#,
            r#"[1].map(x, x + 1).size() == 1 && type != "x""#,
            r#"fields.asil in ["C", "D"] || asil == "D""#,
            "latency_ms < 100.0",
            r#"reaches("11111111") || reaches("SYS-BRK-1")"#,
            r#"reaches("SYS-BRK-1", "refines")"#,
            r#"reached_by("SYS-BRK-1") || reached_by("R-1")"#,
            r#"related("SYS-BRK-1")"#,
            r#"links_to("refines") && !linked_from("verifies")"#,
            r#"linked_from("satisfies")"#,
            r#"reaches("nope")"#,
            "typ == 1",
            "title > 1",
            "1 + 1",
        ];
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (_d, p) = project();
        let g = Arc::new(Graph::new(&p));
        let snaps: Vec<crate::api::Snapshot> =
            ["examples/brake", "examples/tractor", "examples/markdown"]
                .iter()
                .map(|e| crate::api::Snapshot::load(&top.join(e)).unwrap())
                .collect();
        let check =
            |what: &str, world: &World, k: usize, graph: &Arc<Graph>, queries: &[String]| {
                let n = world.member(k).unwrap().project.items.len();
                let all: Vec<usize> = (0..n).collect();
                let bare = World {
                    queries: None,
                    ids: world.ids.clone(),
                    members: world.members.clone(),
                    problems: world.problems.clone(),
                    versions: world.versions.clone(),
                    cross: world.cross,
                };
                for q in queries {
                    let Ok(c) = Query::compile(q) else { continue };
                    let full = c
                        .filter_with(&bare, k, graph, &all, Given::Everything, None)
                        .map(|f| f.0)
                        .map_err(|e| e.message);
                    for round in 0..2 {
                        let kept = c.filter(world, k, graph, &all).map_err(|e| e.message);
                        assert_eq!(kept, full, "{what} {k} {q} round {round}");
                    }
                }
            };
        let mut queries: Vec<String> = corpus.iter().map(|q| q.to_string()).collect();
        check("project", &World::single(&p, &g), 0, &g, &queries);
        // Fields named as a variable is (`text`), and a multiple field left unset.
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: req\n    fields:\n      - {name: text, type: string}\n      - {name: tags, type: string, multiple: true}\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("r.md"),
            "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"req\" text=\"short\">\nOne\n</tyr-item>\n\
             <tyr-item id=\"55555555-5555-4555-8555-555555555555\" type=\"req\" tags=\"a, b\">\nTwo\n</tyr-item>\n",
        )
        .unwrap();
        let shadowed = Arc::new(Project::scan(Model::discover(d.path()).unwrap()));
        assert!(
            shadowed.diagnostics.is_empty(),
            "{:?}",
            shadowed.diagnostics
        );
        let sg = Arc::new(Graph::new(&shadowed));
        let named: Vec<String> = [
            r#"text == "short""#,
            r#"has(fields.text) && fields.text == "short""#,
            r#"text.contains("One")"#,
            "size(tags) == 0",
            r#""a" in tags || size(fields.tags) > 1"#,
            r#"title == "Two" && tags == []"#,
        ]
        .iter()
        .map(|q| q.to_string())
        .collect();
        check("shadowed", &World::single(&shadowed, &sg), 0, &sg, &named);
        for (snap, name) in snaps.iter().zip(["brake", "tractor", "markdown"]) {
            queries.extend(snap.project.queries.iter().map(|q| q.spec.q.clone()));
            let w = snap.world();
            for (k, m) in w.members.iter().enumerate() {
                if let Some(m) = m {
                    check(name, &w, k, m.graph, &queries);
                }
            }
            // A list's rows, sorted and cut from what is kept: as sorted and cut from an
            // answer computed alone.
            let bare = World {
                queries: None,
                ids: w.ids.clone(),
                members: w.members.clone(),
                problems: w.problems.clone(),
                versions: w.versions.clone(),
                cross: w.cross,
            };
            for (k, m) in w.members.iter().enumerate() {
                let Some(m) = m else { continue };
                let project = (k > 0).then(|| w.ids[k].unwrap().to_string());
                for q in &queries {
                    let Ok(c) = Query::compile(q) else { continue };
                    let with_obsolete = crate::api::list::mentions_obsolete(q);
                    let candidates: Vec<usize> = (0..m.project.items.len())
                        .filter(|&i| with_obsolete || !m.project.items[i].obsolete)
                        .collect();
                    let found = c
                        .filter_with(&bare, k, m.graph, &candidates, Given::Everything, None)
                        .map(|f| f.0);
                    for sort in [crate::refs::Sort::File, crate::refs::Sort::Key] {
                        for limit in [None, Some(0), Some(1), Some(3)] {
                            let spec = crate::refs::QuerySpec {
                                q: q.clone(),
                                project: project.clone(),
                                sort,
                                limit,
                                show: Default::default(),
                            };
                            let expected = found.as_ref().map(|f| {
                                let mut f = f.clone();
                                if sort == crate::refs::Sort::Key {
                                    let key = |i: &usize| {
                                        crate::refs::name(m.project, &m.project.items[*i])
                                    };
                                    f.sort_by(|a, b| crate::refs::natural_cmp(&key(a), &key(b)));
                                }
                                f.truncate(limit.unwrap_or(usize::MAX));
                                f.into_iter()
                                    .map(|item| ItemRef { project: k, item })
                                    .collect::<Vec<_>>()
                            });
                            for round in 0..2 {
                                let rows = crate::refs::query_rows(&w, 0, &spec);
                                match (&rows, &expected) {
                                    (Ok(r), Ok(e)) => {
                                        assert_eq!(r, e, "{name} {q} {spec:?} {round}")
                                    }
                                    (Err(crate::refs::QueryError::Invalid(a)), Err(b)) => {
                                        assert_eq!(a, &b.message, "{name} {q}")
                                    }
                                    _ => panic!("{name} {q} {spec:?}: {rows:?}"),
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// The items that `q` over project `k` of `snap` finds.
    fn found(snap: &crate::api::Snapshot, k: usize, q: &str) -> Vec<usize> {
        let (w, q) = (snap.world(), Query::compile(q).unwrap());
        let m = w.member(k).unwrap();
        let all: Vec<usize> = (0..m.project.items.len()).collect();
        q.filter(&w, k, m.graph, &all).unwrap()
    }

    /// <tyr-item id="e4cf07b9-10d5-4420-b126-198d8f552e8b" type="unittest">
    /// Queries that ask another project read the one copy the server holds: for four workspaces
    /// that each ask it of one item of the product, tyr's functions and `doc` among what they
    /// read, the allocations are as many with 16 times the items in the product and in the
    /// three other projects.
    /// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
    /// </tyr-item>
    #[test]
    fn projects_asking_a_product_copy_none_of_it() {
        use crate::api::shared::{Round, Shared};
        use crate::api::{Access, At, Workspace};
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let q = format!(
            "linked_from(\"uses\") || links_to(\"uses\") || reaches(\"{}\") || doc.dir == \"none\"",
            crate::growth::id_in(0, 3)
        );
        let asked = |n: usize| {
            crate::growth::with_projects(&top, (n, 3), "items:\n  - name: need\n", "");
            let main = top.join(n.to_string()).join("main");
            let shared = Arc::new(Shared::default());
            let round = Round::new(&shared);
            let open = || {
                let own = Default::default();
                Workspace::open_shared(At::In(&main), Access::ReadOnly, own, &round).unwrap()
            };
            let spaces: Vec<Workspace> = (0..4).map(|_| open()).collect();
            let q = Query::compile(&q).unwrap();
            let ((), made) = crate::alloc_count::allocations(|| {
                for ws in &spaces {
                    let w = ws.snapshot().world();
                    let m = w.member(1).unwrap();
                    assert_eq!(m.project.items.len(), n);
                    assert_eq!(q.filter(&w, 1, m.graph, &[0]).unwrap(), [0; 0]);
                }
            });
            // One copy of the product, and no other hold on it than theirs and the round's.
            let product = |ws: &Workspace| ws.snapshot().world().member(1).unwrap().project.clone();
            let one = product(&spaces[0]);
            assert!(spaces.iter().all(|ws| Arc::ptr_eq(&one, &product(ws))));
            assert_eq!(Arc::strong_count(&one), spaces.len() + 2);
            made
        };
        let (small, large) = (asked(20), asked(320));
        assert!(
            large < small + 40,
            "{small} allocations for 20 items, {large} for 320"
        );
    }

    /// <tyr-item id="1646e3f6-b4d9-499e-9174-a032984e9dd6" type="unittest">
    /// A query answers from the state it is asked in: after another project changed on disk
    /// (an item gone and the others in other places, a key changed, later a linked item gone) or
    /// a link here was pointed elsewhere, the snapshot before goes on answering as it did, asked
    /// before or not, and the new one answers as a fresh load; a project that no state holds is
    /// freed, also when the files read back the same and what was found is kept.
    /// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_query_answers_from_the_state_it_is_asked_in() {
        use crate::api::{Snapshot, Workspace};
        use crate::disk::DiskState;
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let id = |n| crate::growth::id_in(0, n);
        let model =
            "items:\n  - name: need\nlinks:\n  - {name: uses, from: need, to: 'demo/p0:req'}\n";
        let need = |n: usize, to: usize| {
            format!(
                "<tyr-item id=\"ffff{n:04x}-0000-4000-8000-0000000000d1\" type=\"need\">\nN{n}\n<tyr-link type=\"uses\" project=\"demo/p0\" target=\"{}\"/>\n</tyr-item>\n",
                id(to)
            )
        };
        let text = need(1, 1) + &need(2, 2);
        let mut ws = crate::growth::with_projects(&top, (4, 1), model, &text).watched();
        ws.refresh().unwrap();
        let (main, file) = (top.join("4/main"), top.join("4/p0/r.md"));
        let queries = [
            "linked_from(\"uses\")",
            "reached_by(\"ffff0002\")",
            "related(\"ffff0001\")",
            "key == \"P0-2\"",
            "text.contains(\"R3\")",
        ];
        let answers = |s: &Snapshot| queries.map(|q| found(s, 1, q));
        let look = |ws: &mut Workspace, at: &mut DiskState| {
            let now = DiskState::walk(ws.snapshot());
            let changes = at.changes(&now);
            assert!(!changes.is_empty());
            ws.refresh_files(&now, &changes).unwrap();
            *at = now;
        };
        let mut at = DiskState::walk(ws.snapshot());
        let first = [vec![1, 2], vec![2], vec![1], vec![2], vec![3]];
        assert_eq!(answers(ws.snapshot()), first);
        // One that was asked, and one that was not.
        let (warm, before) = (
            ws.snapshot().clone(),
            std::fs::read_to_string(&file).unwrap(),
        );
        ws.refresh().unwrap();
        let cold = ws.snapshot().clone();

        // The first item goes, so that the others move up, and one has another key.
        let (_, rest) = before.split_once("</tyr-item>\n\n").unwrap();
        std::fs::write(&file, rest.replace("P0-2", "P0-22")).unwrap();
        look(&mut ws, &mut at);
        let then = [vec![0, 1], vec![1], vec![0], vec![], vec![2]];
        assert_eq!(answers(ws.snapshot()), then);
        assert_eq!(answers(&Snapshot::load(&main).unwrap()), then);
        assert_eq!(answers(&cold), first, "not asked before the change");
        assert_eq!(answers(&warm), first, "asked before the change");
        assert_eq!(answers(ws.snapshot()), then);

        // A write in the asking project: its links are others, the product is the same.
        std::fs::write(main.join("m.md"), need(1, 3) + &need(2, 2)).unwrap();
        let held = ws.snapshot().clone();
        look(&mut ws, &mut at);
        assert_eq!(
            answers(ws.snapshot()),
            [vec![1, 2], vec![1], vec![2], vec![], vec![2]]
        );
        assert_eq!(answers(&held), then);
        assert!(Arc::ptr_eq(
            held.world().member(1).unwrap().project,
            ws.snapshot().world().member(1).unwrap().project
        ));

        // Nothing holds a state but who asks it.
        let project = |s: &Snapshot| Arc::downgrade(s.world().member(1).unwrap().project);
        let gone = [project(&warm), project(&cold)];
        drop((warm, cold, held));
        assert!(gone.iter().all(|p| p.upgrade().is_none()));
        let (old, answered) = (project(ws.snapshot()), answers(ws.snapshot()));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, text).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let f = std::fs::File::options().write(true).open(&file).unwrap();
        f.set_modified(later).unwrap();
        drop(f);
        let kept = ws.snapshot().memo.clone();
        look(&mut ws, &mut at);
        assert!(Arc::ptr_eq(&kept, &ws.snapshot().memo), "found anew");
        assert!(old.upgrade().is_none(), "kept with what was found in it");
        assert_eq!(answers(ws.snapshot()), answered);

        // An item that a link leads to goes.
        let text = std::fs::read_to_string(&file).unwrap();
        let mut items: Vec<&str> = text.split_inclusive("</tyr-item>\n\n").collect();
        items.remove(1);
        std::fs::write(&file, items.concat()).unwrap();
        let held = ws.snapshot().clone();
        look(&mut ws, &mut at);
        let last = [vec![1], vec![], vec![1], vec![], vec![1]];
        assert_eq!(answers(ws.snapshot()), last);
        assert_eq!(answers(&Snapshot::load(&main).unwrap()), last);
        assert_eq!(answers(&held), answered);
    }

    /// <tyr-item id="cdf4ef2f-06f8-4ee3-ae4d-6480e8327801" type="unittest">
    /// The search box's syntax check, without the interpreter, accepts and refuses what
    /// `Query::compile` does: for every query of these tests, the examples' documents and
    /// the builder's help, and for invalid ones (parentheses, operators, literals, macros,
    /// the optional syntax), so that a `cel` upgrade that changes its hidden parser fails
    /// here.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn syntax_check_agrees_with_compile() {
        let valid = [
            r#"type == "sw""#,
            r#"asil in ["C", "D"]"#,
            "has(fields.prio) && prio >= 3",
            r#"data.contains("Log") || text.contains("pedal")"#,
            r#"id.startsWith("1") || file.endsWith(".md") && line > 3"#,
            "obsolete",
            "!obsolete && size(links) > 0",
            r#"links.exists(l, l.type == "refines")"#,
            r#"links.all(l, l.type != "x") && links.exists_one(l, true)"#,
            r#"[1].map(x, x + 1).size() == 1 && [2].filter(y, y > 1) == []"#,
            "[1, 2].map(x, x > 1, x * 2)",
            "latency_ms < 100.0 && prio % 2 == 1 && -prio < 0",
            r#"reaches("SYS-BRK-1", "refines") || reached_by("R-1")"#,
            r#"links_to("refines") && !linked_from("verifies")"#,
            "a ? b : c ? d : e",
            "{\"k\": 1, 2: [3u, 4.5e-1, 0x1F]}.size() > 0",
            "r'raw \\d' == R\"x\" && b'\\x00' != b\"\"",
            "'''three\nlines''' + \"\"\"more\"\"\"",
            "\"\\u00e5\\n\\t\\\"\" == 'å'",
            "a.?b == optional.none() && a[?0].hasValue() && [?x, 1] == [] && {?\"k\": v} == {}",
            "[1, 2,] == [1, 2] && {1: 2,} == {1: 2}",
            "!!a && --1 == 1",
            "null == null && true != false",
            "a.b[0][\"c\"]",
            "Msg{field: 1}",
            ".a.b == 1",
            "typ == 1",
            "1 + 1",
            // Not a macro's arity: an ordinary call, refused only when run.
            "has(a.b, c) || [1].map(x) || [1].filter(x, y, z, w)",
        ];
        let invalid = [
            "",
            "   ",
            "type ==",
            "(a",
            "a)",
            "((a) && b",
            "[1, 2",
            "{1: 2",
            "a &&",
            "|| a",
            "a ||| b",
            "1 +",
            "a == == b",
            "a ? b",
            "a ? b :",
            "a.b.",
            "a..b",
            "a.",
            "!",
            "-",
            "a in",
            "1e",
            "0x",
            "1..2",
            "\"unterminated",
            "'single",
            "'''open",
            "'\\q'",
            "\"\\u12\"",
            "b'\\u00e5'",
            "r\"a\" \"b\"",
            "a b",
            "in",
            "a.in",
            "f(,)",
            "x.y(",
            "f(a, b,)",
            "x.y.z(1)(2)",
            "has(a)",
            "[1].all(1, true)",
            "[1].exists(x.y, true)",
            "a.?",
            "a[?]",
            "a.`b`",
            "a = b",
            "a & b",
            "a | b",
            "a ++ b",
            "1 +* 2",
            "#",
            "@a",
            "a;b",
        ];
        let mut queries: Vec<String> = valid
            .iter()
            .chain(&invalid)
            .map(|q| q.to_string())
            .collect();
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for e in ["examples/brake", "examples/tractor", "examples/markdown"] {
            let snap = crate::api::Snapshot::load(&top.join(e)).unwrap();
            queries.extend(snap.project.queries.iter().map(|q| q.spec.q.clone()));
            let cat = crate::query_builder::Catalog::from_model(&snap.project.model, false);
            let help = crate::query_builder::help(&cat);
            let examples = help.into_iter().find(|s| s.title == "Examples").unwrap();
            queries.extend(examples.lines.into_iter().map(|(q, _)| q));
        }
        // The known differences: an empty list or map written with a comma, which
        // ANTLR's grammar allows and the Pratt parser refuses, and nesting deeper than
        // ANTLR's limit (about 96), which only the Pratt parser accepts. Listed, so that
        // a cel release that changes them shows here too.
        // ANTLR's recursion on deep nesting needs more stack than a test thread has in
        // a debug build.
        let deep = |d: usize| format!("{}a{}", "(".repeat(d), ")".repeat(d));
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || {
                let known = [
                    ("[,]".to_string(), true),
                    ("{,}".to_string(), true),
                    (deep(100), false),
                ];
                for (q, compiles) in &known {
                    assert_eq!(Query::compile(q).is_ok(), *compiles, "{q:?}");
                    assert_eq!(check_syntax(q).is_ok(), !compiles, "{q:?}");
                }
                let q = deep(90);
                assert!(Query::compile(&q).is_ok() && check_syntax(&q).is_ok());
            })
            .unwrap()
            .join()
            .unwrap();
        let differ: Vec<String> = queries
            .iter()
            .filter(|q| check_syntax(q).is_ok() != Query::compile(q).is_ok())
            .map(|q| format!("{q:?}: compiles {}", Query::compile(q).is_ok()))
            .collect();
        assert!(differ.is_empty(), "{differ:#?}");
        // Not vacuous: each list is what it says.
        for q in valid {
            assert!(check_syntax(q).is_ok(), "{q:?}");
        }
        for q in invalid {
            let e = check_syntax(q).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{q:?}");
            assert!(e.message.starts_with("invalid query: "), "{q:?}: {e}");
        }
    }
}
