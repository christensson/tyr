//! What a query reads, found without running it: the names it uses and the strings it
//! compares a field with, so that a mistyped field or value of an enum is told when the
//! query is read. A query that names one runs all the same and only finds nothing, or with
//! a negation everything: [`Query::refusal`] says why such a query is not worth running.

use std::collections::BTreeSet;

use cel::IdedExpr;
use cel::common::ast::{EntryExpr, Expr, LiteralValue, operators};

use super::{
    DOC_KEYS, DOC_VARIABLES, FUNCTIONS, Query, VARIABLES, ValueExpr, check_lists, multiple_fields,
    order::{ASK, Fields, Unanswered, unanswered},
    unknown_variable,
};
use crate::diagnostic::suggestion;
use crate::graph::{World, key_or_short};
use crate::model::{DOC_TYPE, EventSourceType, FieldDef, FieldKind, ItemType, Model};
use crate::scan::Project;
use crate::users::Listed;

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
    /// The values it compares a field with: `==`, `!=`, `in`; not the empty text or `null`,
    /// which ask whether there is a value. Lists added up (`needs + doc.needs`) are compared
    /// as one: a value of any of them will do.
    pub compared: BTreeSet<(Vec<Place>, Written)>,
    /// Those it compares a variable with (`line`, `obsolete`, `title`).
    pub variables: BTreeSet<(String, Written)>,
    /// The texts it compares the item's key with, also where it leaves one out.
    pub keys: BTreeSet<String>,
    /// Those of `doc` it reads in `doc.fields`, which holds the declared fields only.
    in_doc_fields: BTreeSet<String>,
    /// The strings it compares `type` with.
    pub types: BTreeSet<String>,
    /// The link types it asks for: `links_to("…")`, `linked_from("…")`.
    pub links: BTreeSet<String>,
    /// Those it follows: `reaches(ITEM, "…")`, `reached_by(ITEM, "…")`.
    pub followed: BTreeSet<String>,
}

/// A value written in a query.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Written {
    Text(String),
    /// A number, as written.
    Number(String),
    Bool(bool),
}

impl std::fmt::Display for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Written::Text(t) => write!(f, "\"{t}\""),
            Written::Number(n) => f.write_str(n),
            Written::Bool(b) => write!(f, "{b}"),
        }
    }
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

/// Why no item can have `value` in field `name`, defined as one of `defs`, and the value meant when the
/// text is how views show one; `None` when one can, or there is no definition. Where one of
/// them is no enum, any value will do: [`never`] looks at the kinds.
pub(super) fn wrong_value(
    name: &str,
    value: &str,
    defs: &[&FieldDef],
) -> Option<(String, Option<String>)> {
    let mut values: Vec<&str> = Vec::new();
    let mut meant: Option<(&str, Option<&str>)> = None;
    let fold = |t: &str| t.replace(['_', '-'], " ").to_lowercase();
    for f in defs {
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

/// The definitions of field `name` in `types`.
fn defs<'a>(types: &[&'a ItemType], name: &str) -> Vec<&'a FieldDef> {
    types.iter().filter_map(|t| t.field(name)).collect()
}

/// Whether a value of `kind` can equal `value`. A field of several values (`multiple`) holds
/// each as text.
fn can_be(kind: &FieldKind, multiple: bool, value: &Written) -> bool {
    match (value, kind) {
        (Written::Text(v), FieldKind::Enum(all)) => all.contains(v),
        (
            Written::Text(_),
            FieldKind::Int { .. } | FieldKind::Float { .. } | FieldKind::Bool | FieldKind::Url,
        ) => multiple,
        (Written::Text(_), _) => true,
        (Written::Number(n), FieldKind::Int { .. }) => {
            n.parse::<f64>().is_ok_and(|n| n.fract() == 0.0)
        }
        (Written::Number(_), FieldKind::Float { .. }) => true,
        (Written::Bool(_), FieldKind::Bool) => true,
        _ => false,
    }
}

/// That `name`, which holds values of `kind`, is never `value`, and how to write what is meant.
pub(super) fn is_never(name: &str, kind: &FieldKind, multiple: bool, value: &Written) -> String {
    let what = match kind {
        FieldKind::Int { .. } => "a whole number",
        FieldKind::Float { .. } => "a number",
        FieldKind::Bool => "true or false",
        FieldKind::Url => "a link",
        FieldKind::Enum(all) => &format!("one of the texts {}", all.join(", ")),
        _ => "text",
    };
    let hint = match (value, kind) {
        (Written::Text(_), FieldKind::Url) => format!("; compare {name}.url"),
        (Written::Text(v), _) => match kind.read(v) {
            Some(v) if !v.is_string() => format!("; write {v}"),
            _ => String::new(),
        },
        (v, FieldKind::Enum(all)) if !all.contains(&v.to_string()) => String::new(),
        (v, _) if can_be(kind, multiple, &Written::Text(v.to_string())) => {
            format!("; write \"{v}\"")
        }
        _ => String::new(),
    };
    format!("{name} is {what}, never {value}{hint}")
}

