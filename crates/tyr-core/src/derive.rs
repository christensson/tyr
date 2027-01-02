//! Derived fields (ADR 0026): values the model computes from an item's other fields and its
//! document's, never written in a file.
//!
//! A field with `derive:` holds a template: text with `{…}` holes, each a CEL expression
//! (`{{` and `}}` write a brace). A hole that is a plain name, `doc.NAME` or
//! `pad(NAME, WIDTH)` is read directly; any other is compiled once, when the model is
//! read. Values are computed once per scan, after it ([`run`]), into the items' and
//! documents' `fields`, so every reader (queries, `list`, layouts, tables) sees them as it
//! sees stored values.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use serde_json::Value;

use crate::model::{FieldDef, FieldKind, ItemType};
use crate::query::{Fields, ValueExpr, has_decimal_literal, pad_text, template_text};
use crate::scan::{Document, Item, Project};

/// Built-in values an item's derived field reads beside its fields.
pub const ITEM_NAMES: [&str; 5] = ["id", "type", "file", "line", "title"];
/// Built-in values of a document, read as `doc.NAME` (or by a document's own derived
/// fields as `NAME`).
pub const DOC_NAMES: [&str; 6] = ["id", "type", "key", "name", "dir", "title"];

/// How a derived field is computed.
#[derive(Debug)]
pub struct Derive {
    /// The template as the model writes it.
    pub source: String,
    parts: Vec<Part>,
    /// The template is one hole and nothing else: its value keeps its type.
    single: bool,
    /// What it reads: its owner's fields and values by name, its document's as `doc.NAME`
    /// (`doc` when a CEL hole reads the whole document).
    pub deps: Vec<String>,
    /// The field gives a `type:`, which the value is checked against.
    pub typed: bool,
}

#[derive(Debug)]
enum Part {
    Lit(String),
    Hole(Hole),
}

#[derive(Debug)]
enum Hole {
    /// One of the owner's fields or built-in values.
    Name(String),
    /// One of the item's document's.
    Doc(String),
    Pad(Box<Hole>, usize),
    Cel(ValueExpr),
}

/// A derived value that could not be computed, for `check`.
#[derive(Debug, Clone)]
pub struct DeriveError {
    /// The item (an index into [`Project::items`]), else the document's own field.
    pub item: Option<usize>,
    /// The document (an index into [`Project::docs`]).
    pub doc: usize,
    pub field: String,
    pub message: String,
}

/// The template split into text and the source of each hole.
fn split(src: &str) -> Result<Vec<(bool, String)>, String> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut lit = String::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '{' if chars.get(i + 1) == Some(&'{') => {
                lit.push('{');
                i += 2;
            }
            '}' if chars.get(i + 1) == Some(&'}') => {
                lit.push('}');
                i += 2;
            }
            '}' => return Err("a '}' without its '{' (write '}}' for a brace)".into()),
            '{' => {
                // The hole runs to its matching brace, past braces and strings inside it.
                let mut depth = 0usize;
                let mut quote: Option<char> = None;
                let mut j = i + 1;
                let mut end = None;
                while j < chars.len() {
                    let d = chars[j];
                    if let Some(q) = quote {
                        if d == '\\' {
                            j += 1;
                        } else if d == q {
                            quote = None;
                        }
                    } else if d == '"' || d == '\'' {
                        quote = Some(d);
                    } else if d == '{' {
                        depth += 1;
                    } else if d == '}' {
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                        depth -= 1;
                    }
                    j += 1;
                }
                let Some(end) = end else {
                    return Err("a '{' without its '}' (write '{{' for a brace)".into());
                };
                if !lit.is_empty() {
                    out.push((false, std::mem::take(&mut lit)));
                }
                out.push((true, chars[i + 1..end].iter().collect()));
                i = end + 1;
            }
            _ => {
                lit.push(c);
                i += 1;
            }
        }
    }
    if !lit.is_empty() {
        out.push((false, lit));
    }
    Ok(out)
}

/// What a hole's names may be: the owner's, and its document's when it is an item.
struct Names<'a> {
    own: Vec<&'a str>,
    /// Float fields among `own`.
    own_floats: Vec<&'a str>,
    /// The document's names, for an item.
    doc: Option<(Vec<&'a str>, Vec<&'a str>)>,
    /// The definitions of the fields among them: what an enum's values are ordered by.
    fields: Fields<'a>,
}

