//! The query builder of the search views: conditions on fields and links chosen from
//! lists, in groups whose rows are joined by and or or, a row or a group negated (ADR
//! 0028), written as a CEL query ([`to_cel`]) and read back from one ([`from_cel`]: any
//! query of the builder's conditions, `&&`, `||`, `!( )` and parentheses), and told in
//! plain words ([`describe`]). Both UIs build from a [`Catalog`] of what the model offers,
//! made from the model ([`Catalog::from_model`]) or from the JSON `tyr model` gives
//! ([`Catalog::from_model_json`]), and show the same help ([`help`]).

use serde_json::Value;

use std::collections::BTreeMap;

use crate::display::{Case, Display, ModelDisplay, styled};
use crate::model::{FieldDef, FieldKind, Model};

/// What a field holds, which decides the comparisons offered.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// One of a list of values (an enum field, the item type).
    Choice(Vec<String>),
    /// Text (string and pattern fields, title, key, text, file).
    Text,
    /// A link to a web page (url fields), which no text equals: set or not.
    Url,
    /// A number (int and float fields).
    Number,
    /// True or false (bool fields, `obsolete`).
    Bool,
    /// Several values (a multiple field), of these when the field is an enum.
    Many(Vec<String>),
    /// A count: of a multiple field's values, of links, of links of a type.
    Count,
    /// A condition on links to or from other items: one comparison, a link type or an
    /// item.
    Links,
}

/// The part of the field list a field is shown in, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// The item's own properties and fields.
    Item,
    /// How many values, links.
    Counts,
    /// The fields of the item's document.
    Document,
    /// Conditions on the links between this item and others.
    Links,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Item,
        Section::Counts,
        Section::Document,
        Section::Links,
    ];

    /// The heading a UI shows over the section's fields.
    pub fn label(self) -> &'static str {
        match self {
            Section::Item => "This item",
            Section::Counts => "Counts",
            Section::Document => "Its document",
            Section::Links => "Other items (links)",
        }
    }
}

/// A field (or a built-in property, a count, a condition on links) conditions can be put
/// on.
#[derive(Debug, Clone, PartialEq)]
pub struct BuilderField {
    /// What conditions name it by: the field's name, `size(F)`, `doc.F` or a function.
    pub name: String,
    /// What a UI shows for it: in plain words when the catalog is made so (ADR 0037),
    /// "Latency ms", "Number of values of tags".
    pub label: String,
    /// What it reads as inside a sentence ([`describe`]): "latency ms", "number of links";
    /// a label as written.
    pub phrase: String,
    pub shape: Shape,
    /// A field some items lack: `is set` and `is not set` are offered.
    pub optional: bool,
    pub section: Section,
    /// The fixed values that read other than written, in plain words; the values
    /// conditions take stay as written.
    pub values_shown: Vec<ShownValue>,
}

/// A fixed value as a UI shows it: `in_review` as "In review", "in review" in a sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownValue {
    /// As written: what a condition takes and its query names.
    pub value: String,
    pub label: String,
    pub phrase: String,
}

/// What the builder offers: the fields, in the order of their sections (built-ins first
/// in each), and the link types.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub fields: Vec<BuilderField>,
    pub link_types: Vec<String>,
}

/// The count of links of a type, the type in the condition's `link`.
pub const LINK_COUNT: &str = "size(links of type)";

/// The count of an item's (outgoing) links.
pub const LINKS_SIZE: &str = "size(links)";

/// The conditions on links, each a function of the query language with the one comparison
/// it makes.
const LINK_FUNCTIONS: [(&str, Op); 5] = [
    ("links_to", Op::LinksTo),
    ("linked_from", Op::LinkedFrom),
    ("reaches", Op::Reaches),
    ("reached_by", Op::ReachedBy),
    ("related", Op::Related),
];

/// The built-in properties a condition can name on an item.
const BUILT_IN: [&str; 6] = ["type", "key", "title", "text", "file", "obsolete"];

fn field(name: &str, label: &str, shape: Shape, section: Section) -> BuilderField {
    BuilderField {
        name: name.into(),
        label: label.into(),
        phrase: label.into(),
        shape,
        optional: false,
        section,
        values_shown: Vec::new(),
    }
}

/// How the catalog names things: as written (`None`, the TUI's plain mode) or as the
/// model's `display:` reads them.
#[derive(Clone, Copy)]
struct Naming<'a>(Option<&'a Display>);

impl Naming<'_> {
    /// A name's label and phrase: its `label` when it has one, else in the names' style and,
    /// in a sentence, in lower case.
    fn name(&self, name: &str, label: Option<&str>) -> (String, String) {
        match (self.0, label) {
            (None, _) => (name.into(), name.into()),
            (Some(_), Some(l)) => (l.into(), l.into()),
            (Some(d), None) => (
                styled(name, d.names, &d.words).into_owned(),
                styled(name, lower(d.names), &d.words).into_owned(),
            ),
        }
    }

    /// A phrase of tyr's ("number of links") as a label: its first letter capital in
    /// sentence and title style.
    fn phrase(&self, phrase: &str) -> String {
        match self.0.map(|d| d.names) {
            Some(Case::Sentence | Case::Title) => {
                let mut c = phrase.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect())
                    .unwrap_or_default()
            }
            _ => phrase.into(),
        }
    }

    /// A built-in property or a phrase of tyr's, as a field of the catalog.
    fn field(&self, name: &str, phrase: &str, shape: Shape, section: Section) -> BuilderField {
        BuilderField {
            label: self.phrase(phrase),
            ..field(name, phrase, shape, section)
        }
    }

    /// The fixed `values` that read other than written: by their label, else in `case`.
    fn values(
        &self,
        values: &[String],
        case: Case,
        labels: &BTreeMap<String, String>,
    ) -> Vec<ShownValue> {
        let Some(d) = self.0 else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for v in values {
            let (label, phrase) = match labels.get(v) {
                Some(l) => (l.clone(), l.clone()),
                None => (
                    styled(v, case, &d.words).into_owned(),
                    styled(v, lower(case), &d.words).into_owned(),
                ),
            };
            if label != *v {
                out.push(ShownValue {
                    value: v.clone(),
                    label,
                    phrase,
                });
            }
        }
        out
    }
}

/// The lower-case style of `case`, for a name inside a sentence (`off` stays).
fn lower(case: Case) -> Case {
    match case {
        Case::Off => Case::Off,
        _ => Case::Lower,
    }
}

/// Built-in properties first, then the model's fields (a name both have is the
/// built-in); then the counts, the document's fields and the conditions on links. Labels
/// two fields would share fall back to the names as written.
fn catalog(
    naming: Naming,
    types: Vec<String>,
    model_fields: impl IntoIterator<Item = BuilderField>,
    doc_fields: impl IntoIterator<Item = BuilderField>,
    link_types: Vec<String>,
) -> Catalog {
    let n = naming;
    let mut fields = vec![n.field("type", "type", Shape::Choice(types), Section::Item)];
    for name in ["key", "title", "text", "file"] {
        fields.push(n.field(name, name, Shape::Text, Section::Item));
    }
    fields.push(n.field("obsolete", "obsolete", Shape::Bool, Section::Item));
    let mut counts = Vec::new();
    for f in model_fields {
        if fields.iter().any(|have| have.name == f.name) {
            continue;
        }
        if matches!(f.shape, Shape::Many(_)) {
            counts.push(n.field(
                &format!("size({})", f.name),
                &format!("number of values of {}", f.phrase),
                Shape::Count,
                Section::Counts,
            ));
        }
        fields.push(BuilderField {
            section: Section::Item,
            ..f
        });
    }
    fields.extend(counts);
    fields.push(n.field(LINKS_SIZE, "number of links", Shape::Count, Section::Counts));
    fields.push(n.field(
        LINK_COUNT,
        "number of links of type",
        Shape::Count,
        Section::Counts,
    ));
    fields.push(n.field("doc.key", "document's key", Shape::Text, Section::Document));
    fields.push(n.field(
        "doc.title",
        "document's title",
        Shape::Text,
        Section::Document,
    ));
    for f in doc_fields {
        let name = format!("doc.{}", f.name);
        if fields.iter().any(|have| have.name == name) {
            continue;
        }
        let phrase = format!("document's {}", f.phrase);
        fields.push(BuilderField {
            label: n.phrase(&phrase),
            phrase,
            name,
            optional: false,
            section: Section::Document,
            ..f
        });
    }
    for (name, op) in LINK_FUNCTIONS {
        fields.push(n.field(name, op.label(), Shape::Links, Section::Links));
    }
    // No two fields of a list may read the same.
    let labels: Vec<(String, String)> = (fields.iter())
        .map(|f| (f.name.clone(), f.label.clone()))
        .collect();
    for i in crate::display::tied(&labels) {
        let f = &mut fields[i];
        f.label = f.name.clone();
        f.phrase = f.name.clone();
    }
    let mut link_types = link_types;
    link_types.dedup();
    Catalog { fields, link_types }
}

fn shape_of(kind: &str, values: Vec<String>, multiple: bool) -> Shape {
    let one = match kind {
        "enum" => Shape::Choice(values),
        "int" | "float" => Shape::Number,
        "bool" => Shape::Bool,
        "url" => Shape::Url,
        _ => Shape::Text,
    };
    match (multiple, one) {
        (true, Shape::Choice(v)) => Shape::Many(v),
        (true, _) => Shape::Many(Vec::new()),
        (false, s) => s,
    }
}

/// Adds `f` to `out`, or, when a field of that name is there already (another item type
/// has it), makes it optional unless both are required.
fn merge(out: &mut Vec<BuilderField>, f: BuilderField) {
    match out.iter_mut().find(|o| o.name == f.name) {
        Some(o) => o.optional |= f.optional,
        None => out.push(f),
    }
}

fn kind_of(kind: &FieldKind) -> (&'static str, Vec<String>) {
    match kind {
        FieldKind::Enum(v) => ("enum", v.clone()),
        FieldKind::Int { .. } => ("int", Vec::new()),
        FieldKind::Float { .. } => ("float", Vec::new()),
        FieldKind::Bool => ("bool", Vec::new()),
        FieldKind::Url => ("url", Vec::new()),
        _ => ("string", Vec::new()),
    }
}

/// How a field of the model reads: its label (or its name as written, where names would
/// tie), the style of its values and their labels.
struct FieldWords<'a> {
    label: Option<&'a str>,
    case: Case,
    labels: &'a BTreeMap<String, String>,
}

fn field_words(f: &FieldDef, values: Case) -> FieldWords<'_> {
    FieldWords {
        label: match &f.label {
            Some(l) => Some(l),
            None if f.as_written => Some(&f.name),
            None => None,
        },
        case: f.value_case.unwrap_or(values),
        labels: &f.labels,
    }
}

