//! What changed in a link's target since it was reviewed, where that is only a small,
//! mechanical change that other targets can have too (ADR 0057): a name of the model
//! replaced by one that is new in it, the key, the level of the headings, the line breaks of
//! paragraphs.
//!
//! The list of changes is not trusted: each is taken back in the item as it is now, and the
//! fingerprint calculated again must be the one the link recorded; made in the item as it was,
//! they must give the fingerprint it has now. What this file overlooks so breaks the proof,
//! and the link is judged alone.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::Serialize;

use super::{Form, counts, digest, matches};
use crate::Result;
use crate::graph::World;
use crate::markdown::{BlockKind, blocks, heading};
use crate::model::{FieldKind, ItemType, Model};
use crate::refs::without_contents;
use crate::scan::{Item, typed_fields};

/// What kind of small change it is, in the order several of one target are named.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SmallKind {
    /// The item type has another name in the model.
    Type,
    /// A field has another name in the model.
    Field,
    /// The item has another key.
    Key,
    /// A value of an enum has another name in the model.
    Value,
    /// Every heading of the text moved by as many levels.
    Level,
    /// The lines of paragraphs break elsewhere.
    LineBreaks,
}

/// One small change of a target.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, schemars::JsonSchema)]
pub struct SmallChange {
    pub kind: SmallKind,
    /// The field, for `key` and `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it was, and is now: a name, a value, the `#`s of the first heading. Not for a key,
    /// which differs from item to item, nor for line breaks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
}

impl SmallChange {
    fn renamed(kind: SmallKind, name: Option<&str>, old: &str, new: &str) -> SmallChange {
        SmallChange {
            kind,
            name: name.map(str::to_string),
            old: Some(old.to_string()),
            new: Some(new.to_string()),
        }
    }

    fn words(&self) -> String {
        let to = format!(
            "{} → {}",
            self.old.as_deref().unwrap_or_default(),
            self.new.as_deref().unwrap_or_default()
        );
        match self.kind {
            SmallKind::Type => format!("type {to}"),
            SmallKind::Field => format!("field {to}"),
            SmallKind::Key => "key".to_string(),
            SmallKind::Value => format!("{}: {to}", self.name.as_deref().unwrap_or_default()),
            SmallKind::Level => format!("heading level {to}"),
            SmallKind::LineBreaks => "line breaks".to_string(),
        }
    }
}

impl SmallChange {
    /// The change as a sentence, for whoever judges it: what the names were and are, and whose.
    pub fn explained(&self) -> String {
        let old = self.old.as_deref().unwrap_or_default();
        let new = self.new.as_deref().unwrap_or_default();
        match self.kind {
            SmallKind::Type => format!("The model's item type {old} is now called {new}."),
            SmallKind::Field => format!("The model's field {old} is now called {new}."),
            SmallKind::Key => "The key is another one.".to_string(),
            SmallKind::Value => format!(
                "The model's value {old} of {} is now called {new}.",
                self.name.as_deref().unwrap_or_default()
            ),
            SmallKind::Level => {
                format!("Every heading moved by as many levels, the first from {old} to {new}.")
            }
            SmallKind::LineBreaks => {
                "The lines of paragraphs break elsewhere, the words are the same.".to_string()
            }
        }
    }
}

/// A set of small changes in the words every front end uses: `priority: high → essential`,
/// `key; heading level ### → ####`, `only line breaks`.
pub fn words(changes: &[SmallChange]) -> String {
    match changes {
        [one] if one.kind == SmallKind::LineBreaks => "only line breaks".to_string(),
        all => (all.iter().map(SmallChange::words))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

/// What a target's change since its review comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Only these, each proven, in order.
    Small {
        changes: Vec<SmallChange>,
        /// The key it had, when that changed.
        was: Option<String>,
    },
    /// Something else too: the link is judged alone.
    Alone(Alone),
}

/// Why a target's change is judged alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alone {
    /// The words of its text, or how it is built of blocks.
    Text,
    /// What the references of its text name.
    References,
    /// The headings did not all move by as many levels.
    Levels,
    /// Its item type, which is not only renamed.
    Type,
    /// The field, whose value is not only renamed.
    Field(String),
    /// A name of the model replaced by one that was there before, or that is there still.
    Known(String),
    /// Its old key, which names another item now.
    KeyOfAnother(String),
    /// Nothing of the item: what counts in a review changed in the model.
    Nothing,
    /// The changes found do not explain the fingerprints.
    NotProven,
}

