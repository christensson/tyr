//! Definitions a model takes from other projects (ADR 0048): field types, item types, link
//! types, event sources and event types listed under an external's `uses:`, or named with `from:` on their entry.
//!
//! They are taken live, every time the model is read, from the other project's model file
//! alone (not a scan, not its externals): [`take`] puts them into the raw model before it is
//! checked, so everything after sees one model. A definition the other project takes in
//! turn is followed to where it is defined, one definition at a time, so projects may list
//! each other as externals; only a definition whose way leads back to itself is refused.
//! Field types a taken definition uses come with it; the item types and links it names are
//! this project's own where it takes them too, else the home project's (`test` reads
//! `tyr/platform:test`; [`refs`]). Where the items of a taken item
//! type are (its files, paths and template) is never taken.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::ExternalDecl;
use super::raw::{
    OneOrMany, RawEvent, RawEventSource, RawExternal, RawField, RawFieldType, RawItem, RawLink,
    RawModel, RawTypeRef,
};
use crate::{Error, err};

mod refs;
mod sources;
#[cfg(test)]
pub(super) use sources::READ;
use sources::two_checkouts;
pub use sources::{
    AtRevision, Live, Missing, Repositories, SourceText, Sources, Texts, Why, needs,
    needs_location, without_hint,
};
pub(super) use sources::{beside_missing, missing_error};

/// The kinds of definition a model can take from another project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    FieldType,
    Item,
    Link,
    EventSource,
    Event,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::FieldType,
        Kind::Item,
        Kind::Link,
        Kind::EventSource,
        Kind::Event,
    ];

    /// The model's key for the kind, such as `field_types` or `items`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::FieldType => "field_types",
            Kind::Item => "items",
            Kind::Link => "links",
            Kind::EventSource => "event_sources",
            Kind::Event => "events",
        }
    }

    /// The kind in words: `field type`, `event source`, `event type`.
    pub fn word(self) -> &'static str {
        match self {
            Kind::FieldType => "field type",
            Kind::Item => "item type",
            Kind::Link => "link type",
            Kind::EventSource => "event source",
            Kind::Event => "event type",
        }
    }

    /// The plural in words, for lists.
    pub fn words(self) -> &'static str {
        match self {
            Kind::FieldType => "field types",
            Kind::Item => "item types",
            Kind::Link => "link types",
            Kind::EventSource => "event sources",
            Kind::Event => "event types",
        }
    }
}

/// How the model takes a definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Listed under the external's `uses:`, as it is.
    Uses,
    /// Its entry says `from:`, and may add to it.
    From,
    /// A field type a taken definition uses (`event type 'testrun'`).
    With(String),
}

/// A definition taken from another project.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Taken {
    pub kind: Kind,
    pub name: String,
    /// The external this model takes it from.
    pub from: String,
    /// Further externals it comes through, the same definition from the same `home`.
    pub also: Vec<String>,
    /// The project that defines it: `from`, or one that project takes it from in turn.
    pub home: String,
    pub how: How,
    /// The definition as taken, additions included, as the model would write it.
    #[serde(skip)]
    pub value: Value,
    /// The definition without what this model's own entry says: the source's part, which
    /// `diff` and `log` compare.
    #[serde(skip)]
    pub theirs: Value,
    /// Of an item type: the fields this model's entry adds.
    #[serde(skip)]
    pub fields_added: Vec<String>,
    /// Of an item type: its key field, when this model's entry gives the field's type.
    #[serde(skip)]
    pub key_type_here: Option<String>,
    /// Of a link type: what of its rules does not hold here, since an item type they start
    /// at is not taken: `hw_test → hw_req (it is not taken)`.
    #[serde(skip)]
    pub left_out: Vec<String>,
}

impl Taken {
    /// Every external it comes through, `from` first.
    pub fn through(&self) -> Vec<&str> {
        std::iter::once(&self.from)
            .chain(&self.also)
            .map(String::as_str)
            .collect()
    }
}

/// A project whose definitions are looked up: the opened one or a source.
struct Project {
    dir: PathBuf,
    externals: Vec<(ExternalDecl, Option<super::raw::RawUses>)>,
    field_types: Vec<RawFieldType>,
    items: Vec<RawItem>,
    links: Vec<RawLink>,
    event_sources: Vec<RawEventSource>,
    events: Vec<RawEvent>,
}

impl Project {
    fn of(dir: PathBuf, raw: &RawModel) -> Project {
        Project {
            dir,
            externals: raw.externals.iter().map(decl_of).collect(),
            field_types: raw.field_types.clone(),
            items: raw.items.clone(),
            links: raw.links.clone(),
            event_sources: raw.event_sources.clone(),
            events: raw.events.clone(),
        }
    }

    /// The names its kind lists, for a message.
    fn names(&self, kind: Kind) -> Vec<String> {
        let mut out: Vec<String> = match kind {
            Kind::FieldType => self
                .field_types
                .iter()
                .filter_map(|f| f.name.clone())
                .collect(),
            Kind::Item => self.items.iter().map(|i| i.name.clone()).collect(),
            Kind::Link => {
                // A name for all its rules.
                let names: std::collections::BTreeSet<&str> =
                    self.links.iter().map(|l| l.name.as_str()).collect();
                names.into_iter().map(str::to_string).collect()
            }
            Kind::EventSource => self.event_sources.iter().map(|s| s.name.clone()).collect(),
            Kind::Event => self.events.iter().map(|e| e.name.clone()).collect(),
        };
        for (d, u) in &self.externals {
            if let Some(u) = u {
                out.extend(
                    uses_of(u, kind)
                        .iter()
                        .map(|n| format!("{n} (from {})", d.id)),
                );
            }
        }
        out
    }

