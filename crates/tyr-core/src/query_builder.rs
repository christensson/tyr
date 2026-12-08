//! The query builder of the search views: conditions on fields and links chosen from
//! lists, written as a CEL query ([`to_cel`]) and read back from one ([`from_cel`], only
//! what [`to_cel`] writes). Both UIs build from a [`Catalog`] of what the model offers,
//! made from the model ([`Catalog::from_model`]) or from the JSON `tyr model` gives
//! ([`Catalog::from_model_json`]), and show the same help ([`help`]).

use serde_json::Value;

use crate::model::{FieldKind, Model};

/// What a field holds, which decides the comparisons offered.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// One of a list of values (an enum field, the item type).
    Choice(Vec<String>),
    /// Text (string, pattern and url fields, title, key, text, file).
    Text,
    /// A number (int and float fields).
    Number,
    /// True or false (bool fields, `obsolete`).
    Bool,
    /// Several values (a multiple field), of these when the field is an enum.
    Many(Vec<String>),
    /// The item's links: the conditions on links.
    Links,
}

/// A field (or a built-in property) conditions can be put on.
#[derive(Debug, Clone, PartialEq)]
pub struct BuilderField {
    pub name: String,
    pub shape: Shape,
    /// A field some items lack: `is set` and `is not set` are offered.
    pub optional: bool,
}

/// What the builder offers: the fields, in order (built-ins first), and the link types.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub fields: Vec<BuilderField>,
    pub link_types: Vec<String>,
}

/// The name under which conditions on links are listed among the fields.
pub const LINKS: &str = "links";

/// Built-in properties first, then the model's fields (a name both have is the built-in).
fn catalog(
    types: Vec<String>,
    model_fields: impl IntoIterator<Item = BuilderField>,
    link_types: Vec<String>,
) -> Catalog {
    let mut fields = vec![
        BuilderField {
            name: "type".into(),
            shape: Shape::Choice(types),
            optional: false,
        },
        text("key"),
        text("title"),
        text("text"),
        text("file"),
        BuilderField {
            name: "obsolete".into(),
            shape: Shape::Bool,
            optional: false,
        },
        BuilderField {
            name: LINKS.into(),
            shape: Shape::Links,
            optional: false,
        },
    ];
    for f in model_fields {
        if !fields.iter().any(|have| have.name == f.name) {
            fields.push(f);
        }
    }
    let mut link_types = link_types;
    link_types.dedup();
    Catalog { fields, link_types }
}

fn text(name: &str) -> BuilderField {
    BuilderField {
        name: name.into(),
        shape: Shape::Text,
        optional: false,
    }
}