impl Names<'_> {
    fn simple(&self, t: &str) -> Option<Hole> {
        if self.own.contains(&t) {
            return Some(Hole::Name(t.to_string()));
        }
        if let (Some(n), Some((doc, _))) = (t.strip_prefix("doc."), &self.doc)
            && doc.contains(&n)
        {
            return Some(Hole::Doc(n.to_string()));
        }
        None
    }

    fn reads_float(&self, t: &str, vars: &[String]) -> bool {
        vars.iter().any(|v| self.own_floats.contains(&v.as_str()))
            || self.doc.as_ref().is_some_and(|(_, floats)| {
                floats.iter().any(|f| {
                    let pat = format!("doc.{f}");
                    t.match_indices(&pat).any(|(at, _)| {
                        !t[at + pat.len()..]
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    })
                })
            })
    }
}

fn hole(t: &str, names: &Names, decimals_field: bool) -> Result<Hole, String> {
    let t = t.trim();
    if t.is_empty() {
        return Err("an empty {} (write {{}} for braces)".into());
    }
    if let Some(h) = names.simple(t) {
        return Ok(h);
    }
    if let Some(inner) = t.strip_prefix("pad(").and_then(|s| s.strip_suffix(')'))
        && let Some((a, w)) = inner.rsplit_once(',')
        && let Ok(w) = w.trim().parse::<usize>()
        && let Some(h) = names.simple(a.trim())
    {
        return Ok(Hole::Pad(Box::new(h), w));
    }
    let first = ValueExpr::compile(t, false).map_err(|e| format!("{{{t}}} is not valid: {e}"))?;
    for v in &first.vars {
        let known = names.own.contains(&v.as_str()) || (v == "doc" && names.doc.is_some());
        if !known {
            let mut all: Vec<&str> = names.own.clone();
            if names.doc.is_some() {
                all.push("doc.NAME");
            }
            return Err(format!(
                "{{{t}}} reads '{v}', which is not one of its names ({})",
                all.join(", ")
            ));
        }
    }
    // `doc.NAME` must name one of the document's values: CEL would read a missing one as
    // nothing, item by item, rather than say so once.
    if let Some((doc, _)) = &names.doc {
        static DOC: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"\bdoc\.([A-Za-z_][A-Za-z0-9_]*)").expect("valid regex")
        });
        for c in DOC.captures_iter(t) {
            let n = &c[1];
            if !doc.contains(&n) && n != "fields" {
                return Err(format!(
                    "{{{t}}} reads doc.{n}, which documents do not have ({})",
                    doc.join(", ")
                ));
            }
        }
    }
    if let Some(e) = first.without_answer(&[names.fields]) {
        return Err(format!("{{{t}}}: {e}"));
    }
    let decimals = decimals_field || has_decimal_literal(t) || names.reads_float(t, &first.vars);
    if !decimals {
        return Ok(Hole::Cel(first.over(names.fields, &[])));
    }
    Ok(Hole::Cel(
        ValueExpr::compile(t, true)
            .map_err(|e| format!("{{{t}}} is not valid: {e}"))?
            .over(names.fields, &[]),
    ))
}

impl Hole {
    fn deps(&self, out: &mut Vec<String>) {
        match self {
            Hole::Name(n) => out.push(n.clone()),
            Hole::Doc(n) => out.push(format!("doc.{n}")),
            Hole::Pad(h, _) => h.deps(out),
            Hole::Cel(e) => out.extend(e.vars.iter().cloned()),
        }
    }

    fn eval(&self, src: &dyn Source) -> Result<Option<Value>, String> {
        Ok(match self {
            Hole::Name(n) => src.own(n).map(Cow::into_owned),
            Hole::Doc(n) => src.doc(n).map(Cow::into_owned),
            Hole::Pad(h, w) => h
                .eval(src)?
                .map(|v| Value::String(pad_text(&template_text(&v), *w))),
            Hole::Cel(e) => e.eval(&|n| {
                if n == "doc" {
                    src.doc_all()
                } else {
                    src.own(n).map(Cow::into_owned)
                }
            })?,
        })
    }