/// The item as a link to it recorded it.
pub struct Then<'a> {
    pub item: &'a Item,
    /// The model that gives the fingerprint recorded, by which the item's fields are read.
    pub model: &'a Model,
    pub recorded: &'a str,
}

/// What is asked of the project and its history only when a change may be a small one.
pub trait Past {
    /// The project's model in the version that was reviewed; `None` when it cannot be read, or
    /// is as it is now.
    fn then(&mut self) -> Result<Option<Rc<Model>>>;
    /// Whether `holds` of no model of any commit but today's; false too when that cannot be
    /// known: the history is cut off, or a model that does not load has all of `words` in it.
    fn never(&mut self, words: &[&str], holds: &dyn Fn(&Model) -> bool) -> Result<bool>;
    /// Whether `key` names another item of the project now.
    fn names_another(&self, key: &str) -> bool;
}

/// What counts of an item in a review, hashed: small enough to keep, so that a version read
/// once can be compared with the item again whenever that changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    item_type: String,
    text: u64,
    /// What its references name ([`Item::ref_targets`]).
    refs: Vec<String>,
    fields: BTreeMap<String, u64>,
}

impl Counted {
    pub fn of(it: &Item) -> Counted {
        #[cfg(test)]
        broken::COUNTED.with(|n| n.set(n.get() + 1));
        let fields = (it.fields.iter()).map(|(name, v)| (name.clone(), hash(&v.to_string())));
        Counted {
            item_type: it.item_type.clone(),
            text: hash(&without_contents(&it.data)),
            refs: it.ref_targets.clone(),
            fields: fields.collect(),
        }
    }

    /// Name what the references of an item of project `k` lead to by id, where they were written
    /// by key or short id: a scan leaves that to a whole project, and never does it for one of
    /// another project ([`Item::ref_targets`]).
    pub fn resolved(mut self, w: &World, k: usize) -> Counted {
        for t in &mut self.refs {
            let Some((project, target, show)) = named(t) else {
                continue;
            };
            let there = match project {
                "" => Some(k),
                p => w.index_of(p),
            };
            if let Some(m) = there.and_then(|there| w.member(there))
                && let Some((n, _)) = crate::refs::resolve(m.graph, target)
            {
                *t = format!("{project}:{}:{show}", m.project.items[n].id);
            }
        }
        self
    }

    /// What to tell of `now`, the item since: the parts of [`Counted::changed`], but for what
    /// says the same in another way. That is a type or a field that the model `by_now` has no
    /// more, when a new one holds the same value, and a reference by a key that nothing has any
    /// more: what it named then is not known. Both are [`Counted::resolved`].
    pub fn told(&self, by: &Model, now: &Counted, by_now: &Model) -> Vec<String> {
        let new_type = by_now.item_type(&now.item_type);
        // A type that the model lost counts its fields as the one it has become.
        let old_type = by.item_type(&self.item_type).or(new_type);
        let mut out = Vec::new();
        if self.item_type != now.item_type && by_now.item_type(&self.item_type).is_some() {
            out.push("type".to_string());
        }
        if self.text != now.text || !self.names_the_same(now) {
            out.push("text".to_string());
        }
        let known = |n: &str| new_type.is_some_and(|t| t.field(n).is_some());
        let renamed: Vec<(&String, &String)> = (self.fields.iter())
            .filter(|(old, _)| !known(old) && !now.fields.contains_key(*old))
            .filter_map(|(old, v)| {
                let new = |(n, x): &(&String, &u64)| *x == v && !self.fields.contains_key(*n);
                Some((old, now.fields.iter().find(new)?.0))
            })
            .collect();
        let names = either(self.fields.keys(), now.fields.keys(), (old_type, new_type));
        out.extend(
            (names.into_iter())
                .filter(|n| self.fields.get(n) != now.fields.get(n))
                .filter(|n| !renamed.iter().any(|(old, new)| n == *old || n == *new)),
        );
        out
    }

