//! Definitions a model takes from other projects (ADR 0048): field types, event sources and
//! event types listed under an external's `uses:`, or named with `from:` on their entry.
//!
//! They are taken live, every time the model is read, from the other project's model file
//! alone (not a scan, not its externals): [`take`] puts them into the raw model before it is
//! checked, so everything after sees one model. A definition the other project takes in
//! turn is followed to where it is defined, one definition at a time, so projects may list
//! each other as externals; only a definition whose way leads back to itself is refused.
//! Field types a taken definition uses come with it; the item types and links it names are
//! the home project's (`test` reads `tyr/platform:test`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::raw::{
    OneOrMany, RawEvent, RawEventSource, RawExternal, RawFieldType, RawModel, RawTypeRef,
};
use super::{ExternalDecl, MODEL_NAMES};
use crate::resolver::{self, Locations};
use crate::{Error, err};

/// The kinds of definition a model can take from another project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    FieldType,
    EventSource,
    Event,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::FieldType, Kind::EventSource, Kind::Event];

    /// The model's key for the kind: `field_types`, `event_sources`, `events`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::FieldType => "field_types",
            Kind::EventSource => "event_sources",
            Kind::Event => "events",
        }
    }

    /// The kind in words: `field type`, `event source`, `event type`.
    pub fn word(self) -> &'static str {
        match self {
            Kind::FieldType => "field type",
            Kind::EventSource => "event source",
            Kind::Event => "event type",
        }
    }

    /// The plural in words, for lists.
    pub fn words(self) -> &'static str {
        match self {
            Kind::FieldType => "field types",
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
    /// The definition as taken, additions included, as the model would write it. `diff` and
    /// `log` compare it without this model's own (`added`).
    #[serde(skip)]
    pub value: Value,
    /// How many `out_of_scope` rules of `value` this model's own entry adds; they come
    /// first.
    #[serde(skip)]
    pub added: usize,
}

impl Taken {
    /// Every external it comes through, `from` first.
    pub fn through(&self) -> Vec<&str> {
        std::iter::once(&self.from)
            .chain(&self.also)
            .map(String::as_str)
            .collect()
    }

    /// The definition without what this model adds to it.
    fn theirs(&self) -> Value {
        let mut v = self.value.clone();
        if let Some(rules) = v.get_mut("out_of_scope").and_then(Value::as_array_mut) {
            rules.drain(..self.added.min(rules.len()));
        }
        v
    }
}

/// A source project's model as read.
pub struct SourceText {
    /// The project's directory.
    pub dir: PathBuf,
    /// Its model file's name in `dir`.
    pub file: String,
    pub text: String,
    /// What a reader of an old version says about it ("as it is now"), if anything.
    pub note: Option<String>,
}

/// Where the models of the projects that definitions are taken from are read.
pub trait Sources {
    /// The model of the project `decl` names, as declared by the model in
    /// `declaring_root`; the error says what is wrong and where tyr looked.
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String>;
}

/// The model files read in one load, by path, so that a project read for its definitions
/// and then loaded as an external is read once. Kept for that load only.
#[derive(Clone, Default)]
pub struct Texts(std::rc::Rc<std::cell::RefCell<BTreeMap<PathBuf, String>>>);