    /// Write the hole's text into `out`; `Ok(false)` when what it reads has no value. The
    /// plain holes borrow their value and write it without copying it first.
    fn write(&self, src: &dyn Source, out: &mut String) -> Result<bool, String> {
        let v = match self {
            Hole::Name(n) => src.own(n),
            Hole::Doc(n) => src.doc(n),
            Hole::Pad(h, w) => {
                let mut t = String::new();
                if !h.write(src, &mut t)? {
                    return Ok(false);
                }
                out.push_str(&pad_text(&t, *w));
                return Ok(true);
            }
            Hole::Cel(_) => self.eval(src)?.map(Cow::Owned),
        };
        let Some(v) = v else {
            return Ok(false);
        };
        match &*v {
            Value::String(t) => out.push_str(t),
            Value::Number(n) if n.is_i64() => {
                let _ = write!(out, "{}", n.as_i64().unwrap_or(0));
            }
            other => out.push_str(&template_text(other)),
        }
        Ok(true)
    }
}

/// What a derived field reads, for one item or document.
pub trait Source {
    /// One of the owner's fields or built-in values.
    fn own(&self, name: &str) -> Option<Cow<'_, Value>>;
    /// One of the item's document's (none for a document's own field).
    fn doc(&self, name: &str) -> Option<Cow<'_, Value>>;
    /// The whole document, for a CEL hole's `doc`.
    fn doc_all(&self) -> Option<Value>;
}

fn doc_value<'a>(doc: &'a Document, name: &str) -> Option<Cow<'a, Value>> {
    match doc.fields.get(name) {
        Some(v) if !DOC_NAMES.contains(&name) => Some(Cow::Borrowed(v)),
        _ => doc.value(name).map(Cow::Owned),
    }
}

struct DocSource<'a>(&'a Document);

impl Source for DocSource<'_> {
    fn own(&self, name: &str) -> Option<Cow<'_, Value>> {
        doc_value(self.0, name)
    }
    fn doc(&self, _: &str) -> Option<Cow<'_, Value>> {
        None
    }
    fn doc_all(&self) -> Option<Value> {
        None
    }
}

struct ItemSource<'a> {
    it: &'a Item,
    doc: Option<&'a Document>,
    object: Option<&'a Value>,
}

impl Source for ItemSource<'_> {
    fn own(&self, name: &str) -> Option<Cow<'_, Value>> {
        let it = self.it;
        match name {
            "id" => Some(Cow::Owned(Value::String(it.id.clone()))),
            "type" => Some(Cow::Owned(Value::String(it.item_type.clone()))),
            "file" => Some(Cow::Owned(Value::String(it.file.clone()))),
            "line" => Some(Cow::Owned(Value::from(it.line))),
            "title" => Some(Cow::Owned(Value::String(it.title.clone()))),
            _ => it.fields.get(name).map(Cow::Borrowed),
        }
    }
    fn doc(&self, name: &str) -> Option<Cow<'_, Value>> {
        self.doc.and_then(|d| doc_value(d, name))
    }
    fn doc_all(&self) -> Option<Value> {
        self.object.cloned()
    }
}

impl Derive {
    /// A template not yet read: [`build`] reads it once the model's fields are known.
    pub(crate) fn unbuilt(source: String, typed: bool) -> Derive {
        Derive {
            source,
            parts: Vec::new(),
            single: false,
            deps: Vec::new(),
            typed,
        }
    }

    fn read(&self, names: &Names, kind: &FieldKind) -> Result<Derive, String> {
        let decimals = matches!(kind, FieldKind::Float { .. }) && self.typed;
        let mut parts = Vec::new();
        for (is_hole, s) in split(&self.source)? {
            parts.push(if is_hole {
                Part::Hole(hole(&s, names, decimals)?)
            } else {
                Part::Lit(s)
            });
        }
        if parts.is_empty() {
            return Err("the template is empty".into());
        }
        let single = parts.len() == 1 && matches!(parts[0], Part::Hole(_));
        let mut deps = Vec::new();
        for p in &parts {
            if let Part::Hole(h) = p {
                h.deps(&mut deps);
            }
        }
        deps.sort();
        deps.dedup();
        Ok(Derive {
            source: self.source.clone(),
            parts,
            single,
            deps,
            typed: self.typed,
        })
    }