/// Why field `name`, defined as one of `defs`, can never equal `value`, by its values or by the
/// kind of them; `None` when it can, or there is no definition.
fn never(name: &str, value: &Written, defs: &[&FieldDef]) -> Option<(String, Option<String>)> {
    if let Written::Text(v) = value
        && let Some(w) = wrong_value(name, v, defs)
    {
        return Some(w);
    }
    let first = defs.first()?;
    let can = |d: &&FieldDef| can_be(&d.kind, d.multiple, value);
    (!defs.iter().any(can)).then(|| (is_never(name, &first.kind, first.multiple, value), None))
}

/// Why variable `name`, of an item or a document, can never equal `value`.
fn variable_never(name: &str, value: &Written) -> Option<(String, Option<String>)> {
    let kind = match name {
        "line" => FieldKind::Int {
            min: None,
            max: None,
        },
        "obsolete" => FieldKind::Bool,
        "fields" | "links" | "doc" => return None,
        _ => FieldKind::String,
    };
    (!can_be(&kind, false, value)).then(|| (is_never(name, &kind, false, value), None))
}

/// What is wrong with a query beside its names and the values of its enums: what the model
/// cannot be refused for, since versions of it that had the slip have to be read.
pub enum Never {
    /// A value of a kind that a field does not have, or a yes or no taken for a list.
    Value(String),
    /// A link type that no project here has.
    Link(String),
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
    let text = Written::Text(value.to_string());
    never(name, &text, &defs(&types, name))?;
    let has = |it: &&crate::scan::Item| {
        (p.model.item_type(&it.item_type))
            .and_then(|t| t.field(name))
            .is_some_and(|f| !f.multiple && !can_be(&f.kind, false, &text))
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
    let listed = Listed::new(w);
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
    let defs = defs(&types, name);
    let wrong = |v: &str| {
        let unread = || {
            let e = defs.first()?.kind.parse(v).err()?;
            let any = |d: &&FieldDef| d.kind.read(v).is_some();
            (!defs.iter().any(any)).then(|| format!("{name}: {e}"))
        };
        (wrong_value(name, v, &defs).map(|(message, _)| message)).or_else(unread)
    };
    (parts.into_iter())
        .filter(|v| !v.trim().is_empty())
        .find_map(wrong)
        .map(|message| Refusal {
            message,
            docs,
            detail: String::new(),
            elsewhere: Vec::new(),
        })
}

impl Place {
    /// Why it can never equal `value`, a field of `types` or of the documents `docs`, or what
    /// every document has.
    fn never(
        &self,
        value: &Written,
        types: &[&ItemType],
        docs: &[&ItemType],
    ) -> Option<(String, Option<String>)> {
        match self {
            Place::Item(n) => never(n, value, &defs(types, n)),
            Place::Doc(n) => match defs(docs, n).as_slice() {
                [] if DOC_KEYS.contains(&n.as_str()) => variable_never(n, value),
                defs => never(n, value, defs),
            },
        }
    }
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
pub(super) type Bound<'a> = Vec<(&'a str, Vec<Place>)>;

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