#[cfg(test)]
thread_local! {
    /// The model files read from disk on this thread, for a test to count.
    pub(super) static READ: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Texts {
    /// The text of the model file `file`, from disk the first time.
    pub fn read(&self, file: &Path) -> std::io::Result<String> {
        if let Some(t) = self.0.borrow().get(file) {
            return Ok(t.clone());
        }
        #[cfg(test)]
        READ.with(|r| r.borrow_mut().push(file.to_path_buf()));
        let text = crate::store::read_string(file)?;
        self.0.borrow_mut().insert(file.to_path_buf(), text.clone());
        Ok(text)
    }
}

/// The projects as they are on disk now, found as externals are ([`resolver::locate`]).
pub struct Live {
    pub locations: Locations,
    pub texts: Texts,
}

impl Live {
    /// With the locations of this process ([`resolver::default_locations`]).
    pub fn process() -> Live {
        Live {
            locations: resolver::default_locations(),
            texts: Texts::default(),
        }
    }
}

impl Sources for Live {
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String> {
        let located = resolver::locate(declaring_root, declaring_root, decl, &self.locations)
            .map_err(|e| e.message)?;
        let Some(at) = located else {
            return Err(not_found(declaring_root, decl, &self.locations));
        };
        let (file, text) = model_text(&at.path, &self.texts)
            .map_err(|why| format!("{why} (found through {})", at.source.describe()))?;
        Ok(SourceText {
            dir: at.path,
            file,
            text,
            note: None,
        })
    }
}

/// A history and the source projects in the same repository, found and opened once however
/// many of its versions are read ([`AtRevision`]).
pub struct Repositories<'a> {
    pub vcs: &'a dyn crate::vcs::Vcs,
    live: Live,
    /// The repository of `vcs`, asked when a source is read first: it runs the version
    /// control.
    own: std::cell::OnceCell<Option<PathBuf>>,
    /// By a source's directory: how to read it at a revision, when it is in the repository
    /// of `vcs`.
    opened: std::cell::RefCell<BTreeMap<PathBuf, Option<SourceVcs>>>,
}

type SourceVcs = std::rc::Rc<dyn crate::vcs::Vcs>;

impl<'a> Repositories<'a> {
    pub fn new(vcs: &'a dyn crate::vcs::Vcs) -> Repositories<'a> {
        Repositories {
            vcs,
            live: Live::process(),
            own: std::cell::OnceCell::new(),
            opened: Default::default(),
        }
    }

    /// The version control of the source in `dir`, when it is in this repository.
    fn same(&self, dir: &Path) -> Option<SourceVcs> {
        if let Some(v) = self.opened.borrow().get(dir) {
            return v.clone();
        }
        let found = crate::vcs::git_at(dir)
            .filter(|g| {
                let own = self.own.get_or_init(|| self.vcs.repository());
                own.is_some() && g.repository() == *own
            })
            .map(SourceVcs::from);
        (self.opened.borrow_mut()).insert(dir.to_path_buf(), found.clone());
        found
    }
}

/// The projects at revision `rev` of the repository the project's history is in: a
/// project in that repository as the revision has it, any other as it is now, saying so
/// (ADR 0048).
pub struct AtRevision<'a> {
    pub repositories: &'a Repositories<'a>,
    pub rev: String,
    /// A directory the model was read from that stands for another (a version written out
    /// elsewhere, ADR 0041): its externals are found from the other.
    pub stands_for: Option<(PathBuf, PathBuf)>,
}

impl<'a> AtRevision<'a> {
    pub fn new(repositories: &'a Repositories<'a>, rev: &str) -> AtRevision<'a> {
        AtRevision {
            repositories,
            rev: rev.to_string(),
            stands_for: None,
        }
    }
}

impl Sources for AtRevision<'_> {
    fn read(&self, declaring_root: &Path, decl: &ExternalDecl) -> Result<SourceText, String> {
        let declaring_root = match &self.stands_for {
            Some((given, real)) if given == declaring_root => real.as_path(),
            _ => declaring_root,
        };
        let now = self.repositories.live.read(declaring_root, decl)?;
        match self.repositories.same(&now.dir) {
            Some(g) => match g.read_at(Some(&self.rev), &now.file) {
                Ok(Some(text)) => Ok(SourceText { text, ..now }),
                Ok(None) => Err(format!(
                    "{} has no {} at {}",
                    now.dir.display(),
                    now.file,
                    self.rev
                )),
                Err(e) => Err(e.message),
            },
            None => Ok(SourceText {
                note: Some(format!(
                    "the definitions taken from {} are as it is now: it is not in this project's repository",
                    decl.id
                )),
                ..now
            }),
        }
    }
}

/// The name and text of the model file in `dir`.
fn model_text(dir: &Path, texts: &Texts) -> Result<(String, String), String> {
    if !crate::store::is_dir(dir) {
        return Err(format!("{} does not exist", dir.display()));
    }
    let Some(file) = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .find(|p| crate::store::is_file(p))
    else {
        return Err(format!("no {} in {}", MODEL_NAMES[0], dir.display()));
    };
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    texts
        .read(&file)
        .map(|t| (name, t))
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
}

