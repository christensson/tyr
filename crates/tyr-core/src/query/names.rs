//! What a query reads, found without running it: the names it uses and the strings it
//! compares a field with, so that a mistyped field or value of an enum is told when the
//! query is read. A query that names one runs all the same and only finds nothing, or with
//! a negation everything: [`Query::refusal`] says why such a query is not worth running.

use std::collections::BTreeSet;

use cel::IdedExpr;
use cel::common::ast::{EntryExpr, Expr, LiteralValue, operators};

use super::{DOC_KEYS, DOC_VARIABLES, Query, VARIABLES, unknown_variable};
use crate::diagnostic::suggestion;
use crate::graph::World;
use crate::model::{DOC_TYPE, FieldKind, ItemType, Model};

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
    /// asks whether there is a value. Lists added up (`needs + doc.needs`) are compared as
    /// one: a value of any of them will do.
    pub compared: BTreeSet<(Vec<Place>, String)>,
    /// Those of `doc` it reads in `doc.fields`, which holds the declared fields only.
    in_doc_fields: BTreeSet<String>,
    /// The strings it compares `type` with.
    pub types: BTreeSet<String>,
    /// The link types it asks for: `links_to("…")`, `linked_from("…")`.
    pub links: BTreeSet<String>,
}

/// Names CEL itself defines: its types, as in `type(x) == string`, and `optional.of(x)`.
const CEL_NAMES: [&str; 11] = [
    "bool",
    "bytes",
    "double",
    "int",
    "list",
    "map",
    "null_type",
    "optional",
    "string",
    "type",
    "uint",
];

/// What a query asks for that nothing can have.
enum Mistake {
    /// A name that is neither a variable nor a field, read as a variable or as a field
    /// (`fields.NAME`, `doc.NAME`).
    Name {
        name: String,
        variable: bool,
        message: String,
    },
    /// A value an enum field does not have, with the one meant when that is sure.
    Value {
        value: String,
        meant: Option<String>,
        message: String,
    },
}

/// Why a query over a project can never match, or a negation in it always does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub message: String,
    /// Documents were asked for.
    docs: bool,
    /// What there is instead, too long to come first; may be empty.
    detail: String,
    /// The other loaded projects that have the field or item type the project lacks.
    pub elsewhere: Vec<String>,
}

impl Refusal {
    /// The message of `tyr list`, with the command that asks the project that has the name.
    pub fn for_list(&self) -> String {
        let documents = match self.docs {
            true => format!(" --type {DOC_TYPE}"),
            false => String::new(),
        };
        self.with(|p| format!("`tyr list --project {p}{documents}`"))
    }

    /// The message of `tyr events`, which asks every project it judges.
    pub fn for_events(&self) -> String {
        self.with(|p| format!("{p}, whose items this run does not judge"))
    }

    /// The message of `tyr check` on a `<tyr-query>`, with the attribute to add.
    pub fn for_document(&self) -> String {
        self.with(|p| format!("project=\"{p}\""))
    }

    fn with(&self, how: impl Fn(&str) -> String) -> String {
        let mut out = self.message.clone();
        if !self.elsewhere.is_empty() {
            let how: Vec<String> = self.elsewhere.iter().map(|p| how(p)).collect();
            out.push_str(&format!("; another project has it: {}", how.join(" or ")));
        }
        out + &self.detail
    }
}