    /// The first key it compares an item's with, in a rule of the model, that no item of the
    /// projects `ks` has, in words. An obsolete item's counts.
    pub fn key_gone(&self, w: &World, ks: &[usize]) -> Option<String> {
        let mut left = self.reads_of().keys;
        for m in ks.iter().filter_map(|&k| w.member(k)) {
            if left.is_empty() {
                return None;
            }
            for it in &m.project.items {
                left.remove(&key_or_short(m.project, it));
            }
        }
        let key = left.into_iter().next()?;
        Some(format!(
            "no item has the key '{key}': write the one it has now, or take it out of the rule"
        ))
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
        out.extend(
            (reads.links.iter().chain(&reads.followed))
                .filter(|l| !model.has_link(l))
                .map(|l| format!("link {l}")),
        );
        for (places, value) in &reads.compared {
            if places
                .iter()
                .all(|p| p.never(value, &types, &docs).is_some())
            {
                out.insert(format!("value {value}"));
            }
        }
        out.extend(self.unanswered(&types, &docs).into_iter().map(|u| match u {
            Unanswered::Value { value, .. } => format!("order of \"{value}\""),
            // By its words, which name the lists.
            Unanswered::Never(m) => format!("order: {m}"),
        }));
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
            let Written::Text(value) = value else {
                continue;
            };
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
        let Some((t, message)) = unknown_type(&reads, &known) else {
            let message = match self.never(w, ks, 0, &types, &documents, held)? {
                Never::Value(m) => m,
                // It may be one of theirs.
                Never::Link(_) if !Listed::around(w, 0, ks).1.is_empty() => return None,
                Never::Link(m) => m,
            };
            return Some(Refusal {
                message,
                docs,
                detail: String::new(),
                elsewhere: Vec::new(),
            });
        };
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

    /// That it takes the yes or no of one of tyr's functions for a list, a number or an item.
    pub(super) fn yes_or_no_misused(&self) -> Option<String> {
        yes_or_no(self.program.expression())
    }

    /// What it compares or follows that can never be, over the items of `types` in the projects
    /// `ks`, with the documents `docs`: a value of a kind the field does not have, and a link
    /// type that neither these projects and `home` nor one that they list define or use.
    pub fn never(
        &self,
        w: &World,
        ks: &[usize],
        home: usize,
        types: &[&ItemType],
        docs: &[&ItemType],
        held: Held,
    ) -> Option<Never> {
        // Documents have none of the functions, which is said of them elsewhere.
        let docs_alone = types.iter().all(|t| t.name == DOC_TYPE) && !types.is_empty();
        if let Some(m) = self.yes_or_no_misused().filter(|_| !docs_alone) {
            return Some(Never::Value(m));
        }
        let reads = self.reads_of();
        let of_fields = reads.compared.iter().find_map(|(places, value)| {
            let wrong: Option<Vec<_>> = (places.iter())
                .map(|p| {
                    p.never(value, types, docs).filter(|_| match (p, value) {
                        (Place::Item(n), Written::Text(v)) => !held(n, v),
                        _ => true,
                    })
                })
                .collect();
            wrong?.into_iter().next()
        });
        // A field of its name (`key`, `text`) stands before the variable where an item has it.
        let of_variables = || {
            (reads.variables.iter()).find_map(|(n, v)| {
                let field = defs(types, n);
                let can = !field.is_empty() && never(n, v, &field).is_none();
                variable_never(n, v).filter(|_| !can)
            })
        };
        if let Some((message, _)) = of_fields.or_else(of_variables) {
            return Some(Never::Value(message));
        }
        let mut unlike = self.unanswered(types, docs).into_iter();
        if let Some(m) = unlike.find_map(|u| match u {
            Unanswered::Never(m) => Some(m),
            Unanswered::Value { .. } => None,
        }) {
            return Some(Never::Value(m));
        }
        let asked = reads.links.iter().chain(&reads.followed);
        let asked: Vec<&String> = asked.filter(|l| !l.trim().is_empty()).collect();
        if asked.is_empty() {
            return None;
        }
        let listed = Listed::of(w, home);
        let projects: Vec<&Project> = (0..w.members.len())
            .filter(|j| ks.contains(j) || listed.sees(*j))
            .filter_map(|j| Some(&**w.member(j)?.project))
            .collect();
        // Another project's own list is no business of `home`: known, but not named.
        let all: Vec<&Project> = (Listed::around(w, home, ks).0.into_iter())
            .filter_map(|j| Some(&**w.member(j)?.project))
            .collect();
        let used = |p: &Project, l: &str| {
            let mut links = p.items.iter().flat_map(|it| &it.links);
            links.any(|x| x.link_type == l)
        };
        let unknown = asked.into_iter().find(|l| {
            !all.iter().any(|p| p.model.has_link(l)) && !all.iter().any(|p| used(p, l))
        })?;
        let mut names: Vec<&str> = Vec::new();
        for n in projects.iter().flat_map(|p| p.model.link_names()) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        Some(Never::Link(format!(
            "unknown link type '{unknown}' (there are: {}){}",
            names.join(", "),
            suggestion(unknown, &names)
        )))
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
            let Written::Text(value) = value else {
                continue;
            };
            let wrong: Option<Vec<_>> = (places.iter())
                .map(|place| match place {
                    Place::Item(n) => {
                        wrong_value(n, value, &defs(types, n)).filter(|_| !held(n, value))
                    }
                    Place::Doc(n) => wrong_value(n, value, &defs(docs, n)),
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
        // Nor can what no list has come before or after a value, also where items still have it.
        (self.unanswered(types, docs).into_iter()).find_map(|u| match u {
            Unanswered::Value {
                value,
                meant,
                message,
            } => Some(Mistake::Value {
                value,
                meant,
                message,
            }),
            Unanswered::Never(_) => None,
        })
    }

    /// The comparisons by order that no type has an answer to.
    fn unanswered(&self, types: &[&ItemType], docs: &[&ItemType]) -> Vec<Unanswered> {
        // Each type with each project's documents; one without fields where there are none.
        fn of<'a>(ts: &[&'a ItemType]) -> Vec<&'a [FieldDef]> {
            match ts {
                [] => vec![&[]],
                ts => ts.iter().map(|t| t.fields.as_slice()).collect(),
            }
        }
        let docs = of(docs);
        let all: Vec<Fields> = (of(types).into_iter())
            .flat_map(|own| docs.iter().map(move |&doc| Fields { own, doc }))
            .collect();
        unanswered(self.program.expression(), &all)
    }
}