    /// Whether the references name what those of `now` do, as far as is known.
    fn names_the_same(&self, now: &Counted) -> bool {
        self.refs.len() == now.refs.len()
            && (self.refs.iter().zip(&now.refs)).all(|(old, new)| {
                old == new
                    || match (named(old), named(new)) {
                        (Some((p, target, show)), Some((q, _, other))) => {
                            let by_id = uuid::Uuid::parse_str(target).is_ok();
                            !by_id && (p, show) == (q, other)
                        }
                        _ => false,
                    }
            })
    }

    /// The parts that differ in `now`, of those that count by the model of either: `type`,
    /// `text`, and the names of fields.
    pub fn changed(&self, by: &Model, now: &Counted, by_now: &Model) -> Vec<String> {
        let types = (
            by.item_type(&self.item_type),
            by_now.item_type(&now.item_type),
        );
        let mut out = Vec::new();
        if self.item_type != now.item_type {
            out.push("type".to_string());
        }
        if self.text != now.text || self.refs != now.refs {
            out.push("text".to_string());
        }
        let names = either(self.fields.keys(), now.fields.keys(), types);
        out.extend((names.into_iter()).filter(|n| self.fields.get(n) != now.fields.get(n)));
        out
    }
}

/// The project, the target and the form of an entry of [`Item::ref_targets`].
fn named(t: &str) -> Option<(&str, &str, &str)> {
    let (project, rest) = t.split_once(':')?;
    let (target, show) = rest.rsplit_once(':')?;
    Some((project, target, show))
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The parts of a target that changed since it was reviewed, of those that count: `type`,
/// `text`, and the names of its fields.
pub fn parts_changed(then: &Then, model: &Model, now: &Item) -> Vec<String> {
    Counted::of(then.item).changed(then.model, &Counted::of(now), model)
}

/// The fields either version has that count in a review by either model, in order.
fn counted(then: &Then, model: &Model, now: &Item) -> Vec<String> {
    let types = types(then, model, now);
    either(then.item.fields.keys(), now.fields.keys(), types)
}

/// The fields `old` or `new` has that count by either type, in order.
fn either<'n>(
    old: impl Iterator<Item = &'n String>,
    new: impl Iterator<Item = &'n String>,
    (old_type, new_type): (Option<&ItemType>, Option<&ItemType>),
) -> Vec<String> {
    let mut names: Vec<&String> = old.chain(new).collect();
    names.sort_unstable();
    names.dedup();
    let names = names.into_iter();
    #[cfg(test)]
    let names = names.filter(|n| !broken::OVERLOOKED.with(|o| o.borrow().contains(n)));
    names
        .filter(|n| counts(old_type, n) || counts(new_type, n))
        .cloned()
        .collect()
}

fn types<'m>(
    then: &Then<'m>,
    model: &'m Model,
    now: &Item,
) -> (Option<&'m ItemType>, Option<&'m ItemType>) {
    (
        then.model.item_type(&then.item.item_type),
        model.item_type(&now.item_type),
    )
}