/// Why no item can have `value` in field `name` of `types`, and the value meant when the
/// text is how views show one; `None` when one can, or no type has the field. A type where
/// the field is free text may have any value.
fn wrong_value(name: &str, value: &str, types: &[&ItemType]) -> Option<(String, Option<String>)> {
    let mut values: Vec<&str> = Vec::new();
    let mut meant: Option<(&str, Option<&str>)> = None;
    let fold = |t: &str| t.replace(['_', '-'], " ").to_lowercase();
    for f in types.iter().filter_map(|t| t.field(name)) {
        let FieldKind::Enum(all) = &f.kind else {
            return None;
        };
        for v in all {
            if !values.contains(&v.as_str()) {
                values.push(v);
            }
            let label = f.labels.get(v).map(String::as_str);
            let exact = label == Some(value);
            if exact && meant.is_none_or(|(_, l)| l != Some(value))
                || meant.is_none()
                    && (label.is_some_and(|l| fold(l) == fold(value))
                        || label.is_none() && value.contains(' ') && fold(v) == fold(value))
            {
                meant = Some((v, label));
            }
        }
    }
    if values.is_empty() || values.contains(&value) {
        return None;
    }
    let message = match meant {
        Some((v, Some(l))) => {
            format!("'{value}' is no value of {name}: use '{v}' (shown as {l})")
        }
        Some((v, None)) => format!("'{value}' is no value of {name}: use '{v}'"),
        None => format!(
            "'{value}' is no value of {name} ({}){}",
            values.join(", "),
            suggestion(value, &values)
        ),
    };
    Some((message, meant.map(|(v, _)| v.to_string())))
}

/// A value that a query or `field` asks for, which the model has no more and items still
/// have: a renamed or removed value of an enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub field: String,
    pub value: String,
    /// How many items have it.
    pub items: usize,
}

impl Dropped {
    /// In words, for the end of a list.
    pub fn note(&self) -> String {
        let (items, have) = match self.items {
            1 => ("item", "has"),
            _ => ("items", "have"),
        };
        format!(
            "'{}' is no value of {} any more; {} {items} still {have} it",
            self.value, self.field, self.items
        )
    }
}

/// `value` of field `name`, when no item of project `k` may have it but some do. Not of a
/// field of several values, which is compared by its parts.
fn dropped(w: &World, k: usize, name: &str, value: &str) -> Option<Dropped> {
    let p = w.member(k)?.project;
    let types: Vec<&ItemType> = p.model.items.iter().collect();
    wrong_value(name, value, &types)?;
    let has = |it: &&crate::scan::Item| {
        (p.model.item_type(&it.item_type))
            .and_then(|t| t.field(name))
            .is_some_and(|f| matches!(f.kind, FieldKind::Enum(_)) && !f.multiple)
            && (it.fields.get(name)).is_some_and(|v| v.as_str() == Some(value))
    };
    let items = p.items.iter().filter(has).count();
    (items > 0).then(|| Dropped {
        field: name.to_string(),
        value: value.to_string(),
        items,
    })
}

/// Whether a value that no type of the model has is one that items still have.
type Held<'a> = &'a dyn Fn(&str, &str) -> bool;

/// The projects the opened model lists, and itself, but not `ks`, for which `has` holds.
fn elsewhere(w: &World, ks: &[usize], has: impl Fn(&Model) -> bool) -> Vec<String> {
    let listed = crate::users::Listed::new(w);
    (0..w.members.len())
        .filter(|j| !ks.contains(j) && listed.sees(*j))
        .filter(|&j| w.member(j).is_some_and(|m| has(&m.project.model)))
        .filter_map(|j| w.ids[j].map(str::to_string))
        .collect()
}

/// Why `--field NAME=VALUE` of `tyr list` over project `k` (its documents: `docs`) can
/// match nothing, as [`Query::refusal`] says it of a query; `value` as written, a list with
/// commas for a field of several.
///
/// A value that the model dropped and items still have is none to refuse: [`Dropped`], for
/// the note that says so.
pub fn field_refusal(
    w: &World,
    k: usize,
    docs: bool,
    name: &str,
    value: Option<&str>,
) -> std::result::Result<Option<Dropped>, Refusal> {
    match field_refusal_over(w, &[k], docs, name, value) {
        None => Ok(None),
        Some(r) => match value.filter(|_| !docs).and_then(|v| dropped(w, k, name, v)) {
            Some(d) => Ok(Some(d)),
            None => Err(r),
        },
    }
}