fn shape_of(kind: &str, values: Vec<String>, multiple: bool) -> Shape {
    let one = match kind {
        "enum" => Shape::Choice(values),
        "int" | "float" => Shape::Number,
        "bool" => Shape::Bool,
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

impl Catalog {
    pub fn from_model(model: &Model) -> Catalog {
        let mut fields = Vec::new();
        let types = model.items.len();
        for t in &model.items {
            for f in &t.fields {
                let (kind, values) = match &f.kind {
                    FieldKind::Enum(v) => ("enum", v.clone()),
                    FieldKind::Int { .. } => ("int", Vec::new()),
                    FieldKind::Float { .. } => ("float", Vec::new()),
                    FieldKind::Bool => ("bool", Vec::new()),
                    _ => ("string", Vec::new()),
                };
                let in_all = model
                    .items
                    .iter()
                    .filter(|o| o.fields.iter().any(|g| g.name == f.name && g.required))
                    .count()
                    == types;
                merge(
                    &mut fields,
                    BuilderField {
                        name: f.name.clone(),
                        shape: shape_of(kind, values, f.multiple),
                        optional: !in_all,
                    },
                );
            }
        }
        catalog(
            model.items.iter().map(|t| t.name.clone()).collect(),
            fields,
            model.links.iter().map(|l| l.name.clone()).collect(),
        )
    }

    /// From the JSON `tyr model` gives (`items[].fields[]`, `links[]`), as a browser has it.
    pub fn from_model_json(model: &Value) -> Catalog {
        let items = model["items"].as_array().cloned().unwrap_or_default();
        let strs = |v: &Value| -> Vec<String> {
            (v.as_array().into_iter().flatten())
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        };
        let mut fields = Vec::new();
        for t in &items {
            for f in t["fields"].as_array().into_iter().flatten() {
                let Some(name) = f["name"].as_str() else {
                    continue;
                };
                let in_all = items.iter().all(|o| {
                    (o["fields"].as_array().into_iter().flatten())
                        .any(|g| g["name"] == name && g["required"] == true)
                });
                merge(
                    &mut fields,
                    BuilderField {
                        name: name.into(),
                        shape: shape_of(
                            f["type"].as_str().unwrap_or("string"),
                            strs(&f["values"]),
                            f["multiple"] == true,
                        ),
                        optional: !in_all,
                    },
                );
            }
        }
        catalog(
            items
                .iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect(),
            fields,
            (model["links"].as_array().into_iter().flatten())
                .filter_map(|l| l["name"].as_str().map(str::to_string))
                .collect(),
        )
    }

    pub fn field(&self, name: &str) -> Option<&BuilderField> {
        self.fields.iter().find(|f| f.name == name)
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
            Op::LinkedFrom => "is linked from by type",
            Op::Reaches => "reaches item",
            Op::ReachedBy => "is reached by item",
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
        Shape::Bool => vec![Op::IsTrue, Op::IsFalse],
        Shape::Many(_) => vec![Op::Includes, Op::IsEmpty],
        Shape::Links => vec![Op::LinksTo, Op::LinkedFrom, Op::Reaches, Op::ReachedBy],
    };
    if field.optional && !matches!(field.shape, Shape::Many(_) | Shape::Links) {
        ops.extend([Op::IsSet, Op::NotSet]);
    }
    ops
}

/// The values a condition on the field may choose from (empty: typed freely). For links,
/// `LinksTo` and `LinkedFrom` choose a link type; `Reaches` and `ReachedBy` name an item.
pub fn values_for<'a>(catalog: &'a Catalog, field: &'a BuilderField, op: Op) -> &'a [String] {
    match (&field.shape, op) {
        (Shape::Choice(v) | Shape::Many(v), _) => v,
        (Shape::Links, Op::LinksTo | Op::LinkedFrom) => &catalog.link_types,
        _ => &[],
    }
}

/// One condition: `field op values`; `link` narrows `Reaches` and `ReachedBy` to a link
/// type.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub field: String,
    pub op: Op,
    pub values: Vec<String>,
    pub link: Option<String>,
}

/// Conditions that must all hold (`all`) or any one.
#[derive(Debug, Clone, PartialEq)]
pub struct Builder {
    pub all: bool,
    pub conditions: Vec<Condition>,
}

impl Default for Builder {
    fn default() -> Self {
        Builder {
            all: true,
            conditions: Vec::new(),
        }
    }
}

/// Whether a condition is whole: it names a value where its operator takes one.
pub fn complete(c: &Condition) -> bool {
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

/// A value as CEL: a number for a number field, else a string.
fn literal(shape: &Shape, v: &str) -> String {
    match shape {
        Shape::Number if v.trim().parse::<f64>().is_ok() => v.trim().to_string(),
        _ => quote(v),
    }
}

/// One condition as CEL; `None` when it is not whole or its field is unknown.
pub fn condition_cel(catalog: &Catalog, c: &Condition) -> Option<String> {
    if !complete(c) {
        return None;
    }
    let shape = &catalog.field(&c.field)?.shape;
    let f = var(&c.field);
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
    })
}

