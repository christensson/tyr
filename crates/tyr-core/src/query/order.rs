//! `<`, `<=`, `>` and `>=` of an enum field: by the places of the values in the model's list,
//! as `--sort` orders them, never by their letters (SW-LIST-20). CEL knows texts only, so a
//! query is rewritten before it runs over items of a type: both sides of such a comparison
//! become the places of what they are. A value the list lacks has no place: the comparison
//! then fails, as one of a missing value does, and neither it nor its negation matches.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use cel::common::ast::{CallExpr, EntryExpr, Expr, LiteralValue, operators};
use cel::objects::{Key, Map};
use cel::{Context, IdedExpr, Value};

use super::names::{Bound, Place, Written, is_never, place, text, written, wrong_value};
use super::{DOC_KEYS, Query, VARIABLES};
use crate::model::{FieldDef, FieldKind, Model};

/// The fields that an item, a document or a source of one type has, and its document's.
#[derive(Clone, Copy, Default)]
pub(crate) struct Fields<'a> {
    pub own: &'a [FieldDef],
    pub doc: &'a [FieldDef],
}

impl<'a> Fields<'a> {
    fn of(&self, p: &Place) -> Option<&'a FieldDef> {
        let (fields, name) = match p {
            Place::Item(n) => (self.own, n),
            Place::Doc(n) => (self.doc, n),
        };
        fields.iter().find(|f| f.name == *name)
    }
}

/// An expression as it runs over one type, with the lists its comparisons ask.
pub(super) struct Ordered {
    pub(super) program: IdedExpr,
    /// By the name the program reads each under, which no query can write.
    lists: Vec<(String, Value)>,
}

impl Ordered {
    /// `e` for what has `fields`; `None` where it compares no enum field so. `others`: the
    /// fields of the other types, for a field that its own type does not define.
    pub(super) fn of(e: &IdedExpr, fields: Fields, others: &[Fields]) -> Option<Ordered> {
        #[cfg(test)]
        crate::growth::step();
        let mut out = Ordered {
            program: e.clone(),
            lists: Vec::new(),
        };
        let mut program = std::mem::take(&mut out.program);
        out.rewrite(&mut program, &mut Vec::new(), fields, others);
        out.program = program;
        (!out.lists.is_empty()).then_some(out)
    }

    pub(super) fn add(&self, ctx: &mut Context) {
        for (name, places) in &self.lists {
            ctx.add_variable_from_value(name.clone(), places.clone());
        }
    }

    fn rewrite(&mut self, e: &mut IdedExpr, bound: &mut Bound, fields: Fields, others: &[Fields]) {
        let list: Option<Vec<String>> = compared(e, bound).and_then(|sides| {
            let places = || sides.iter().flat_map(|s| &s.places);
            if hidden(&sides, fields).is_some() {
                return Some(Vec::new());
            }
            let lists = lists(places().filter_map(|p| fields.of(p)));
            match lists.as_slice() {
                [one] => Some(one.to_vec()),
                // A value its own type does not define is in no list, nor is one in two.
                [] => (places().all(|p| fields.of(p).is_none())
                    && places().any(|p| others.iter().any(|o| is_enum(o.of(p)))))
                .then(Vec::new),
                _ => Some(Vec::new()),
            }
        });
        each_part(e, bound, &mut |x, bound| {
            self.rewrite(x, bound, fields, others);
        });
        if let (Some(list), Expr::Call(c)) = (list, &mut e.expr) {
            let name = format!("places {}", self.lists.len());
            for side in &mut c.args {
                let at = text(side).and_then(|t| list.iter().position(|v| v == t));
                let side_id = side.id;
                let of = std::mem::take(side);
                side.id = side_id;
                side.expr = match at {
                    Some(n) => Expr::Literal(LiteralValue::Int((n as i64).into())),
                    None => Expr::Call(CallExpr {
                        func_name: operators::INDEX.into(),
                        target: None,
                        args: vec![
                            IdedExpr {
                                id: side_id,
                                expr: Expr::Ident(name.clone()),
                            },
                            of,
                        ],
                    }),
                };
            }
            let places: HashMap<Key, Value> = (list.iter().enumerate())
                .map(|(n, v)| (Key::String(Arc::new(v.clone())), Value::Int(n as i64)))
                .collect();
            self.lists.push((name, Value::Map(Map::from(places))));
        }
    }
}

fn is_enum(f: Option<&FieldDef>) -> bool {
    f.is_some_and(|f| matches!(f.kind, FieldKind::Enum(_)))
}