/// [`field_refusal`] over the projects `ks` together: a field one of them has is known.
pub fn field_refusal_over(
    w: &World,
    ks: &[usize],
    docs: bool,
    name: &str,
    value: Option<&str>,
) -> Option<Refusal> {
    let models: Vec<&Model> = (ks.iter())
        .filter_map(|&k| Some(&w.member(k)?.project.model))
        .collect();
    let types: Vec<&ItemType> = match docs {
        true => models.iter().map(|m| &m.documents).collect(),
        false => models.iter().flat_map(|m| m.items.iter()).collect(),
    };
    let known: Vec<&str> = (types.iter())
        .flat_map(|t| t.fields.iter().map(|f| f.name.as_str()))
        .collect();
    if !known.contains(&name) {
        // A property every document has.
        if docs && (name == "file" || name != "fields" && DOC_KEYS.contains(&name)) {
            return None;
        }
        let whose = if docs { "documents" } else { "the model" };
        return Some(Refusal {
            message: format!(
                "'{name}' is not a field of {whose}{}",
                suggestion(name, &known)
            ),
            docs,
            detail: String::new(),
            elsewhere: elsewhere(w, ks, |m| match docs {
                true => m.documents.field(name).is_some(),
                false => m.items.iter().any(|t| t.field(name).is_some()),
            }),
        });
    }
    let value = value?;
    let several = (types.iter()).any(|t| t.field(name).is_some_and(|f| f.multiple));
    let parts: Vec<&str> = match several {
        true => value.split(',').map(str::trim).collect(),
        // Compared as given.
        false => vec![value],
    };
    (parts.into_iter())
        .filter(|v| !v.trim().is_empty())
        .find_map(|v| wrong_value(name, v, &types))
        .map(|(message, _)| Refusal {
            message,
            docs,
            detail: String::new(),
            elsewhere: Vec::new(),
        })
}

impl Reads {
    /// The item's fields whose value it reads, by name or in `fields`.
    pub fn fields(&self) -> impl Iterator<Item = &String> {
        (self.names.iter())
            .filter(|n| !VARIABLES.contains(&n.as_str()))
            .chain(&self.in_fields)
    }
}

/// The variables of the macros around an expression, each with the fields its values are
/// of, when it goes over fields of several values.
type Bound<'a> = Vec<(&'a str, Vec<Place>)>;

impl Query {
    /// What it reads.
    pub fn reads_of(&self) -> Reads {
        let mut out = Reads::default();
        walk(self.program.expression(), &mut Vec::new(), &mut out);
        out
    }