    /// The value for one item or document; `Ok(None)` when something it reads has none.
    pub fn eval(&self, def: &FieldDef, src: &dyn Source) -> Result<Option<Value>, String> {
        let value = if self.single {
            let Part::Hole(h) = &self.parts[0] else {
                unreachable!("a single part is a hole")
            };
            match h.eval(src).map_err(cannot)? {
                Some(v) => v,
                None => return Ok(None),
            }
        } else {
            let mut s = String::with_capacity(self.source.len() + 8);
            for p in &self.parts {
                match p {
                    Part::Lit(l) => s.push_str(l),
                    Part::Hole(h) => {
                        if !h.write(src, &mut s).map_err(cannot)? {
                            return Ok(None);
                        }
                    }
                }
            }
            Value::String(s)
        };
        if !self.typed {
            return Ok(Some(value));
        }
        let text = template_text(&value);
        def.kind
            .parse(&text)
            .map(Some)
            .map_err(|e| format!("gives '{text}': {e}"))
    }
}

fn cannot(e: String) -> String {
    format!("cannot be computed: {e}")
}

/// Refuse a write to an item's derived field, saying what to set instead: every input but
/// the item's built-in values (a field named `key` or `name` is the item's own field).
pub fn refuse_write(fd: &FieldDef) -> crate::Result<()> {
    refuse(fd, false)
}

/// [`refuse_write`] for a document's own derived field, whose built-in values (`key`,
/// `name`, `dir`) are the document's path.
pub fn refuse_doc_write(fd: &FieldDef) -> crate::Result<()> {
    refuse(fd, true)
}

fn refuse(fd: &FieldDef, on_doc: bool) -> crate::Result<()> {
    let Some(d) = &fd.derive else {
        return Ok(());
    };
    let mut instead: Vec<String> = Vec::new();
    for dep in &d.deps {
        if dep == "doc" {
            instead.push("the document's fields".into());
        } else if let Some(n) = dep.strip_prefix("doc.") {
            if !DOC_NAMES.contains(&n) {
                instead.push(format!("the document's {n}"));
            }
        } else {
            let known =
                ITEM_NAMES.contains(&dep.as_str()) || (on_doc && DOC_NAMES.contains(&dep.as_str()));
            if !known {
                instead.push(dep.clone());
            }
        }
    }
    let hint = match instead.len() {
        0 => String::new(),
        1 => format!("; set {} instead", instead[0]),
        n => format!(
            "; set {} or {} instead",
            instead[..n - 1].join(", "),
            instead[n - 1]
        ),
    };
    crate::bail!(
        InvalidInput,
        "field '{}' is derived ({}), never written{hint}",
        fd.name,
        d.source
    )
}

/// The order to compute `fields`' derived fields in, each after those it reads, or the
/// cycle that prevents one.
fn order(fields: &[FieldDef]) -> Result<Vec<usize>, String> {
    let derived: Vec<usize> = (0..fields.len())
        .filter(|&i| fields[i].derive.is_some())
        .collect();
    let mut done: Vec<usize> = Vec::new();
    // 0 unvisited, 1 on the path, 2 done.
    let mut mark = vec![0u8; fields.len()];
    fn visit(
        i: usize,
        fields: &[FieldDef],
        mark: &mut [u8],
        done: &mut Vec<usize>,
        path: &mut Vec<usize>,
    ) -> Result<(), String> {
        match mark[i] {
            2 => return Ok(()),
            1 => {
                let at = path.iter().position(|&p| p == i).unwrap_or(0);
                let mut names: Vec<&str> = path[at..]
                    .iter()
                    .map(|&p| fields[p].name.as_str())
                    .collect();
                names.push(&fields[i].name);
                return Err(format!(
                    "derived fields read each other: {}",
                    names.join(" → ")
                ));
            }
            _ => {}
        }
        mark[i] = 1;
        path.push(i);
        if let Some(d) = &fields[i].derive {
            for dep in &d.deps {
                if let Some(j) = fields
                    .iter()
                    .position(|f| &f.name == dep && f.derive.is_some())
                {
                    visit(j, fields, mark, done, path)?;
                }
            }
        }
        path.pop();
        mark[i] = 2;
        done.push(i);
        Ok(())
    }
    for &i in &derived {
        visit(i, fields, &mut mark, &mut done, &mut Vec::new())?;
    }
    Ok(done)
}