/// A field of the model as the builder offers it (its section set by [`catalog`]).
fn model_field(
    naming: Naming,
    name: &str,
    kind: &str,
    values: Vec<String>,
    multiple: bool,
    words: FieldWords,
) -> BuilderField {
    let (label, phrase) = naming.name(name, words.label);
    let values_shown = match kind {
        "enum" => naming.values(&values, words.case, words.labels),
        _ => Vec::new(),
    };
    BuilderField {
        label,
        phrase,
        values_shown,
        ..field(name, name, shape_of(kind, values, multiple), Section::Item)
    }
}

impl Catalog {
    /// From the model; `shown` names fields and fixed values as its `display:` reads them
    /// (ADR 0037), else as written.
    pub fn from_model(model: &Model, shown: bool) -> Catalog {
        let naming = Naming(shown.then_some(&model.display));
        let words = |f| (field_words(f, model.display.values), kind_of(&f.kind));
        let mut fields = Vec::new();
        let types = model.items.len();
        for t in &model.items {
            for f in &t.fields {
                let (w, (kind, values)) = words(f);
                let in_all = model
                    .items
                    .iter()
                    .filter(|o| o.fields.iter().any(|g| g.name == f.name && g.required))
                    .count()
                    == types;
                merge(
                    &mut fields,
                    BuilderField {
                        optional: !in_all,
                        ..model_field(naming, &f.name, kind, values, f.multiple, w)
                    },
                );
            }
        }
        let docs = (model.documents.fields.iter()).map(|f| {
            let (w, (kind, values)) = words(f);
            model_field(naming, &f.name, kind, values, f.multiple, w)
        });
        catalog(
            naming,
            model.items.iter().map(|t| t.name.clone()).collect(),
            fields,
            docs,
            model.links.iter().map(|l| l.name.clone()).collect(),
        )
    }

    /// From the JSON `tyr model` gives (`items[].fields[]`, `documents.fields[]`,
    /// `links[]`, `display`), as a browser has it; `shown` as [`Catalog::from_model`].
    pub fn from_model_json(model: &Value, shown: bool) -> Catalog {
        let md = ModelDisplay::from_model_json(model);
        let naming = Naming(shown.then_some(&md.display));
        let empty = BTreeMap::new();
        let items = model["items"].as_array().cloned().unwrap_or_default();
        let strs = |v: &Value| -> Vec<String> {
            (v.as_array().into_iter().flatten())
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        };
        let of_json = |item_type: &str, f: &Value| {
            let name = f["name"].as_str()?;
            let (case, labels) = md
                .values_of(item_type, name)
                .unwrap_or((md.display.values, &empty));
            let words = FieldWords {
                label: md.label_of(item_type, name),
                case,
                labels,
            };
            Some(model_field(
                naming,
                name,
                f["type"].as_str().unwrap_or("string"),
                strs(&f["values"]),
                f["multiple"] == true,
                words,
            ))
        };
        let mut fields = Vec::new();
        for t in &items {
            let ty = t["name"].as_str().unwrap_or_default();
            for f in t["fields"].as_array().into_iter().flatten() {
                let Some(bf) = of_json(ty, f) else {
                    continue;
                };
                let in_all = items.iter().all(|o| {
                    (o["fields"].as_array().into_iter().flatten())
                        .any(|g| g["name"] == bf.name.as_str() && g["required"] == true)
                });
                merge(
                    &mut fields,
                    BuilderField {
                        optional: !in_all,
                        ..bf
                    },
                );
            }
        }
        let docs: Vec<BuilderField> = (model["documents"]["fields"].as_array().into_iter())
            .flatten()
            .filter_map(|f| of_json(crate::model::DOC_TYPE, f))
            .collect();
        catalog(
            naming,
            items
                .iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect(),
            fields,
            docs,
            (model["links"].as_array().into_iter().flatten())
                .filter_map(|l| l["name"].as_str().map(str::to_string))
                .collect(),
        )
    }

    pub fn field(&self, name: &str) -> Option<&BuilderField> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The label a UI shows for the field named `name` (the name, for one it lacks).
    pub fn label<'a>(&'a self, name: &'a str) -> &'a str {
        self.field(name).map_or(name, |f| f.label.as_str())
    }

    /// The label a UI shows for the value `v` of the field named `field`: in plain words
    /// where the catalog has them, else as written.
    pub fn value_label<'a>(&'a self, field: &str, v: &'a str) -> &'a str {
        self.shown_value(field, v).map_or(v, |s| s.label.as_str())
    }

    /// The value `v` of `field` as it reads in a sentence.
    pub fn value_phrase<'a>(&'a self, field: &str, v: &'a str) -> &'a str {
        self.shown_value(field, v).map_or(v, |s| s.phrase.as_str())
    }

    fn shown_value(&self, field: &str, v: &str) -> Option<&ShownValue> {
        (self.field(field)?.values_shown.iter()).find(|s| s.value == v)
    }
}

/// A comparison a condition makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Is,
    IsNot,
    AnyOf,
    Contains,
    StartsWith,
    Matches,
    Greater,
    Less,
    Includes,
    IsEmpty,
    IsTrue,
    IsFalse,
    IsSet,
    NotSet,
    /// Has an outgoing link of the type.
    LinksTo,
    /// Has an incoming link of the type.
    LinkedFrom,
    /// Reaches the item along outgoing links (of the type, when one is given).
    Reaches,
    /// Is reached from the item.
    ReachedBy,
    /// Is linked directly with the item, in either direction.
    Related,
}

/// How many values an operator takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    Nothing,
    One,
    Several,
}

impl Op {
    /// The words a UI shows for it.
    pub fn label(self) -> &'static str {
        match self {
            Op::Is => "is",
            Op::IsNot => "is not",
            Op::AnyOf => "is any of",
            Op::Contains => "contains",
            Op::StartsWith => "starts with",
            Op::Matches => "matches (regex)",
            Op::Greater => "is greater than",
            Op::Less => "is less than",
            Op::Includes => "includes",
            Op::IsEmpty => "is empty",
            Op::IsTrue => "is true",
            Op::IsFalse => "is false",
            Op::IsSet => "is set",
            Op::NotSet => "is not set",
            Op::LinksTo => "has a link of type",
            Op::LinkedFrom => "has an incoming link of type",
            Op::Reaches => "reaches item",
            Op::ReachedBy => "is reached by item",
            Op::Related => "is linked directly with item",
        }
    }

    pub fn takes(self) -> Takes {
        match self {
            Op::AnyOf => Takes::Several,
            Op::IsEmpty | Op::IsTrue | Op::IsFalse | Op::IsSet | Op::NotSet => Takes::Nothing,
            _ => Takes::One,
        }
    }
}

/// The operators offered for a field, the first being the default.
pub fn ops_for(field: &BuilderField) -> Vec<Op> {
    let mut ops = match &field.shape {
        Shape::Choice(_) => vec![Op::Is, Op::IsNot, Op::AnyOf],
        Shape::Text => vec![Op::Contains, Op::Is, Op::IsNot, Op::StartsWith, Op::Matches],
        Shape::Number => vec![Op::Is, Op::IsNot, Op::Greater, Op::Less],
        Shape::Url => vec![Op::IsSet, Op::NotSet],
        Shape::Bool => vec![Op::IsTrue, Op::IsFalse],
        Shape::Many(_) => vec![Op::Includes, Op::IsEmpty],
        Shape::Count => vec![Op::Is, Op::IsNot, Op::Greater, Op::Less],
        Shape::Links => (LINK_FUNCTIONS.iter())
            .filter(|(n, _)| *n == field.name)
            .map(|(_, op)| *op)
            .collect(),
    };
    if field.optional
        && !matches!(
            field.shape,
            Shape::Many(_) | Shape::Links | Shape::Count | Shape::Url
        )
    {
        ops.extend([Op::IsSet, Op::NotSet]);
    }
    ops
}

/// The values a condition on the field may choose from (empty: typed freely). For links,
/// `LinksTo` and `LinkedFrom` choose a link type; `Reaches`, `ReachedBy` and `Related`
/// name an item.
pub fn values_for<'a>(catalog: &'a Catalog, field: &'a BuilderField, op: Op) -> &'a [String] {
    match (&field.shape, op) {
        (Shape::Choice(v) | Shape::Many(v), _) => v,
        (Shape::Links, Op::LinksTo | Op::LinkedFrom) => &catalog.link_types,
        _ => &[],
    }
}

/// One condition: `field op values`; `link` narrows `Reaches` and `ReachedBy` to a link
/// type, and names the type whose links [`LINK_COUNT`] counts.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub field: String,
    pub op: Op,
    pub values: Vec<String>,
    pub link: Option<String>,
}

/// How a row is joined to the rows before it in its group: and binds tighter than or, as
/// in CEL, so a group's rows form or-terms, each a run of rows joined by and.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joiner {
    And,
    Or,
}

impl Joiner {
    /// The word a UI shows: "and", "or".
    pub fn label(self) -> &'static str {
        match self {
            Joiner::And => "and",
            Joiner::Or => "or",
        }
    }

    pub fn other(self) -> Joiner {
        match self {
            Joiner::And => Joiner::Or,
            Joiner::Or => Joiner::And,
        }
    }
}

/// A row of a group: a condition (negated when `not`) or a group of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Cond { cond: Condition, not: bool },
    Group(Group),
}

impl Node {
    /// A condition that is not negated.
    pub fn cond(cond: Condition) -> Node {
        Node::Cond { cond, not: false }
    }
}

/// A row and how it is joined to the rows before it (unused for the first row).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub joiner: Joiner,
    pub node: Node,
}

/// Rows joined by and or or, the whole negated when `not`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    pub not: bool,
    pub rows: Vec<Row>,
}

/// What a group asks of its rows, as the UIs offer it: derived from its joiners and its
/// `not`, never stored. `Match` and `DontMatch` are groups whose rows mix and with or.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    All,
    Any,
    NoneOf,
    NotAll,
    Match,
    DontMatch,
}

impl Quantifier {
    /// The four a UI offers, in the order Tab cycles them.
    pub const OFFERED: [Quantifier; 4] = [
        Quantifier::All,
        Quantifier::Any,
        Quantifier::NoneOf,
        Quantifier::NotAll,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Quantifier::All => "All of",
            Quantifier::Any => "Any of",
            Quantifier::NoneOf => "None of",
            Quantifier::NotAll => "Not all of",
            Quantifier::Match => "Match",
            Quantifier::DontMatch => "Don't match",
        }
    }

    /// The next in [`Quantifier::OFFERED`] (a mixed group goes to "All of").
    pub fn next(self) -> Quantifier {
        match self {
            Quantifier::All => Quantifier::Any,
            Quantifier::Any => Quantifier::NoneOf,
            Quantifier::NoneOf => Quantifier::NotAll,
            Quantifier::NotAll | Quantifier::Match | Quantifier::DontMatch => Quantifier::All,
        }
    }
}