/// The different lists of values of those of `defs` that are enums.
fn lists<'a>(defs: impl Iterator<Item = &'a FieldDef>) -> Vec<&'a [String]> {
    let mut out: Vec<&[String]> = Vec::new();
    for f in defs {
        if let FieldKind::Enum(all) = &f.kind
            && !out.contains(&all.as_slice())
        {
            out.push(all);
        }
    }
    out
}

/// What one side of a comparison may be: the values of fields, and those written in the query.
#[derive(Default)]
struct Side {
    places: Vec<Place>,
    written: Vec<Written>,
    /// Something else too, such as a text made of a field.
    more: bool,
    /// It is `null`, which has no place.
    null: bool,
    /// One of them, by a condition (`? :`).
    chosen: bool,
    /// Fields read in a way that is not followed (`{"a": asil}.a`).
    hidden: Vec<Place>,
    /// It reads a field whose name is computed (`fields[x]`).
    unnamed: bool,
}

/// The sides of `e`, if it compares by order.
fn compared(e: &IdedExpr, bound: &Bound) -> Option<[Side; 2]> {
    let Expr::Call(c) = &e.expr else { return None };
    let by_order = [
        operators::LESS,
        operators::LESS_EQUALS,
        operators::GREATER,
        operators::GREATER_EQUALS,
    ];
    let [a, b] = c.args.as_slice() else {
        return None;
    };
    if c.target.is_some() || !by_order.contains(&c.func_name.as_str()) {
        return None;
    }
    Some([a, b].map(|x| {
        let mut side = Side {
            null: matches!(&x.expr, Expr::Literal(LiteralValue::Null)),
            ..Side::default()
        };
        read(x, bound, false, &mut side);
        side
    }))
}

/// Add to `out` what `e` may be, or with `elements` what the list it is holds: a field also
/// through a macro's variable, `filter`, `[0]`, `? :` and `orValue`.
fn read(e: &IdedExpr, bound: &Bound, elements: bool, out: &mut Side) {
    if let Expr::Ident(n) = &e.expr {
        match bound.iter().rev().find(|(b, _)| b == n) {
            // The list a macro builds holds what its steps add.
            Some((_, p)) if elements && p.is_empty() => {}
            Some((_, p)) if !p.is_empty() => out.places.extend(p.iter().cloned()),
            Some(_) => out.more = true,
            // A field may have the name of a variable (`title`).
            None if ["fields", "doc", "links", "type"].contains(&n.as_str()) => out.more = true,
            None => out.places.push(Place::Item(n.clone())),
        }
        return;
    }
    if let Some(p) = place(e, bound) {
        out.places.push(p);
        return;
    }
    if !elements && let Some(v) = written(e) {
        out.written.push(v);
        return;
    }
    match &e.expr {
        Expr::Call(c) => match (c.func_name.as_str(), &c.target, c.args.as_slice()) {
            (operators::CONDITIONAL, None, [_, a, b]) => {
                out.chosen = true;
                read(a, bound, elements, out);
                read(b, bound, elements, out);
            }
            (operators::ADD, None, [a, b]) if elements => {
                read(a, bound, true, out);
                read(b, bound, true, out);
            }
            (operators::INDEX | operators::OPT_INDEX, None, [list, at]) if text(at).is_none() => {
                match of_fields(list, bound) {
                    true => out.unnamed = true,
                    false => read(list, bound, true, out),
                }
            }
            // `fields.?asil`, `fields[?"asil"]`.
            (operators::OPT_SELECT | operators::OPT_INDEX, None, [of, name]) => {
                let plain = IdedExpr {
                    id: 0,
                    expr: Expr::Call(CallExpr {
                        func_name: operators::INDEX.into(),
                        target: None,
                        args: vec![of.clone(), name.clone()],
                    }),
                };
                match place(&plain, bound) {
                    Some(p) => out.places.push(p),
                    None => hide(e, bound, out),
                }
            }
            // These give the value itself.
            ("dyn" | "string", None, [of]) | ("of", Some(_), [of]) | ("optional.of", _, [of]) => {
                read(of, bound, elements, out);
            }
            ("orValue", Some(of), [other]) => {
                read(of, bound, elements, out);
                read(other, bound, elements, out);
            }
            ("value", Some(of), []) => read(of, bound, elements, out),
            // These, and the operators but `[ ]`, make another value, compared as what it is.
            (f, _, _) if MAKES.contains(&f) => out.more = true,
            (f, _, _) if f != operators::INDEX && !f.starts_with(|c: char| c.is_alphabetic()) => {
                out.more = true;
            }
            _ => hide(e, bound, out),
        },
        Expr::List(l) => {
            for x in &l.elements {
                read(x, bound, false, out);
            }
        }
        Expr::Comprehension(c) if elements => {
            let mut inner = bound.clone();
            inner.push((&c.iter_var, elements_of(&c.iter_range, bound)));
            inner.push((&c.accu_var, Vec::new()));
            read(&c.loop_step, &inner, true, out);
        }
        Expr::Select(s) if !s.test => hide(e, bound, out),
        _ => out.more = true,
    }
}