/// What changed in item `now`, of the project with `model`, since a link recorded it as
/// `then`: only small changes, or something that is judged alone.
pub fn small(then: &Then, model: &Model, now: &Item, past: &mut dyn Past) -> Result<Change> {
    let old = then.item;
    let mut found = match in_fields(then, model, now, past)? {
        Ok(found) => found,
        Err(alone) => return Ok(Change::Alone(alone)),
    };
    if old.ref_targets != now.ref_targets {
        return Ok(Change::Alone(Alone::References));
    }
    let texts = (without_contents(&old.data), without_contents(&now.data));
    let texts = match rewritten(&texts.0, &texts.1) {
        Ok(t) => t,
        Err(alone) => return Ok(Change::Alone(alone)),
    };
    if let Some((from, to)) = texts.level {
        found.changes.push(SmallChange::renamed(
            SmallKind::Level,
            None,
            &"#".repeat(from),
            &"#".repeat(to),
        ));
    }
    if texts.breaks {
        found.changes.push(SmallChange {
            kind: SmallKind::LineBreaks,
            name: None,
            old: None,
            new: None,
        });
    }
    if found.changes.is_empty() {
        return Ok(Change::Alone(Alone::Nothing));
    }
    found.changes.sort();
    if !proven(then, model, now, &found, &texts) {
        return Ok(Change::Alone(Alone::NotProven));
    }
    Ok(Change::Small {
        changes: found.changes,
        was: found.key.map(|(old, _)| old),
    })
}

/// The small changes of an item's type and fields.
#[derive(Default)]
struct InFields {
    changes: Vec<SmallChange>,
    /// The key it had, and has.
    key: Option<(String, String)>,
}

impl InFields {
    /// The fields of `it` as written, with every change made (`forward`) or taken back.
    fn raw(&self, it: &Item, forward: bool) -> Vec<crate::scan::RawFieldValue> {
        let mut raw = it.raw_fields.clone();
        let pair = |old: &str, new: &str| match forward {
            true => (old.to_string(), new.to_string()),
            false => (new.to_string(), old.to_string()),
        };
        for c in &self.changes {
            let name = c.name.as_deref().unwrap_or_default();
            let (Some(old), Some(new)) = (match (&self.key, c.kind) {
                (Some((old, new)), SmallKind::Key) => (Some(old), Some(new)),
                _ => (c.old.as_ref(), c.new.as_ref()),
            }) else {
                continue;
            };
            let (from, to) = pair(old, new);
            match c.kind {
                SmallKind::Field => {
                    for f in raw.iter_mut().filter(|f| f.name == from) {
                        f.name = to.clone();
                    }
                }
                SmallKind::Key | SmallKind::Value => {
                    for f in raw.iter_mut().filter(|f| f.name == name) {
                        // One value, or one of several.
                        let parts = f.value.split(',').map(str::trim);
                        f.value = match f.value.trim() == from {
                            true => to.clone(),
                            false => (parts.map(|p| if p == from { &to } else { p }))
                                .collect::<Vec<_>>()
                                .join(","),
                        };
                    }
                }
                SmallKind::Type | SmallKind::Level | SmallKind::LineBreaks => {}
            }
        }
        raw
    }
}