impl Group {
    /// The one joiner of all its rows, `None` when they mix and with or. A group of one
    /// row keeps the joiner it was given, so that "Any of" with one row stays so.
    pub fn joiner(&self) -> Option<Joiner> {
        let first = self.rows.first().map_or(Joiner::And, |r| r.joiner);
        self.rows.iter().all(|r| r.joiner == first).then_some(first)
    }

    pub fn quantifier(&self) -> Quantifier {
        match (self.joiner(), self.not) {
            (Some(Joiner::And), false) => Quantifier::All,
            (Some(Joiner::Or), false) => Quantifier::Any,
            (Some(Joiner::Or), true) => Quantifier::NoneOf,
            (Some(Joiner::And), true) => Quantifier::NotAll,
            (None, false) => Quantifier::Match,
            (None, true) => Quantifier::DontMatch,
        }
    }

    /// Sets every joiner and the `not` to what `q` asks; `Match` and `DontMatch` only set
    /// the `not`.
    pub fn set_quantifier(&mut self, q: Quantifier) {
        let (joiner, not) = match q {
            Quantifier::All => (Some(Joiner::And), false),
            Quantifier::Any => (Some(Joiner::Or), false),
            Quantifier::NoneOf => (Some(Joiner::Or), true),
            Quantifier::NotAll => (Some(Joiner::And), true),
            Quantifier::Match => (None, false),
            Quantifier::DontMatch => (None, true),
        };
        self.not = not;
        if let Some(j) = joiner {
            for r in &mut self.rows {
                r.joiner = j;
            }
        }
    }

    /// The joiner a row added to the group gets: the last row's.
    pub fn next_joiner(&self) -> Joiner {
        self.rows.last().map_or(Joiner::And, |r| r.joiner)
    }

    /// Adds `node` as the last row.
    pub fn push(&mut self, node: Node) {
        let joiner = self.next_joiner();
        self.rows.push(Row { joiner, node });
    }

    /// The first row's joiner, unused, follows the second's, so that moving rows about
    /// keeps a group of one joiner so.
    fn tidy(&mut self) {
        if self.rows.len() > 1 {
            self.rows[0].joiner = self.rows[1].joiner;
        }
        for r in &mut self.rows {
            if let Node::Group(g) = &mut r.node {
                g.tidy();
            }
        }
    }

    /// The or-terms: runs of rows joined by and, as indices into `rows`.
    pub fn runs(&self) -> Vec<std::ops::Range<usize>> {
        let mut out: Vec<std::ops::Range<usize>> = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            match out.last_mut() {
                Some(run) if r.joiner == Joiner::And && i > 0 => run.end = i + 1,
                _ => out.push(i..i + 1),
            }
        }
        out
    }
}

/// The deepest groups the UIs offer to nest: the whole query and three levels in it.
pub const MAX_DEPTH: usize = 4;

/// Where a row is: its index in each group from the whole query (the root) down. The
/// root itself is the empty path.
pub type Path = Vec<usize>;

/// A query being built: a group of rows, the root, which may hold groups of their own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Builder {
    pub root: Group,
}

impl Builder {
    /// Conditions joined by and (`all`) or by or.
    pub fn of(all: bool, conditions: Vec<Condition>) -> Builder {
        let joiner = if all { Joiner::And } else { Joiner::Or };
        Builder {
            root: Group {
                not: false,
                rows: (conditions.into_iter())
                    .map(|c| Row {
                        joiner,
                        node: Node::cond(c),
                    })
                    .collect(),
            },
        }
    }

    /// The row at `path` (not the root).
    pub fn node(&self, path: &[usize]) -> Option<&Node> {
        let (last, up) = path.split_last()?;
        Some(&self.group(up)?.rows.get(*last)?.node)
    }

    pub fn node_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        let (last, up) = path.split_last()?;
        Some(&mut self.group_mut(up)?.rows.get_mut(*last)?.node)
    }

    pub fn row_mut(&mut self, path: &[usize]) -> Option<&mut Row> {
        let (last, up) = path.split_last()?;
        self.group_mut(up)?.rows.get_mut(*last)
    }

    /// The group at `path`: the root for the empty path.
    pub fn group(&self, path: &[usize]) -> Option<&Group> {
        let mut g = &self.root;
        for &i in path {
            match &g.rows.get(i)?.node {
                Node::Group(inner) => g = inner,
                Node::Cond { .. } => return None,
            }
        }
        Some(g)
    }

    pub fn group_mut(&mut self, path: &[usize]) -> Option<&mut Group> {
        let mut g = &mut self.root;
        for &i in path {
            match &mut g.rows.get_mut(i)?.node {
                Node::Group(inner) => g = inner,
                Node::Cond { .. } => return None,
            }
        }
        Some(g)
    }

    /// The condition at `path`.
    pub fn condition_mut(&mut self, path: &[usize]) -> Option<&mut Condition> {
        match self.node_mut(path)? {
            Node::Cond { cond, .. } => Some(cond),
            Node::Group(_) => None,
        }
    }

    /// Every row in reading order, each with its path: a group before its rows.
    pub fn paths(&self) -> Vec<Path> {
        fn walk(g: &Group, at: &mut Path, out: &mut Vec<Path>) {
            for (i, r) in g.rows.iter().enumerate() {
                at.push(i);
                out.push(at.clone());
                if let Node::Group(inner) = &r.node {
                    walk(inner, at, out);
                }
                at.pop();
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &mut Vec::new(), &mut out);
        out
    }

    /// The levels of groups the row at `path` holds, itself included: 0 for a condition.
    pub fn height(&self, path: &[usize]) -> usize {
        fn of(n: &Node) -> usize {
            match n {
                Node::Cond { .. } => 0,
                Node::Group(g) => 1 + g.rows.iter().map(|r| of(&r.node)).max().unwrap_or(0),
            }
        }
        self.node(path).map_or(0, of)
    }

    /// Whether the row at `path` may go into a group at `group` (whose own path that is)
    /// within [`MAX_DEPTH`]: the root is level 1.
    pub fn fits(&self, path: &[usize], group: &[usize]) -> bool {
        group.len() + 1 + self.height(path) <= MAX_DEPTH
    }

    /// Adds `node` to the group at `group` at `index` (at most its length), joined as the
    /// group's last row; the path it got.
    pub fn insert(&mut self, group: &[usize], index: usize, node: Node) -> Option<Path> {
        let g = self.group_mut(group)?;
        let index = index.min(g.rows.len());
        let joiner = g.next_joiner();
        g.rows.insert(index, Row { joiner, node });
        self.root.tidy();
        Some([group, &[index]].concat())
    }

    /// Joins the row at `path` to the rows before it by `j`; for the first row, which has
    /// none before it, nothing changes.
    pub fn set_joiner(&mut self, path: &[usize], j: Joiner) {
        if path.last().is_some_and(|&i| i > 0)
            && let Some(r) = self.row_mut(path)
        {
            r.joiner = j;
            self.root.tidy();
        }
    }

    /// Negates the row at `path` (a condition or a group), or takes the negation away.
    pub fn toggle_not(&mut self, path: &[usize]) {
        match self.node_mut(path) {
            Some(Node::Cond { not, .. }) => *not = !*not,
            Some(Node::Group(g)) => g.not = !g.not,
            None => {}
        }
    }

    /// Takes away the row at `path`.
    pub fn remove(&mut self, path: &[usize]) -> Option<Row> {
        let (last, up) = path.split_last()?;
        let g = self.group_mut(up)?;
        (*last < g.rows.len())
            .then(|| g.rows.remove(*last))
            .inspect(|_| self.root.tidy())
    }

    /// Moves the row at `path` up (`by` -1) or down (1) within its group; its new path.
    pub fn shift(&mut self, path: &[usize], by: isize) -> Option<Path> {
        let (&last, up) = path.split_last()?;
        let g = self.group_mut(up)?;
        let to = last.checked_add_signed(by)?;
        if to >= g.rows.len() {
            return None;
        }
        g.rows.swap(last, to);
        self.root.tidy();
        Some([up, &[to]].concat())
    }

    /// Moves the row at `path` into the group at `group`, at `index` there (paths as they
    /// are before the move), joined as that group's last row (within its own group, by its
    /// own joiner, as [`Builder::shift`] keeps it). `None`, and nothing moved,
    /// for a group within the row itself or deeper than [`MAX_DEPTH`]. The new path.
    pub fn move_to(&mut self, path: &[usize], group: &[usize], index: usize) -> Option<Path> {
        if path.is_empty() || group.starts_with(path) || self.group(group).is_none() {
            return None;
        }
        if !self.fits(path, group) {
            return None;
        }
        let (&last, up) = path.split_last()?;
        // Removing the row shifts the later rows of its group, and with them a path
        // through one of them.
        let mut target = group.to_vec();
        let mut index = index;
        if target.len() > up.len() && target.starts_with(up) && target[up.len()] > last {
            target[up.len()] -= 1;
        } else if target == up && index > last {
            index -= 1;
        }
        let row = self.remove(path)?;
        let g = self.group_mut(&target)?;
        let index = index.min(g.rows.len());
        // Within its group a row keeps its joiner, as when moved by keys; into another it
        // is joined as that group's last row.
        let joiner = if target == up {
            row.joiner
        } else {
            g.next_joiner()
        };
        g.rows.insert(
            index,
            Row {
                joiner,
                node: row.node,
            },
        );
        self.root.tidy();
        Some([&target[..], &[index]].concat())
    }

    /// Moves the row into the group just above it (as its last row) or just below it (as
    /// its first), when there is one; the new path.
    pub fn move_into(&mut self, path: &[usize], above: bool) -> Option<Path> {
        let (&last, up) = path.split_last()?;
        let sibling = if above {
            last.checked_sub(1)?
        } else {
            last + 1
        };
        let Node::Group(g) = self.node(&[up, &[sibling]].concat())? else {
            return None;
        };
        let index = if above { g.rows.len() } else { 0 };
        self.move_to(path, &[up, &[sibling]].concat(), index)
    }

    /// The group just above (true) or below the row at `path`, when there is one.
    pub fn group_beside(&self, path: &[usize], above: bool) -> bool {
        let Some((&last, up)) = path.split_last() else {
            return false;
        };
        let sibling = if above {
            last.checked_sub(1)
        } else {
            Some(last + 1)
        };
        sibling.is_some_and(|s| {
            matches!(self.node(&[up, &[s]].concat()), Some(Node::Group(_)))
                && self.fits(path, &[up, &[s]].concat())
        })
    }

    /// Moves the row out of its group, to just after the group; the new path.
    pub fn move_out(&mut self, path: &[usize]) -> Option<Path> {
        if path.len() < 2 {
            return None;
        }
        let parent = &path[..path.len() - 1];
        let (&at, grand) = parent.split_last()?;
        let joiner = self.row_mut(parent)?.joiner;
        let new = self.move_to(path, grand, at + 1)?;
        if let Some(r) = self.row_mut(&new) {
            r.joiner = joiner;
        }
        self.root.tidy();
        Some(new)
    }

    /// Puts the row at `path` in a new group of its own, in its place; the row's new path.
    pub fn wrap(&mut self, path: &[usize]) -> Option<Path> {
        let up = &path[..path.len().checked_sub(1)?];
        if up.len() + 2 + self.height(path) > MAX_DEPTH {
            return None;
        }
        let row = self.row_mut(path)?;
        let node = std::mem::replace(&mut row.node, Node::Group(Group::default()));
        row.node = Node::Group(Group {
            not: false,
            rows: vec![Row {
                joiner: Joiner::And,
                node,
            }],
        });
        Some([path, &[0]].concat())
    }
}

