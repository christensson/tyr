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
mod tests;