/// Where tyr looked for `decl` and found nothing, in one sentence.
fn not_found(declaring_root: &Path, decl: &ExternalDecl, locations: &Locations) -> String {
    let mut looked = vec!["not given for this run (--project-path, TYR_PROJECTS)".to_string()];
    let files = resolver::local_files(declaring_root);
    if files.is_empty() {
        looked.push(format!(
            "no {} in {} or above",
            resolver::PROJECTS_FILE,
            declaring_root.display()
        ));
    } else {
        let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        looked.push(format!("not in {}", names.join(", ")));
    }
    if decl.path.is_none() {
        looked.push("the model gives no `path:`".into());
    }
    match &locations.user_registry {
        Some(u) => looked.push(format!("not in {}", u.display())),
        None => looked.push("no user registry on this system".into()),
    }
    format!("not found: {}", looked.join("; "))
}

/// The error of a source that cannot be read.
fn unavailable(id: &str, why: &str) -> Error {
    err!(
        Model,
        "externals '{id}': this model takes definitions from it, and it cannot be read: {why}. \
         {HINT}{id} PATH`"
    )
}

/// How the hint of [`unavailable`] starts, up to the project's id.
const HINT: &str = "Say where it is: `tyr projects add ";

/// `message` without the hints of [`unavailable`], for an old version: the project is found
/// now, but was not there then.
pub fn without_hint(message: &str) -> String {
    let hint = format!(" {HINT}");
    let mut parts = message.split(&hint);
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        out.push_str(p.split_once('`').map_or("", |(_, after)| after));
    }
    out
}

/// A project whose definitions are looked up: the opened one or a source.
struct Project {
    dir: PathBuf,
    externals: Vec<(ExternalDecl, Option<super::raw::RawUses>)>,
    field_types: Vec<RawFieldType>,
    event_sources: Vec<RawEventSource>,
    events: Vec<RawEvent>,
}