/// The small changes of the type and the fields, or why the link is judged alone.
fn in_fields(
    then: &Then,
    model: &Model,
    now: &Item,
    past: &mut dyn Past,
) -> Result<std::result::Result<InFields, Alone>> {
    let old = then.item;
    let mut out = InFields::default();
    let (old_name, new_name) = (old.item_type.as_str(), now.item_type.as_str());
    if old_name != new_name {
        let names = |m: &Model| vec![m.items.iter().map(|t| t.name.clone()).collect()];
        if !renamed(model, past, old_name, new_name, &names)? {
            return Ok(Err(if model.item_type(old_name).is_some() {
                Alone::Type
            } else {
                Alone::Known(new_name.to_string())
            }));
        }
        out.changes.push(SmallChange::renamed(
            SmallKind::Type,
            None,
            old_name,
            new_name,
        ));
    }
    // The types of a model that can be this one: under either of its names, or one that no
    // type has now, which it may have had between.
    let types_in = |m: &Model| -> Vec<ItemType> {
        let mine = |t: &&ItemType| {
            [old_name, new_name].contains(&t.name.as_str()) || model.item_type(&t.name).is_none()
        };
        m.items.iter().filter(mine).cloned().collect()
    };
    let (old_type, new_type) = types(then, model, now);
    let changed: Vec<String> = (counted(then, model, now).into_iter())
        .filter(|n| old.fields.get(n) != now.fields.get(n))
        .collect();
    let (gone, rest): (Vec<_>, Vec<_>) =
        (changed.into_iter()).partition(|n| !now.fields.contains_key(n));
    let (came, both): (Vec<_>, Vec<_>) =
        (rest.into_iter()).partition(|n| !old.fields.contains_key(n));
    match (gone.as_slice(), came.as_slice()) {
        ([], []) => {}
        ([from], [to]) if old.fields[from] == now.fields[to] => {
            let names = |m: &Model| -> Vec<Names> {
                let of = |t: &ItemType| t.fields.iter().map(|f| f.name.clone()).collect();
                types_in(m).iter().map(of).collect()
            };
            if !renamed(model, past, from, to, &names)? {
                return Ok(Err(Alone::Known(to.clone())));
            }
            out.changes
                .push(SmallChange::renamed(SmallKind::Field, None, from, to));
        }
        ([name, ..], _) | ([], [name, ..]) => return Ok(Err(Alone::Field(name.clone()))),
    }
    for name in both {
        let (was, is) = (&old.fields[&name], &now.fields[&name]);
        let key_of = |t: Option<&ItemType>| t.and_then(|t| t.key_field()).map(|f| f.name.clone());
        if key_of(old_type).as_ref() == Some(&name) && key_of(new_type).as_ref() == Some(&name) {
            let (Some(was), Some(is)) = (was.as_str(), is.as_str()) else {
                return Ok(Err(Alone::Field(name)));
            };
            if past.names_another(was) {
                return Ok(Err(Alone::KeyOfAnother(was.to_string())));
            }
            out.key = Some((was.to_string(), is.to_string()));
            out.changes.push(SmallChange {
                kind: SmallKind::Key,
                name: Some(name),
                old: None,
                new: None,
            });
            continue;
        }
        let pair = match (was, is) {
            (serde_json::Value::Array(was), serde_json::Value::Array(is)) => {
                let gone: Vec<_> = was.iter().filter(|v| !is.contains(v)).collect();
                let came: Vec<_> = is.iter().filter(|v| !was.contains(v)).collect();
                match (gone.as_slice(), came.as_slice()) {
                    // The same values, in the order the model now has.
                    ([], []) => continue,
                    ([a], [b]) => (a.as_str(), b.as_str()),
                    _ => (None, None),
                }
            }
            _ => (was.as_str(), is.as_str()),
        };
        let (Some(from), Some(to)) = pair else {
            return Ok(Err(Alone::Field(name)));
        };
        // The values of this field, also under a name that no field of the type has now.
        let values = |m: &Model| -> Vec<Names> {
            let mine = |f: &str| {
                f == name || !new_type.is_some_and(|t| t.fields.iter().any(|g| g.name == f))
            };
            let types = types_in(m);
            (types.iter().flat_map(|t| &t.fields))
                .filter(|f| mine(&f.name))
                .filter_map(|f| match &f.kind {
                    FieldKind::Enum(all) => Some(all.iter().cloned().collect()),
                    _ => None,
                })
                .collect()
        };
        if !renamed(model, past, from, to, &values)? {
            return Ok(Err(match values(model).iter().any(|v| v.contains(to)) {
                true => Alone::Known(to.to_string()),
                false => Alone::Field(name),
            }));
        }
        out.changes.push(SmallChange::renamed(
            SmallKind::Value,
            Some(&name),
            from,
            to,
        ));
    }
    Ok(Ok(out))
}

/// The names a model has in one place: its types, a type's fields, a field's values.
type Names = BTreeSet<String>;