impl Condition {
    /// Whether its value names an item (reaches, is reached by, is linked with).
    pub fn names_item(&self) -> bool {
        matches!(self.op, Op::Reaches | Op::ReachedBy | Op::Related)
    }

    /// Whether it takes a link type besides its value: `Some(false)` where the type may be
    /// left out (any link: reaches, is reached by), `Some(true)` where it must be chosen
    /// (the number of links of a type).
    pub fn takes_link(&self) -> Option<bool> {
        if self.field == LINK_COUNT {
            Some(true)
        } else if matches!(self.op, Op::Reaches | Op::ReachedBy) {
            Some(false)
        } else {
            None
        }
    }
}

/// Whether a condition is whole: it names a value where its operator takes one, and the
/// link type where it counts links of a type.
pub fn complete(c: &Condition) -> bool {
    if c.field == LINK_COUNT && c.link.as_deref().is_none_or(str::is_empty) {
        return false;
    }
    match c.op.takes() {
        Takes::Nothing => true,
        Takes::One => c.values.first().is_some_and(|v| !v.trim().is_empty()),
        Takes::Several => !c.values.is_empty(),
    }
}

/// A CEL string literal.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const REGEX_SPECIAL: &str = "\\.+*?()|[]{}^$#&-~";

fn regex_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if REGEX_SPECIAL.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The literal text a regex written by [`regex_escape`] stands for, else `None`.
fn regex_unescape(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(chars.next().filter(|n| REGEX_SPECIAL.contains(*n))?);
        } else if REGEX_SPECIAL.contains(c) {
            return None;
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && ![
            "in", "true", "false", "null", "as", "break", "const", "continue", "else",
        ]
        .contains(&s)
        && ![
            "for",
            "function",
            "if",
            "import",
            "let",
            "loop",
            "package",
            "namespace",
        ]
        .contains(&s)
        && !["return", "var", "void", "while"].contains(&s)
}

/// How a query names the field: as a variable, or `fields["…"]` when its name is no CEL
/// name.
fn var(name: &str) -> String {
    if is_ident(name) {
        name.to_string()
    } else {
        format!("fields[{}]", quote(name))
    }
}

/// How a query reads the value a condition is on: a field or property ([`var`]), a
/// document's (`doc.F`, `doc["F"]`) or a count (`size(F)`, `size(links)`, the links of
/// type `link`).
fn expr(name: &str, link: Option<&str>) -> String {
    if name == LINK_COUNT {
        format!(
            "size(links.filter(l, l.type == {}))",
            quote(link.unwrap_or_default())
        )
    } else if let Some(inner) = name.strip_prefix("size(").and_then(|n| n.strip_suffix(')')) {
        format!("size({})", expr(inner, None))
    } else if let Some(f) = name.strip_prefix("doc.") {
        if is_ident(f) {
            format!("doc.{f}")
        } else {
            format!("doc[{}]", quote(f))
        }
    } else {
        var(name)
    }
}

/// A value as CEL: a number for a number field or a count (a whole one), else a string.
fn literal(shape: &Shape, v: &str) -> String {
    match shape {
        Shape::Number if v.trim().parse::<f64>().is_ok() => v.trim().to_string(),
        Shape::Count if v.trim().parse::<u64>().is_ok() => v.trim().to_string(),
        _ => quote(v),
    }
}

/// One condition as CEL; `None` when it is not whole or its field is unknown.
pub fn condition_cel(catalog: &Catalog, c: &Condition) -> Option<String> {
    if !complete(c) {
        return None;
    }
    let shape = &catalog.field(&c.field)?.shape;
    let f = expr(&c.field, c.link.as_deref());
    let v = || literal(shape, &c.values[0]);
    let with_link = |name: &str| match &c.link {
        Some(l) => format!("{name}({}, {})", quote(&c.values[0]), quote(l)),
        None => format!("{name}({})", quote(&c.values[0])),
    };
    Some(match c.op {
        Op::Is => format!("{f} == {}", v()),
        Op::IsNot => format!("{f} != {}", v()),
        Op::AnyOf => format!(
            "{f} in [{}]",
            (c.values.iter())
                .map(|x| literal(shape, x))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Op::Contains => format!(
            "{f}.matches({})",
            quote(&format!("(?i){}", regex_escape(&c.values[0])))
        ),
        Op::StartsWith => format!("{f}.startsWith({})", v()),
        Op::Matches => format!("{f}.matches({})", v()),
        Op::Greater => format!("{f} > {}", v()),
        Op::Less => format!("{f} < {}", v()),
        Op::Includes => format!("{} in {f}", quote(&c.values[0])),
        Op::IsEmpty => format!("size({f}) == 0"),
        Op::IsTrue => f,
        Op::IsFalse => format!("!{f}"),
        Op::IsSet => format!("{} in fields", quote(&c.field)),
        Op::NotSet => format!("!({} in fields)", quote(&c.field)),
        Op::LinksTo => format!("links_to({})", quote(&c.values[0])),
        Op::LinkedFrom => format!("linked_from({})", quote(&c.values[0])),
        Op::Reaches => with_link("reaches"),
        Op::ReachedBy => with_link("reached_by"),
        Op::Related => format!("related({})", quote(&c.values[0])),
    })
}

/// The builder's query: its whole conditions joined by `&&` and `||` as the rows say, a
/// nested group in parentheses, a negated row or group as `!( … )`; empty without any
/// whole condition. Rows of a group that mixes the two are written by CEL's precedence
/// (and before or), without parentheses: [`from_cel`] reads them back as one group, and
/// [`describe`] shows the parentheses.
pub fn to_cel(catalog: &Catalog, b: &Builder) -> String {
    group_text(&b.root, true, &|c| condition_cel(catalog, c), &Words::CEL).unwrap_or_default()
}

/// The words of a query's text: CEL, or the plain words of [`describe`].
struct Words {
    and: &'static str,
    or: &'static str,
    not_group: &'static str,
    /// Parentheses around a run of `and` in a group that mixes the two.
    runs: bool,
}

impl Words {
    const CEL: Words = Words {
        and: " && ",
        or: " || ",
        not_group: "!(",
        runs: false,
    };
    const PLAIN: Words = Words {
        and: " and ",
        or: " or ",
        not_group: "not (",
        runs: true,
    };
}

/// A group's text, `None` when it has no whole condition.
fn group_text(
    g: &Group,
    top: bool,
    cond: &dyn Fn(&Condition) -> Option<String>,
    w: &Words,
) -> Option<String> {
    // Runs of and over every row as the tree shows them, then the incomplete rows and
    // empty groups left out of their run, so that one never changes the and/or of the
    // others; a run left empty is left out.
    let mut runs: Vec<Vec<String>> = Vec::new();
    for (i, r) in g.rows.iter().enumerate() {
        if i == 0 || r.joiner == Joiner::Or {
            runs.push(Vec::new());
        }
        let text = match &r.node {
            Node::Cond { cond: c, not } => cond(c).map(|t| {
                if *not {
                    format!("{}{t})", w.not_group)
                } else {
                    t
                }
            }),
            Node::Group(inner) => group_text(inner, false, cond, w),
        };
        if let (Some(t), Some(run)) = (text, runs.last_mut()) {
            run.push(t);
        }
    }
    runs.retain(|r| !r.is_empty());
    if runs.is_empty() {
        return None;
    }
    let several = runs.len() > 1;
    let text = runs
        .iter()
        .map(|run| {
            let t = run.join(w.and);
            if w.runs && several && run.len() > 1 {
                format!("({t})")
            } else {
                t
            }
        })
        .collect::<Vec<_>>()
        .join(w.or);
    Some(if g.not {
        format!("{}{text})", w.not_group)
    } else if top {
        text
    } else {
        format!("({text})")
    })
}

/// The query in plain words, the parentheses where CEL's precedence puts them: "type is
/// sys_req and (status is draft or not (has a link of type verifies))". Empty without a
/// whole condition.
pub fn describe(catalog: &Catalog, b: &Builder) -> String {
    group_text(
        &b.root,
        true,
        &|c| condition_words(catalog, c),
        &Words::PLAIN,
    )
    .unwrap_or_default()
}

/// One condition in plain words; `None` when it is not whole.
pub fn condition_words(catalog: &Catalog, c: &Condition) -> Option<String> {
    if !complete(c) {
        return None;
    }
    let field = catalog.field(&c.field)?;
    let values = (c.values.iter())
        .map(|v| catalog.value_phrase(&c.field, v))
        .collect::<Vec<_>>()
        .join(", ");
    // The number of links of a type names it after the phrase.
    let name = match (&c.link, c.takes_link()) {
        (Some(l), Some(true)) => format!("{} {l}", field.phrase),
        _ => field.phrase.clone(),
    };
    let mut s = match c.op.takes() {
        Takes::Nothing => format!("{name} {}", c.op.label()),
        _ if field.shape == Shape::Links => format!("{} {values}", c.op.label()),
        _ => format!("{name} {} {values}", c.op.label()),
    };
    if let (Some(l), Some(false)) = (&c.link, c.takes_link()) {
        s.push_str(&format!(" along {l}"));
    }
    Some(s)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Str(String),
    Num(String),
    P(&'static str),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    const PUNCT: [&str; 14] = [
        "==", "!=", "&&", "||", ">", "<", "(", ")", "[", "]", ",", "!", ".", "-",
    ];
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '"' {
            let mut v = String::new();
            i += 1;
            loop {
                match *c.get(i)? {
                    '"' => break,
                    '\\' => {
                        i += 1;
                        v.push(match *c.get(i)? {
                            'n' => '\n',
                            x @ ('"' | '\\') => x,
                            _ => return None,
                        });
                    }
                    x => v.push(x),
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(v));
        } else if ch.is_ascii_digit() {
            let start = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(c[start..i].iter().collect()));
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Name(c[start..i].iter().collect()));
        } else {
            let rest: String = c[i..c.len().min(i + 2)].iter().collect();
            let p = PUNCT.iter().find(|p| rest.starts_with(**p))?;
            i += p.chars().count();
            out.push(Tok::P(p));
        }
    }
    Some(out)
}