    /// What it takes from the project `id`, as its model says: `field types verdict; event
    /// types testrun`. A long list of names is cut.
    fn takes_words(&self, id: &str) -> String {
        let words = |kind: Kind| {
            let mut names: Vec<&str> = (self.externals.iter())
                .filter(|(d, _)| d.id == id)
                .filter_map(|(_, u)| u.as_ref())
                .flat_map(|u| uses_of(u, kind))
                .map(|n| n.trim())
                .collect();
            let from = |f: &Option<String>| f.as_deref().map(str::trim) == Some(id);
            match kind {
                Kind::FieldType => names.extend(
                    (self.field_types.iter())
                        .filter(|f| from(&f.from))
                        .filter_map(|f| f.name.as_deref()),
                ),
                Kind::Item => names.extend(
                    (self.items.iter())
                        .filter(|i| from(&i.from))
                        .map(|i| i.name.as_str()),
                ),
                // A rule's `from` names item types.
                Kind::Link => {}
                Kind::EventSource => names.extend(
                    (self.event_sources.iter())
                        .filter(|s| from(&s.from))
                        .map(|s| s.name.as_str()),
                ),
                Kind::Event => names.extend(
                    (self.events.iter())
                        .filter(|e| from(&e.from))
                        .map(|e| e.name.as_str()),
                ),
            }
            let more = names.len().saturating_sub(5);
            names.truncate(5);
            let more = match more {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            (!names.is_empty()).then(|| format!("{} {}{more}", kind.words(), names.join(", ")))
        };
        (Kind::ALL.into_iter().filter_map(words))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The definition of `kind` `name` as this project writes it, if it does.
    fn entry(&self, kind: Kind, name: &str) -> Option<Entry> {
        Some(match kind {
            Kind::FieldType => Entry::FieldType(
                (self.field_types.iter())
                    .find(|f| f.name.as_deref() == Some(name))?
                    .clone(),
            ),
            Kind::Item => Entry::Item(self.items.iter().find(|i| i.name == name)?.clone()),
            Kind::Link => {
                let rules: Vec<RawLink> = (self.links.iter())
                    .filter(|l| l.name == name)
                    .cloned()
                    .collect();
                if rules.is_empty() {
                    return None;
                }
                Entry::Links(rules)
            }
            Kind::EventSource => Entry::EventSource(
                (self.event_sources.iter())
                    .find(|s| s.name == name)?
                    .clone(),
            ),
            Kind::Event => Entry::Event(self.events.iter().find(|e| e.name == name)?.clone()),
        })
    }

    /// The external whose `uses:` names `kind` `name`.
    fn used(&self, kind: Kind, name: &str) -> Option<&ExternalDecl> {
        (self.externals.iter())
            .find(|(_, u)| {
                u.as_ref()
                    .is_some_and(|u| uses_of(u, kind).iter().any(|n| n.trim() == name))
            })
            .map(|(d, _)| d)
    }

    /// Where the project has `kind` `name` from: `Some(None)` when it defines it, `None` when
    /// it does not have it.
    fn next(&self, kind: Kind, name: &str) -> Option<Option<ExternalDecl>> {
        let entry = self.entry(kind, name);
        if let Some(from) = entry.as_ref().and_then(entry_from) {
            let decl = self.externals.iter().find(|(d, _)| d.id == from)?;
            return Some(Some(decl.0.clone()));
        }
        match (self.used(kind, name), entry) {
            // Rules written under the name of a taken link type add to it.
            (Some(d), None | Some(Entry::Links(_))) => Some(Some(d.clone())),
            (_, Some(_)) => Some(None),
            (None, None) => None,
        }
    }
}

/// Whether `v` can be the name of a tag or a commit: one word without what git reads as more
/// than a name (`v1.0~2`, `main..x`, `HEAD@{1}`).
pub(crate) fn is_version(v: &str) -> bool {
    !v.is_empty()
        && !v.starts_with('-')
        && !v.contains("..")
        && !v.contains("@{")
        && !v.contains(|c: char| c.is_whitespace() || c.is_control() || "~^:?*[\\".contains(c))
}

fn decl_of(e: &RawExternal) -> (ExternalDecl, Option<super::raw::RawUses>) {
    (
        ExternalDecl {
            id: e.id.trim().to_string(),
            path: e.path.as_ref().map(|p| p.trim().to_string()),
            // Written into messages: one line, whatever else is wrong with the model.
            url: (e.url.as_ref())
                .map(|u| u.trim().replace(char::is_control, " "))
                .filter(|u| !u.is_empty()),
            version: (e.version.as_ref())
                .map(|v| v.trim().to_string())
                .filter(|v| is_version(v)),
            readonly: e.readonly,
        },
        e.uses.clone(),
    )
}

fn uses_of(u: &super::raw::RawUses, kind: Kind) -> &[String] {
    match kind {
        Kind::FieldType => &u.field_types,
        Kind::Item => &u.items,
        Kind::Link => &u.links,
        Kind::EventSource => &u.event_sources,
        Kind::Event => &u.events,
    }
}

/// A definition as found, typed.
#[derive(Clone)]
enum Entry {
    FieldType(RawFieldType),
    Item(RawItem),
    /// Every rule of a link type.
    Links(Vec<RawLink>),
    EventSource(RawEventSource),
    Event(RawEvent),
}

impl Entry {
    fn value(&self) -> Value {
        let v = match self {
            Entry::Links(rules) => {
                let rule = |r: &RawLink| {
                    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
                    if let Some(o) = v.as_object_mut() {
                        o.remove("name");
                        o.retain(|_, x| !x.is_null());
                    }
                    v
                };
                return Value::Array(rules.iter().map(rule).collect());
            }
            Entry::FieldType(f) => serde_json::to_value(f),
            Entry::Item(i) => serde_json::to_value(i),
            Entry::EventSource(s) => serde_json::to_value(s),
            Entry::Event(e) => serde_json::to_value(e),
        };
        let mut v = v.unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            o.remove("from");
            o.retain(|_, x| !x.is_null());
        }
        v
    }

    /// The named field types it uses.
    fn field_types(&self) -> Vec<String> {
        let fields = match self {
            Entry::FieldType(_) | Entry::Links(_) => return Vec::new(),
            Entry::Item(i) => &i.fields,
            Entry::EventSource(s) => &s.fields,
            Entry::Event(e) => &e.fields,
        };
        (fields.iter())
            .filter_map(|f| match &f.kind {
                Some(RawTypeRef::Name(n)) if !BUILT_IN.contains(&n.as_str()) => Some(n.clone()),
                _ => None,
            })
            .collect()
    }
}

/// The built-in field types, which are nobody's: no model defines one of these names.
pub(super) const BUILT_IN: [&str; 9] = [
    "string", "int", "float", "bool", "url", "text", "markdown", "enum", "pattern",
];

/// A definition resolved: where it is defined, and the field types it brings.
struct Found {
    entry: Entry,
    home: String,
    with: Vec<(String, Found)>,
    own: Own,
}

/// What the opened project's entry with `from:` says of a definition.
#[derive(Default)]
struct Own {
    /// The definition without it; `None` when no such entry adds anything.
    theirs: Option<Entry>,
    fields_added: Vec<String>,
    key_type_here: Option<String>,
}

/// The definition of an item type without what is each project's own: where its items are
/// and what `create` writes there, and the names of the model's autolinks.
fn without_place(i: &mut RawItem) {
    i.files = OneOrMany::default();
    i.paths = OneOrMany::default();
    i.template = None;
    i.autolinks = None;
    for f in &mut i.fields {
        f.autolinks = None;
    }
}

/// The key field of an item type as written, as [`super::ItemType::key_field`] finds it;
/// `with` holds the field types its fields name.
fn raw_key(fields: &[RawField], with: &[(String, Found)]) -> Option<usize> {
    let listed = |f: &RawField| {
        let kind = match &f.kind {
            None => return false,
            Some(RawTypeRef::Inline(t)) => t.kind.as_str(),
            Some(RawTypeRef::Name(n)) => match with.iter().find(|(m, _)| m == n) {
                Some((_, found)) => match &found.entry {
                    Entry::FieldType(t) => t.kind.as_str(),
                    _ => "",
                },
                None => n.as_str(),
            },
        };
        kind == "enum" || kind == "bool"
    };
    let typed = |f: &RawField| f.unique && f.derive.is_none() && !listed(f);
    super::key_of(fields.iter().map(|f| (f.name.as_str(), typed(f))))
}

/// One step of the way to a definition: `project` has `kind` `name`.
#[derive(Clone, PartialEq, Eq)]
struct Step {
    project: String,
    kind: Kind,
    name: String,
}

struct Resolver<'a> {
    sources: &'a dyn Sources,
    own: String,
    /// The projects already found from a directory: (id, declaring directory).
    checked: std::collections::BTreeSet<(String, PathBuf)>,
    projects: BTreeMap<String, Result<Project, Why>>,
    notes: Vec<String>,
    /// The model files read, with the SHA-256 of their bytes.
    read: Vec<(PathBuf, String)>,
    /// What is wrong with an entry that adds to a definition, told beside the rest.
    problems: Vec<Error>,
}