impl ValueExpr {
    /// Why none of `types` can answer a comparison by order in it, in words.
    pub(crate) fn without_answer(&self, types: &[Fields]) -> Option<String> {
        let first = (unanswered(self.program.expression(), types).into_iter()).next()?;
        Some(match first {
            Unanswered::Value { message, .. } | Unanswered::Never(message) => {
                // `has` takes `fields`, which neither a source nor a derived field reads.
                let plain = message.split_once(ASK).map(|(m, _)| m.to_string());
                plain.unwrap_or(message)
            }
        })
    }

    /// What is wrong with an expression over a source of one of `sources`, whose fields it reads
    /// by name: a field of several values treated as one, a value that none of them can have,
    /// or a source type that is none of them.
    pub fn source_mistake(&self, sources: &[&EventSourceType]) -> Option<String> {
        let e = self.program.expression();
        let lists = multiple_fields(sources.iter().flat_map(|s| &s.fields));
        if let Err(e) = check_lists(e, &lists) {
            return Some(e.message);
        }
        let mut reads = Reads::default();
        walk(e, &mut Vec::new(), &mut reads);
        let never = |n: &str, v: &Written| {
            let defs: Vec<&FieldDef> = sources.iter().filter_map(|s| s.field(n)).collect();
            never(n, v, &defs).map(|(message, _)| message)
        };
        for (places, value) in &reads.compared {
            let wrong: Option<Vec<String>> = (places.iter())
                .map(|p| match p {
                    Place::Item(n) => never(n, value),
                    Place::Doc(_) => None,
                })
                .collect();
            if let Some(m) = wrong.and_then(|w| w.into_iter().next()) {
                return Some(m);
            }
        }
        // A field of a source may have the name of an item's variable.
        for (n, v) in &reads.variables {
            let wrong = match n == "type" {
                true => variable_never(n, v).map(|(message, _)| message),
                false => never(n, v),
            };
            if wrong.is_some() {
                return wrong;
            }
        }
        let fields: Vec<Fields> = (sources.iter())
            .map(|s| Fields {
                own: &s.fields,
                doc: &[],
            })
            .collect();
        if let Some(m) = self.without_answer(&fields) {
            return Some(m);
        }
        let known: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
        let t = (reads.types.iter()).find(|t| !known.contains(&t.as_str()))?;
        Some(format!(
            "'{t}' is no event source its events come from ({}){}",
            known.join(", "),
            suggestion(t, &known)
        ))
    }
}

/// The first of tyr's functions whose yes or no `e` takes for something else: the list of the
/// items it is about, their number, or one of them. CEL fails on that item by item, or finds
/// the two unequal, and the query finds nothing without a word. What can be meant of a yes or no
/// (`== true`, `==` another function, `? :`, `in` a list of them) is none.
fn yes_or_no(e: &IdedExpr) -> Option<String> {
    let mut bound = Vec::new();
    variables_of_macros(e, &mut bound);
    misused(e, &bound)
}

/// The variables that the macros in `e` name, wherever they hold.
fn variables_of_macros<'a>(e: &'a IdedExpr, out: &mut Vec<&'a str>) {
    if let Expr::Comprehension(c) = &e.expr {
        out.push(&c.iter_var);
        out.extend(c.iter_var2.as_deref());
    }
    parts(e)
        .into_iter()
        .for_each(|x| variables_of_macros(x, out));
}