/// Read every derived field's template now that the model's fields are known, and order
/// them. Problems are returned with `what` naming the owner, as the model reports them.
pub(crate) fn build(items: &mut [ItemType], documents: &mut ItemType) -> Vec<String> {
    let mut errors = Vec::new();
    let doc_names: Vec<String> = (documents.fields.iter().map(|f| f.name.clone()))
        .chain(DOC_NAMES.iter().map(|s| s.to_string()))
        .collect();
    let doc_floats: Vec<String> = (documents.fields.iter())
        .filter(|f| matches!(f.kind, FieldKind::Float { .. }))
        .map(|f| f.name.clone())
        .collect();
    let mut one = |t: &mut ItemType,
                   doc: Option<(&[String], &[String])>,
                   doc_fields: &[FieldDef],
                   what: &str| {
        let own: Vec<String> = (t.fields.iter().map(|f| f.name.clone()))
            .chain(
                if doc.is_some() {
                    &ITEM_NAMES[..]
                } else {
                    &DOC_NAMES[..]
                }
                .iter()
                .map(|s| s.to_string()),
            )
            .collect();
        let floats: Vec<String> = (t.fields.iter())
            .filter(|f| matches!(f.kind, FieldKind::Float { .. }))
            .map(|f| f.name.clone())
            .collect();
        let names = Names {
            own: own.iter().map(String::as_str).collect(),
            own_floats: floats.iter().map(String::as_str).collect(),
            doc: doc.map(|(n, f)| {
                (
                    n.iter().map(String::as_str).collect(),
                    f.iter().map(String::as_str).collect(),
                )
            }),
            fields: Fields {
                own: &t.fields,
                doc: doc_fields,
            },
        };
        let mut ok = true;
        let mut built: Vec<(usize, Derive)> = Vec::new();
        for (i, f) in t.fields.iter().enumerate() {
            if let Some(d) = &f.derive {
                match d.read(&names, &f.kind) {
                    Ok(d) => built.push((i, d)),
                    Err(e) => {
                        errors.push(format!("{what} field '{}': {e}", f.name));
                        ok = false;
                    }
                }
            }
        }
        for (i, d) in built {
            t.fields[i].derive = Some(Arc::new(d));
        }
        if ok {
            match order(&t.fields) {
                Ok(o) => t.derived = o,
                Err(e) => errors.push(format!("{what}: {e}")),
            }
        }
    };
    one(documents, None, &[], "documents");
    for t in items.iter_mut() {
        let what = format!("items '{}'", t.name);
        one(t, Some((&doc_names, &doc_floats)), &documents.fields, &what);
    }
    errors
}

/// A document as a value for a CEL hole's `doc`: its built-in values and fields, also
/// under `fields`, as queries give it.
fn doc_object(doc: &Document) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in &doc.fields {
        m.insert(k.clone(), v.clone());
    }
    for n in DOC_NAMES {
        if let Some(v) = doc.value(n) {
            m.insert(n.to_string(), v);
        }
    }
    m.insert(
        "fields".into(),
        Value::Object(
            doc.fields
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ),
    );
    Value::Object(m)
}

/// Compute the derived fields of one item of type `def` anew; the fields that fail, each
/// with why.
fn derive_item(
    def: &ItemType,
    it: &mut Item,
    doc: Option<&Document>,
    object: Option<&Value>,
) -> Vec<(String, String)> {
    let mut errors = Vec::new();
    for &i in &def.derived {
        it.fields.remove(&def.fields[i].name);
    }
    for &i in &def.derived {
        let f = &def.fields[i];
        let Some(dv) = &f.derive else { continue };
        match dv.eval(f, &ItemSource { it, doc, object }) {
            Ok(Some(v)) => {
                it.fields.insert(f.name.clone(), v);
            }
            Ok(None) => {}
            Err(message) => errors.push((f.name.clone(), message)),
        }
    }
    errors
}

/// The derived fields of `it`, an item of `project` with other values than it has there.
pub(crate) fn again(project: &Project, it: &mut Item) {
    let Some(def) = project.model.item_type(&it.item_type) else {
        return;
    };
    if !def.derived.is_empty() {
        let doc = project.docs.get(it.doc);
        derive_item(def, it, doc, doc.map(doc_object).as_ref());
    }
}