/// Functions that make another value of a text.
const MAKES: [&str; 20] = [
    "size",
    "contains",
    "startsWith",
    "endsWith",
    "matches",
    "int",
    "uint",
    "double",
    "bool",
    "bytes",
    "type",
    "duration",
    "timestamp",
    "pad",
    "hasValue",
    "reaches",
    "reached_by",
    "related",
    "links_to",
    "linked_from",
];

/// Whether `e` is all the fields, of the item or its document.
fn of_fields(e: &IdedExpr, bound: &Bound) -> bool {
    match &e.expr {
        Expr::Ident(n) => {
            ["fields", "doc"].contains(&n.as_str()) && !bound.iter().any(|(b, _)| b == n)
        }
        _ => place(e, bound) == Some(Place::Doc("fields".into())),
    }
}

/// Add the fields that `e` reads somewhere, and the name it asks something for: it may be one.
fn hide(e: &IdedExpr, bound: &Bound, out: &mut Side) {
    fn walk(e: &mut IdedExpr, bound: &mut Bound, out: &mut Side) {
        out.hidden.extend(super::names::one_place(e, bound));
        each_part(e, bound, &mut |x, bound| walk(x, bound, out));
    }
    out.more = true;
    let name = match &e.expr {
        Expr::Select(s) => Some(s.field.as_str()),
        Expr::Call(c) => c.args.get(1).and_then(text),
        _ => None,
    };
    out.hidden.extend(name.map(|n| Place::Item(n.into())));
    walk(&mut e.clone(), &mut bound.clone(), out);
}

/// The fields whose values the list `e` holds.
fn elements_of(e: &IdedExpr, bound: &Bound) -> Vec<Place> {
    let mut side = Side::default();
    read(e, bound, true, &mut side);
    side.places
}

/// Call `f` with each part of `e` and the variables of the macros around it.
fn each_part(e: &mut IdedExpr, bound: &mut Bound, f: &mut dyn FnMut(&mut IdedExpr, &mut Bound)) {
    match &mut e.expr {
        Expr::Select(s) => f(&mut s.operand, bound),
        Expr::Call(c) => {
            for x in c.target.iter_mut().map(|t| &mut **t).chain(&mut c.args) {
                f(x, bound);
            }
        }
        Expr::List(l) => l.elements.iter_mut().for_each(|x| f(x, bound)),
        Expr::Map(m) => {
            for en in &mut m.entries {
                if let EntryExpr::MapEntry(me) = &mut en.expr {
                    f(&mut me.key, bound);
                    f(&mut me.value, bound);
                }
            }
        }
        Expr::Comprehension(c) => {
            f(&mut c.iter_range, bound);
            f(&mut c.accu_init, bound);
            let mut inner = bound.clone();
            inner.push((&c.iter_var, elements_of(&c.iter_range, bound)));
            inner.extend(c.iter_var2.as_deref().map(|v| (v, Vec::new())));
            inner.push((&c.accu_var, Vec::new()));
            for x in [&mut c.loop_cond, &mut c.loop_step, &mut c.result] {
                f(x, &mut inner);
            }
        }
        _ => {}
    }
}

/// Before the form that asks whether there is a value, last in a message: only a query has it.
pub(super) const ASK: &str = "; to ask for a value: ";

/// Why no type answers a comparison by order.
pub(super) enum Unanswered {
    /// A text that the field's list lacks, with the value meant when that is sure.
    Value {
        value: String,
        meant: Option<String>,
        message: String,
    },
    /// What the field is compared with never is one of its values.
    Never(String),
}

/// Whether `e` compares by order anywhere.
pub(super) fn compares(e: &IdedExpr) -> bool {
    !comparisons(e).is_empty()
}