/// The expressions that `e` is made of.
fn parts(e: &IdedExpr) -> Vec<&IdedExpr> {
    match &e.expr {
        Expr::Call(c) => c.target.iter().map(|t| &**t).chain(&c.args).collect(),
        Expr::Select(s) => vec![&s.operand],
        Expr::Comprehension(c) => vec![&c.iter_range, &c.loop_cond, &c.loop_step, &c.result],
        Expr::List(l) => l.elements.iter().collect(),
        Expr::Map(m) => (m.entries.iter())
            .flat_map(|en| match &en.expr {
                EntryExpr::MapEntry(me) => vec![&me.key, &me.value],
                EntryExpr::StructField(_) => Vec::new(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// [`yes_or_no`], with the variables of macros, which may hold anything.
fn misused(e: &IdedExpr, bound: &[&str]) -> Option<String> {
    use operators::*;
    /// What to say where `x` is the yes or no of a function, also by `!`, `&&`, `||` or `? :`.
    fn taken(x: &IdedExpr) -> Option<String> {
        let Expr::Call(c) = &x.expr else { return None };
        match (c.func_name.as_str(), c.args.as_slice()) {
            (LOGICAL_NOT, [a]) => return taken(a),
            (LOGICAL_AND | LOGICAL_OR | CONDITIONAL, [.., a, b]) => {
                return taken(a).or_else(|| taken(b));
            }
            _ => {}
        }
        if c.target.is_some() || !FUNCTIONS.contains(&c.func_name.as_str()) {
            return None;
        }
        let args: Vec<String> = (c.args.iter())
            .map(|a| text(a).map_or("…".into(), |t| format!("\"{t}\"")))
            .collect();
        let call = format!("{}({})", c.func_name, args.join(", "));
        let list = match c.func_name.as_str() {
            "linked_from" => "; the column linked_from names the items that link here",
            "links_to" => "; the list is links: links.exists(l, l.type == \"TYPE\")",
            _ => "",
        };
        Some(format!(
            "{call} is true or false, not a list or an item: write it alone, or !{call}{list}"
        ))
    }
    // What is no yes or no, whatever the item: written out, computed, or a variable whose name
    // no field can have.
    let other = |x: &IdedExpr| match &x.expr {
        Expr::Literal(l) => !matches!(l, LiteralValue::Boolean(_)),
        Expr::List(_) | Expr::Map(_) => true,
        Expr::Ident(n) => {
            let all = [
                "id", "type", "file", "line", "title", "data", "fields", "links", "doc",
            ];
            all.contains(&n.as_str()) && !bound.contains(&n.as_str())
        }
        Expr::Call(c) => matches!(
            c.func_name.as_str(),
            ADD | SUBSTRACT | MULTIPLY | DIVIDE | MODULO | NEGATE | "size"
        ),
        _ => false,
    };
    let wrong = match &e.expr {
        Expr::Call(c) => {
            let of_args = match (c.func_name.as_str(), c.args.as_slice()) {
                (EQUALS | NOT_EQUALS | LESS | LESS_EQUALS | GREATER | GREATER_EQUALS, [a, b]) => {
                    (other(b).then_some(a).and_then(taken))
                        .or_else(|| other(a).then_some(b).and_then(taken))
                }
                (ADD | SUBSTRACT | MULTIPLY | DIVIDE | MODULO, [a, b]) => {
                    taken(a).or_else(|| taken(b))
                }
                (INDEX | NEGATE | "size", [a, ..]) => taken(a),
                (IN, [_, list]) => taken(list),
                _ => None,
            };
            c.target.as_deref().and_then(taken).or(of_args)
        }
        Expr::Select(s) => taken(&s.operand),
        Expr::Comprehension(c) => taken(&c.iter_range),
        _ => None,
    };
    wrong.or_else(|| parts(e).into_iter().find_map(|x| misused(x, bound)))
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
pub(super) fn place(e: &IdedExpr, bound: &Bound) -> Option<Place> {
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

/// The value written as `e`.
pub(super) fn written(e: &IdedExpr) -> Option<Written> {
    match &e.expr {
        Expr::Literal(LiteralValue::Boolean(b)) => Some(Written::Bool(*b.inner())),
        Expr::Call(c) if c.func_name == operators::NEGATE => {
            let n = number(c.args.first()?)?;
            Some(Written::Number(format!("-{n}")))
        }
        _ => (number(e).map(Written::Number))
            .or_else(|| text(e).map(|t| Written::Text(t.to_string()))),
    }
}

/// The values `e` is, or lists; not the empty text.
fn values(e: &IdedExpr) -> Vec<Written> {
    let given = |v: &Written| !matches!(v, Written::Text(t) if t.trim().is_empty());
    let one = |e: &IdedExpr| written(e).filter(given);
    match &e.expr {
        Expr::List(l) => l.elements.iter().filter_map(one).collect(),
        _ => one(e).into_iter().collect(),
    }
}

/// A number written in the query.
fn number(e: &IdedExpr) -> Option<String> {
    match &e.expr {
        Expr::Literal(LiteralValue::Int(n)) => Some(n.inner().to_string()),
        Expr::Literal(LiteralValue::UInt(n)) => Some(n.inner().to_string()),
        Expr::Literal(LiteralValue::Double(n)) => Some(n.inner().to_string()),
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
                    // Whether there is a value is no value.
                    if matches!(&field.expr, Expr::Select(s) if s.test) {
                        continue;
                    }
                    if let Expr::Ident(n) = &field.expr
                        && VARIABLES.contains(&n.as_str())
                        && !bound.iter().any(|(b, _)| b == n)
                    {
                        (out.variables).extend(values(value).into_iter().map(|v| (n.clone(), v)));
                    }
                    let p = match looked_in {
                        true => places(field, bound),
                        false => one_place(field, bound),
                    };
                    let key = matches!(&field.expr, Expr::Ident(n) if n == "key")
                        && !bound.iter().any(|(b, _)| *b == "key")
                        || p == [Place::Item("key".into())];
                    if key {
                        let keys = texts(value).into_iter().filter(|v| !v.trim().is_empty());
                        out.keys.extend(keys.map(str::to_string));
                    }
                    if !p.is_empty() {
                        let all = values(value).into_iter();
                        out.compared.extend(all.map(|v| (p.clone(), v)));
                    }
                }
            }
            if ["links_to", "linked_from"].contains(&c.func_name.as_str()) {
                let names = c.args.iter().flat_map(texts);
                out.links.extend(names.map(str::to_string));
            }
            if ["reaches", "reached_by"].contains(&c.func_name.as_str()) {
                let names = c.args.iter().skip(1).flat_map(texts);
                out.followed.extend(names.map(str::to_string));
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

    /// A project with a field of each kind, that lists `lib`, whose link type is `needs`.
    fn kinds(lib: bool) -> (tempfile::TempDir, crate::api::Workspace) {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let write = |dir: &str, model: &str, text: &str| {
            std::fs::create_dir_all(top.join(dir)).unwrap();
            std::fs::write(top.join(dir).join("tyr-model.yaml"), model).unwrap();
            std::fs::write(top.join(dir).join("r.md"), text).unwrap();
        };
        let model = concat!(
            "id: x/main\nexternals: [{id: x/lib, path: ../lib}]\n",
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: req\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "      - {name: n, type: {type: int, max: 20}}\n",
            "      - {name: ms, type: float}\n",
            "      - {name: ok, type: bool}\n",
            "      - {name: level, type: {type: enum, values: [low, high]}}\n",
            "      - {name: rigs, type: string, multiple: true}\n",
            "      - {name: note, type: string}\n",
            "      - {name: page, type: url}\n",
            "      - {name: mixed, type: int}\n",
            "  - name: rule\n    fields:\n",
            "      - {name: mixed, type: {type: enum, values: [a, b]}}\n",
            "documents: {fields: [{name: rev, type: int}]}\n",
            "links:\n  - {name: refines, from: req, to: req}\n",
        );
        let text = concat!(
            "<tyr-doc rev=\"1\"/>\n\n",
            "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\" key=\"A\" n=\"7\" ms=\"10\" ok=\"true\" rigs=\"5\" note=\"1.50\" page=\"https://x.y/z\">\nA\n</tyr-item>\n\n",
            "<tyr-item id=\"00000002-0000-4000-8000-000000000000\" type=\"req\" key=\"B\" n=\"99\" ms=\"-0.5\" ok=\"false\">\nB\n</tyr-item>\n",
        );
        write("main", model, text);
        if lib {
            let model = "id: x/lib\nitems:\n  - name: need\nlinks:\n  - {name: needs, from: need, to: need}\n";
            write("lib", model, "Nothing.\n");
        }
        let ws =
            crate::api::Workspace::open(&top.join("main"), crate::api::Access::ReadOnly).unwrap();
        (d, ws)
    }

    /// The keys that `tyr list` finds, or why it refuses.
    fn listed(ws: &crate::api::Workspace, q: &str, field: &str) -> Result<String, String> {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let args = crate::api::list::ListArgs {
            query: some(q),
            field: some(field).into_iter().collect(),
            ..Default::default()
        };
        let r = crate::api::list::list(ws, &args).map_err(|e| e.message)?;
        let keys = r.items.into_iter().filter_map(|i| i.summary.key);
        Ok(keys.collect::<Vec<_>>().join(" "))
    }

    /// <tyr-item id="f27f124b-df6f-4a51-8e8b-5f4c9a1ea101" type="unittest">
    /// `tyr list` refuses a query that takes the yes or no of one of tyr's functions for a list,
    /// a number or an item, wherever it stands in the query and whatever would hide it, saying
    /// what to write; it answers one that uses it as a yes or no, also compared, chosen by,
    /// listed or looked for, and one of a list that has the function in its test.
    /// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_yes_or_no_is_no_list() {
        let (_d, ws) = kinds(true);
        let alone = |call: &str| {
            format!("{call} is true or false, not a list or an item: write it alone, or !{call}")
        };
        let from = "linked_from(\"needs\")";
        for (q, call) in [
            ("linked_from(\"needs\").size() > 0", from),
            ("size(linked_from(\"needs\")) > 0", from),
            ("linked_from(\"needs\").exists(l, l == \"A\")", from),
            ("linked_from(\"needs\").all(l, l == \"A\")", from),
            ("linked_from(\"needs\").filter(l, true) == []", from),
            ("linked_from(\"needs\").map(l, l) == []", from),
            ("\"A\" in linked_from(\"needs\")", from),
            ("linked_from(\"needs\")[0] == \"A\"", from),
            ("linked_from(\"needs\") == 0", from),
            ("0 < linked_from(\"needs\")", from),
            ("linked_from(\"needs\") != []", from),
            ("linked_from(\"needs\") + 1 > 0", from),
            ("linked_from(\"needs\").key == \"A\"", from),
            ("key == \"A\" || linked_from(\"needs\") > 0", from),
            ("key == \"A\" ? true : !(linked_from(\"needs\") == 1)", from),
            ("rigs.exists(r, linked_from(\"needs\").size() > 1)", from),
            ("[linked_from(\"needs\").size()] == [0]", from),
            ("linked_from(\"needs\") != size(links)", from),
            ("linked_from(\"needs\") != line", from),
            ("links == linked_from(\"needs\")", from),
            ("!linked_from(\"needs\") != 1", from),
            ("(linked_from(\"needs\") || ok).size() > 0", from),
            ("(ok ? linked_from(\"needs\") : false) == 1", from),
            ("links_to(\"refines\").size() > 0", "links_to(\"refines\")"),
            ("related(\"A\") == \"B\"", "related(\"A\")"),
            (
                "size(reaches(\"A\", \"needs\")) == 1",
                "reaches(\"A\", \"needs\")",
            ),
            ("\"A\" in reached_by(\"B\")", "reached_by(\"B\")"),
            ("selected(\"scope\").size() > 0", "selected(\"scope\")"),
        ] {
            let e = listed(&ws, q, "").expect_err(q);
            assert!(e.contains(&alone(call)), "{q}: {e}");
        }
        for (q, want) in [
            ("linked_from(\"needs\") == true", ""),
            ("linked_from(\"needs\") != true", "A B"),
            ("linked_from(\"needs\") == links_to(\"refines\")", "A B"),
            ("(linked_from(\"needs\") ? 1 : 0) == 0", "A B"),
            ("linked_from(\"needs\") in [false]", "A B"),
            (
                "[linked_from(\"needs\"), links_to(\"refines\")].all(b, !b)",
                "A B",
            ),
            ("links.filter(l, linked_from(\"needs\")).size() == 0", "A B"),
            ("size([1].filter(x, !linked_from(\"needs\"))) == 1", "A B"),
            ("string(linked_from(\"needs\")) == \"false\"", "A B"),
            (
                "[false].exists(line, line == linked_from(\"needs\"))",
                "A B",
            ),
            (
                "(linked_from(\"needs\") || true) == !links_to(\"refines\")",
                "A B",
            ),
            ("linked_from(\"needs\") != (size(links) == 0)", "A B"),
            ("key + \"linked_from().size()\" != \"\"", "A B"),
        ] {
            assert_eq!(listed(&ws, q, "").as_deref(), Ok(want), "{q}");
        }
    }

    /// <tyr-item id="7a372410-dca0-4e0c-bd9f-f7b514cbb249" type="unittest">
    /// `tyr list` refuses a query that compares a field or a variable with a value of a kind it
    /// never holds, in a list, a macro, `fields` and `doc` too, saying what to write; and one that
    /// asks for a link type that no project here has. It answers one that compares numbers of
    /// either form, asks for no value, counts, or looks at a field that another type has as
    /// text, and one with a link type of a listed project; and, with a listed project missing,
    /// any link type.
    /// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_can_never_be_is_refused() {
        let (_d, ws) = kinds(true);
        for (q, want) in [
            ("n != \"3\"", "n is a whole number, never \"3\"; write 3"),
            ("n == 1.5", "n is a whole number, never 1.5"),
            ("fields.n in [1, \"2\"]", "never \"2\"; write 2"),
            ("ms == \"1e1\"", "ms is a number, never \"1e1\"; write 10.0"),
            ("ok != \"yes\"", "ok is true or false, never \"yes\""),
            ("!(ok == \"true\")", "never \"true\"; write true"),
            ("ok == 1", "ok is true or false, never 1"),
            ("level != 3", "level is one of the texts low, high, never 3"),
            ("note != -5", "note is text, never -5; write \"-5\""),
            (
                "rigs.exists(r, r == 5)",
                "rigs is text, never 5; write \"5\"",
            ),
            ("!(5 in rigs)", "rigs is text, never 5"),
            ("page != \"https://x.y/z\"", "page is a link, never"),
            ("mixed == \"c\"", "mixed is a whole number, never \"c\""),
            ("key != 3", "key is text, never 3; write \"3\""),
            ("line == \"3\"", "line is a whole number"),
            ("obsolete != \"true\"", "obsolete is true or false"),
            ("doc.rev == \"1\"", "rev is a whole number"),
            ("doc.title == 1", "title is text, never 1"),
            (
                "!linked_from(\"refine\")",
                "unknown link type 'refine' (there are: refines, needs); did you mean 'refines'?",
            ),
            ("links_to(\"x\")", "unknown link type 'x'"),
            ("!reaches(\"A\", \"x\")", "unknown link type 'x'"),
            ("reached_by(\"A\", \"x\")", "unknown link type 'x'"),
        ] {
            let e = listed(&ws, q, "").expect_err(q);
            assert!(e.contains(want), "{q}: {e}");
        }
        for (q, want) in [
            ("n == 7 || n == 7.0 || n == 8u", "A"),
            ("n != 3", "A B"),
            ("ms == 10 && ms != 3", "A"),
            ("ms == -0.5", "B"),
            ("ok == true", "A"),
            ("has(fields.level) == false", "A B"),
            ("has(fields.note) == true", "A"),
            ("n == null || level == \"\" || n != \"\"", "A B"),
            ("size(rigs) == 1 && \"5\" in rigs", "A"),
            ("rigs.exists_one(r, r == \"5\")", "A"),
            ("note != \"5\" && note == \"1.50\"", "A"),
            ("page.url == \"https://x.y/z\"", "A"),
            ("type == \"rule\" && (mixed == \"a\" || mixed == 1)", ""),
            ("line > 0 && line != 3.0 && obsolete == false", "B"),
            ("doc.rev == 1", "A B"),
            (
                "[1, 2].exists(line, line == 1) && [\"n\"].exists(n, n == \"n\")",
                "A B",
            ),
            ("!linked_from(\"needs\") && !links_to(\"refines\")", "A B"),
            ("(n == 7) == true", "A"),
            // One that is no whole number up to 20 is kept as it is written.
            ("n == \"99\"", "B"),
        ] {
            assert_eq!(listed(&ws, q, "").as_deref(), Ok(want), "{q}");
        }
        let (d, ws) = kinds(false);
        assert_eq!(listed(&ws, "!linked_from(\"x\")", "").as_deref(), Ok("A B"));
        assert!(listed(&ws, "n == \"3\"", "").is_err());
        // A key that is a number is compared as one.
        let main = crate::store::canonical(d.path()).unwrap().join("main");
        let model = "items:\n  - name: req\n    fields: [{name: key, type: int, unique: true}]\n";
        std::fs::write(main.join("tyr-model.yaml"), model).unwrap();
        let text = "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\" key=\"3\">\nA\n</tyr-item>\n";
        std::fs::write(main.join("r.md"), text).unwrap();
        let ws = crate::api::Workspace::open(&main, crate::api::Access::ReadOnly).unwrap();
        assert_eq!(listed(&ws, "key == 3 && key != 4", "").as_deref(), Ok("3"));
    }

    /// <tyr-item id="e87679d1-cd8a-426a-baca-e3311e0edf6c" type="unittest">
    /// `tyr list --field` reads the value as the field's type does: a number in any form finds
    /// it, a text only as it is written; a value that no type can read is refused, but not one
    /// out of the range, nor one that an item has all the same. The query it becomes for the
    /// terminal UI finds the same.
    /// <tyr-link type="verifies" target="514dd768-5f27-4bdb-8e32-e5203e941d03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_field_is_read_by_its_type() {
        let (_d, ws) = kinds(true);
        for (f, want) in [
            ("n=7", Ok("A")),
            ("n=07", Ok("A")),
            ("n=+7", Ok("A")),
            ("n= 7", Ok("A")),
            ("n=8", Ok("")),
            ("n=50", Ok("")),
            ("n=ten", Err("n: 'ten' is not an integer")),
            ("n=7.5", Err("n: '7.5' is not an integer")),
            ("ms=10", Ok("A")),
            ("ms=10.0", Ok("A")),
            ("ms=1e1", Ok("A")),
            ("ms=-.5", Ok("B")),
            ("ms=ten", Err("ms: 'ten' is not a number")),
            ("ok=true", Ok("A")),
            ("ok=yes", Err("ok: 'yes' is not a bool")),
            ("note=1.50", Ok("A")),
            ("note=1.5", Ok("")),
            ("rigs=5", Ok("A")),
            ("rigs=05", Ok("")),
            ("mixed=c", Err("mixed: 'c' is not an integer")),
            ("mixed=a", Ok("")),
            ("ok=", Ok("")),
            ("level=", Ok("A B")),
        ] {
            let args = crate::api::list::ListArgs {
                field: vec![f.to_string()],
                ..Default::default()
            };
            let query = crate::api::list::as_query(&ws, &args);
            match want {
                Ok(keys) => {
                    assert_eq!(listed(&ws, "", f).as_deref(), Ok(keys), "{f}");
                    let q = query.unwrap().unwrap();
                    assert_eq!(listed(&ws, &q, "").as_deref(), Ok(keys), "{f}: {q}");
                }
                Err(why) => {
                    let e = listed(&ws, "", f).expect_err(f);
                    assert!(e.starts_with(why), "{f}: {e}");
                    assert_eq!(query.unwrap_err().message, e, "{f}");
                }
            }
        }
        // Out of its range, so kept as it is written.
        assert_eq!(listed(&ws, "", "n=99").as_deref(), Ok("B"));
        assert_eq!(listed(&ws, "", "page=https://x.y/z").as_deref(), Ok("A"));
    }
}