    /// The keys it needs an item to have, `key == "…"` and `key in […]` (`fields.key` too),
    /// also joined by `&&` and `||`. A key it only leaves out (`!=`, `!( )`) is none, nor is
    /// a part of one (`key.startsWith("SW-")`) or a comparison within anything else.
    pub fn keys_named(&self) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        needed(self.program.expression(), true, &is_key, &mut out);
        out
    }

    /// The files it needs an item to be in, `doc.key == "…"` and `file == "…"`, also with `in`:
    /// as [`Query::keys_named`].
    pub fn files_named(&self) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        needed(self.program.expression(), true, &is_file, &mut out);
        out
    }

    /// The item types it needs an item to be of, `type == "…"` and `type in […]`: as
    /// [`Query::keys_named`].
    pub fn types_named(&self) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        needed(self.program.expression(), true, &is_type, &mut out);
        out
    }

    /// What is wrong with what it reads, for a rule: [`Query::check_multiple`], then
    /// [`Query::mistake`], then [`Query::unknown_type`] of `known`.
    pub fn misread(
        &self,
        types: &[&ItemType],
        docs: &[&ItemType],
        known: &[&str],
    ) -> Option<String> {
        match self.check_multiple(types.iter().copied()) {
            Err(e) => Some(e.to_string()),
            Ok(()) => (self.mistake(types, docs)).or_else(|| self.unknown_type(known)),
        }
    }

    /// The first item type it compares `type` with that is none of `known`, in words.
    pub fn unknown_type(&self, known: &[&str]) -> Option<String> {
        unknown_type(&self.reads_of(), known).map(|(_, message)| message)
    }

    /// The first name it reads that is neither a variable nor a field of any of `types`
    /// (for `doc`, of any of `docs`), or value it compares an enum field with that none of
    /// them has, in words with the likely one; `None` when it can match.
    pub fn mistake(&self, types: &[&ItemType], docs: &[&ItemType]) -> Option<String> {
        match self.first_mistake(&self.reads_of(), types, docs, &VARIABLES, &|_, _| false)? {
            Mistake::Name { message, .. } | Mistake::Value { message, .. } => Some(message),
        }
    }

    /// Why a query of project `k`'s items (its documents: `docs`) asks for what nothing
    /// there can have: a name that is neither a variable nor a field, also where an `&&`
    /// or `||` would hide it, a value its enum lacks or an item type the model lacks.
    pub fn refusal(&self, w: &World, k: usize, docs: bool) -> Option<Refusal> {
        self.refusal_over(w, &[k], docs)
    }

    /// [`Query::refusal`] over the items of the projects `ks` together: what one of them
    /// has is known, and those not loaded are left out.
    pub fn refusal_over(&self, w: &World, ks: &[usize], docs: bool) -> Option<Refusal> {
        self.refused(w, ks, docs, &|_, _| false)
    }

    /// The names it reads and the values it compares them with that nothing in `model` has:
    /// two versions of a model that lack the same ones answer it alike.
    pub fn unknown_in(&self, model: &Model) -> BTreeSet<String> {
        let reads = self.reads_of();
        let types: Vec<&ItemType> = model.items.iter().collect();
        let docs = [&model.documents];
        let field = |n: &str| types.iter().any(|t| t.field(n).is_some());
        let mut out = BTreeSet::new();
        out.extend((reads.names.iter()).filter(|n| {
            !VARIABLES.contains(&n.as_str()) && !CEL_NAMES.contains(&n.as_str()) && !field(n)
        }));
        out.extend((reads.in_fields.iter().chain(&reads.asked)).filter(|n| !field(n)));
        let mut out: BTreeSet<String> = out.into_iter().cloned().collect();
        out.extend(
            (reads.doc.iter())
                .filter(|n| {
                    let known = DOC_KEYS.contains(&n.as_str()) && !reads.in_doc_fields.contains(*n);
                    !known && model.documents.field(n).is_none()
                })
                .map(|n| format!("doc.{n}")),
        );
        out.extend(
            (reads.types.iter())
                .filter(|t| model.item_type(t).is_none())
                .map(|t| format!("type {t}")),
        );
        for (places, value) in &reads.compared {
            let wrong = |p: &Place| match p {
                Place::Item(n) => wrong_value(n, value, &types).is_some(),
                Place::Doc(n) => wrong_value(n, value, &docs).is_some(),
            };
            if places.iter().all(wrong) {
                out.insert(format!("value {value}"));
            }
        }
        out
    }

    /// [`Query::refusal`] for a list of the items there are now, where a value that the
    /// model dropped and items still have is none to refuse: those it asks for.
    pub fn refusal_now(&self, w: &World, k: usize) -> std::result::Result<Vec<Dropped>, Refusal> {
        if let Some(r) = self.refused(w, &[k], false, &|n, v| dropped(w, k, n, v).is_some()) {
            return Err(r);
        }
        let mut out: Vec<Dropped> = Vec::new();
        for (places, value) in &self.reads_of().compared {
            for place in places {
                if let Place::Item(n) = place
                    && let Some(d) = dropped(w, k, n, value)
                    && !out.contains(&d)
                {
                    out.push(d);
                }
            }
        }
        Ok(out)
    }

    fn refused(&self, w: &World, ks: &[usize], docs: bool, held: Held) -> Option<Refusal> {
        let models: Vec<&Model> = (ks.iter())
            .filter_map(|&k| Some(&w.member(k)?.project.model))
            .collect();
        if models.is_empty() {
            return None;
        }
        let reads = self.reads_of();
        let documents: Vec<&ItemType> = models.iter().map(|m| &m.documents).collect();
        let (types, documents, variables): (Vec<&ItemType>, Vec<&ItemType>, &[&str]) = match docs {
            true => (documents, Vec::new(), &DOC_VARIABLES),
            false => (
                models.iter().flat_map(|m| m.items.iter()).collect(),
                documents,
                &VARIABLES,
            ),
        };
        match self.first_mistake(&reads, &types, &documents, variables, held) {
            None => {}
            Some(Mistake::Name {
                name,
                variable,
                message,
            }) => {
                let has = |m: &Model| match reads.doc.contains(&name) {
                    true => m.documents.field(&name).is_some(),
                    false if docs => m.documents.field(&name).is_some(),
                    false => m.items.iter().any(|t| t.field(&name).is_some()),
                };
                let (message, detail) = match variable {
                    true => unknown_variable(&name, &types, docs),
                    false => (message, String::new()),
                };
                return Some(Refusal {
                    message,
                    docs,
                    detail,
                    elsewhere: elsewhere(w, ks, has),
                });
            }
            Some(Mistake::Value {
                value,
                meant,
                message,
            }) => {
                // With the value meant, how a field of several values is compared too.
                let form = self.check_multiple(types.iter().copied()).err();
                let message = match (meant, form) {
                    (Some(v), Some(e)) => format!(
                        "{message}; {}",
                        (e.message).replace(&format!("\"{value}\""), &format!("\"{v}\""))
                    ),
                    _ => message,
                };
                return Some(Refusal {
                    message,
                    docs,
                    detail: String::new(),
                    elsewhere: Vec::new(),
                });
            }
        }
        let known: Vec<&str> = match docs {
            true => vec![DOC_TYPE],
            false => {
                // In the order the models define them, each once.
                let mut names: BTreeSet<&str> = types.iter().map(|t| t.name.as_str()).collect();
                (types.iter().map(|t| t.name.as_str()))
                    .filter(|n| names.remove(n))
                    .collect()
            }
        };
        let (t, message) = unknown_type(&reads, &known)?;
        let message = match (docs, t) {
            (true, _) => format!("a query of documents finds no '{t}': their type is {DOC_TYPE}"),
            (false, DOC_TYPE) => {
                format!("documents are not items: list them with `tyr list --type {DOC_TYPE}`")
            }
            _ => message,
        };
        Some(Refusal {
            message,
            docs,
            detail: String::new(),
            elsewhere: elsewhere(w, ks, |m| !docs && m.item_type(t).is_some()),
        })
    }

    fn first_mistake(
        &self,
        reads: &Reads,
        types: &[&ItemType],
        docs: &[&ItemType],
        variables: &[&str],
        held: Held,
    ) -> Option<Mistake> {
        let of = |ts: &[&ItemType]| -> Vec<String> {
            let names: BTreeSet<&str> = (ts.iter())
                .flat_map(|t| t.fields.iter().map(|f| f.name.as_str()))
                .collect();
            names.into_iter().map(str::to_string).collect()
        };
        let unknown = |name: &str, known: &[String], whose: &str, variables: &[&str], variable| {
            let mut all: Vec<&str> = known.iter().map(String::as_str).collect();
            let fields = match all.is_empty() {
                true => "none".to_string(),
                false => all.join(", "),
            };
            all.extend(variables);
            Mistake::Name {
                name: name.to_string(),
                variable,
                message: format!(
                    "'{name}' is no field of {whose} (fields: {fields}){}",
                    suggestion(name, &all)
                ),
            }
        };
        let (own, own_doc) = (of(types), of(docs));
        let whose = match types {
            [t, ..] if t.name == DOC_TYPE => "documents".to_string(),
            _ => {
                // Each once: several projects may have a type of the same name.
                let mut names: BTreeSet<&str> = types.iter().map(|t| t.name.as_str()).collect();
                (types.iter().map(|t| t.name.as_str()))
                    .filter(|n| names.remove(n))
                    .collect::<Vec<_>>()
                    .join(" or ")
            }
        };
        for n in &reads.names {
            let known = variables.contains(&n.as_str()) || CEL_NAMES.contains(&n.as_str());
            if !known && !own.contains(n) {
                return Some(unknown(n, &own, &whose, variables, true));
            }
        }
        if let Some(n) = (reads.in_fields.iter().chain(&reads.asked)).find(|n| !own.contains(n)) {
            return Some(unknown(n, &own, &whose, &[], false));
        }
        for n in &reads.doc {
            let known = DOC_KEYS.contains(&n.as_str()) && !reads.in_doc_fields.contains(n);
            if !known && !own_doc.contains(n) {
                return Some(unknown(n, &own_doc, "documents", &DOC_KEYS, false));
            }
        }
        for (places, value) in &reads.compared {
            let wrong: Option<Vec<_>> = (places.iter())
                .map(|place| match place {
                    Place::Item(n) => wrong_value(n, value, types).filter(|_| !held(n, value)),
                    Place::Doc(n) => wrong_value(n, value, docs),
                })
                .collect();
            if let Some((message, meant)) = wrong.and_then(|w| {
                // Of lists added up, the one with a likely value.
                w.into_iter()
                    .min_by_key(|(m, meant)| (meant.is_none(), !m.contains("did you mean")))
            }) {
                return Some(Mistake::Value {
                    value: value.clone(),
                    meant,
                    message,
                });
            }
        }
        None
    }
}