impl Project {
    fn of(dir: PathBuf, raw: &RawModel) -> Project {
        Project {
            dir,
            externals: raw.externals.iter().map(decl_of).collect(),
            field_types: raw.field_types.clone(),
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
}

fn decl_of(e: &RawExternal) -> (ExternalDecl, Option<super::raw::RawUses>) {
    (
        ExternalDecl {
            id: e.id.trim().to_string(),
            path: e.path.as_ref().map(|p| p.trim().to_string()),
            readonly: e.readonly,
        },
        e.uses.clone(),
    )
}

fn uses_of(u: &super::raw::RawUses, kind: Kind) -> &[String] {
    match kind {
        Kind::FieldType => &u.field_types,
        Kind::EventSource => &u.event_sources,
        Kind::Event => &u.events,
    }
}

/// A definition as found, typed.
#[derive(Clone)]
enum Entry {
    FieldType(RawFieldType),
    EventSource(RawEventSource),
    Event(RawEvent),
}

impl Entry {
    fn value(&self) -> Value {
        let v = match self {
            Entry::FieldType(f) => serde_json::to_value(f),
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
            Entry::FieldType(_) => return Vec::new(),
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

/// The built-in field types, which are nobody's.
const BUILT_IN: [&str; 9] = [
    "string", "int", "float", "bool", "url", "text", "markdown", "enum", "pattern",
];

/// A definition resolved: where it is defined, and the field types it brings.
struct Found {
    entry: Entry,
    home: String,
    with: Vec<(String, Found)>,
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
    projects: BTreeMap<String, Result<Project, String>>,
    notes: Vec<String>,
}

impl Resolver<'_> {
    /// The project `decl` names, declared by `by` (whose directory declares it), read
    /// once per load; one id found at two directories is refused.
    fn load(&mut self, by: &str, by_dir: &Path, decl: &ExternalDecl) -> Result<(), Error> {
        if let Some(p) = self.projects.get(&decl.id) {
            let seen = !self.checked.insert((decl.id.clone(), by_dir.to_path_buf()));
            return match p {
                Err(why) => Err(unavailable(&decl.id, why)),
                // The opened project is read as given, wherever another one finds it.
                Ok(_) if seen || decl.id == self.own => Ok(()),
                Ok(p) => {
                    // The same project, seen from another one: it must be the same checkout.
                    match self.sources.read(by_dir, decl) {
                        Ok(s) if same_dir(&s.dir, &p.dir) => Ok(()),
                        Ok(s) => Err(err!(
                            Model,
                            "externals '{}': found at {} and, from {by}, at {}: two checkouts of one project; record one for both (`tyr projects add {} PATH`)",
                            decl.id,
                            p.dir.display(),
                            s.dir.display(),
                            decl.id
                        )),
                        Err(_) => Ok(()),
                    }
                }
            };
        }
        let read = self.sources.read(by_dir, decl).and_then(|s| {
            let opts = serde_saphyr::options! { strict_booleans: true };
            let raw: RawModel = serde_saphyr::from_str_with_options(&s.text, opts)
                .map_err(|e| format!("its model is not valid: {e}"))?;
            match raw.id.as_deref().map(str::trim) {
                Some(found) if found == decl.id => {}
                Some(found) => {
                    return Err(format!(
                        "{} holds project '{found}', not '{}'",
                        s.dir.display(),
                        decl.id
                    ));
                }
                None => return Err(format!("the model in {} has no id", s.dir.display())),
            }
            if let Some(n) = s.note {
                self.notes.push(n);
            }
            Ok(Project::of(s.dir, &raw))
        });
        let failed = read.as_ref().err().cloned();
        self.checked.insert((decl.id.clone(), by_dir.to_path_buf()));
        self.projects.insert(decl.id.clone(), read);
        match failed {
            Some(why) => Err(unavailable(&decl.id, &why)),
            None => Ok(()),
        }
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
        let entry: Option<Entry> = match kind {
            Kind::FieldType => (p.field_types.iter())
                .find(|f| f.name.as_deref() == Some(name))
                .cloned()
                .map(Entry::FieldType),
            Kind::EventSource => (p.event_sources.iter())
                .find(|s| s.name == name)
                .cloned()
                .map(Entry::EventSource),
            Kind::Event => (p.events.iter())
                .find(|e| e.name == name)
                .cloned()
                .map(Entry::Event),
        };
        let used: Vec<ExternalDecl> = (p.externals.iter())
            .filter(|(_, u)| {
                u.as_ref()
                    .is_some_and(|u| uses_of(u, kind).iter().any(|n| n == name))
            })
            .map(|(d, _)| d.clone())
            .collect();
        let entry_from = entry.as_ref().and_then(entry_from);
        let elsewhere: Option<ExternalDecl> = match (&entry_from, used.first()) {
            (Some(f), _) => match p.externals.iter().find(|(d, _)| d.id == *f) {
                Some((d, _)) => Some(d.clone()),
                None => {
                    return Err(err!(
                        Model,
                        "{at}: {} '{name}': from: '{f}' is not among its externals",
                        kind.key()
                    ));
                }
            },
            (None, Some(d)) if entry.is_none() => Some(d.clone()),
            _ => None,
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
                qualify(&mut e, at);
                Ok(Found {
                    entry: e,
                    home: at.to_string(),
                    with,
                })
            }
            (local, Some(d)) => {
                self.load(at, &dir, &d)?;
                let mut base = self.resolve(&d.id, kind, name, way)?;
                // The rules a `from:` entry adds come first: where one of them and one of
                // the source's both hold, the project's own reason is the one shown.
                if let (Some(Entry::Event(add)), Entry::Event(ev)) = (local, &mut base.entry) {
                    let theirs = std::mem::take(&mut ev.out_of_scope);
                    ev.out_of_scope = add.out_of_scope;
                    ev.out_of_scope.extend(theirs);
                }
                Ok(base)
            }
        }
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

/// Make the item types and links `e`, defined in `home`, names into `home`'s
/// (`test` → `home:test`).
fn qualify(e: &mut Entry, home: &str) {
    let q = |list: &mut OneOrMany| {
        let v = std::mem::take(list).into_vec();
        *list = OneOrMany::Many(
            v.into_iter()
                .map(|t| match t.contains(':') {
                    true => t,
                    false => super::qualified(home, t.trim()),
                })
                .collect(),
        );
    };
    if let Entry::Event(ev) = e {
        q(&mut ev.targets);
        if let Some(o) = &mut ev.outcome {
            q(&mut o.through);
        }
    }
}

/// Make the names of `own`'s item types and links in `e` plain again (`own:test` → `test`).
fn unqualify(e: &mut Entry, own: &str) {
    let u = |list: &mut OneOrMany| {
        let v = std::mem::take(list).into_vec();
        *list = OneOrMany::Many(
            v.into_iter()
                .map(|t| match super::split_qualified(&t) {
                    Some((p, ty)) if p == own => ty.to_string(),
                    _ => t,
                })
                .collect(),
        );
    };
    if let Entry::Event(ev) = e {
        u(&mut ev.targets);
        if let Some(o) = &mut ev.outcome {
            u(&mut o.through);
        }
    }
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

/// What [`take`] gives: the definitions taken and what the readers said about them.
#[derive(Debug, Default, Clone)]
pub struct Took {
    pub taken: Vec<Taken>,
    pub notes: Vec<String>,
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
        raw.field_types.retain(|f| f.from.is_none());
        raw.event_sources.retain(|x| x.from.is_none());
        raw.events.retain(|x| x.from.is_none());
        (errors, names)
    })
}

fn take_all(raw: &mut RawModel, root: &Path, sources: &dyn Sources) -> Result<Took, Vec<Error>> {
    let mut errors: Vec<Error> = Vec::new();
    // Not yet: item types and links.
    for e in &raw.externals {
        if let Some(u) = &e.uses
            && (!u.items.is_empty() || !u.links.is_empty())
        {
            errors.push(err!(
                Model,
                "externals '{}': uses: item types and links cannot be taken from another project yet; take field_types, event_sources and events",
                e.id.trim()
            ));
        }
    }
    for i in &raw.items {
        if i.from.is_some() {
            errors.push(err!(
                Model,
                "items '{}': from: item types cannot be taken from another project yet; only field types, event sources and event types",
                i.name
            ));
        }
    }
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
    for s in raw.event_sources.iter().filter(|s| s.from.is_some()) {
        if s.default_event.is_some() || !s.fields.is_empty() {
            errors.push(err!(
                Model,
                "event_sources '{}': taken from {}: give only name and from (an event source is taken as it is)",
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
                if !errors.iter().any(|x| x.message == e.message) {
                    errors.push(e);
                }
                continue;
            }
        };
        let mut stack = vec![(found, how, from.clone())];
        while let Some((f, how, by)) = stack.pop() {
            let Found {
                mut entry,
                home,
                with,
            } = f;
            // A field type that came with a definition from the project itself: it is
            // already here.
            if home == own && matches!(how, How::With(_)) {
                continue;
            }
            unqualify(&mut entry, &own);
            let added = match (&entry, &how) {
                (Entry::Event(e), How::From) => (raw.events.iter())
                    .find(|x| x.name == e.name)
                    .map_or(0, |x| x.out_of_scope.len()),
                _ => 0,
            };
            let t = Taken {
                kind: match &entry {
                    Entry::FieldType(_) => Kind::FieldType,
                    Entry::EventSource(_) => Kind::EventSource,
                    Entry::Event(_) => Kind::Event,
                },
                name: match &entry {
                    Entry::FieldType(x) => x.name.clone().unwrap_or_default(),
                    Entry::EventSource(x) => x.name.clone(),
                    Entry::Event(x) => x.name.clone(),
                },
                from: by.clone(),
                also: Vec::new(),
                home: home.clone(),
                how,
                value: entry.value(),
                added,
            };
            let label = format!("{} '{}'", t.kind.word(), t.name);
            add(&mut out, t, entry, &mut errors);
            for (_, w) in with {
                stack.push((w, How::With(label.clone()), by.clone()));
            }
        }
    }

    // A taken name the model defines itself.
    for (t, _) in &out {
        let here = match t.kind {
            Kind::FieldType => raw
                .field_types
                .iter()
                .any(|f| f.name.as_deref() == Some(&t.name) && f.from.is_none()),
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
                Kind::FieldType => true,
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
            Entry::FieldType(_) => {}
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
    Ok(Took { taken, notes })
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
/// The rules the model itself adds to a definition are left out: they are in its file, whose
/// changes say so.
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
                super::changes::walk(&key(t), &o.theirs(), &t.theirs(), &mut lines);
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