/// Whether the model has `new` in place of `old`, and that is all: of the names in that place
/// (`names`, of each place it can be in a model) only `old` went since the version reviewed and
/// only `new` came, and no version of the model had both, or had `new` beside another that
/// came and went. With more than one to choose from, somebody chose for this item, which is
/// no renaming.
fn renamed(
    model: &Model,
    past: &mut dyn Past,
    old: &str,
    new: &str,
    names: &dyn Fn(&Model) -> Vec<Names>,
) -> Result<bool> {
    let having = |m: &Model, name: &str| names(m).into_iter().find(|n| n.contains(name));
    let Some(now) = having(model, new) else {
        return Ok(false);
    };
    let mut then: Vec<Names> = past.then()?.map_or(Vec::new(), |m| names(&m));
    then.retain(|n| n.contains(old));
    let only = |a: &Names, b: &Names, name: &str| a.difference(b).eq([name]);
    if then.is_empty() || !(then.iter()).all(|t| only(t, &now, old) && only(&now, t, new)) {
        return Ok(false);
    }
    // One that was there then, or is now, is no other to choose.
    let known = |x: &String| now.contains(x) || then.iter().any(|t| t.contains(x));
    let chosen = |n: &Names| n.contains(new) && n.iter().any(|x| x == old || !known(x));
    past.never(&[old, new], &|m| names(m).iter().any(chosen))
}

/// Whether the changes found are all there is: with them taken back in the item as it is now,
/// it has the fingerprint recorded, by the model that gives that; with them made in the item
/// as it was, the fingerprint it has now, by the model as it is. The second finds what counts
/// only now, such as a field that was `suspect: false`.
fn proven(then: &Then, model: &Model, now: &Item, found: &InFields, texts: &Rewritten) -> bool {
    #[cfg(test)]
    if broken::UNPROVEN.with(|u| u.get()) {
        return true;
    }
    let made = |it: &Item, like: &Item, model: &Model, data: &str, forward: bool| {
        let mut out = it.clone();
        out.item_type = like.item_type.clone();
        out.raw_fields = found.raw(it, forward);
        out.fields = typed_fields(model.item_type(&out.item_type), &out.raw_fields);
        out.data = data.to_string();
        out
    };
    let back = made(now, then.item, then.model, &texts.back, false);
    let forth = made(then.item, now, model, &texts.forth, true);
    matches(then.model, then.recorded, &back)
        && digest(model, &forth, Form::Current) == digest(model, now, Form::Current)
}

/// Two versions of a text that differ at most in the level of their headings and in where the
/// lines of their paragraphs break.
struct Rewritten {
    /// The text as it is now, with both taken back.
    back: String,
    /// The text as it was, with both made.
    forth: String,
    /// The level of the first heading then and now, when they moved.
    level: Option<(usize, usize)>,
    breaks: bool,
}