/// The first item type `reads` compares `type` with that is none of `known`, and that it is
/// unknown, in words.
fn unknown_type<'a>(reads: &'a Reads, known: &[&str]) -> Option<(&'a str, String)> {
    let t = (reads.types.iter()).find(|t| !known.contains(&t.as_str()))?;
    let message = format!(
        "unknown item type '{t}' (the model defines: {}){}",
        known.join(", "),
        suggestion(t, known)
    );
    Some((t, message))
}

/// The fields whose values `e` is: the field it reads, or those a macro's variable goes
/// over.
pub(super) fn one_place(e: &IdedExpr, bound: &Bound) -> Vec<Place> {
    if let Expr::Ident(n) = &e.expr
        && let Some((_, p)) = bound.iter().rev().find(|(b, _)| b == n)
    {
        return p.clone();
    }
    place(e, bound).into_iter().collect()
}

/// The fields whose values the list `e` holds: one, or those of the lists it adds up; none
/// when it holds anything else too.
fn places(e: &IdedExpr, bound: &Bound) -> Vec<Place> {
    match &e.expr {
        Expr::Call(c) if c.func_name == operators::ADD => {
            let mut out = Vec::new();
            for x in &c.args {
                let p = places(x, bound);
                if p.is_empty() {
                    return p;
                }
                out.extend(p);
            }
            out
        }
        _ => one_place(e, bound),
    }
}