/// The field a condition starts with: `name`, `fields["name"]`, `doc.name`,
/// `doc["name"]` or a count `size(…)` of one, of `links` or of the links of a type; the
/// link type that count names; and the tokens after.
fn field_at(t: &[Tok]) -> Option<(String, Option<String>, &[Tok])> {
    use Tok::{Name, P, Str};
    match t {
        [Name(s), P("("), rest @ ..] if s == "size" => {
            if let [
                Name(links),
                P("."),
                Name(filter),
                P("("),
                Name(l1),
                P(","),
                Name(l2),
                P("."),
                Name(ty),
                P("=="),
                Str(link),
                P(")"),
                P(")"),
                rest @ ..,
            ] = rest
                && links == "links"
                && filter == "filter"
                && l1 == "l"
                && l2 == "l"
                && ty == "type"
            {
                return Some((LINK_COUNT.into(), Some(link.clone()), rest));
            }
            // One size( only: not read again, so that a deep nesting cannot overflow.
            if matches!(rest, [Name(s), P("("), ..] if s == "size") {
                return None;
            }
            let (inner, None, [P(")"), rest @ ..]) = field_at(rest)? else {
                return None;
            };
            (!inner.starts_with("size(")).then(|| (format!("size({inner})"), None, rest))
        }
        [Name(d), P("."), Name(n), rest @ ..] if d == "doc" => {
            Some((format!("doc.{n}"), None, rest))
        }
        [Name(d), P("["), Str(n), P("]"), rest @ ..] if d == "doc" => {
            Some((format!("doc.{n}"), None, rest))
        }
        [Name(f), P("["), Str(n), P("]"), rest @ ..] if f == "fields" => {
            Some((n.clone(), None, rest))
        }
        [Name(n), rest @ ..] => Some((n.clone(), None, rest)),
        _ => None,
    }
}

fn value_of(t: &Tok) -> Option<String> {
    match t {
        Tok::Str(s) | Tok::Num(s) => Some(s.clone()),
        Tok::P(_) | Tok::Name(_) => None,
    }
}

fn cond(field: &str, op: Op, values: Vec<String>) -> Condition {
    Condition {
        field: field.into(),
        op,
        values,
        link: None,
    }
}

/// One condition read back from its tokens.
fn parse_condition(t: &[Tok]) -> Option<Condition> {
    use Tok::{Name, P, Str};
    // Calls of tyr's functions, `size(…) == 0`, `!(… in fields)` and `"v" in f`.
    match t {
        [Name(f), P("("), Str(v), P(")")] => {
            let (name, op) = LINK_FUNCTIONS.iter().find(|(n, _)| n == f)?;
            return Some(cond(name, *op, vec![v.clone()]));
        }
        [Name(f), P("("), Str(v), P(","), Str(l), P(")")] => {
            let (name, op) = (LINK_FUNCTIONS.iter())
                .find(|(n, op)| n == f && matches!(op, Op::Reaches | Op::ReachedBy))?;
            let mut c = cond(name, *op, vec![v.clone()]);
            c.link = Some(l.clone());
            return Some(c);
        }
        [Name(s), P("("), inner @ .., P(")"), P("=="), Tok::Num(z)] if s == "size" && z == "0" => {
            // Of a multiple field: it is empty; a count of 0 reads so too (the same text).
            if let Some((f, None, [])) = field_at(inner)
                && !f.starts_with("size(")
                && f != "links"
            {
                return Some(cond(&f, Op::IsEmpty, Vec::new()));
            }
        }
        [Str(f), Name(i), Name(fs)] if i == "in" && fs == "fields" => {
            return Some(cond(f, Op::IsSet, Vec::new()));
        }
        [P("!"), P("("), Str(f), Name(i), Name(fs), P(")")] if i == "in" && fs == "fields" => {
            return Some(cond(f, Op::NotSet, Vec::new()));
        }
        [Str(v), Name(i), rest @ ..] if i == "in" => {
            let (f, None, []) = field_at(rest)? else {
                return None;
            };
            return Some(cond(&f, Op::Includes, vec![v.clone()]));
        }
        [P("!"), rest @ ..] => {
            let (f, None, []) = field_at(rest)? else {
                return None;
            };
            return Some(cond(&f, Op::IsFalse, Vec::new()));
        }
        _ => {}
    }
    let (f, link, rest) = field_at(t)?;
    let one = |op: Op, v: &Tok| {
        Some(Condition {
            link: link.clone(),
            ..cond(&f, op, vec![value_of(v)?])
        })
    };
    match rest {
        [] => Some(cond(&f, Op::IsTrue, Vec::new())),
        [P("=="), v] => one(Op::Is, v),
        [P("!="), v] => one(Op::IsNot, v),
        [P(">"), v] => one(Op::Greater, v),
        [P("<"), v] => one(Op::Less, v),
        [Name(i), P("["), list @ .., P("]")] if i == "in" => {
            let mut values = Vec::new();
            for (n, t) in list.iter().enumerate() {
                if n % 2 == 1 {
                    if *t != P(",") {
                        return None;
                    }
                } else {
                    values.push(value_of(t)?);
                }
            }
            Some(cond(&f, Op::AnyOf, values))
        }
        [P("."), Name(m), P("("), Str(v), P(")")] => match m.as_str() {
            "startsWith" => Some(cond(&f, Op::StartsWith, vec![v.clone()])),
            "matches" => match v.strip_prefix("(?i)").and_then(regex_unescape) {
                Some(lit) => Some(cond(&f, Op::Contains, vec![lit])),
                None => Some(cond(&f, Op::Matches, vec![v.clone()])),
            },
            _ => None,
        },
        _ => None,
    }
}

/// The builder for words typed in the search box (not a query), finding what the words
/// find: for each word a group of "Any of" the title, the key and the text containing it
/// (the key first for a word shaped like one: letters, a dash, a digit, `SW-12`), all of
/// them to hold; one word's group is the whole query. `None` for a query.
pub fn from_words(text: &str) -> Option<Builder> {
    if crate::query::classify(text) == crate::query::QueryMode::Cel {
        return None;
    }
    let mut groups: Vec<Group> = text
        .split_whitespace()
        .map(|w| {
            let keyish = w.contains('-')
                && w.chars().any(|c| c.is_ascii_alphabetic())
                && w.chars().any(|c| c.is_ascii_digit());
            let fields: [&str; 3] = if keyish {
                ["key", "title", "text"]
            } else {
                ["title", "key", "text"]
            };
            Group {
                not: false,
                rows: (fields.iter())
                    .map(|f| Row {
                        joiner: Joiner::Or,
                        node: Node::cond(cond(f, Op::Contains, vec![w.to_string()])),
                    })
                    .collect(),
            }
        })
        .collect();
    if groups.len() == 1 {
        return groups.pop().map(|root| Builder { root });
    }
    Some(Builder {
        root: Group {
            not: false,
            rows: (groups.into_iter())
                .map(|g| Row {
                    joiner: Joiner::And,
                    node: Node::Group(g),
                })
                .collect(),
        },
    })
}

/// How deep [`from_cel`] reads parentheses before it gives up (the UIs offer
/// [`MAX_DEPTH`]).
const READ_DEPTH: usize = 32;

/// Reads a query of conditions the builder knows, `&&`, `||`, `!( )` and parentheses.
struct Reader<'a> {
    t: &'a [Tok],
    i: usize,
    catalog: &'a Catalog,
}

impl Reader<'_> {
    /// `expr := and ('||' and)*`: the rows of a group.
    fn expr(&mut self, depth: usize) -> Option<Vec<Row>> {
        if depth > READ_DEPTH {
            return None;
        }
        let mut rows = Vec::new();
        let mut joiner = Joiner::And;
        loop {
            rows.push(Row {
                joiner,
                node: self.unary(depth)?,
            });
            joiner = match self.t.get(self.i) {
                Some(Tok::P("&&")) => Joiner::And,
                Some(Tok::P("||")) => Joiner::Or,
                _ => return Some(rows),
            };
            self.i += 1;
        }
    }

    /// `unary := '!' '(' expr ')' | '(' expr ')' | condition`.
    fn unary(&mut self, depth: usize) -> Option<Node> {
        match self.t.get(self.i)? {
            Tok::P("!") => {
                // `!obsolete` and `!("f" in fields)` are conditions of their own.
                if let Some(c) = self.condition() {
                    return Some(Node::cond(c));
                }
                if self.t.get(self.i + 1) != Some(&Tok::P("(")) {
                    return None;
                }
                self.i += 2;
                let rows = self.expr(depth + 1)?;
                self.close()?;
                match <[Row; 1]>::try_from(rows) {
                    Ok(
                        [
                            Row {
                                node: Node::Cond { cond, not: false },
                                ..
                            },
                        ],
                    ) => Some(Node::Cond { cond, not: true }),
                    Ok([one]) => Some(Node::Group(Group {
                        not: true,
                        rows: vec![one],
                    })),
                    Err(rows) => Some(Node::Group(Group { not: true, rows })),
                }
            }
            Tok::P("(") => {
                self.i += 1;
                let rows = self.expr(depth + 1)?;
                self.close()?;
                Some(Node::Group(Group { not: false, rows }))
            }
            _ => self.condition().map(Node::cond),
        }
    }

    fn close(&mut self) -> Option<()> {
        (self.t.get(self.i) == Some(&Tok::P(")"))).then(|| self.i += 1)
    }

    /// The condition starting here, up to the next `&&` or `||` or the `)` that closes
    /// what holds it, when it is one the builder knows and writes exactly so: nothing is
    /// guessed (a number where text was written, say).
    fn condition(&mut self) -> Option<Condition> {
        let mut depth = 0usize;
        let mut j = self.i;
        while let Some(t) = self.t.get(j) {
            match t {
                Tok::P("(" | "[") => depth += 1,
                Tok::P(")" | "]") if depth == 0 => break,
                Tok::P(")" | "]") => depth -= 1,
                Tok::P("&&" | "||") if depth == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let span = &self.t[self.i..j];
        let c = parse_condition(span)?;
        let field = self.catalog.field(&c.field)?;
        if !ops_for(field).contains(&c.op) {
            return None;
        }
        if lex(&condition_cel(self.catalog, &c)?)? != span {
            return None;
        }
        self.i = j;
        Some(c)
    }
}

/// The builder for a query made of conditions the builder knows, joined by `&&` and `||`,
/// negated with `!( … )` and grouped by parentheses, read by CEL's precedence (and binds
/// tighter than or): `A && B || C` is a group of `A and B`, then `or C`. A query wholly in
/// parentheses is the root group itself. `None` for any other query (an unknown function,
/// a comparison of two fields, a condition written otherwise than the builder writes it),
/// which the builder then does not show. Its meaning is kept exactly; [`to_cel`] may
/// write it otherwise (spaces, parentheses).
pub fn from_cel(catalog: &Catalog, text: &str) -> Option<Builder> {
    let t = text.trim();
    if t.is_empty() {
        return Some(Builder::default());
    }
    let toks = lex(t)?;
    let mut r = Reader {
        t: &toks,
        i: 0,
        catalog,
    };
    let rows = r.expr(0)?;
    if r.i != toks.len() {
        return None;
    }
    let mut root = match <[Row; 1]>::try_from(rows) {
        Ok(
            [
                Row {
                    node: Node::Group(g),
                    ..
                },
            ],
        ) => g,
        Ok([one]) => Group {
            not: false,
            rows: vec![one],
        },
        Err(rows) => Group { not: false, rows },
    };
    // Parentheses around the whole query, however many, are the root itself.
    while !root.not
        && let [
            Row {
                node: Node::Group(_),
                ..
            },
        ] = root.rows.as_slice()
    {
        let Some(Row {
            node: Node::Group(g),
            ..
        }) = root.rows.pop()
        else {
            break;
        };
        root = g;
    }
    root.tidy();
    Some(Builder { root })
}

/// Whether applying the builder would write `text` otherwise than it stands (spaces
/// aside): the UIs then say how.
pub fn rewrites(catalog: &Catalog, b: &Builder, text: &str) -> bool {
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    !text.trim().is_empty()
        && crate::query::classify(text) == crate::query::QueryMode::Cel
        && squeeze(&to_cel(catalog, b)) != squeeze(text)
}

/// A part of the query help: a title and its lines, each a term and what it means.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpSection {
    pub title: &'static str,
    pub lines: Vec<(String, String)>,
}