/// The comparisons by order in `e`.
fn comparisons(e: &IdedExpr) -> Vec<[Side; 2]> {
    fn walk(e: &mut IdedExpr, bound: &mut Bound, out: &mut Vec<[Side; 2]>) {
        out.extend(compared(e, bound));
        each_part(e, bound, &mut |x, bound| walk(x, bound, out));
    }
    let mut out = Vec::new();
    walk(&mut e.clone(), &mut Vec::new(), &mut out);
    out
}

/// Why the order of what `sides` compare is not known over one type, though it may be an enum's.
fn hidden(sides: &[Side; 2], fields: Fields) -> Option<String> {
    let an_enum = |p: &&Place| is_enum(fields.of(p));
    if let Some(p) = sides.iter().flat_map(|s| &s.hidden).find(an_enum) {
        let name = super::unset::name(p);
        return Some(format!(
            "{name} is compared by the order of its values only where it is read plainly: write {name} itself on a side of the comparison"
        ));
    }
    // What is compared with a number is one.
    let number = |s: &Side| {
        let text = |v: &Written| matches!(v, Written::Text(_));
        !s.more && s.places.is_empty() && !s.written.is_empty() && !s.written.iter().any(text)
    };
    let mut all = fields.own.iter().chain(fields.doc);
    let unnamed = sides.iter().any(|s| s.unnamed) && !sides.iter().any(number);
    (unnamed && all.any(|f| is_enum(Some(f)))).then(|| {
        "the field of a computed name has no known order of its values: name the field".to_string()
    })
}

/// Whether the values of `f` are text, one or several.
fn is_text(f: &FieldDef) -> bool {
    f.multiple
        || !matches!(
            f.kind,
            FieldKind::Int { .. } | FieldKind::Float { .. } | FieldKind::Bool | FieldKind::Url
        )
}

/// Whether the comparison of `sides` has an answer over one type, or why not; `None` when the
/// type lacks the fields, or all that one side reads: no item of it has an answer then.
/// A value written in `? :` may be meant for another of `types`.
fn why(
    sides: &[Side; 2],
    fields: Fields,
    types: &[Fields],
) -> Option<std::result::Result<(), Unanswered>> {
    if let Some(m) = hidden(sides, fields) {
        return Some(Err(Unanswered::Never(m)));
    }
    let defs: Vec<(&Place, &FieldDef)> = (sides.iter().flat_map(|s| &s.places))
        .filter_map(|p| Some((p, fields.of(p)?)))
        .collect();
    let &(first, _) = defs.first()?;
    let known = |p: &Place| {
        fields.of(p).is_some()
            || match p {
                Place::Item(n) => VARIABLES.contains(&n.as_str()),
                Place::Doc(n) => DOC_KEYS.contains(&n.as_str()),
            }
    };
    let lacking = |s: &Side| {
        !s.more && s.written.is_empty() && !s.places.is_empty() && !s.places.iter().any(known)
    };
    if sides.iter().any(lacking) {
        return None;
    }
    let lists = lists(defs.iter().map(|(_, f)| *f));
    let Some(list) = lists.first() else {
        return Some(Ok(()));
    };
    let of = |l: &[String]| {
        (defs.iter())
            .find(|(_, f)| matches!(&f.kind, FieldKind::Enum(all) if all == l))
            .map_or((first, None), |(p, f)| (*p, Some(*f)))
    };
    let (place, def) = of(list);
    let def = def?;
    let name = super::unset::name(place);
    if let Some(other) = lists.get(1) {
        return Some(Err(Unanswered::Never(format!(
            "{name} ({}) and {} ({}) have no common order: their values are not the same list",
            list.join(", "),
            super::unset::name(of(other).0),
            other.join(", "),
        ))));
    }
    if let Some((p, f)) = defs.iter().find(|(_, f)| !is_text(f)) {
        return Some(Err(Unanswered::Never(format!(
            "{name} is one of the texts {}, {} {}: neither comes before the other",
            list.join(", "),
            super::unset::name(p),
            match f.kind {
                FieldKind::Bool => "true or false",
                FieldKind::Url => "a link",
                _ => "a number",
            },
        ))));
    }
    if sides.iter().any(|s| s.null) {
        return Some(Err(Unanswered::Never(format!(
            "{name} is one of the texts {}, and null comes neither before nor after them{ASK}{}",
            list.join(", "),
            super::unset::given(place)
        ))));
    }
    let elsewhere = |v: &Written| {
        let lists = |f: &FieldDef| matches!((&f.kind, v), (FieldKind::Enum(all), Written::Text(t)) if all.contains(t));
        (types.iter()).any(|t| defs.iter().any(|(p, _)| t.of(p).is_some_and(lists)))
    };
    let written = sides
        .iter()
        .flat_map(|s| s.written.iter().map(|v| (v, s.chosen)));
    for (v, chosen) in written {
        if chosen && elsewhere(v) {
            continue;
        }
        let Written::Text(t) = v else {
            let m = is_never(&name, &def.kind, def.multiple, v);
            return Some(Err(Unanswered::Never(m)));
        };
        if let Some((message, meant)) = wrong_value(&name, t, &[def]) {
            let message = match t.trim().is_empty() {
                // `status > ""` asked by letters whether there is a value.
                true => format!("{message}{ASK}{}", super::unset::given(place)),
                false => message,
            };
            return Some(Err(Unanswered::Value {
                value: t.clone(),
                meant,
                message,
            }));
        }
    }
    Some(Ok(()))
}