/// `it`, an item of a version of a file read alone, with its derived fields; `doc`: the document
/// it was in there. `None` where its type has none.
pub(crate) fn of_version(
    model: &crate::model::Model,
    it: &Item,
    doc: Option<&Document>,
) -> Option<Item> {
    let def = (model.item_type(&it.item_type)).filter(|def| !def.derived.is_empty())?;
    let mut it = it.clone();
    derive_item(def, &mut it, doc, doc.map(doc_object).as_ref());
    Some(it)
}

/// Compute every derived field of the project's documents and items, after a scan. A
/// value written in a file under a derived field's name is replaced (`check` reports it).
pub fn run(project: &mut Project) -> Vec<DeriveError> {
    let model = &project.model;
    let mut errors = Vec::new();
    let docs_derive = !model.documents.derived.is_empty();
    if docs_derive {
        let def = &model.documents;
        for (d, doc) in project.docs.iter_mut().enumerate() {
            for &i in &def.derived {
                doc.fields.remove(&def.fields[i].name);
            }
            for &i in &def.derived {
                let f = &def.fields[i];
                let Some(dv) = &f.derive else { continue };
                let r = dv.eval(f, &DocSource(doc));
                match r {
                    Ok(Some(v)) => {
                        doc.fields.insert(f.name.clone(), v);
                    }
                    Ok(None) => {}
                    Err(message) => errors.push(DeriveError {
                        item: None,
                        doc: d,
                        field: f.name.clone(),
                        message,
                    }),
                }
            }
        }
    }
    if !model.items.iter().any(|t| !t.derived.is_empty()) {
        return errors;
    }
    let types: BTreeMap<&str, &ItemType> = (model.items.iter())
        .filter(|t| !t.derived.is_empty())
        .map(|t| (t.name.as_str(), t))
        .collect();
    let docs = &project.docs;
    // The documents as CEL holes read them whole, made once each, when a hole does.
    let whole = types.values().any(|t| {
        t.fields.iter().any(|f| {
            f.derive
                .as_ref()
                .is_some_and(|d| d.deps.iter().any(|d| d == "doc"))
        })
    });
    let objects: Vec<Option<Value>> = if whole {
        docs.iter().map(|d| Some(doc_object(d))).collect()
    } else {
        Vec::new()
    };
    let one = |n: usize, it: &mut Item, errors: &mut Vec<DeriveError>| {
        let Some(def) = types.get(it.item_type.as_str()) else {
            return;
        };
        let doc = docs.get(it.doc);
        let object = objects.get(it.doc).and_then(Option::as_ref);
        for (field, message) in derive_item(def, it, doc, object) {
            errors.push(DeriveError {
                item: Some(n),
                doc: it.doc,
                field,
                message,
            });
        }
    };
    // Items are independent: a large project shares them out over the cores.
    let threads = if cfg!(target_arch = "wasm32") || project.items.len() < 2000 {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
    };
    if threads <= 1 {
        for (n, it) in project.items.iter_mut().enumerate() {
            one(n, it, &mut errors);
        }
    } else {
        let size = project.items.len().div_ceil(threads);
        let found: Vec<Vec<DeriveError>> = std::thread::scope(|sc| {
            let handles: Vec<_> = (project.items.chunks_mut(size).enumerate())
                .map(|(c, chunk)| {
                    let one = &one;
                    sc.spawn(move || {
                        let mut errors = Vec::new();
                        for (k, it) in chunk.iter_mut().enumerate() {
                            one(c * size + k, it, &mut errors);
                        }
                        errors
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_default())
                .collect()
        });
        errors.extend(found.into_iter().flatten());
    }
    errors
}

#[cfg(test)]
mod tests {
    use crate::model::Model;
    use crate::scan::Project;
    use serde_json::json;

    const MODEL: &str = concat!(
        "items:\n",
        "  - name: req\n",
        "    fields:\n",
        "      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\n",
        "      - {name: sequence, type: int}\n",
        "      - {name: weight, type: float}\n",
        "      - {name: margin, type: int}\n",
        "      - {name: ref, derive: 'COMB-{doc.domain}-{pad(sequence, 3)}', unique: true}\n",
        "      - {name: total, type: float, derive: '{weight * 2 + margin}'}\n",
        "      - {name: count, derive: '{margin * 2}'}\n",
        "      - {name: braces, derive: '{{{sequence}}} of {doc.name}'}\n",
        "      - {name: twice, derive: '{ref}/{ref}'}\n",
        "      - {name: area, derive: '{doc.code + \"-\" + type}'}\n",
        "documents:\n",
        "  fields:\n",
        "    - {name: domain, type: string}\n",
        "    - {name: code, derive: 'D-{domain}'}\n",
    );

    fn project(model: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, Project) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        for (name, text) in files {
            std::fs::write(d.path().join(name), text).unwrap();
        }
        let m = Model::discover(d.path()).unwrap();
        (d, Project::scan(m))
    }

    fn item(id: u32, attrs: &str) -> String {
        format!(
            "<tyr-item id=\"00000000-0000-4000-8000-{id:012}\" type=\"req\" {attrs}>\nText {id}.\n</tyr-item>\n"
        )
    }

    /// <tyr-item id="ba7d1c0e-55f2-4f0b-9a63-7e2f8d41c6a5" type="unittest">
    /// Derived fields are computed after a scan from the item's fields and its document's:
    /// a pattern with a padded number, decimals mixed with whole numbers, a single hole
    /// keeping its type, literal braces, derived fields read by others (also a document's
    /// own), nothing when an input is missing; they are left out of review fingerprints and
    /// the time they took is kept.
    /// <tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"></tyr-link>
    /// </tyr-item>
    #[test]
    fn derived_fields_compute_from_fields_and_document() {
        let doc = format!(
            "<tyr-doc domain=\"BRK\"/>\n{}{}",
            item(1, "key=\"R-1\" sequence=\"7\" weight=\"1.5\" margin=\"3\""),
            item(2, "key=\"R-2\""),
        );
        let (_d, p) = project(MODEL, &[("a.md", &doc)]);
        assert!(p.derive_errors.is_empty(), "{:?}", p.derive_errors);
        let f = &p.items[0].fields;
        assert_eq!(f["ref"], json!("COMB-BRK-007"));
        assert_eq!(f["total"], json!(6.0));
        assert_eq!(f["count"], json!(6), "one hole keeps its whole number");
        assert_eq!(f["braces"], json!("{7} of a.md"));
        assert_eq!(f["twice"], json!("COMB-BRK-007/COMB-BRK-007"));
        assert_eq!(f["area"], json!("D-BRK-req"));
        assert_eq!(p.docs[0].fields["code"], json!("D-BRK"));
        // Inputs missing: no value, no error.
        let g = &p.items[1].fields;
        for n in ["ref", "total", "count", "braces", "twice"] {
            assert!(!g.contains_key(n), "{n}: {g:?}");
        }
        assert_eq!(g["area"], json!("D-BRK-req"));
        assert!(!p.derive_time.is_zero());

        // A document's field changes derived values but not the fingerprint.
        let print = crate::review::fingerprint(&p.model, &p.items[0]);
        let (_d2, q) = project(
            MODEL,
            &[("a.md", &doc.replace("domain=\"BRK\"", "domain=\"CHS\""))],
        );
        assert_eq!(q.items[0].fields["ref"], json!("COMB-CHS-007"));
        assert_eq!(crate::review::fingerprint(&q.model, &q.items[0]), print);

        // Without derived fields, nothing is timed.
        let (_d3, r) = project("items:\n  - name: req\n", &[("a.md", &item(1, ""))]);
        assert!(r.derive_time.is_zero());
    }

    /// <tyr-item id="d04e6a2b-8c51-4f7e-a3b9-1f6c2e9d7a84" type="unittest">
    /// Derived values that cannot be computed are kept for `check`, and a large project
    /// computes them on several cores with the same results as one.
    /// <tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"></tyr-link>
    /// </tyr-item>
    #[test]
    fn derived_fields_fail_alone_and_share_out() {
        let model = MODEL.replace(
            "      - {name: count, derive: '{margin * 2}'}\n",
            "      - {name: count, derive: '{100 / margin}'}\n      - {name: small, type: {type: int, max: 5}, derive: '{margin}'}\n",
        );
        let doc = format!(
            "<tyr-doc domain=\"BRK\"/>\n{}{}",
            item(1, "margin=\"0\""),
            item(2, "margin=\"9\""),
        );
        let (_d, p) = project(&model, &[("a.md", &doc)]);
        let errs: Vec<(Option<usize>, &str, &str)> = (p.derive_errors.iter())
            .map(|e| (e.item, e.field.as_str(), e.message.as_str()))
            .collect();
        assert_eq!(
            errs,
            [
                (Some(0), "count", "cannot be computed: division by zero"),
                (Some(1), "small", "gives '9': 9 is outside the range ..5"),
            ],
            "{:?}",
            p.derive_errors
        );

        let mut big = String::from("<tyr-doc domain=\"X\"/>\n");
        for i in 0..2500u32 {
            big.push_str(&item(
                i,
                &format!("sequence=\"{i}\" margin=\"{}\"", i % 7 + 1),
            ));
        }
        let (_d, p) = project(MODEL, &[("big.md", &big)]);
        assert_eq!(p.items.len(), 2500);
        for (i, it) in p.items.iter().enumerate() {
            assert_eq!(it.fields["ref"], json!(format!("COMB-X-{i:03}")));
            assert_eq!(it.fields["count"], json!((i as i64 % 7 + 1) * 2));
        }
    }

    /// <tyr-item id="6f1b9e3d-2a7c-4d58-b0e6-8c4a1f7d3b29" type="unittest">
    /// The model refuses derived fields it cannot compute: a hole that does not compile or
    /// reads an unknown name, fields that read each other, `required` on one, an empty `{}`
    /// or a stray brace, and a field without a type that is not derived.
    /// <tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"></tyr-link>
    /// </tyr-item>
    #[test]
    fn derived_fields_are_checked_in_the_model() {
        let bad = |fields: &str| -> String {
            let d = tempfile::tempdir().unwrap();
            let m = format!(
                "items:\n  - name: req\n    fields:\n      - {{name: n, type: int}}\n{fields}"
            );
            std::fs::write(d.path().join("tyr-model.yaml"), m).unwrap();
            Model::discover(d.path()).unwrap_err().message
        };
        let e = bad("      - {name: a, derive: '{n +}'}\n");
        assert!(
            e.contains("items 'req' field 'a': {n +} is not valid"),
            "{e}"
        );
        let e = bad("      - {name: a, derive: '{m * 2}'}\n");
        assert!(e.contains("reads 'm', which is not one of its names (n, a, id, type, file, line, title, doc.NAME)"), "{e}");
        let e = bad("      - {name: a, derive: 'x{doc.nope + \"\"}'}\n");
        assert!(
            e.contains(
                "reads doc.nope, which documents do not have (id, type, key, name, dir, title)"
            ),
            "{e}"
        );
        let e = bad("      - {name: a, derive: '{b}'}\n      - {name: b, derive: '{a}'}\n");
        assert!(
            e.contains("derived fields read each other: a → b → a"),
            "{e}"
        );
        let e = bad("      - {name: a, required: true, derive: '{n}'}\n");
        assert!(
            e.contains("a derived field is computed, never written: 'required' does not apply"),
            "{e}"
        );
        let e = bad("      - {name: a, derive: 'x{}'}\n");
        assert!(e.contains("an empty {}"), "{e}");
        let e = bad("      - {name: a, derive: 'x}'}\n");
        assert!(e.contains("a '}' without its '{'"), "{e}");
        let e = bad("      - {name: a}\n");
        assert!(e.contains("field 'a': give it a type"), "{e}");
    }

    /// <tyr-item id="6160dc0d-917e-4004-b4d7-b49f1db7f549" type="unittest">
    /// A refused write to a derived field names every input to set: an item's own `key`
    /// too, which only a document's derived field reads as its path.
    /// <tyr-link type="verifies" target="9286a9e8-96a3-4909-a4e0-a84845168d3f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn refused_writes_name_every_input() {
        let m = Model::from_str(
            concat!(
                "items:\n  - name: req\n    fields:\n",
                "      - {name: key, type: string, unique: true}\n",
                "      - {name: asil, type: string}\n",
                "      - {name: label, derive: '{key}-{asil}-{title}'}\n",
                "documents:\n  fields:\n    - {name: code, derive: '{key}-{name}'}\n",
            ),
            std::path::Path::new("/p"),
            std::path::Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        let label = m.item_type("req").unwrap().field("label").unwrap();
        assert_eq!(
            super::refuse_write(label).unwrap_err().message,
            "field 'label' is derived ({key}-{asil}-{title}), never written; set asil or key \
             instead"
        );
        let code = m.documents.field("code").unwrap();
        assert_eq!(
            super::refuse_doc_write(code).unwrap_err().message,
            "field 'code' is derived ({key}-{name}), never written"
        );
    }
}