/// A piece of a text, as far as a change of layout may touch it.
enum Piece<'t> {
    /// An ATX heading: its indentation, its level and what stands after the `#`s.
    Heading(&'t str, usize, &'t str),
    /// A paragraph whose line breaks say nothing: its lines, and its words as one line.
    Paragraph(Vec<&'t str>, String),
    /// Any other line, blank ones too: it says what it says as it is written.
    Line(&'t str),
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut next = 0;
    for b in blocks(text) {
        out.extend(lines[next..b.lines.start].iter().map(|l| Piece::Line(l)));
        next = b.lines.end;
        let own = &lines[b.lines.clone()];
        match (b.kind, own) {
            (BlockKind::Heading(level), [line]) if heading(line).is_some() => {
                let at = line.len() - line.trim_start().len();
                out.push(Piece::Heading(&line[..at], level, &line[at + level..]));
            }
            (BlockKind::Paragraph, own) if own.iter().all(|l| breaks_freely(l)) => {
                let joined: Vec<&str> = own.iter().map(|l| l.trim_start_matches(' ')).collect();
                out.push(Piece::Paragraph(own.to_vec(), joined.join(" ")));
            }
            _ => out.extend(own.iter().map(|l| Piece::Line(l))),
        }
    }
    out.extend(lines[next..].iter().map(|l| Piece::Line(l)));
    out
}

/// Whether `text` holds a line that starts a tag, or a tag anywhere that keeps white space:
/// where such HTML ends depends on what reads it.
fn raw_html(text: &str) -> bool {
    let tag = |l: &str| {
        let l = l.trim_start();
        let after = l.strip_prefix('<').and_then(|l| l.chars().next());
        after.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
            && !l.starts_with("<tyr-ref/>")
    };
    let lower = text.to_ascii_lowercase();
    text.lines().any(tag)
        || (["<pre", "<script", "<style", "<textarea"].iter()).any(|t| lower.contains(t))
}

/// Whether `line` of a paragraph says the same joined to the lines around it: it ends in no
/// hard break, and nothing in it is, or could be read as, a list item, a table, a tag, a
/// definition or a formula, for which the start of a line counts. Rather too strict: a line
/// refused only means that its link is judged alone.
fn breaks_freely(line: &str) -> bool {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3
        || line.ends_with([' ', '\t', '\\'])
        || t.contains(['|', '\t'])
        || t.contains("]:")
    {
        return false;
    }
    let plain = t.replace("<tyr-ref/>", "");
    let mut before = ' ';
    for c in plain.chars() {
        if before == '<' && (c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            return false;
        }
        before = c;
    }
    let mut chars = t.chars();
    let (Some(first), second) = (chars.next(), chars.next()) else {
        return false;
    };
    let starts = match first {
        '(' | '"' | '\'' | '“' | '‘' | '«' | '„' => true,
        '`' => !t.starts_with("```"),
        '*' | '_' => second.is_some_and(|c| c.is_alphanumeric() || matches!(c, '*' | '_' | '`')),
        '[' => true,
        '<' => t.starts_with("<tyr-ref/>"),
        c => c.is_alphanumeric(),
    };
    // `1.`, `12)`, `(a)`, `iv.`, `3.1`, `2a)`, `①`: a list to a reader, whatever Markdown makes
    // of it.
    let word = t.split(' ').next().unwrap_or_default();
    let name = word.trim_matches(['(', ')', '[', ']', '.', ':']);
    let letters = |of: &str| name.chars().all(|c| of.contains(c.to_ascii_lowercase()));
    let digits = name.starts_with(|c: char| c.is_ascii_digit());
    let numbered = name
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.');
    let short =
        name.chars().count() == 1 || letters("ivxlc") || digits && numbered && name.len() < 9;
    let marked = word.ends_with([')', '.', ']', ':']) || digits && name.contains('.');
    let circled = matches!(first, '\u{2460}'..='\u{24ff}' | '\u{2776}'..='\u{2793}');
    let mark = circled || short && marked && (digits || name.len() < 6);
    starts && !mark && !t.contains("$$")
}

/// Whether the text of two versions of an item differs at most in where its lines break and in
/// the level of its headings, all moved by as many.
pub(crate) fn only_laid_out(old: &Item, new: &Item) -> bool {
    old.ref_targets == new.ref_targets
        && rewritten(&without_contents(&old.data), &without_contents(&new.data)).is_ok()
}

/// The two versions of a text rewritten into each other, or why they differ in more.
fn rewritten(old: &str, new: &str) -> std::result::Result<Rewritten, Alone> {
    let mut out = Rewritten {
        back: new.to_string(),
        forth: old.to_string(),
        level: None,
        breaks: false,
    };
    if old == new {
        return Ok(out);
    }
    // In raw HTML white space and `#` can be what a reader sees, also after a blank line.
    if raw_html(old) || raw_html(new) {
        return Err(Alone::Text);
    }
    let (then, now) = (pieces(old), pieces(new));
    if then.len() != now.len() {
        return Err(Alone::Text);
    }
    let (mut back, mut forth): (Vec<String>, Vec<String>) = Default::default();
    // How far each heading moved: `None` for one that cannot (underlined).
    let mut moved: Vec<isize> = Vec::new();
    for p in then.iter().zip(&now) {
        match p {
            (Piece::Heading(lead, a, rest), Piece::Heading(lead2, b, rest2)) => {
                moved.push(*b as isize - *a as isize);
                out.level = out.level.or(Some((*a, *b)));
                back.push(format!("{lead2}{}{rest2}", "#".repeat(*a)));
                forth.push(format!("{lead}{}{rest}", "#".repeat(*b)));
            }
            (Piece::Paragraph(a, joined), Piece::Paragraph(b, joined2)) if joined == joined2 => {
                out.breaks |= a != b;
                back.extend(a.iter().map(|l| l.to_string()));
                forth.extend(b.iter().map(|l| l.to_string()));
            }
            (Piece::Line(a), Piece::Line(b)) if a == b => {
                back.push(b.to_string());
                forth.push(a.to_string());
            }
            _ => return Err(Alone::Text),
        }
    }
    let by = moved.first().copied().unwrap_or(0);
    let underlined = |text: &str| {
        (blocks(text).iter()).any(|b| matches!(b.kind, BlockKind::Heading(_)) && b.lines.len() > 1)
    };
    if moved.iter().any(|m| *m != by) || (by != 0 && underlined(new)) {
        return Err(Alone::Levels);
    }
    if by == 0 {
        out.level = None;
    }
    (out.back, out.forth) = (back.join("\n"), forth.join("\n"));
    match out.back == old && out.forth == new {
        true => Ok(out),
        false => Err(Alone::Text),
    }
}

/// For tests of the proof: what this file could overlook, and the proof left out.
#[cfg(test)]
pub(crate) mod broken {
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// Fields whose change is not seen.
        pub(crate) static OVERLOOKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// How often an item was read for what counts of it.
        pub(crate) static COUNTED: Cell<usize> = const { Cell::new(0) };
        /// Whether every change found is taken for proven.
        pub(crate) static UNPROVEN: Cell<bool> = const { Cell::new(false) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="6548ef0d-6029-4d4d-8766-3bec9207807d" type="unittest">
    /// What is told of an item since its review leaves out what only has another name: an item
    /// type or a field that the model renamed, its value the same, and a reference by a key that
    /// nothing has any more. Told are another value under the new name, a type the model has
    /// still, and a reference to another item, also to one of another project.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_name_is_not_told() {
        let text = concat!(
            "items:\n  - name: demand\n    fields:\n",
            "      - {name: reason, type: string}\n",
            "      - {name: status, type: string, suspect: false}\n  - name: note\n"
        );
        let at = std::path::Path::new("p");
        let model = Model::from_str(text, at, &at.join("tyr-model.yaml")).unwrap();
        let it = |ty: &str, fields: &[(&str, &str)], refs: &[&str]| Counted {
            item_type: ty.to_string(),
            text: 1,
            refs: refs.iter().map(|r| r.to_string()).collect(),
            fields: (fields.iter())
                .map(|(n, v)| (n.to_string(), hash(v)))
                .collect(),
        };
        let told = |a: &Counted, b: &Counted| a.told(&model, b, &model);
        let nothing = Vec::<String>::new();
        let old = it("need", &[("rationale", "a"), ("status", "x")], &[]);
        let now = it("demand", &[("reason", "a"), ("status", "y")], &[]);
        assert_eq!(told(&old, &now), nothing);
        let now = it("demand", &[("reason", "b"), ("status", "x")], &[]);
        assert_eq!(told(&old, &now), ["rationale", "reason"]);
        let (note, demand) = (it("note", &[], &[]), it("demand", &[], &[]));
        assert_eq!(told(&note, &demand), ["type"]);
        let to = |t: &str| it("demand", &[], &[t]);
        let a = to(":00000001-1111-4111-8111-111111111111:key");
        let b = to(":00000002-1111-4111-8111-111111111111:key");
        assert_eq!(told(&to(":R-2:key"), &a), nothing);
        assert_eq!(told(&b, &a), ["text"]);
        assert_eq!(told(&to("x/lib:R-2:key"), &a), ["text"]);
        assert_eq!(told(&a, &demand), ["text"]);
    }
}