/// The help both search views show: how words and queries are told apart, the variables
/// (with the model's fields and their values), operators, functions and examples made of
/// the model's own types and fields.
pub fn help(catalog: &Catalog) -> Vec<HelpSection> {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let mut sections = vec![HelpSection {
        title: "Words or a query",
        lines: vec![
            pair(
                "brake pedal",
                "words: items whose title, key, text or text fields hold every word, in any case",
            ),
            pair(
                "type == \"…\"",
                "a CEL query: anything with an operator, a quote or a call; Enter runs it",
            ),
        ],
    }];
    let mut vars = vec![
        pair("type", "the item type"),
        pair("key", "the key, else the short id"),
        pair(
            "title, text",
            "the title and the text as read (references by their text)",
        ),
        pair("data", "the text as written, tags and all"),
        pair("file, line", "where the item is written"),
        pair(
            "obsolete",
            "true for an obsolete item (left out unless named)",
        ),
        pair("fields", "every field as a map: \"asil\" in fields"),
        pair(
            "doc",
            "the item's document: doc.title, doc.key and its fields",
        ),
    ];
    for f in &catalog.fields {
        if f.section != Section::Item || BUILT_IN.contains(&f.name.as_str()) {
            continue;
        }
        let what = match &f.shape {
            Shape::Choice(v) => format!("one of {}", v.join(", ")),
            Shape::Many(v) if v.is_empty() => "a list of values".to_string(),
            Shape::Many(v) => format!("a list of {}", v.join(", ")),
            Shape::Number => "a number".to_string(),
            Shape::Bool => "true or false".to_string(),
            Shape::Url => "a link; its parts are url and title".to_string(),
            Shape::Text | Shape::Links | Shape::Count => "text".to_string(),
        };
        let what = if f.optional {
            format!("{what}; not every item has it")
        } else {
            what
        };
        vars.push((var(&f.name), what));
    }
    sections.push(HelpSection {
        title: "Variables",
        lines: vars,
    });
    sections.push(HelpSection {
        title: "Operators",
        lines: vec![
            pair("== != < > <= >=", "compare"),
            pair("&& || !", "and, or, not"),
            pair(
                "x in [\"a\", \"b\"]",
                "one of a list; \"a\" in f: a multiple field holds it",
            ),
            pair("( )", "group"),
        ],
    });
    sections.push(HelpSection {
        title: "Functions",
        lines: vec![
            pair("title.contains(\"x\")", "holds x (case matters)"),
            pair(
                "title.matches(\"(?i)x\")",
                "a regular expression; (?i) ignores case",
            ),
            pair("key.startsWith(\"SW-\")", "starts with"),
            pair("size(f)", "the length of a list or text"),
            pair("size(links)", "the number of links the item writes"),
            pair(
                "size(links.filter(l, l.type == \"T\"))",
                "the number of its links of type T",
            ),
            pair("links_to(\"T\")", "has an outgoing link of type T"),
            pair(
                "linked_from(\"T\")",
                "has an incoming link of type T, from an item not obsolete",
            ),
            pair(
                "reaches(\"KEY\"[, \"T\"])",
                "leads to KEY along outgoing links (of type T)",
            ),
            pair("reached_by(\"KEY\"[, \"T\"])", "KEY leads to it"),
            pair(
                "related(\"KEY\")",
                "linked directly with KEY, in either direction",
            ),
        ],
    });
    let mut examples = Vec::new();
    if let Some(Shape::Choice(types)) = catalog.field("type").map(|f| &f.shape)
        && let Some(t) = types.first()
    {
        examples.push(pair(&format!("type == {}", quote(t)), "items of one type"));
    }
    if let Some((f, v)) = (catalog.fields.iter()).find_map(|f| match &f.shape {
        Shape::Choice(v) if f.name != "type" && v.len() > 1 => Some((f, v)),
        _ => None,
    }) {
        examples.push(pair(
            &format!("{} in [{}, {}]", var(&f.name), quote(&v[0]), quote(&v[1])),
            "one of two values",
        ));
    }
    examples.push(pair(
        "title.matches(\"(?i)brake\")",
        "the title holds \"brake\" in any case",
    ));
    if let Some(l) = catalog.link_types.first() {
        examples.push(pair(
            &format!("!linked_from({})", quote(l)),
            "nothing links here by this type yet",
        ));
        examples.push(pair(
            &format!("links_to({})", quote(l)),
            "the item writes such a link",
        ));
    }
    if let (Some(Shape::Choice(types)), Some(l)) = (
        catalog.field("type").map(|f| &f.shape),
        catalog.link_types.first(),
    ) && let Some(t) = types.first()
    {
        examples.push(pair(
            &format!(
                "type == {} && (obsolete || !linked_from({}))",
                quote(t),
                quote(l)
            ),
            "a group: and binds tighter than or",
        ));
        examples.push(pair(
            &format!("size(links.filter(l, l.type == {})) > 1", quote(l)),
            "more than one link of this type",
        ));
    }
    if let Some(f) = catalog.fields.iter().find(|f| f.optional) {
        examples.push(pair(
            &format!("!({} in fields)", quote(&f.name)),
            "the field is not set",
        ));
    }
    examples.push(pair("obsolete", "only obsolete items"));
    sections.push(HelpSection {
        title: "Examples",
        lines: examples,
    });
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Catalog {
        let f = |name: &str, shape: Shape, optional: bool| BuilderField {
            optional,
            ..field(name, name, shape, Section::Item)
        };
        catalog(
            Naming(None),
            vec!["sys_req".into(), "sw_req".into()],
            vec![
                f(
                    "asil",
                    Shape::Choice(vec!["QM".into(), "A".into(), "B".into()]),
                    false,
                ),
                f(
                    "status",
                    Shape::Choice(vec!["draft".into(), "approved".into()]),
                    true,
                ),
                f("tags", Shape::Many(vec!["a".into(), "b".into()]), true),
                f("weight", Shape::Number, true),
                f("safety-goal", Shape::Text, true),
                f("key", Shape::Text, false),
            ],
            vec![
                f("owner", Shape::Text, false),
                f("review-board", Shape::Choice(vec!["x".into()]), false),
            ],
            vec!["refines".into(), "verifies".into()],
        )
    }

    /// <tyr-item id="0b5d81e9-5f0f-4b8c-9f71-2a4a0f2d6c11" type="unittest">
    /// Every operator the builder offers for every kind of field writes a query that reads
    /// back as the same conditions, joined by all or any; a query with a condition the
    /// builder does not write so (an unknown function or field, another spelling) is not
    /// read back.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn conditions_round_trip() {
        let cat = sample();
        let value = |f: &BuilderField, op: Op| -> Vec<String> {
            let vs = values_for(&cat, f, op);
            match (op.takes(), op) {
                (Takes::Nothing, _) => Vec::new(),
                (Takes::Several, _) => vs.iter().take(2).cloned().collect(),
                (_, Op::Reaches | Op::ReachedBy | Op::Related) => vec!["SYS-1".into()],
                _ if matches!(f.shape, Shape::Number | Shape::Count) => vec!["3".into()],
                _ => vec![
                    vs.first()
                        .cloned()
                        .unwrap_or_else(|| "a \"b\" c.d (e)".into()),
                ],
            }
        };
        let mut n = 0;
        for f in &cat.fields {
            for op in ops_for(f) {
                let c = Condition {
                    field: f.name.clone(),
                    op,
                    values: value(f, op),
                    link: (f.name == LINK_COUNT).then(|| "verifies".into()),
                };
                for all in [true, false] {
                    let b = Builder::of(
                        all,
                        vec![c.clone(), cond("type", Op::Is, vec!["sw_req".into()])],
                    );
                    let cel = to_cel(&cat, &b);
                    crate::query::Query::compile(&cel).unwrap_or_else(|e| panic!("{cel}: {e}"));
                    assert_eq!(from_cel(&cat, &cel).as_ref(), Some(&b), "{cel}");
                    n += 1;
                }
            }
        }
        assert!(n > 50, "{n}");
        let mut linked = cond("reaches", Op::Reaches, vec!["SYS-1".into()]);
        linked.link = Some("refines".into());
        let b = Builder::of(true, vec![linked]);
        assert_eq!(to_cel(&cat, &b), r#"reaches("SYS-1", "refines")"#);
        assert_eq!(from_cel(&cat, &to_cel(&cat, &b)), Some(b));
        // A field whose name is no CEL name is read from `fields`.
        let odd = Builder::of(true, vec![cond("safety-goal", Op::Is, vec!["x".into()])]);
        assert_eq!(to_cel(&cat, &odd), r#"fields["safety-goal"] == "x""#);
        // Words of a contains are escaped for the regex and the string.
        let c = cond("title", Op::Contains, vec!["a.b \"c\"".into()]);
        assert_eq!(
            condition_cel(&cat, &c).unwrap(),
            r#"title.matches("(?i)a\\.b \"c\"")"#
        );
        // Written by hand: an unknown function or field, a count, a condition written
        // otherwise than the builder writes it.
        for hand in [
            r#"title.endsWith("x")"#,
            r#"weight == "3""#,
            r#"title.matches("x") == true"#,
            r#"type == "a" &&"#,
            r#"(type == "a""#,
            r#"nosuch == "x""#,
            r#"size(title) > 1"#,
            r#"size(links.filter(x, x.type == "a")) > 1"#,
        ] {
            assert_eq!(from_cel(&cat, hand), None, "{hand}");
        }
        // An unfinished condition is left out of the query.
        let half = Builder::of(
            true,
            vec![
                cond("asil", Op::Is, Vec::new()),
                cond("obsolete", Op::IsFalse, Vec::new()),
            ],
        );
        assert_eq!(to_cel(&cat, &half), "!obsolete");
    }

    /// <tyr-item id="5c0a9d3e-21f4-4c09-8e6b-7b0d9b2d4e32" type="unittest">
    /// The catalog lists its fields in four sections (this item: the built-ins, then the
    /// model's fields; counts; its document; links to other items), from the model and
    /// from its JSON alike, a field some item types lack being optional; the help
    /// names the model's fields with their values and gives examples that compile.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn catalog_and_help_come_from_the_model() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
        let model = Model::load(&root.join("tyr-model.yaml")).unwrap();
        let cat = Catalog::from_model(&model, false);
        let names: Vec<&str> = cat.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names[..6], BUILT_IN);
        // In the order of their sections, each with its fields.
        let sections: Vec<Section> = cat.fields.iter().map(|f| f.section).collect();
        assert!(sections.is_sorted(), "{sections:?}");
        for s in Section::ALL {
            assert!(sections.contains(&s), "{s:?}");
        }
        assert!(names.contains(&"doc.owner"), "{names:?}");
        assert_eq!(cat.label("doc.status"), "document's status");
        assert_eq!(cat.label("linked_from"), "has an incoming link of type");
        assert!(names.contains(&"asil"), "{names:?}");
        assert!(cat.link_types.contains(&"satisfies".to_string()));
        let json = model.to_json();
        assert_eq!(Catalog::from_model_json(&json, false), cat);
        let help = help(&cat);
        let vars = &help.iter().find(|s| s.title == "Variables").unwrap().lines;
        assert!(
            vars.iter().any(|(t, m)| t == "asil" && m.contains("QM")),
            "{vars:?}"
        );
        let examples = &help.iter().find(|s| s.title == "Examples").unwrap().lines;
        for (q, _) in examples {
            crate::query::Query::compile(q).unwrap_or_else(|e| panic!("{q}: {e}"));
        }
    }
    /// <tyr-item id="1276b943-04a9-4f55-8813-e464254d0628" type="unittest">
    /// Words typed in the search box start the builder as a group for each word, any of
    /// the title, the key and the text containing it (the key first, for a word shaped like
    /// one), all of them to hold, read back as the same tree; a query does not.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_start_the_builder() {
        let cat = sample();
        let b = from_words("brake  pedal").unwrap();
        assert_eq!(
            to_cel(&cat, &b),
            concat!(
                r#"(title.matches("(?i)brake") || key.matches("(?i)brake") || text.matches("(?i)brake"))"#,
                r#" && (title.matches("(?i)pedal") || key.matches("(?i)pedal") || text.matches("(?i)pedal"))"#
            )
        );
        assert_eq!(from_cel(&cat, &to_cel(&cat, &b)), Some(b.clone()));
        assert_eq!(b.group(&[0]).unwrap().quantifier(), Quantifier::Any);
        assert_eq!(from_words("type == \"sw_req\""), None);
        // One word: its group is the whole query.
        let one = from_words("pedal").unwrap();
        assert_eq!(one.root.quantifier(), Quantifier::Any);
        assert_eq!(from_cel(&cat, &to_cel(&cat, &one)), Some(one));
        // A key among the words: the key first.
        let k = from_words("SW-12 pedal").unwrap();
        assert!(
            to_cel(&cat, &k).starts_with(r#"(key.matches("(?i)SW\\-12") || title"#),
            "{}",
            to_cel(&cat, &k)
        );
        crate::query::Query::compile(&to_cel(&cat, &k)).unwrap();
    }

    /// <tyr-item id="325e58de-a54b-480f-b131-9c37682fc035" type="unittest">
    /// With the model's `display:`, the catalog names fields, built-ins, phrases and fixed
    /// values in plain words (from the model and its JSON alike) and tells a query with
    /// them in lower case, a label as written; the conditions, the CEL they write and the
    /// query read back keep the names and values as written; made as written, the
    /// catalog reads as before.
    /// <tyr-link type="verifies" target="bd6e3b5e-c958-4a3d-9b3d-1e975cca6720"></tyr-link>
    /// </tyr-item>
    #[test]
    fn catalog_in_plain_words() {
        let model = Model::from_str(
            concat!(
                "display: {values: sentence, words: [ASIL]}\n",
                "field_types:\n",
                "  - name: status\n    type: enum\n    values: [draft, in_review, not_set]\n",
                "    labels: {not_set: Not decided}\n",
                "items:\n  - name: sw_req\n    fields:\n",
                "      - {name: status, type: status}\n",
                "      - {name: latencyMs, type: float, label: \"Latency (ms)\"}\n",
                "      - {name: tags, type: string, multiple: true}\n",
                "      - {name: asil_level, type: string}\n",
                "documents:\n  fields:\n",
                "    - {name: status, type: status}\n",
                "    - {name: asil_level, type: string}\n",
                "    - {name: latencyMs, type: float, label: \"Latency (ms)\"}\n",
                "links:\n  - {name: refines, from: sw_req, to: sw_req}\n",
            ),
            std::path::Path::new("/proj"),
            std::path::Path::new("/proj/tyr-model.yaml"),
        )
        .unwrap();
        let cat = Catalog::from_model(&model, true);
        assert_eq!(Catalog::from_model_json(&model.to_json(), true), cat);
        for (name, label) in [
            ("type", "Type"),
            ("obsolete", "Obsolete"),
            ("status", "Status"),
            ("latencyMs", "Latency (ms)"),
            ("asil_level", "ASIL level"),
            ("size(tags)", "Number of values of tags"),
            (LINKS_SIZE, "Number of links"),
            ("doc.status", "Document's status"),
            ("doc.asil_level", "Document's ASIL level"),
            ("doc.latencyMs", "Document's Latency (ms)"),
            ("linked_from", "Has an incoming link of type"),
        ] {
            assert_eq!(cat.label(name), label, "{name}");
        }
        assert_eq!(cat.value_label("status", "in_review"), "In review");
        assert_eq!(cat.value_label("status", "not_set"), "Not decided");
        assert_eq!(cat.value_label("doc.status", "draft"), "Draft");
        assert_eq!(cat.value_label("type", "sw_req"), "sw_req");
        // Conditions keep what is written; the words say it in lower case.
        let b = Builder::of(
            true,
            vec![
                cond(
                    "status",
                    Op::AnyOf,
                    vec!["in_review".into(), "not_set".into()],
                ),
                cond("latencyMs", Op::Greater, vec!["2".into()]),
            ],
        );
        let cel = to_cel(&cat, &b);
        assert_eq!(
            cel,
            r#"status in ["in_review", "not_set"] && latencyMs > 2"#
        );
        assert_eq!(from_cel(&cat, &cel), Some(b.clone()));
        assert_eq!(
            describe(&cat, &b),
            "status is any of in review, Not decided and Latency (ms) is greater than 2"
        );
        crate::query::Query::compile(&cel).unwrap();
        // As written: today's labels, and the query reads the same.
        let plain = Catalog::from_model(&model, false);
        assert_eq!(plain.label("doc.status"), "document's status");
        assert_eq!(plain.label("latencyMs"), "latencyMs");
        assert_eq!(plain.value_label("status", "in_review"), "in_review");
        assert_eq!(to_cel(&plain, &b), cel);
        assert_eq!(
            describe(&plain, &b),
            "status is any of in_review, not_set and latencyMs is greater than 2"
        );
        assert_eq!(Catalog::from_model_json(&model.to_json(), false), plain);
    }

    /// <tyr-item id="d5844fa3-a15e-46be-98b9-836ffd44b212" type="unittest">
    /// Every condition the builder offers on the brake example, counts, the document's
    /// fields and links included, plain and negated, is a query that runs; a count of
    /// links of a type finds what `links_to` finds.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_offered_condition_runs() {
        use crate::api::{Access, Workspace, list};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
        let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
        let cat = Catalog::from_model(&ws.project().model, false);
        let count = |q: &str| -> usize {
            let args = list::ListArgs {
                query: Some(q.into()),
                ..Default::default()
            };
            list::list(&ws, &args)
                .unwrap_or_else(|e| panic!("{q}: {e}"))
                .items
                .len()
        };
        let mut n = 0;
        for f in &cat.fields {
            for op in ops_for(f) {
                let vs = values_for(&cat, f, op);
                let values = match op.takes() {
                    Takes::Nothing => Vec::new(),
                    Takes::Several => vs.iter().take(2).cloned().collect(),
                    Takes::One if matches!(op, Op::Reaches | Op::ReachedBy | Op::Related) => {
                        vec!["SYS-BRK-1".into()]
                    }
                    Takes::One if matches!(f.shape, Shape::Number | Shape::Count) => {
                        vec!["1".into()]
                    }
                    Takes::One => vec![vs.first().cloned().unwrap_or_else(|| "a".into())],
                };
                let c = Condition {
                    field: f.name.clone(),
                    op,
                    values,
                    link: (f.name == LINK_COUNT).then(|| "refines".into()),
                };
                for not in [false, true] {
                    let b = Builder {
                        root: Group {
                            not: false,
                            rows: vec![Row {
                                joiner: Joiner::And,
                                node: Node::Cond {
                                    cond: c.clone(),
                                    not,
                                },
                            }],
                        },
                    };
                    let cel = to_cel(&cat, &b);
                    assert!(!cel.is_empty(), "{c:?}");
                    count(&cel);
                    // Read back as the same query (`!` before "is set" is "is not set").
                    let back = from_cel(&cat, &cel).unwrap_or_else(|| panic!("{cel}"));
                    assert_eq!(to_cel(&cat, &back), cel);
                    n += 1;
                }
            }
        }
        assert!(n > 60, "{n}");
        let by_type = r#"size(links.filter(l, l.type == "refines")) > 0"#;
        assert!(count(by_type) > 0);
        assert_eq!(count(by_type), count(r#"links_to("refines")"#));
        assert!(from_cel(&cat, by_type).is_some());
        assert!(count(r#"size(links) > 1"#) > 0);
    }

    fn row(joiner: Joiner, node: Node) -> Row {
        Row { joiner, node }
    }

    fn c(field: &str, op: Op, v: &str) -> Node {
        Node::cond(cond(field, op, vec![v.into()]))
    }

    /// `type is sys_req and (status is draft or not: has a link of type verifies)`.
    fn grouped() -> Builder {
        Builder {
            root: Group {
                not: false,
                rows: vec![
                    row(Joiner::And, c("type", Op::Is, "sys_req")),
                    row(
                        Joiner::And,
                        Node::Group(Group {
                            not: false,
                            rows: vec![
                                row(Joiner::Or, c("status", Op::Is, "draft")),
                                row(
                                    Joiner::Or,
                                    Node::Cond {
                                        cond: cond(
                                            "links_to",
                                            Op::LinksTo,
                                            vec!["verifies".into()],
                                        ),
                                        not: true,
                                    },
                                ),
                            ],
                        }),
                    ),
                ],
            },
        }
    }

    /// <tyr-item id="6fd950c8-afb1-4e33-8d3b-e81a5023a558" type="unittest">
    /// Groups, and or or per row, a negated row and a negated group are written as CEL and
    /// read back as the same tree; a query typed by hand made of the builder's conditions
    /// is read by CEL's precedence (`A && B || C` is `A and B`, then `or C`) and its
    /// rewrite is told; anything else is not read; the plain words show the parentheses.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn groups_round_trip() {
        let cat = sample();
        let b = grouped();
        let cel = to_cel(&cat, &b);
        assert_eq!(
            cel,
            r#"type == "sys_req" && (status == "draft" || !(links_to("verifies")))"#
        );
        crate::query::Query::compile(&cel).unwrap();
        assert_eq!(from_cel(&cat, &cel), Some(b.clone()));
        assert!(!rewrites(&cat, &b, &cel));
        assert_eq!(
            describe(&cat, &b),
            "type is sys_req and (status is draft or not (has a link of type verifies))"
        );
        assert_eq!(b.group(&[1]).unwrap().quantifier(), Quantifier::Any);
        // Every quantifier of the inner group, and of the root, round trips.
        for q in Quantifier::OFFERED {
            for root in Quantifier::OFFERED {
                let mut x = grouped();
                x.group_mut(&[1]).unwrap().set_quantifier(q);
                x.root.set_quantifier(root);
                let cel = to_cel(&cat, &x);
                crate::query::Query::compile(&cel).unwrap_or_else(|e| panic!("{cel}: {e}"));
                assert_eq!(from_cel(&cat, &cel).as_ref(), Some(&x), "{cel}");
                assert_eq!(x.group(&[1]).unwrap().quantifier(), q);
            }
        }
        let mut none = grouped();
        none.group_mut(&[1])
            .unwrap()
            .set_quantifier(Quantifier::NoneOf);
        assert_eq!(
            to_cel(&cat, &none),
            r#"type == "sys_req" && !(status == "draft" || !(links_to("verifies")))"#
        );
        assert_eq!(
            describe(&cat, &none),
            "type is sys_req and not (status is draft or not (has a link of type verifies))"
        );
        // An incomplete row is left out of its own run: the and/or of the others stays.
        let row = |j, v: &str| Row {
            joiner: j,
            node: Node::cond(cond(
                "status",
                Op::Is,
                (!v.is_empty()).then(|| v.to_string()).into_iter().collect(),
            )),
        };
        let gap = Builder {
            root: Group {
                not: false,
                rows: vec![
                    row(Joiner::Or, "draft"),
                    row(Joiner::Or, ""),
                    row(Joiner::And, "ok"),
                ],
            },
        };
        assert_eq!(to_cel(&cat, &gap), r#"status == "draft" || status == "ok""#);
        // Parentheses around the whole query, however many, read as the root; a deep
        // nesting of size( is refused, not followed.
        let twice = from_cel(&cat, r#"((status == "draft" || status == "ok"))"#).unwrap();
        assert_eq!(from_cel(&cat, &to_cel(&cat, &twice)), Some(twice));
        let deep = format!("{}links{} > 1", "size(".repeat(20000), ")".repeat(20000));
        assert_eq!(from_cel(&cat, &deep), None);
        // Precedence: and binds tighter, in one group that mixes the two.
        let typed = r#"type == "sys_req" && asil == "A" || obsolete"#;
        let mixed = from_cel(&cat, typed).unwrap();
        assert_eq!(mixed.root.quantifier(), Quantifier::Match);
        assert_eq!(mixed.root.runs(), vec![0..2, 2..3]);
        assert_eq!(to_cel(&cat, &mixed), typed);
        assert_eq!(
            describe(&cat, &mixed),
            "(type is sys_req and asil is A) or obsolete is true"
        );
        // `!` before a condition of its own (`!obsolete`, a field not set) stays that
        // condition; before parentheses it negates them.
        let neg = from_cel(
            &cat,
            r#"!obsolete && !("status" in fields) && !(asil == "A")"#,
        )
        .unwrap();
        let ops: Vec<(Op, bool)> = (neg.root.rows.iter())
            .map(|r| match &r.node {
                Node::Cond { cond, not } => (cond.op, *not),
                Node::Group(_) => panic!("{neg:?}"),
            })
            .collect();
        assert_eq!(
            ops,
            [(Op::IsFalse, false), (Op::NotSet, false), (Op::Is, true)]
        );
        // Typed by hand: read, and applying writes it otherwise.
        for (hand, canonical) in [
            (r#"(type == "a")"#, r#"type == "a""#),
            (
                r#"((asil == "A" || asil == "B")) && obsolete"#,
                r#"((asil == "A" || asil == "B")) && obsolete"#,
            ),
            (
                r#"(asil == "A" || asil == "B") && (obsolete)"#,
                r#"(asil == "A" || asil == "B") && (obsolete)"#,
            ),
            (
                r#"!(asil == "A" || obsolete)"#,
                r#"!(asil == "A" || obsolete)"#,
            ),
            (
                r#"title.matches("(?i)x")  &&key=="K""#,
                r#"title.matches("(?i)x") && key == "K""#,
            ),
        ] {
            let b = from_cel(&cat, hand).unwrap_or_else(|| panic!("{hand}"));
            assert_eq!(to_cel(&cat, &b), canonical, "{hand}");
            let squeeze = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(
                rewrites(&cat, &b, hand),
                squeeze(hand) != squeeze(canonical),
                "{hand}"
            );
        }
        // Refused: a comparison of two fields, an unknown function, an unclosed group.
        for hand in [
            r#"asil == status"#,
            r#"type == "a" && nosuch("x")"#,
            r#"(type == "a" || obsolete"#,
            r#"type == "a")"#,
            r#"!!obsolete"#,
        ] {
            assert_eq!(from_cel(&cat, hand), None, "{hand}");
        }
        // Counts and links read as sentences.
        let n = from_cel(
            &cat,
            r#"size(links.filter(l, l.type == "refines")) > 1 && reaches("S-1", "refines")"#,
        )
        .unwrap();
        assert_eq!(
            describe(&cat, &n),
            "number of links of type refines is greater than 1 and reaches item S-1 along refines"
        );
        // Deep nesting reads; past the reader's limit it is refused, not overflowed.
        let deep = format!("{}obsolete{}", "(".repeat(10), ")".repeat(10));
        assert!(from_cel(&cat, &deep).is_some());
        let too = format!("{}obsolete{}", "(".repeat(200), ")".repeat(200));
        assert_eq!(from_cel(&cat, &too), None);
    }

    /// <tyr-item id="9b4912ea-e131-4b3d-875b-50aeeeca7cf5" type="unittest">
    /// Rows move up and down within their group, into the group beside them and out of
    /// it, are wrapped in a new group and removed; a group never goes into itself nor
    /// deeper than four levels, and a group of one joiner keeps it as its rows move.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_move_between_groups() {
        let cat = sample();
        let mut b = grouped();
        // Down into the group below, as its first row; back out, after it.
        assert!(b.group_beside(&[0], false));
        let p = b.move_into(&[0], false).unwrap();
        assert_eq!(p, [0, 0]);
        assert_eq!(
            to_cel(&cat, &b),
            r#"(type == "sys_req" || status == "draft" || !(links_to("verifies")))"#
        );
        let p = b.move_out(&p).unwrap();
        assert_eq!(p, [1]);
        assert_eq!(
            to_cel(&cat, &b),
            r#"(status == "draft" || !(links_to("verifies"))) && type == "sys_req""#
        );
        // Up within the root, then into the group above, as its last row.
        let p = b.shift(&p, -1).unwrap();
        assert_eq!(p, [0]);
        assert_eq!(b.shift(&p, -1), None);
        let mut b2 = b.clone();
        let p2 = b2.shift(&[0], 1).unwrap();
        let p2 = b2.move_into(&p2, true).unwrap();
        assert_eq!(p2, [0, 2]);
        assert_eq!(
            to_cel(&cat, &b2),
            r#"(status == "draft" || !(links_to("verifies")) || type == "sys_req")"#
        );
        // Shifting rows of one joiner keeps it.
        let g = b2.group_mut(&[0]).unwrap();
        assert_eq!(g.quantifier(), Quantifier::Any);
        let p = b2.shift(&[0, 2], -1).unwrap();
        b2.shift(&p, -1).unwrap();
        assert_eq!(b2.group(&[0]).unwrap().quantifier(), Quantifier::Any);
        // Wrapped in a group of its own: the same query, one more pair of parentheses.
        let mut w = grouped();
        let p = w.wrap(&[0]).unwrap();
        assert_eq!(p, [0, 0]);
        assert_eq!(
            to_cel(&cat, &w),
            r#"(type == "sys_req") && (status == "draft" || !(links_to("verifies")))"#
        );
        // Not into itself; not past four levels.
        assert_eq!(w.move_to(&[1], &[1], 0), None);
        let mut deep = grouped();
        let p = deep.wrap(&[1, 0]).unwrap();
        assert_eq!(p, [1, 0, 0]);
        let p = deep.wrap(&p).unwrap();
        assert_eq!(p, [1, 0, 0, 0]);
        assert_eq!(deep.wrap(&p), None, "a fifth level");
        assert!(!deep.fits(&[1], &[0, 0]) || deep.group(&[0, 0]).is_none());
        assert_eq!(deep.move_to(&[1], &[1, 0, 0], 0), None);
        // Removed; the paths of every row in reading order.
        let mut r = grouped();
        assert_eq!(r.paths(), vec![vec![0], vec![1], vec![1, 0], vec![1, 1]]);
        r.remove(&[1, 0]).unwrap();
        assert_eq!(
            to_cel(&cat, &r),
            r#"type == "sys_req" && (!(links_to("verifies")))"#
        );
        assert_eq!(r.group(&[1]).unwrap().quantifier(), Quantifier::Any);
        // Moved within its group to a later place, by a drop.
        let mut d = Builder::of(
            true,
            vec![
                cond("asil", Op::Is, vec!["A".into()]),
                cond("asil", Op::Is, vec!["B".into()]),
                cond("obsolete", Op::IsTrue, vec![]),
            ],
        );
        let p = d.move_to(&[0], &[], 3).unwrap();
        assert_eq!(p, [2]);
        assert_eq!(
            to_cel(&cat, &d),
            r#"asil == "B" && obsolete && asil == "A""#
        );
        // Within its own group, a drag moves a row as J and K do, joiner and all.
        let row = |j, v: &str| Row {
            joiner: j,
            node: Node::cond(cond("status", Op::Is, vec![v.to_string()])),
        };
        let mixed = Builder {
            root: Group {
                not: false,
                rows: vec![
                    row(Joiner::And, "a"),
                    row(Joiner::And, "b"),
                    row(Joiner::Or, "c"),
                ],
            },
        };
        let (mut dragged, mut keyed) = (mixed.clone(), mixed);
        assert_eq!(dragged.move_to(&[1], &[], 3), Some(vec![2]));
        assert_eq!(keyed.shift(&[1], 1), Some(vec![2]));
        assert_eq!(to_cel(&cat, &dragged), to_cel(&cat, &keyed));
    }
}