/// The field `e` reads, if it is one.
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
        Expr::Ident(n) if bound.iter().any(|(b, _)| b == n) => None,
        Expr::Ident(n) if VARIABLES.contains(&n.as_str()) => None,
        Expr::Ident(n) => Some(Place::Item(n.clone())),
        Expr::Select(s) => of(&s.operand, &s.field),
        Expr::Call(c) if c.func_name == operators::INDEX => match (c.args.first(), c.args.get(1)) {
            (Some(o), Some(i)) => of(o, text(i)?),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `e`, which reads a document's value, reads it in `doc.fields`.
fn in_fields_of_doc(e: &IdedExpr) -> bool {
    let operand = match &e.expr {
        Expr::Select(s) => Some(&*s.operand),
        Expr::Call(c) => c.args.first(),
        _ => None,
    };
    operand.is_some_and(|o| matches!(&o.expr, Expr::Select(_)))
}

/// A string written in the query.
pub(super) fn text(e: &IdedExpr) -> Option<&str> {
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

/// Whether `e` reads the item's key.
fn is_key(e: &IdedExpr) -> bool {
    match &e.expr {
        Expr::Ident(n) => n == "key",
        _ => place(e, &Vec::new()) == Some(Place::Item("key".into())),
    }
}

/// Whether `e` reads the path of the item's file: a document's `key` is that, a field of the
/// name is `doc.fields.key`.
fn is_file(e: &IdedExpr) -> bool {
    match &e.expr {
        Expr::Ident(n) => n == "file",
        _ => place(e, &Vec::new()) == Some(Place::Doc("key".into())) && !in_fields_of_doc(e),
    }
}

/// Whether `e` reads the item's type.
fn is_type(e: &IdedExpr) -> bool {
    matches!(&e.expr, Expr::Ident(n) if n == "type")
}

/// The values `e`, which has to hold, or not to (`holds`), needs what `is` finds to have.
fn needed<'a>(
    e: &'a IdedExpr,
    holds: bool,
    is: &dyn Fn(&IdedExpr) -> bool,
    out: &mut BTreeSet<&'a str>,
) {
    let Expr::Call(c) = &e.expr else { return };
    match (c.func_name.as_str(), c.args.as_slice()) {
        (operators::LOGICAL_AND | operators::LOGICAL_OR, args) => {
            args.iter().for_each(|x| needed(x, holds, is, out));
        }
        (operators::LOGICAL_NOT, [x]) => needed(x, !holds, is, out),
        (f @ (operators::EQUALS | operators::NOT_EQUALS), [a, b])
            if holds == (f == operators::EQUALS) =>
        {
            for (field, value) in [(a, b), (b, a)] {
                out.extend(text(value).filter(|v| is(field) && !v.trim().is_empty()));
            }
        }
        (operators::IN, [a, list]) if holds && is(a) => {
            out.extend(texts(list).into_iter().filter(|v| !v.trim().is_empty()));
        }
        _ => {}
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
                if in_fields_of_doc(e) {
                    out.in_doc_fields.insert(n.clone());
                }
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
                // Lists added up are looked in; what `==` compares, or `in` looks for, may
                // be strings joined.
                let is_in = c.func_name == operators::IN;
                for (field, value, looked_in) in [(a, b, false), (b, a, is_in)] {
                    if matches!(&field.expr, Expr::Ident(n) if n == "type")
                        && !bound.iter().any(|(b, _)| *b == "type")
                    {
                        let values = texts(value).into_iter().filter(|v| !v.trim().is_empty());
                        out.types.extend(values.map(str::to_string));
                    }
                    let p = match looked_in {
                        true => places(field, bound),
                        false => one_place(field, bound),
                    };
                    if !p.is_empty() {
                        for v in texts(value).into_iter().filter(|v| !v.trim().is_empty()) {
                            out.compared.insert((p.clone(), v.to_string()));
                        }
                    }
                }
            }
            if ["links_to", "linked_from"].contains(&c.func_name.as_str()) {
                let names = c.args.iter().flat_map(texts);
                out.links.extend(names.map(str::to_string));
            }
            for x in c.target.iter().map(|t| &**t).chain(&c.args) {
                walk(x, bound, out);
            }
        }
        Expr::Comprehension(c) => {
            walk(&c.iter_range, bound, out);
            walk(&c.accu_init, bound, out);
            let n = bound.len();
            bound.push((&c.iter_var, places(&c.iter_range, bound)));
            if let Some(v) = &c.iter_var2 {
                bound.push((v, Vec::new()));
            }
            bound.push((&c.accu_var, Vec::new()));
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

    /// <tyr-item id="81ce0a5a-15e6-443f-8f39-04e97c4fd1f1" type="unittest">
    /// The keys a query needs are those it compares `key` with, alone, in a list, or joined
    /// by `&&` and `||`; one it leaves out, a prefix, a pattern, another field, a document's
    /// key and a comparison within a macro are none.
    /// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn keys_a_query_needs() {
        for (q, want) in [
            ("key == \"A-1\"", "A-1"),
            ("\"A-1\" == key", "A-1"),
            ("fields.key == \"A-1\"", "A-1"),
            ("key in [\"A-2\", \"A-1\", \"\"]", "A-1 A-2"),
            (
                "type == \"req\" && (key == \"A-1\" || key in [\"A-2\"])",
                "A-1 A-2",
            ),
            ("!(key != \"A-1\" && !(key == \"A-2\"))", "A-1 A-2"),
            ("key != \"A-1\"", ""),
            ("!(key == \"A-1\")", ""),
            ("!(key in [\"A-1\", \"A-2\"])", ""),
            ("!(type == \"req\" && key == \"A-1\")", ""),
            ("(key == \"A-1\") == false", ""),
            ("key.startsWith(\"A-\")", ""),
            ("key.matches(\"A-[12]\")", ""),
            ("key.contains(\"A-1\") || key == note", ""),
            ("key == \"\"", ""),
            ("key + \"x\" == \"A-1x\"", ""),
            ("note == \"A-1\" || id == \"A-1\" || title == \"A-1\"", ""),
            ("doc.key == \"a.md\"", ""),
            ("[\"A-1\"].exists(key, key == \"A-1\")", ""),
            ("linked_from(\"verifies\").exists(l, l.key == \"A-1\")", ""),
        ] {
            let query = Query::compile(q).unwrap();
            let got: Vec<&str> = query.keys_named().into_iter().collect();
            assert_eq!(got.join(" "), want, "{q}");
        }
    }

    /// <tyr-item id="f27a90c5-1b63-4e8d-a7d4-05c8e3b69f12" type="unittest">
    /// The files a query needs are those it compares `doc.key` or `file` with, by the rules of
    /// its keys: none that it leaves out, no part of a path, no document's field of the name
    /// `key`, and nothing else of a document.
    /// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn files_a_query_needs() {
        for (q, want) in [
            ("doc.key == \"a.md\"", "a.md"),
            ("doc[\"key\"] == \"a.md\"", "a.md"),
            (
                "type == \"req\" && file in [\"b.md\", \"a.md\"]",
                "a.md b.md",
            ),
            ("doc.key == \"a.md\" || !(file != \"b.md\")", "a.md b.md"),
            ("doc.key != \"a.md\" && !(file == \"b.md\")", ""),
            ("doc.fields.key == \"a.md\"", ""),
            ("doc.name == \"a.md\" || doc.dir == \"a\"", ""),
            ("doc.key.startsWith(\"a\") || key == \"a.md\"", ""),
            ("[\"a.md\"].exists(file, file == \"a.md\")", ""),
        ] {
            let query = Query::compile(q).unwrap();
            let got: Vec<&str> = query.files_named().into_iter().collect();
            assert_eq!(got.join(" "), want, "{q}");
        }
    }

    /// <tyr-item id="01836ec0-9dfd-44b3-b4b9-e745a8d88d89" type="unittest">
    /// Lists added up are compared as one: a value of any of them will do, one of none is
    /// a mistake, and strings joined are not looked at; CEL's own names are none; a label names its value, `_`, `-` and case aside only where the text is
    /// how a value is shown, and near misses are only suggested.
    /// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sums_and_labels() {
        let text = concat!(
            "items:\n  - name: req\n    fields:\n",
            "      - {name: needs, type: {type: enum, values: [rain, wash]}, multiple: true}\n",
            "      - {name: level, type: {type: enum, values: [low, high_b], labels: {high_b: High B}}}\n",
            "documents:\n  fields:\n",
            "    - {name: needs, type: {type: enum, values: [rain, heat]}, multiple: true}\n",
        );
        let root = std::path::Path::new("/proj");
        let model = Model::from_str(text, root, &root.join("tyr-model.yaml")).unwrap();
        let of = |q: &str| {
            let types: Vec<&ItemType> = model.items.iter().collect();
            Query::compile(q)
                .unwrap()
                .mistake(&types, &[&model.documents])
        };
        for q in [
            "(needs + doc.needs).all(f, f in [\"heat\", \"wash\"])",
            "\"heat\" in needs + doc.needs",
            // Strings joined are no value of either.
            "level + level == \"lowlow\"",
            "level + level in [\"lowlow\"]",
            "needs.exists(n, n + level == \"rainlow\")",
            // CEL's own names.
            "type(level) == string",
            "optional.of(level).hasValue()",
            "doc.title == \"T\"",
            "(needs + [\"other\"]).exists(f, f == \"other\")",
        ] {
            assert_eq!(of(q), None, "{q}");
        }
        for (q, want) in [
            (
                "(needs + doc.needs).all(f, f in [\"heta\"])",
                "'heta' is no value of needs",
            ),
            ("doc.file == \"r.md\"", "'file' is no field of documents"),
            (
                "doc.fields.title == \"T\"",
                "'title' is no field of documents",
            ),
            ("level == \"High B\"", "use 'high_b' (shown as High B)"),
            ("level == \"HIGH-B\"", "use 'high_b' (shown as High B)"),
            (
                "level == \"lwo\"",
                "'lwo' is no value of level (low, high_b); did you mean 'low'?",
            ),
        ] {
            let m = of(q).unwrap_or_else(|| panic!("nothing on {q}"));
            assert!(m.contains(want), "{q}: {m}");
        }
    }
}