impl Resolver<'_> {
    /// The project `decl` names, declared by `by` (whose directory declares it), read
    /// once per load; one id found at two directories is refused.
    fn load(&mut self, by: &str, by_dir: &Path, decl: &ExternalDecl) -> Result<(), Error> {
        if let Some(p) = self.projects.get(&decl.id) {
            let seen = !self.checked.insert((decl.id.clone(), by_dir.to_path_buf()));
            return match p {
                Err(why) => {
                    let why = why.clone();
                    Err(self.missing(by, by_dir, decl, why))
                }
                // The opened project is read as given, wherever another one finds it.
                Ok(_) if seen || decl.id == self.own => Ok(()),
                Ok(p) => {
                    // The same project, seen from another one: it must be the same checkout.
                    match self.sources.read(by_dir, decl) {
                        Ok(s) if same_dir(&s.dir, &p.dir) => Ok(()),
                        Ok(s) => {
                            let found = self.sources.found_through(by_dir, decl);
                            let by = (by, by_dir);
                            Err(two_checkouts(decl, &p.dir, by, &s.dir, found))
                        }
                        Err(_) => Ok(()),
                    }
                }
            };
        }
        let read = self.sources.read(by_dir, decl).and_then(|s| {
            let opts = serde_saphyr::options! { strict_booleans: true };
            let raw: RawModel =
                serde_saphyr::from_str_with_options(&s.text, opts).map_err(|e| {
                    let at = s.dir.join(&s.file).display().to_string();
                    let told = crate::scan::yaml_conflict::told(&at, &s.text);
                    Why::Broken(told.unwrap_or_else(|| format!("{at} is not valid: {e}")))
                })?;
            match raw.id.as_deref().map(str::trim) {
                Some(found) if found == decl.id => {}
                Some(found) => {
                    return Err(Why::Wrong(format!(
                        "{} holds project '{found}', not '{}'",
                        s.dir.display(),
                        decl.id
                    )));
                }
                None => {
                    let why = format!("the model in {} has no id", s.dir.display());
                    return Err(Why::Wrong(why));
                }
            }
            if let Some(n) = s.note {
                self.notes.push(n);
            }
            let sha256 = super::sha256_hex(s.text.as_bytes());
            self.read.push((s.dir.join(&s.file), sha256));
            Ok(Project::of(s.dir, &raw))
        });
        let failed = read.as_ref().err().cloned();
        self.checked.insert((decl.id.clone(), by_dir.to_path_buf()));
        self.projects.insert(decl.id.clone(), read);
        match failed {
            Some(why) => Err(self.missing(by, by_dir, decl, why)),
            None => Ok(()),
        }
    }

    /// The error of `decl`, which the project `by` in `by_dir` takes from, not read.
    fn missing(&self, by: &str, by_dir: &Path, decl: &ExternalDecl, why: Why) -> Error {
        let takes = match self.projects.get(by) {
            Some(Ok(p)) => p.takes_words(&decl.id),
            _ => String::new(),
        };
        let found = self.sources.found_through(by_dir, decl);
        Missing::new(decl, why, by_dir, takes, found).error()
    }

    /// The definition `kind` `name` of project `at`, followed to its home; `way` holds the
    /// steps that led here.
    fn resolve(
        &mut self,
        at: &str,
        kind: Kind,
        name: &str,
        way: &mut Vec<Step>,
    ) -> Result<Found, Error> {
        let step = Step {
            project: at.to_string(),
            kind,
            name: name.to_string(),
        };
        if way.contains(&step) {
            way.push(step);
            return Err(circle(way));
        }
        way.push(step);
        let r = self.resolve_step(at, kind, name, way);
        way.pop();
        r
    }

    fn resolve_step(
        &mut self,
        at: &str,
        kind: Kind,
        name: &str,
        way: &mut Vec<Step>,
    ) -> Result<Found, Error> {
        let p = match self.projects.get(at) {
            Some(Ok(p)) => p,
            _ => return Err(err!(Internal, "project '{at}' not read")),
        };
        let what = format!("{} '{name}'", kind.word());
        let entry = p.entry(kind, name);
        let elsewhere = match p.next(kind, name) {
            Some(elsewhere) => elsewhere,
            None => match entry.as_ref().and_then(entry_from) {
                Some(f) => {
                    return Err(err!(
                        Model,
                        "{at}: {} '{name}': from: '{f}' is not among its externals",
                        kind.key()
                    ));
                }
                None => None,
            },
        };
        let dir = p.dir.clone();
        match (entry, elsewhere) {
            (None, None) => {
                let mut names = p.names(kind);
                names.sort();
                Err(err!(
                    Model,
                    "{at} has no {what} (it has: {})",
                    if names.is_empty() {
                        "none".to_string()
                    } else {
                        names.join(", ")
                    }
                ))
            }
            (Some(e), None) => {
                let with = self.with(at, &e, way)?;
                let mut e = e;
                refs::mark(&mut e, at);
                if let Entry::Item(i) = &mut e {
                    without_place(i);
                }
                Ok(Found {
                    entry: e,
                    home: at.to_string(),
                    with,
                    own: Own::default(),
                })
            }
            (local, Some(d)) => {
                self.load(at, &dir, &d)?;
                let mut base = self.resolve(&d.id, kind, name, way)?;
                self.rename(at, &mut base.entry);
                match (local, &mut base.entry) {
                    // The rules a `from:` entry adds come first: where one of them and one
                    // of the source's both hold, the project's own reason is the one shown.
                    (Some(Entry::Event(add)), Entry::Event(ev)) => {
                        base.own.theirs = Some(Entry::Event(ev.clone()));
                        let theirs = std::mem::take(&mut ev.out_of_scope);
                        ev.out_of_scope = add.out_of_scope;
                        ev.out_of_scope.extend(theirs);
                    }
                    // Which runs it needs is each project's own to say.
                    (Some(Entry::EventSource(add)), Entry::EventSource(s))
                        if add.expect_each.is_some() =>
                    {
                        base.own.theirs = Some(Entry::EventSource(s.clone()));
                        s.expect_each = add.expect_each;
                    }
                    (Some(Entry::Item(add)), Entry::Item(_)) => {
                        self.adapt(at, &d.id, add, &mut base, way)?;
                    }
                    (Some(Entry::Links(add)), Entry::Links(rules)) => {
                        let mut add = Entry::Links(add);
                        refs::mark(&mut add, at);
                        if let Entry::Links(add) = add {
                            rules.extend(add);
                        }
                    }
                    _ => {}
                }
                Ok(base)
            }
        }
    }

    /// Add what the entry `add` of project `at` says to the item type `base`, taken from
    /// `from`: its fields with new names, the type of the key field, and, in the opened
    /// project, where its items are.
    fn adapt(
        &mut self,
        at: &str,
        from: &str,
        add: RawItem,
        base: &mut Found,
        way: &mut Vec<Step>,
    ) -> Result<(), Error> {
        let Entry::Item(item) = &mut base.entry else {
            return Ok(());
        };
        let key = raw_key(&item.fields, &base.with);
        let mut theirs = item.clone();
        let mut own = Own::default();
        let what = match at == self.own {
            true => format!("items '{}'", add.name),
            false => format!("{at}: items '{}'", add.name),
        };
        let mut added: Vec<RawField> = Vec::new();
        for f in &add.fields {
            let Some(k) = item.fields.iter().position(|x| x.name == f.name) else {
                if let Some(k) = key
                    && f.name == "key"
                    && f.unique
                    && f.derive.is_none()
                {
                    self.problems.push(err!(
                        Model,
                        "{what} field 'key': it would be the item's key in place of {from}'s '{}'; give it another name",
                        item.fields[k].name
                    ));
                    continue;
                }
                own.fields_added.push(f.name.clone());
                added.push(f.clone());
                continue;
            };
            if Some(k) != key {
                self.problems.push(err!(
                    Model,
                    "{what} field '{}': {from}'s type has it; remove it here: fields added need new names, and of the type's own fields only the key can be given another type{}",
                    f.name,
                    key.map_or(String::new(), |k| format!(" ('{}')", item.fields[k].name))
                ));
                continue;
            }
            let only_type = f.kind.is_some()
                && !(f.required || f.unique || f.show || f.multiple)
                && f.suspect.is_none()
                && f.derive.is_none()
                && f.label.is_none()
                && f.autolinks.is_none()
                && f.role.is_none()
                && !f.with_results;
            if !only_type {
                self.problems.push(err!(
                    Model,
                    "{what} field '{}': give only name and type; the rest of the key (required, unique, show, label, …) is {from}'s",
                    f.name
                ));
                continue;
            }
            if own.key_type_here.is_some() {
                self.problems
                    .push(err!(Model, "{what}: field '{}' is defined twice", f.name));
                continue;
            }
            // A named type is this project's: read as it writes it.
            let mut types = Vec::new();
            if let Some(RawTypeRef::Name(n)) = &f.kind
                && (self.projects.get(at)).is_some_and(|p| {
                    p.as_ref()
                        .is_ok_and(|p| p.next(Kind::FieldType, n).is_some())
                })
            {
                let t = self.resolve(at, Kind::FieldType, n, way)?;
                types.push((n.clone(), t));
            }
            let retyped = RawField {
                kind: f.kind.clone(),
                ..item.fields[k].clone()
            };
            if raw_key(&[retyped], &types).is_none() {
                self.problems.push(err!(
                    Model,
                    "{what} field '{}': an enum or a bool cannot be a key; give a string, a pattern or an int",
                    f.name
                ));
                continue;
            }
            item.fields[k].kind = f.kind.clone();
            theirs.fields[k].kind = None;
            own.key_type_here = Some(f.name.clone());
        }
        // The type of the key given here takes the place of the source's, which then does
        // not come along unless another field uses it.
        let used = Entry::Item(theirs.clone()).field_types();
        base.with.retain(|(n, _)| used.contains(n));
        item.fields.extend(added);
        if at == self.own {
            item.files = add.files;
            item.paths = add.paths;
            item.template = add.template;
            item.autolinks = add.autolinks;
            own.theirs = Some(Entry::Item(theirs));
            base.own = own;
            return Ok(());
        }
        // Taken on through this project: what it adds comes with its field types.
        let more = Entry::Item(RawItem {
            fields: add.fields,
            ..item.clone()
        });
        without_place(item);
        for (n, f) in self.with(at, &more, way)? {
            if !base.with.iter().any(|(m, x)| *m == n && x.home == f.home) {
                base.with.push((n, f));
            }
        }
        Ok(())
    }

    /// The field types `e`, defined in `at`, uses.
    fn with(
        &mut self,
        at: &str,
        e: &Entry,
        way: &mut Vec<Step>,
    ) -> Result<Vec<(String, Found)>, Error> {
        let mut out = Vec::new();
        for n in e.field_types() {
            if out.iter().any(|(m, _)| *m == n) {
                continue;
            }
            let f = self.resolve(at, Kind::FieldType, &n, way)?;
            out.push((n, f));
        }
        Ok(out)
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b
        || match (crate::store::canonical(a), crate::store::canonical(b)) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

fn entry_from(e: &Entry) -> Option<String> {
    match e {
        Entry::FieldType(f) => f.from.clone(),
        Entry::Item(i) => i.from.clone(),
        // A rule's `from` names item types.
        Entry::Links(_) => None,
        Entry::EventSource(s) => s.from.clone(),
        Entry::Event(ev) => ev.from.clone(),
    }
    .map(|f| f.trim().to_string())
}

/// The error of a way that leads back to where it started, naming each step.
fn circle(way: &[Step]) -> Error {
    let last = way.last().cloned();
    let start = way
        .iter()
        .position(|s| Some(s) == last.as_ref())
        .unwrap_or(0);
    let steps = &way[start..];
    let mut text = format!(
        "{} '{}' leads back to itself: {}",
        steps[0].kind.word(),
        steps[0].name,
        steps[0].project
    );
    for s in &steps[1..] {
        text.push_str(&format!(" takes it from {}, which", s.project));
    }
    let text = text.trim_end_matches(", which").to_string();
    err!(Model, "{text}; define it in one of them")
}

/// Whether the model takes anything, so that nothing more is read when it does not.
fn takes_any(raw: &RawModel) -> bool {
    raw.externals.iter().any(|e| e.uses.is_some())
        || raw.field_types.iter().any(|f| f.from.is_some())
        || raw.event_sources.iter().any(|s| s.from.is_some())
        || raw.events.iter().any(|e| e.from.is_some())
        || raw.items.iter().any(|i| i.from.is_some())
}

/// Whether the model in `text` takes anything from another project, read without checking
/// it; `None` for one that does not parse.
pub fn takes(text: &str) -> Option<bool> {
    let opts = serde_saphyr::options! { strict_booleans: true };
    serde_saphyr::from_str_with_options::<RawModel>(text, opts)
        .ok()
        .map(|raw| takes_any(&raw))
}

/// What a model says of itself and of other projects, read without checking it: for a project
/// that cannot be opened since one it needs is missing ([`crate::api::projects`]).
#[derive(Debug, Clone)]
pub struct AsWritten {
    pub id: Option<String>,
    pub name: Option<String>,
    pub vcs: Option<crate::vcs::VcsKind>,
    pub externals: Vec<ExternalDecl>,
}

/// The model in `text` as written; `None` for one that does not parse.
pub fn as_written(text: &str) -> Option<AsWritten> {
    let opts = serde_saphyr::options! { strict_booleans: true };
    let raw = serde_saphyr::from_str_with_options::<RawModel>(text, opts).ok()?;
    Some(AsWritten {
        id: raw.id.as_deref().map(|i| i.trim().to_string()),
        name: raw.name.clone(),
        vcs: (raw.vcs.as_deref()).and_then(|v| crate::vcs::VcsKind::parse(v.trim()).ok().flatten()),
        externals: raw.externals.iter().map(|e| decl_of(e).0).collect(),
    })
}

/// What [`take`] gives: the definitions taken and what the readers said about them.
#[derive(Debug, Default, Clone)]
pub struct Took {
    pub taken: Vec<Taken>,
    pub notes: Vec<String>,
    /// The model files read, with the SHA-256 of their bytes ([`Model::sources`]).
    pub sources: Vec<(PathBuf, String)>,
}

impl Took {
    pub(super) fn find(&self, kind: Kind, name: &str) -> Option<&Taken> {
        (self.taken.iter()).find(|t| t.kind == kind && t.name == name)
    }

    /// What a message about a definition says after its name when it is another project's
    /// (` (taken from acme/pump)`), whose model has the text; else nothing.
    pub(super) fn origin(&self, kind: Kind, name: &str) -> String {
        self.find(kind, name)
            .map_or(String::new(), |t| format!(" (taken from {})", t.from))
    }
}

/// The error of a taken link type none of whose rules starts at an item type of this model;
/// `missing`: the types they start at, with their projects; `whose` as for [`refs::links`].
fn starts_nowhere(
    name: &str,
    from: &str,
    missing: &[(String, String)],
    whose: &dyn Fn(&str) -> Option<String>,
) -> Error {
    let types: Vec<&str> = missing.iter().map(|(_, t)| t.as_str()).collect();
    let types = types.join(", ");
    if let Some((p, t, w)) = (missing.iter()).find_map(|(p, t)| Some((p, t, whose(t)?))) {
        let what = match w.starts_with("taken") {
            true => w,
            false => format!("{w} item type"),
        };
        return err!(
            Model,
            "link type '{name}' taken from {from}: its rules start at {types}, and '{t}' here is {what}; take {p}'s instead, or write the rule here"
        );
    }
    let mut takes: Vec<(&str, Vec<&str>)> = Vec::new();
    for (p, t) in missing {
        match takes.iter_mut().find(|(q, _)| q == p) {
            Some((_, l)) => l.push(t),
            None => takes.push((p, vec![t])),
        }
    }
    let takes: Vec<String> = (takes.iter())
        .map(|(p, l)| {
            format!(
                "`uses: {{items: [{}]}}` under externals '{p}'",
                l.join(", ")
            )
        })
        .collect();
    err!(
        Model,
        "link type '{name}' taken from {from}: its rules start at {types}, which this model does not take; take one too ({})",
        takes.join(", or ")
    )
}

/// The error of a definition that names the link type `l` of project `p`, which the model does
/// not take; `what` says where, and `take` how to take it.
fn not_taken(raw: &RawModel, what: &str, p: &str, l: &str, take: &str) -> Error {
    match raw.links.iter().any(|x| x.name == l) {
        true => err!(
            Model,
            "{what}, and '{l}' here is this model's own link type; take {p}'s {take}: rules written here under its name add to it"
        ),
        false => err!(
            Model,
            "{what}, which this model does not have; take it too {take}"
        ),
    }
}

/// Put the definitions `raw` takes from other projects into it, read through `sources`
/// from the projects its externals name; `root` is the model's directory. Every problem is
/// returned, none applied half, with the names of the field types not taken.
pub(super) fn take(
    raw: &mut RawModel,
    root: &Path,
    sources: &dyn Sources,
) -> Result<Took, (Vec<Error>, Vec<String>)> {
    if !takes_any(raw) {
        return Ok(Took::default());
    }
    take_all(raw, root, sources).map_err(|errors| {
        // A field type that could not be taken: the fields that use it would only say
        // again that it is unknown.
        // So is every name the model takes, and every field type it uses and does not
        // define itself: it may have come with a definition that was not taken.
        let mut names: Vec<String> = (raw.externals.iter())
            .filter_map(|e| e.uses.as_ref())
            .flat_map(|u| Kind::ALL.into_iter().flat_map(|k| uses_of(u, k).to_vec()))
            .chain(
                (raw.field_types.iter())
                    .filter(|f| f.from.is_some())
                    .filter_map(|f| f.name.clone()),
            )
            .chain(
                (raw.event_sources.iter())
                    .filter(|x| x.from.is_some())
                    .map(|x| x.name.clone()),
            )
            .chain(
                (raw.events.iter())
                    .filter(|x| x.from.is_some())
                    .map(|x| x.name.clone()),
            )
            .collect();
        let local: Vec<&str> = (raw.field_types.iter())
            .filter(|f| f.from.is_none())
            .filter_map(|f| f.name.as_deref())
            .collect();
        let fields = (raw.items.iter().flat_map(|i| &i.fields))
            .chain(raw.event_sources.iter().flat_map(|x| &x.fields))
            .chain(raw.events.iter().flat_map(|x| &x.fields))
            .chain(raw.documents.iter().flat_map(|d| &d.fields));
        for f in fields {
            if let Some(RawTypeRef::Name(n)) = &f.kind
                && !BUILT_IN.contains(&n.as_str())
                && !local.contains(&n.as_str())
            {
                names.push(n.clone());
            }
        }
        // The entries that name another project would only add errors of their own.
        names.extend(
            (raw.items.iter())
                .filter(|i| i.from.is_some())
                .map(|i| i.name.clone()),
        );
        raw.items.retain(|i| i.from.is_none());
        raw.field_types.retain(|f| f.from.is_none());
        raw.event_sources.retain(|x| x.from.is_none());
        raw.events.retain(|x| x.from.is_none());
        (errors, names)
    })
}

fn take_all(raw: &mut RawModel, root: &Path, sources: &dyn Sources) -> Result<Took, Vec<Error>> {
    let mut errors: Vec<Error> = Vec::new();
    let Some(own) = raw.id.as_deref().map(str::trim).map(str::to_string) else {
        errors.push(err!(
            Model,
            "a model that takes definitions from other projects needs an id of its own; add `id: …`"
        ));
        return Err(errors);
    };
    // What the model's own entries may say besides `name` and `from`.
    for f in raw.field_types.iter().filter(|f| f.from.is_some()) {
        let extra = !f.kind.is_empty()
            || f.values.is_some()
            || f.done.is_some()
            || f.min.is_some()
            || f.max.is_some()
            || f.regex.is_some()
            || f.display.is_some()
            || f.labels.is_some();
        if extra {
            errors.push(err!(
                Model,
                "field_types '{}': taken from {}: give only name and from (a field type is taken as it is)",
                f.name.as_deref().unwrap_or("?"),
                f.from.as_deref().unwrap_or_default()
            ));
        }
    }
    for i in raw.items.iter().filter(|i| i.from.is_some()) {
        let extra = i.title.is_some()
            || i.required_words.is_some()
            || i.forbidden_words.is_some()
            || i.required_paragraphs.is_some()
            || i.one_requirement
            || i.selection
            || i.test_function;
        if extra {
            errors.push(err!(
                Model,
                "items '{}': taken from {}: give only name, from, fields, files, paths, template and autolinks (its title, wording rules, selection and test_function are taken as they are)",
                i.name,
                i.from.as_deref().unwrap_or_default()
            ));
        }
    }
    for s in raw.event_sources.iter().filter(|s| s.from.is_some()) {
        if s.default_event.is_some() || !s.fields.is_empty() {
            errors.push(err!(
                Model,
                "event_sources '{}': taken from {}: give only name, from and expect_each (its fields are taken as they are)",
                s.name,
                s.from.as_deref().unwrap_or_default()
            ));
        }
    }
    for e in raw.events.iter().filter(|e| e.from.is_some()) {
        let extra = e.label.is_some()
            || !e.sources.clone().into_vec().is_empty()
            || !e.targets.clone().into_vec().is_empty()
            || !e.fields.is_empty()
            || e.outcome.is_some();
        if extra {
            errors.push(err!(
                Model,
                "events '{}': taken from {}: give only name, from and out_of_scope (rules added to its own)",
                e.name,
                e.from.as_deref().unwrap_or_default()
            ));
        }
    }

    let mut r = Resolver {
        sources,
        own: own.clone(),
        checked: Default::default(),
        projects: BTreeMap::new(),
        notes: Vec::new(),
        read: Vec::new(),
        problems: Vec::new(),
    };
    r.projects
        .insert(own.clone(), Ok(Project::of(root.to_path_buf(), raw)));

    // What the model takes, in its order: (kind, name, external, how).
    let mut wanted: Vec<(Kind, String, String, How)> = Vec::new();
    for e in &raw.externals {
        let Some(u) = &e.uses else { continue };
        for kind in Kind::ALL {
            for n in uses_of(u, kind) {
                wanted.push((
                    kind,
                    n.trim().to_string(),
                    e.id.trim().to_string(),
                    How::Uses,
                ));
            }
        }
    }
    let entries: Vec<(Kind, String, String)> = (raw.field_types.iter())
        .filter_map(|f| Some((Kind::FieldType, f.name.clone()?, f.from.clone()?)))
        .chain(
            (raw.items.iter()).filter_map(|i| Some((Kind::Item, i.name.clone(), i.from.clone()?))),
        )
        .chain(
            (raw.event_sources.iter())
                .filter_map(|s| Some((Kind::EventSource, s.name.clone(), s.from.clone()?))),
        )
        .chain(
            (raw.events.iter())
                .filter_map(|e| Some((Kind::Event, e.name.clone(), e.from.clone()?))),
        )
        .collect();
    for (kind, name, from) in entries {
        if let Some((_, _, x, _)) = wanted.iter().find(|(k, n, _, _)| *k == kind && *n == name) {
            errors.push(err!(
                Model,
                "{} '{name}': taken with `from: {from}` and under externals '{x}': uses; keep one of them",
                kind.key()
            ));
            continue;
        }
        wanted.push((kind, name, from.trim().to_string(), How::From));
    }
    // By kind, so that what a link type names has been looked for before it.
    wanted.sort_by_key(|(kind, ..)| *kind);
    let mut failed: Vec<(Kind, String)> = Vec::new();

    // Resolve each, through the model's own entry (so that `from:` additions count).
    let mut out: Vec<(Taken, Entry)> = Vec::new();
    fn add(out: &mut Vec<(Taken, Entry)>, t: Taken, e: Entry, errors: &mut Vec<Error>) {
        match out
            .iter_mut()
            .find(|(o, _)| o.kind == t.kind && o.name == t.name)
        {
            None => out.push((t, e)),
            Some((o, _)) if o.home == t.home && o.value == t.value => {
                let more = if matches!(o.how, How::With(_)) && !matches!(t.how, How::With(_)) {
                    o.how = t.how;
                    std::mem::replace(&mut o.from, t.from)
                } else {
                    t.from
                };
                if o.from != more && !o.also.contains(&more) {
                    o.also.push(more);
                }
                o.also.retain(|a| *a != o.from);
            }
            Some((o, _)) if o.from == t.from => errors.push(err!(
                Model,
                "{} '{}' is taken twice from {}, and they differ; take it once",
                t.kind.word(),
                t.name,
                t.from
            )),
            Some((o, _)) => errors.push(err!(
                Model,
                "{} '{}' is taken twice, through {} and through {}, and they differ (one of them adds to it, or they have it from different projects); take it once",
                t.kind.word(),
                t.name,
                o.from,
                t.from
            )),
        }
    }
    for (kind, name, from, how) in wanted {
        if !raw.externals.iter().any(|e| e.id.trim() == from) {
            errors.push(err!(
                Model,
                "{} '{name}': from: '{from}' is not among externals; add it there (`externals: [{{id: {from}, path: …}}]`)",
                kind.key()
            ));
            continue;
        }
        let mut way = Vec::new();
        let found = match how {
            How::From => r.resolve(&own, kind, &name, &mut way),
            _ => {
                let decl = (raw.externals.iter())
                    .find(|e| e.id.trim() == from)
                    .map(|e| decl_of(e).0)
                    .unwrap_or_else(|| ExternalDecl {
                        id: from.clone(),
                        path: None,
                        url: None,
                        version: None,
                        readonly: false,
                    });
                way.push(Step {
                    project: own.clone(),
                    kind,
                    name: name.clone(),
                });
                match r.load(&own, root, &decl) {
                    Err(e) => Err(e),
                    Ok(()) => r.resolve(&from, kind, &name, &mut way),
                }
            }
        };
        let found = match found {
            Ok(f) => f,
            Err(e) => {
                let ids = |e: &Error| e.missing.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
                let said = |x: &Error| match e.missing.is_empty() {
                    true => x.message == e.message,
                    // One project missing is one error, whoever takes from it.
                    false => ids(x) == ids(&e),
                };
                if !errors.iter().any(said) {
                    errors.push(e);
                }
                failed.push((kind, name));
                continue;
            }
        };
        let mut stack = vec![(found, how, from.clone())];
        while let Some((f, how, by)) = stack.pop() {
            let Found {
                mut entry,
                home,
                with,
                own: mine,
            } = f;
            // A field type that came with a definition from the project itself: it is
            // already here.
            if home == own && matches!(how, How::With(_)) {
                continue;
            }
            r.rename(&own, &mut entry);
            let mut left_out = Vec::new();
            if let Entry::Links(rules) = &mut entry {
                // Item types are read before link types.
                let whose = |n: &str| {
                    let written = |i: &RawItem| i.name == n && i.from.is_none();
                    if raw.items.iter().any(written) {
                        return Some("this model's own".to_string());
                    }
                    (out.iter())
                        .find(|(t, _)| t.kind == Kind::Item && t.name == n)
                        .map(|(t, _)| format!("taken from {}", t.from))
                };
                let read = refs::links(std::mem::take(rules), &own, &whose);
                if read.rules.is_empty() {
                    // Where the type itself could not be taken, that is the error.
                    if !(read.missing.iter())
                        .any(|(_, t)| failed.contains(&(Kind::Item, t.clone())))
                    {
                        errors.push(starts_nowhere(&name, &by, &read.missing, &whose));
                    }
                    failed.push((Kind::Link, name.clone()));
                    continue;
                }
                for (how, p, l) in read.other {
                    if failed.contains(&(Kind::Link, l.clone())) {
                        continue;
                    }
                    let what = format!("link type '{name}' taken from {by}: {how} '{l}'");
                    let take = format!("(`uses: {{links: [{l}]}}` under externals '{p}')");
                    errors.push(not_taken(raw, &what, &p, &l, &take));
                }
                *rules = read.rules;
                left_out = read.left_out;
            }
            if let Entry::Event(ev) = &mut entry {
                for (p, l) in refs::event(ev, &own) {
                    if failed.contains(&(Kind::Link, l.clone())) {
                        continue;
                    }
                    let what = format!(
                        "event type '{name}' taken from {by} judges this project's items through '{l}'"
                    );
                    let take = format!("(`uses: {{links: [{l}]}}` under externals '{p}')");
                    errors.push(not_taken(raw, &what, &p, &l, &take));
                }
            }
            // Of an entry of a project on the way, only what the opened one's says is own.
            let mine = match how {
                How::From => mine,
                _ => Own::default(),
            };
            let value = entry.value();
            let theirs = match mine.theirs {
                None => value.clone(),
                Some(mut t) => {
                    if let Entry::Event(ev) = &mut t {
                        refs::event(ev, &own);
                    }
                    t.value()
                }
            };
            let t = Taken {
                kind: match &entry {
                    Entry::FieldType(_) => Kind::FieldType,
                    Entry::Item(_) => Kind::Item,
                    Entry::Links(_) => Kind::Link,
                    Entry::EventSource(_) => Kind::EventSource,
                    Entry::Event(_) => Kind::Event,
                },
                name: match &entry {
                    Entry::FieldType(x) => x.name.clone().unwrap_or_default(),
                    Entry::Item(x) => x.name.clone(),
                    Entry::Links(_) => name.clone(),
                    Entry::EventSource(x) => x.name.clone(),
                    Entry::Event(x) => x.name.clone(),
                },
                from: by.clone(),
                also: Vec::new(),
                home: home.clone(),
                how,
                value,
                theirs,
                fields_added: mine.fields_added,
                key_type_here: mine.key_type_here,
                left_out,
            };
            let label = format!("{} '{}'", t.kind.word(), t.name);
            add(&mut out, t, entry, &mut errors);
            for (_, w) in with {
                stack.push((w, How::With(label.clone()), by.clone()));
            }
        }
    }

    errors.append(&mut r.problems);

    // A taken name the model defines itself.
    for (t, _) in &out {
        let here = match t.kind {
            Kind::FieldType => raw
                .field_types
                .iter()
                .any(|f| f.name.as_deref() == Some(&t.name) && f.from.is_none()),
            Kind::Item => raw
                .items
                .iter()
                .any(|i| i.name == t.name && i.from.is_none()),
            // Rules of one name add up.
            Kind::Link => false,
            Kind::EventSource => raw
                .event_sources
                .iter()
                .any(|s| s.name == t.name && s.from.is_none()),
            Kind::Event => raw
                .events
                .iter()
                .any(|e| e.name == t.name && e.from.is_none()),
        };
        if here {
            let how = match &t.how {
                How::With(w) => format!(" (with {w})"),
                _ => String::new(),
            };
            errors.push(err!(
                Model,
                "{} '{}' is defined here and taken from {}{how}; remove one of them",
                t.kind.key(),
                t.name,
                t.from
            ));
        }
    }
    // What a taken definition names that this model must have too: the projects of its
    // item types and links, its event sources and default event.
    let listed = |p: &str| p == own || raw.externals.iter().any(|e| e.id.trim() == p);
    let has = |kind: Kind, n: &str| {
        out.iter().any(|(t, _)| t.kind == kind && t.name == n)
            || match kind {
                Kind::EventSource => raw.event_sources.iter().any(|x| x.name == n),
                Kind::Event => raw.events.iter().any(|x| x.name == n),
                Kind::FieldType | Kind::Item | Kind::Link => true,
            }
    };
    for (t, e) in &out {
        let what = format!("{} '{}' taken from {}", t.kind.word(), t.name, t.from);
        match e {
            Entry::Event(ev) => {
                let named = (ev.targets.clone().into_vec().into_iter())
                    .chain(ev.outcome.iter().flat_map(|o| o.through.clone().into_vec()));
                for q in named {
                    if let Some((p, _)) = super::split_qualified(&q)
                        && !listed(p)
                    {
                        errors.push(err!(
                            Model,
                            "{what} names {q}, of project '{p}', which this model does not list; add it under externals (`externals: [{{id: {p}, path: …}}]`)"
                        ));
                    }
                }
                for s in ev.sources.clone().into_vec() {
                    if !has(Kind::EventSource, &s) {
                        errors.push(err!(
                            Model,
                            "{what} is made by event source '{s}', which this model does not have; take it too (`uses: {{event_sources: [{s}]}}` under externals '{}')",
                            t.from
                        ));
                    }
                }
            }
            Entry::EventSource(x) => {
                if let Some(d) = &x.default_event
                    && !has(Kind::Event, d)
                {
                    errors.push(err!(
                        Model,
                        "{what} has default_event '{d}', which this model does not have; take it too (`uses: {{events: [{d}]}}` under externals '{}')",
                        t.from
                    ));
                }
            }
            Entry::Links(rules) => {
                for l in rules {
                    for q in l.to.clone().into_vec() {
                        if let Some((p, _)) = super::split_qualified(&q)
                            && !listed(p)
                        {
                            errors.push(err!(
                                Model,
                                "{what} names {q}, of project '{p}', which this model does not list; add it under externals (`externals: [{{id: {p}, path: …}}]`)"
                            ));
                        }
                    }
                }
                let direction = |l: &RawLink| l.direction.clone().unwrap_or("up".into());
                let theirs: Vec<String> = rules.iter().map(direction).collect();
                for l in raw.links.iter().filter(|l| l.name == t.name) {
                    let d = direction(l);
                    if !theirs.contains(&d) {
                        errors.push(err!(
                            Model,
                            "links '{}': direction {d}, but {}'s is {}; one name has one direction: write `direction: {}`",
                            t.name,
                            t.from,
                            theirs[0],
                            theirs[0]
                        ));
                    }
                }
            }
            Entry::FieldType(_) | Entry::Item(_) => {}
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    // Into the raw model: an entry with `from:` replaced where it is, the rest appended.
    for (t, e) in &out {
        match e.clone() {
            Entry::FieldType(mut f) => {
                f.from = None;
                match raw
                    .field_types
                    .iter_mut()
                    .find(|x| x.name.as_deref() == Some(&t.name))
                {
                    Some(x) => *x = f,
                    None => raw.field_types.push(f),
                }
            }
            Entry::Item(mut i) => {
                i.from = None;
                match raw.items.iter_mut().find(|x| x.name == t.name) {
                    Some(x) => *x = i,
                    None => raw.items.push(i),
                }
            }
            // Before the model's own rules of the name: the first says its direction.
            Entry::Links(rules) => {
                let at = (raw.links.iter())
                    .position(|x| x.name == t.name)
                    .unwrap_or(raw.links.len());
                raw.links.splice(at..at, rules);
            }
            Entry::EventSource(mut s) => {
                s.from = None;
                match raw.event_sources.iter_mut().find(|x| x.name == t.name) {
                    Some(x) => *x = s,
                    None => raw.event_sources.push(s),
                }
            }
            Entry::Event(mut ev) => {
                ev.from = None;
                match raw.events.iter_mut().find(|x| x.name == t.name) {
                    Some(x) => *x = ev,
                    None => raw.events.push(ev),
                }
            }
        }
    }
    let mut taken: Vec<Taken> = out.into_iter().map(|(t, _)| t).collect();
    taken.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    let mut notes = r.notes;
    notes.sort();
    notes.dedup();
    Ok(Took {
        taken,
        notes,
        sources: r.read,
    })
}

/// Whether note `n` says that definitions were taken from a project as it is now
/// ([`AtRevision`]).
pub fn as_it_is_now(n: &str) -> bool {
    n.starts_with("the definitions taken from ") && n.contains(" are as it is now: ")
}

/// `notes` with the note that definitions are taken from a project as it is now left out
/// where a note of that project's own says it is taken as it is now: said once.
pub fn said_once(notes: &mut Vec<String>) {
    let ids: Vec<String> = (notes.iter())
        .filter(|n| n.contains("it is taken as it is now"))
        .filter_map(|n| {
            n.strip_prefix("project '")?
                .split_once("':")
                .map(|(id, _)| id.to_string())
        })
        .collect();
    notes.retain(|n| {
        !ids.iter()
            .any(|id| n.starts_with(&format!("the definitions taken from {id} are as it is now")))
    });
}

/// The changes between the definitions two versions of a model take, one line each, as
/// [`super::model_changes`] writes them: `events[testrun] (from tyr/p).outcome.fail: …`.
/// What the model itself adds to a definition is left out: it is in its file, whose changes
/// say so.
pub fn taken_changes(old: &[Taken], new: &[Taken]) -> Vec<String> {
    let mut out = Vec::new();
    let key = |t: &Taken| format!("{}[{}] (from {})", t.kind.key(), t.name, t.home);
    for t in new {
        match old.iter().find(|o| o.kind == t.kind && o.name == t.name) {
            None => out.push(format!("{}: taken", key(t))),
            Some(o) if o.home != t.home => out.push(format!(
                "{}[{}]: from {} → {}",
                t.kind.key(),
                t.name,
                o.home,
                t.home
            )),
            Some(o) => {
                let mut lines = Vec::new();
                match (&o.theirs, &t.theirs) {
                    // The rules of a link type.
                    (Value::Array(a), Value::Array(b)) => super::changes::entries(
                        |at| match at {
                            None => key(t),
                            Some(i) => format!("{}[#{}]", key(t), i + 1),
                        },
                        a,
                        b,
                        &mut lines,
                    ),
                    (a, b) => super::changes::walk(&key(t), a, b, &mut lines),
                }
                out.extend(lines);
            }
        }
    }
    for o in old {
        if !new.iter().any(|t| t.kind == o.kind && t.name == o.name) {
            out.push(format!("{}: no longer taken", key(o)));
        }
    }
    out
}

#[cfg(test)]
mod tests;