/// The comparisons by order in `e` that none of `types` can answer though one has the fields,
/// each with why over the first of them. What a single type cannot answer is no mistake, as of
/// `==`: it matches nothing there.
pub(super) fn unanswered(e: &IdedExpr, types: &[Fields]) -> Vec<Unanswered> {
    (comparisons(e).iter())
        .filter_map(|sides| {
            let mut first = None;
            for w in types.iter().filter_map(|t| why(sides, *t, types)) {
                match w {
                    Ok(()) => return None,
                    Err(w) => {
                        first.get_or_insert(w);
                    }
                }
            }
            first
        })
        .collect()
}

impl Query {
    /// What holds of an item when it has a place for all that the query compares by order, in
    /// words of a query: one for each field. `None` when that cannot be told by its fields alone.
    pub(crate) fn has_places(&self, model: &Model) -> Option<Vec<String>> {
        let doc = &model.documents.fields;
        let types: Vec<(&str, Fields)> = (model.items.iter())
            .map(|t| {
                (
                    t.name.as_str(),
                    Fields {
                        own: &t.fields,
                        doc,
                    },
                )
            })
            .collect();
        let by_order: Vec<[Side; 2]> = (comparisons(self.program.expression()).into_iter())
            .filter(|sides| {
                let mut places = sides.iter().flat_map(|s| &s.places);
                places.any(|p| types.iter().any(|(_, f)| is_enum(f.of(p))))
            })
            .collect();
        // By field: each list with the types whose field has it; no list where a type's field is
        // text, or holds several values: it then has only those of its list. A type that lacks
        // an answer stands in none.
        type Groups<'a> = BTreeMap<Option<&'a [String]>, BTreeSet<&'a str>>;
        let mut all: BTreeMap<String, Groups> = BTreeMap::new();
        for sides in &by_order {
            for p in sides.iter().flat_map(|s| &s.places) {
                let Place::Item(n) = p else { return None };
                all.entry(n.clone()).or_default();
            }
        }
        for (t, f) in types {
            if (by_order.iter()).any(|sides| matches!(why(sides, f, &[]), Some(Err(_)))) {
                continue;
            }
            for sides in &by_order {
                let places = || sides.iter().flat_map(|s| &s.places);
                let an_enum = |p: &Place| is_enum(f.of(p));
                if places().any(an_enum) && (sides.iter().any(|s| s.more) || !places().all(an_enum))
                {
                    return None;
                }
                for p in places() {
                    let (Place::Item(n), Some(d)) = (p, f.of(p)) else {
                        continue;
                    };
                    let list = match &d.kind {
                        FieldKind::Enum(all) if !d.multiple => Some(all.as_slice()),
                        _ => None,
                    };
                    let groups = all.entry(n.clone()).or_default();
                    groups.entry(list).or_default().insert(t);
                }
            }
        }
        let words = |(n, groups): (&String, &Groups)| {
            let of: Vec<String> = (groups.iter())
                .map(|(list, types)| {
                    let of = format!("type in {}", serde_json::json!(types));
                    match list {
                        None => of,
                        Some(l) => format!(
                            "{of} && fields[{}] in {}",
                            serde_json::json!(n),
                            serde_json::json!(l)
                        ),
                    }
                })
                .collect();
            match of.is_empty() {
                true => "false".to_string(),
                false => of.join(" || "),
            }
        };
        Some(all.iter().map(words).collect())
    }
}

#[cfg(test)]
mod tests;