/// The builder's query: its whole conditions joined by `&&` (all) or `||` (any); empty
/// without any.
pub fn to_cel(catalog: &Catalog, b: &Builder) -> String {
    let join = if b.all { " && " } else { " || " };
    (b.conditions.iter())
        .filter_map(|c| condition_cel(catalog, c))
        .collect::<Vec<_>>()
        .join(join)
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

/// The field a condition starts with: `name` or `fields["name"]`, and the tokens after.
fn field_at(t: &[Tok]) -> Option<(String, &[Tok])> {
    match t {
        [
            Tok::Name(f),
            Tok::P("["),
            Tok::Str(n),
            Tok::P("]"),
            rest @ ..,
        ] if f == "fields" => Some((n.clone(), rest)),
        [Tok::Name(n), rest @ ..] => Some((n.clone(), rest)),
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
            let op = match f.as_str() {
                "links_to" => Op::LinksTo,
                "linked_from" => Op::LinkedFrom,
                "reaches" => Op::Reaches,
                "reached_by" => Op::ReachedBy,
                _ => return None,
            };
            return Some(cond(LINKS, op, vec![v.clone()]));
        }
        [Name(f), P("("), Str(v), P(","), Str(l), P(")")] => {
            let op = match f.as_str() {
                "reaches" => Op::Reaches,
                "reached_by" => Op::ReachedBy,
                _ => return None,
            };
            let mut c = cond(LINKS, op, vec![v.clone()]);
            c.link = Some(l.clone());
            return Some(c);
        }
        [Name(s), P("("), inner @ .., P(")"), P("=="), Tok::Num(z)] if s == "size" && z == "0" => {
            let (f, rest) = field_at(inner)?;
            return rest.is_empty().then(|| cond(&f, Op::IsEmpty, Vec::new()));
        }
        [Str(f), Name(i), Name(fs)] if i == "in" && fs == "fields" => {
            return Some(cond(f, Op::IsSet, Vec::new()));
        }
        [P("!"), P("("), Str(f), Name(i), Name(fs), P(")")] if i == "in" && fs == "fields" => {
            return Some(cond(f, Op::NotSet, Vec::new()));
        }
        [Str(v), Name(i), rest @ ..] if i == "in" => {
            let (f, rest) = field_at(rest)?;
            return rest
                .is_empty()
                .then(|| cond(&f, Op::Includes, vec![v.clone()]));
        }
        [P("!"), rest @ ..] => {
            let (f, rest) = field_at(rest)?;
            return rest.is_empty().then(|| cond(&f, Op::IsFalse, Vec::new()));
        }
        _ => {}
    }
    let (f, rest) = field_at(t)?;
    let one = |op: Op, v: &Tok| Some(cond(&f, op, vec![value_of(v)?]));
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

/// The builder for words typed in the search box (not a query): each word a condition
/// that the title contains it, or for a word shaped like a key (letters, a dash, a digit:
/// `SW-12`) that the key does, all of them to hold, as the words find them. `None` for
/// a query.
pub fn from_words(text: &str) -> Option<Builder> {
    if crate::query::classify(text) == crate::query::QueryMode::Cel {
        return None;
    }
    Some(Builder {
        all: true,
        conditions: text
            .split_whitespace()
            .map(|w| {
                let keyish = w.contains('-')
                    && w.chars().any(|c| c.is_ascii_alphabetic())
                    && w.chars().any(|c| c.is_ascii_digit());
                let field = if keyish { "key" } else { "title" };
                cond(field, Op::Contains, vec![w.to_string()])
            })
            .collect(),
    })
}

/// The builder that writes `text`, when it is a query the builder writes (exactly, spaces
/// aside); `None` for any other query, which the builder then does not show.
pub fn from_cel(catalog: &Catalog, text: &str) -> Option<Builder> {
    let t = text.trim();
    if t.is_empty() {
        return Some(Builder::default());
    }
    let toks = lex(t)?;
    let ands = toks.contains(&Tok::P("&&"));
    let ors = toks.contains(&Tok::P("||"));
    if ands && ors {
        return None;
    }
    let sep = Tok::P(if ors { "||" } else { "&&" });
    let conditions = toks
        .split(|x| *x == sep)
        .map(parse_condition)
        .collect::<Option<Vec<_>>>()?;
    for c in &conditions {
        let field = catalog.field(&c.field)?;
        if !ops_for(field).contains(&c.op) {
            return None;
        }
    }
    let b = Builder {
        all: !ors,
        conditions,
    };
    // Only what the builder writes itself: spaces may differ, nothing else.
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    (squeeze(&to_cel(catalog, &b)) == squeeze(t)).then_some(b)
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
                "words: items whose title or key holds every word, in any case",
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
        if ["type", "key", "title", "text", "file", "obsolete", LINKS].contains(&f.name.as_str()) {
            continue;
        }
        let what = match &f.shape {
            Shape::Choice(v) => format!("one of {}", v.join(", ")),
            Shape::Many(v) if v.is_empty() => "a list of values".to_string(),
            Shape::Many(v) => format!("a list of {}", v.join(", ")),
            Shape::Number => "a number".to_string(),
            Shape::Bool => "true or false".to_string(),
            Shape::Text | Shape::Links => "text".to_string(),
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
            pair("links_to(\"T\")", "has an outgoing link of type T"),
            pair("linked_from(\"T\")", "has an incoming link of type T"),
            pair(
                "reaches(\"KEY\"[, \"T\"])",
                "leads to KEY along outgoing links (of type T)",
            ),
            pair("reached_by(\"KEY\"[, \"T\"])", "KEY leads to it"),
            pair(
                "related(\"KEY\")",
                "linked to KEY in either direction, at any depth",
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
        catalog(
            vec!["sys_req".into(), "sw_req".into()],
            vec![
                BuilderField {
                    name: "asil".into(),
                    shape: Shape::Choice(vec!["QM".into(), "A".into(), "B".into()]),
                    optional: false,
                },
                BuilderField {
                    name: "status".into(),
                    shape: Shape::Choice(vec!["draft".into(), "approved".into()]),
                    optional: true,
                },
                BuilderField {
                    name: "tags".into(),
                    shape: Shape::Many(vec!["a".into(), "b".into()]),
                    optional: true,
                },
                BuilderField {
                    name: "weight".into(),
                    shape: Shape::Number,
                    optional: true,
                },
                BuilderField {
                    name: "safety-goal".into(),
                    shape: Shape::Text,
                    optional: true,
                },
                BuilderField {
                    name: "key".into(),
                    shape: Shape::Text,
                    optional: false,
                },
            ],
            vec!["refines".into(), "verifies".into()],
        )
    }

    /// <tyr-item id="0b5d81e9-5f0f-4b8c-9f71-2a4a0f2d6c11" type="unittest">
    /// Every operator the builder offers for every kind of field writes a query that reads
    /// back as the same conditions, joined by all or any; a query written by hand is not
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
                (_, Op::Reaches | Op::ReachedBy) => vec!["SYS-1".into()],
                _ if f.shape == Shape::Number => vec!["3".into()],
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
                    link: None,
                };
                for all in [true, false] {
                    let b = Builder {
                        all,
                        conditions: vec![c.clone(), cond("type", Op::Is, vec!["sw_req".into()])],
                    };
                    let cel = to_cel(&cat, &b);
                    crate::query::Query::compile(&cel).unwrap_or_else(|e| panic!("{cel}: {e}"));
                    assert_eq!(from_cel(&cat, &cel).as_ref(), Some(&b), "{cel}");
                    n += 1;
                }
            }
        }
        assert!(n > 50, "{n}");
        let mut linked = cond(LINKS, Op::Reaches, vec!["SYS-1".into()]);
        linked.link = Some("refines".into());
        let b = Builder {
            all: true,
            conditions: vec![linked],
        };
        assert_eq!(to_cel(&cat, &b), r#"reaches("SYS-1", "refines")"#);
        assert_eq!(from_cel(&cat, &to_cel(&cat, &b)), Some(b));
        // A field whose name is no CEL name is read from `fields`.
        let odd = Builder {
            all: true,
            conditions: vec![cond("safety-goal", Op::Is, vec!["x".into()])],
        };
        assert_eq!(to_cel(&cat, &odd), r#"fields["safety-goal"] == "x""#);
        // Words of a contains are escaped for the regex and the string.
        let c = cond("title", Op::Contains, vec!["a.b \"c\"".into()]);
        assert_eq!(
            condition_cel(&cat, &c).unwrap(),
            r#"title.matches("(?i)a\\.b \"c\"")"#
        );
        // Written by hand: mixed && and ||, a group, an unknown function or field.
        for hand in [
            r#"type == "a" && asil == "B" || obsolete"#,
            r#"(type == "a")"#,
            r#"title.endsWith("x")"#,
            r#"nosuch == "x""#,
            r#"size(tags) > 1"#,
        ] {
            assert_eq!(from_cel(&cat, hand), None, "{hand}");
        }
        // An unfinished condition is left out of the query.
        let half = Builder {
            all: true,
            conditions: vec![
                cond("asil", Op::Is, Vec::new()),
                cond("obsolete", Op::IsFalse, Vec::new()),
            ],
        };
        assert_eq!(to_cel(&cat, &half), "!obsolete");
    }

    /// <tyr-item id="5c0a9d3e-21f4-4c09-8e6b-7b0d9b2d4e32" type="unittest">
    /// The catalog lists the built-ins first and the model's fields after, from the model
    /// and from its JSON alike, a field some item types lack being optional; the help
    /// names the model's fields with their values and gives examples that compile.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn catalog_and_help_come_from_the_model() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
        let model = Model::load(&root.join("tyr-model.yaml")).unwrap();
        let cat = Catalog::from_model(&model);
        let names: Vec<&str> = cat.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names[..7],
            ["type", "key", "title", "text", "file", "obsolete", LINKS]
        );
        assert!(names.contains(&"asil"), "{names:?}");
        assert!(cat.link_types.contains(&"satisfies".to_string()));
        let json = model.to_json();
        assert_eq!(Catalog::from_model_json(&json), cat);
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
    /// Words typed in the search box start the builder as conditions that the title
    /// contains each word (the key, for a word shaped like one), all to hold; a query does
    /// not.
    /// <tyr-link type="verifies" target="9c6847fd-eab3-46a5-8cc2-8808bc15e84c"></tyr-link>
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_start_the_builder() {
        let cat = sample();
        let b = from_words("brake  pedal").unwrap();
        assert_eq!(
            to_cel(&cat, &b),
            r#"title.matches("(?i)brake") && title.matches("(?i)pedal")"#
        );
        assert_eq!(from_cel(&cat, &to_cel(&cat, &b)), Some(b));
        assert_eq!(from_words("type == \"sw_req\""), None);
        // A key among the words: found by the key, as the words find it.
        let k = from_words("SW-12 pedal").unwrap();
        assert_eq!(
            to_cel(&cat, &k),
            r#"key.matches("(?i)SW\\-12") && title.matches("(?i)pedal")"#
        );
    }
}
