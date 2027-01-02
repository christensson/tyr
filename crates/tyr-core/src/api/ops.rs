//! The operations registry: every API operation with its name, description, kind, and the
//! JSON Schemas of its arguments and result.
//!
//! Frontends that expose operations generically use this table instead of their own: the
//! MCP server lists and calls tools from it, `tyr schema` prints it, and a REST server would
//! derive its routes from it. Adding an operation here makes it available to all of them;
//! the CLI adds a hand-written subcommand for good command-line ergonomics (a test checks
//! that it does).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::check::{CheckArgs, CheckResult};
use super::coverage::{CoverageArgs, CoverageResult};
use super::create::{CreateArgs, CreateOutput};
use super::delete::{DeleteArgs, DeleteResult};
use super::diff::{DiffArgs, DiffResult};
use super::document::{DocArgs, DocResult, EditDocArgs, EditDocResult};
use super::history::{ImpactArgs, ImpactResult, LogArgs, LogResult};
use super::info::{InfoArgs, InfoResult};
use super::init::{InitArgs, InitResult};
use super::known_gaps::{KnownGapsArgs, KnownGapsResult};
use super::link::{LinkArgs, LinkOutput, UnlinkArgs};
use super::list::{ListArgs, ListResult, ShowArgs, ShowResult, TraceArgs, TraceResult};
use super::obsolete::{ObsoleteArgs, ObsoleteResult};
use super::projects::{ProjectsArgs, ProjectsResult};
use super::reference::{RefArgs, RefResult};
use super::review::{ReviewArgs, ReviewResult};
use super::set::{SetArgs, SetOutput};
use super::{API_VERSION, Access, At, Workspace};
use crate::disk::DiskState;
use crate::resolver::Locations;
use crate::{Context, ErrorKind, Result, bail};
use std::path::Path;

/// What an operation does to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Reads only.
    Read,
    /// Changes files; repeating it may change them again.
    Write,
    /// Changes files and removes information.
    Destructive,
}

/// Arguments of operations that take none.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

/// Arguments of `model`.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelArgs {
    /// Give the JSON Schema of tyr-model.yaml instead, every key explained.
    #[serde(default)]
    pub schema: bool,
    /// Give tyr-model.yaml as written, comments included (what `edit_model` edits).
    #[serde(default)]
    pub raw: bool,
}

pub struct Operation {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    /// JSON Schema (draft 2020-12) of the arguments object.
    pub args_schema: fn() -> Value,
    /// JSON Schema (draft 2020-12) of the result object.
    pub result_schema: fn() -> Value,
    run: Runner,
}

/// How an operation runs: in a loaded project, or in a directory that need not hold one
/// (`init`, and `model` for the description of the model file).
#[derive(Clone, Copy)]
enum Runner {
    Project(fn(&mut Workspace, Value) -> Result<Output>),
    Dir(fn(At, &Locations, Value) -> Result<Output>),
}

impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Operation")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Operation {
    /// Run the operation in an open workspace. Write operations fail with
    /// [`ErrorKind::ReadOnly`] on a read-only workspace; arguments that do not match the
    /// schema fail with [`ErrorKind::InvalidInput`].
    ///
    /// An operation that writes holds the project's write lock (ADR 0022) while it runs: it
    /// scans the workspace first, so it sees every write made before, and after reads again
    /// the files it wrote ([`Workspace::refresh_written`]), so the workspace shows them.
    pub fn run(&self, ws: &mut Workspace, args: Value) -> Result<Output> {
        let writes = self.writes(&args);
        if writes {
            self.allowed(ws.access(), ws.read_only_why())?;
        }
        let root = ws.project().model.root.clone();
        let _doing = crate::lock::cut_off::doing(self.name);
        let lock = if !writes {
            None
        } else {
            let lock = crate::lock::WriteLock::acquire(&root)?;
            let _open = crate::lock::span("open");
            match self.run {
                Runner::Project(_) => ws.refresh()?,
                // Works from the files alone (`edit_model`): it must run where the model
                // on disk is broken, to repair it.
                Runner::Dir(_) => {
                    let _ = ws.refresh();
                }
            }
            Some(lock)
        };
        // Only a write's phases are traced.
        let op = writes.then(|| crate::lock::span("op"));
        let offered = writes.then(|| ws.offer_parses());
        let once = crate::vcs::once();
        let out = match self.run {
            Runner::Project(f) => f(ws, args),
            // Its files alone, which another project may have by now.
            Runner::Dir(f) => ws.still_there().and_then(|()| {
                let locations = ws.locations().clone();
                f(At::In(&root), &locations, args)
            }),
        };
        drop((once, op, offered));
        if writes {
            // A failed write puts its files back; refresh either way. A model left invalid
            // by a write keeps the last snapshot. Nothing to read when the operation's last
            // act was to read what it wrote.
            let _ = match self.run {
                Runner::Project(_) => ws.refresh_written(),
                Runner::Dir(_) => ws.refresh(),
            };
            crate::edit::drop_handed();
        }
        telling(out, lock.as_ref())
    }

    /// [`Operation::run`] for a front end that keeps its workspace with the disk state
    /// `disk` its snapshot was read at (ADR 0030). A write walks the tree inside the lock
    /// and reads again only the files that changed since `disk`, and those whose stamp was
    /// racy there ([`DiskState::changes_for_write`]), so that it sees every write made
    /// before; after it, only the files it wrote ([`Workspace::refresh_written`]).
    /// Returns, with the result, the disk state the workspace shows now: the walk's, with
    /// the files the write wrote taken as read ([`DiskState::after_write`]); a read returns
    /// `disk` as it is.
    pub fn run_from(
        &self,
        ws: &mut Workspace,
        args: Value,
        disk: &DiskState,
    ) -> (Result<Output>, DiskState) {
        self.run_from_waiting(ws, args, disk, &|_| {}, &|| Ok(()))
    }

    /// [`Operation::run_from`], calling `waiting` when the write lock is still held by
    /// another writer after [`crate::lock::NOTICE`] ([`WriteLock::wait`]), and `may` once it
    /// is taken: a write it refuses changes nothing, whatever was allowed before the wait.
    ///
    /// [`WriteLock::wait`]: crate::lock::WriteLock::wait
    pub fn run_from_waiting(
        &self,
        ws: &mut Workspace,
        args: Value,
        disk: &DiskState,
        waiting: &dyn Fn(&crate::lock::Holder),
        may: &dyn Fn() -> Result<()>,
    ) -> (Result<Output>, DiskState) {
        if !self.writes(&args) {
            return (self.run(ws, args), disk.clone());
        }
        if let Err(e) = self.allowed(ws.access(), ws.read_only_why()) {
            return (Err(e), disk.clone());
        }
        let root = ws.project().model.root.clone();
        let _doing = crate::lock::cut_off::doing(self.name);
        let lock = match crate::lock::WriteLock::wait(
            &root,
            crate::lock::limit(crate::lock::WAIT),
            waiting,
        ) {
            Ok(l) => l,
            Err(e) => return (Err(e), disk.clone()),
        };
        let lock = Some(&lock);
        if let Err(e) = may() {
            return (telling(Err(e), lock), disk.clone());
        }
        let walk = crate::lock::span("walk");
        let mut now = DiskState::walk(ws.snapshot());
        drop(walk);
        let reading = crate::lock::span("read");
        // What the walk marked its files by: only what the refresh changed is marked again.
        let mut walked = ws.snapshot().clone();
        let changes = disk.changes_for_write(&now);
        let mut unread = false;
        match (ws.refresh_files(&now, &changes), self.run) {
            (Err(e), Runner::Project(_)) => return (telling(Err(e), lock), disk.clone()),
            // Works from the files alone (`edit_model`), to repair a broken model.
            (Err(_), Runner::Dir(_)) => unread = true,
            // Walked again after the read, for what the new model walks: what differs
            // from the walk before is read, a change landing meanwhile too.
            // What it walks changes with the model, and when an external project is back.
            (Ok(()), run) if changes.model || !walked.same_projects(ws.snapshot()) => {
                walked = ws.snapshot().clone();
                let again = DiskState::walk(&walked);
                let changes = now.changes(&again);
                let read = match changes.is_empty() {
                    true => Ok(()),
                    false => ws.refresh_files(&again, &changes),
                };
                if let (Err(e), Runner::Project(_)) = (read, run) {
                    return (Err(e), disk.clone());
                }
                now = again;
            }
            (Ok(()), _) => {}
        }
        drop(reading);
        now.know_since(&walked, ws.snapshot());
        // What `now` is marked by from here.
        let known = ws.snapshot().clone();
        ws.writes_from_here();
        let from = crate::edit::mark();
        let op = crate::lock::span("op");
        let offered = ws.offer_parses();
        let once = crate::vcs::once();
        let out = match self.run {
            Runner::Project(f) => f(ws, args),
            // Its files alone, which another project may have by now.
            Runner::Dir(f) => ws.still_there().and_then(|()| {
                let locations = ws.locations().clone();
                f(At::In(&root), &locations, args)
            }),
        };
        drop((once, op, offered));
        // A failed write puts its files back: read again either way. A model left
        // invalid keeps the last snapshot, and `now`: what was written is unread.
        let whole = matches!(self.run, Runner::Dir(_));
        let (read, mut state) = ws.refresh_after_write(&now, from, whole);
        crate::edit::drop_handed();
        if unread && read.is_err() {
            // Broken before it, and after: nothing was read since `disk`, so the next look
            // is to find the model changed.
            return (telling(out, lock), disk.clone());
        }
        state.know_since(&known, ws.snapshot());
        (telling(out, lock), state)
    }

    /// Run the operation for the project at or above `dir`, opening it only when the
    /// operation needs it, so that `init` works where there is no project yet.
    pub fn run_in(
        &self,
        dir: &Path,
        access: Access,
        locations: Locations,
        args: Value,
    ) -> Result<Output> {
        self.run_external(dir, access, locations, None, args)
    }

    /// [`Operation::run_in`] for a project opened as an external of the project `home`
    /// ([`Workspace::with_home`]).
    pub fn run_external(
        &self,
        dir: &Path,
        access: Access,
        locations: Locations,
        home: Option<super::Home>,
        args: Value,
    ) -> Result<Output> {
        let any = |_: &crate::scan::Project| Ok(());
        self.run_at(At::From(dir), access, locations, home, args, &any, &|| {
            Ok(())
        })
    }

    /// [`Operation::run_external`] for the project at `at`, unless `opened` refuses it as it
    /// was opened: for a front end that knows where its project is. One that is another's
    /// external is run in its own directory in any case, never in a project above it. A write
    /// asks `may` once it holds the write lock ([`Operation::run_from_waiting`]).
    #[allow(clippy::too_many_arguments)]
    pub fn run_at(
        &self,
        at: At,
        access: Access,
        locations: Locations,
        home: Option<super::Home>,
        args: Value,
        opened: &dyn Fn(&crate::scan::Project) -> Result<()>,
        may: &dyn Fn() -> Result<()>,
    ) -> Result<Output> {
        // Only `init` runs where there is no project yet.
        let at = match at {
            At::From(dir) if home.is_some() && self.name != "init" => At::In(dir),
            at => at,
        };
        let root;
        let dir = match at {
            At::From(dir) | At::In(dir) => dir,
            At::Again { .. } => {
                root = at.lock_root();
                &root
            }
        };
        // Marked `readonly: true` by the project that opened it: read-only, saying why.
        let why = (home.as_ref()).and_then(|h| {
            let command = h.read_only.as_ref()?;
            Some(super::projects::read_only_here(&h.id, dir, command))
        });
        let access = match why {
            Some(_) => Access::ReadOnly,
            None => access,
        };
        // A call that only reads runs on a read-only project too, and without the lock.
        let writes = self.writes(&args);
        if writes {
            self.allowed(access, why.as_deref())?;
        }
        let _doing = crate::lock::cut_off::doing(self.name);
        // The opening too: what it asks of the versions named is asked again by a report.
        let _once = crate::vcs::once();
        let lock = if !writes {
            None
        } else {
            let root = match self.name {
                "init" => super::init::lock_root(dir),
                _ => at.lock_root(),
            };
            let lock = crate::lock::WriteLock::acquire(&root)?;
            if let Err(e) = may() {
                return telling(Err(e), Some(&lock));
            }
            Some(lock)
        };
        if let (Some(h), At::In(_)) = (&home, at) {
            super::still::holds(dir, &h.id, !self.needs_project())?;
        }
        let out = match self.run {
            Runner::Project(f) => {
                let open = lock.as_ref().map(|_| crate::lock::span("open"));
                // A write keeps the parses for its edits.
                let ws = match lock {
                    Some(_) => Workspace::open_for_write(at, access, locations)?,
                    None => match Workspace::open_at(at, access, locations.clone()) {
                        // Where projects are needs no definitions of a missing one.
                        Err(e) if self.name == "projects" => {
                            let r = super::projects::without_the_needed(
                                dir,
                                &locations,
                                &self::args(args)?,
                                e,
                            )?;
                            return Ok(Output::Projects(r));
                        }
                        ws => ws?,
                    },
                };
                opened(ws.project())?;
                let mut ws = ws.at_root().with_home(home);
                drop(open);
                let _op = lock.as_ref().map(|_| crate::lock::span("op"));
                let offered = lock.as_ref().map(|_| ws.offer_parses());
                let out = f(&mut ws, args);
                drop(offered);
                // MCP over standard input runs the next call on this thread: the parses
                // handed over are this call's, and the next may have another model.
                crate::edit::drop_handed();
                out
            }
            Runner::Dir(f) => {
                // `init` looks for no project: it would write one where the opened one was.
                if !matches!(at, At::From(_)) {
                    at.found()?;
                }
                let _op = lock.as_ref().map(|_| crate::lock::span("op"));
                f(at, &locations, args)
            }
        };
        telling(out, lock.as_ref())
    }

    /// Whether the operation needs a project to run in.
    pub fn needs_project(&self) -> bool {
        matches!(self.run, Runner::Project(_))
    }

    /// Whether the operation changes only the user's own state, not the project: the
    /// pinned items (ADR 0032). It runs without the project's write lock, on a read-only
    /// workspace too, and never reads the project again after; `pin` and `unpin` are the
    /// user's, so the MCP server does not offer them.
    pub fn personal(&self) -> bool {
        super::pins::PERSONAL.contains(&self.name)
    }

    /// Whether only people run the operation: accepting a gap is a person's decision, which an
    /// assistant may propose. The MCP server does not offer it, nor the web UI's server its
    /// writes (ADR 0065).
    pub fn by_people(&self) -> bool {
        self.name == "known_gaps"
    }

    /// Why this call is for a person on the command line alone, not for an assistant nor the web
    /// UI's API: `init` with `force` writes over the project's model.
    pub fn not_from_here(&self, args: &Value) -> Result<()> {
        if self.name == "init" && args.get("force").and_then(Value::as_bool) == Some(true) {
            bail!(
                NotAllowed,
                "nothing was written: writing over a model or an index that is there (`force`) is \
                 a person's decision, on the command line; change the model with \
                 `tyr model --replace OLD --with NEW`"
            );
        }
        Ok(())
    }

    /// Whether this call may be stopped before it ends ([`crate::stop`]): one that writes
    /// nothing, neither the project's files nor the user's, nor in memory to look at what a
    /// write would do (`set` with `check`).
    pub fn stoppable(&self, args: &Value) -> bool {
        self.kind == Kind::Read || (self.name == "review" && !self.writes(args))
    }

    /// Whether this call may write the project: a write operation, unless its arguments
    /// only read (`known_gaps` without `add` or with `check`, `review` with `list` or with none
    /// of `items`, `group` and `undo`, or `edit_model`, `set`, `create` and `ref` with
    /// `check`), or
    /// it is [`personal`](Operation::personal). A call that only reads runs without the
    /// write lock, on a read-only workspace too, and a server runs it beside others. Every
    /// front end decides by this rule (the command line through its registry operation):
    /// a rule that reads another argument needs it in the command line's `operation` too,
    /// and a row for each outcome in its test `commands_write_as_the_registry_says`.
    pub fn writes(&self, args: &Value) -> bool {
        if self.personal() {
            return false;
        }
        let flag = |name: &str| args.get(name).and_then(Value::as_bool) == Some(true);
        // One item may be given as a text.
        let none = |v: &Value| match v {
            Value::Array(a) => a.is_empty(),
            v => !v.is_string(),
        };
        let lists = self.name == "review"
            && args.get("group").is_none_or(Value::is_null)
            && !flag("undo")
            && (flag("list") || args.get("items").is_none_or(none));
        let checks = matches!(self.name, "edit_model" | "set" | "create" | "ref") && flag("check");
        let listed = self.name == "known_gaps" && (!flag("add") || flag("check"));
        self.kind != Kind::Read && !lists && !checks && !listed
    }

    /// Whether the operation may run with `access`; `why`: the reason a project is
    /// read-only, when it is not `--readonly` ([`Workspace::read_only_why`]).
    fn allowed(&self, access: Access, why: Option<&str>) -> Result<()> {
        if self.kind != Kind::Read && !self.personal() && access == Access::ReadOnly {
            if let Some(why) = why {
                bail!(ReadOnly, "{why}");
            }
            bail!(
                ReadOnly,
                "'{}' changes files, but the workspace is read-only",
                self.name
            );
        }
        Ok(())
    }
}

/// `out` with what the write before this one left when it was cut off
/// ([`crate::lock::WriteLock::left`]): first in the result, or at the end of the error.
fn telling(out: Result<Output>, lock: Option<&crate::lock::WriteLock>) -> Result<Output> {
    let Some(left) = lock.and_then(|l| l.left()) else {
        return out;
    };
    match out {
        Ok(mut out) => {
            out.tell_first(left);
            Ok(out)
        }
        Err(e) => Err(crate::Error::new(e.kind, format!("{}\n{left}", e.message))),
    }
}

/// The result of an operation, typed, so that a frontend can also render it as text.
pub enum Output {
    Init(InitResult),
    EditModel(super::edit_model::EditModelResult),
    Model { json: Value, text: String },
    Check(CheckResult),
    Info(Box<InfoResult>),
    Coverage(CoverageResult),
    KnownGaps(KnownGapsResult),
    Events(super::events::EventsResult),
    Projects(ProjectsResult),
    List(ListResult),
    Show(ShowResult),
    Trace(TraceResult),
    Impact(ImpactResult),
    Report(Box<super::report::ReportResult>),
    Log(LogResult),
    Diff(Box<DiffResult>),
    Set(SetOutput),
    Create(CreateOutput),
    Link(LinkOutput),
    Unlink(LinkOutput),
    Ref(RefResult),
    Obsolete(ObsoleteResult),
    Review(ReviewResult),
    Doc(DocResult),
    EditDoc(EditDocResult),
    Delete(DeleteResult),
    Move(super::moving::MoveResult),
    Pins(super::pins::PinsResult),
    Pin(super::pins::PinResult),
    Unpin(super::pins::PinResult),
    Split(Box<super::split::SplitResult>),
    UndoSplit(super::split::undo::Undone),
}

impl Output {
    /// Say `line` before what else the write says: as the first of its findings, or in its
    /// `note` where these are counts, or it has none.
    fn tell_first(&mut self, line: &str) {
        let line = line.to_string();
        match self {
            Output::Set(SetOutput::One(r)) => r.findings.insert(0, line),
            Output::Set(SetOutput::Many(r)) => r.note = Some(line),
            Output::Create(CreateOutput::One(r)) => r.findings.insert(0, line),
            Output::Create(CreateOutput::Many(r)) => r.findings.insert(0, line),
            Output::Link(LinkOutput::One(r)) | Output::Unlink(LinkOutput::One(r)) => {
                r.findings.insert(0, line)
            }
            Output::Link(LinkOutput::Many(r)) | Output::Unlink(LinkOutput::Many(r)) => {
                r.note = Some(line)
            }
            Output::Ref(r) => r.findings.insert(0, line),
            Output::Obsolete(r) => r.findings.insert(0, line),
            Output::Review(r) => r.findings.insert(0, line),
            Output::EditDoc(r) => r.findings.insert(0, line),
            Output::Delete(r) => r.findings.insert(0, line),
            Output::Move(r) => r.findings.insert(0, line),
            Output::Split(r) => r.new.findings.insert(0, line),
            Output::UndoSplit(r) => r.said = format!("{line} {}", r.said),
            Output::EditModel(r) => r.note = Some(line),
            Output::Check(r) => r.notes.insert(0, line),
            Output::KnownGaps(r) => r.notes.insert(0, line),
            // `init` makes the project; the others write none of its files.
            Output::Init(_)
            | Output::Model { .. }
            | Output::Info(_)
            | Output::Coverage(_)
            | Output::Events(_)
            | Output::Projects(_)
            | Output::List(_)
            | Output::Show(_)
            | Output::Trace(_)
            | Output::Impact(_)
            | Output::Report(_)
            | Output::Log(_)
            | Output::Diff(_)
            | Output::Doc(_)
            | Output::Pins(_)
            | Output::Pin(_)
            | Output::Unpin(_) => {}
        }
    }

    pub fn to_json(&self) -> Value {
        let j = |v: &dyn erased::Ser| v.json();
        match self {
            Output::Init(r) => j(r),
            Output::EditModel(r) => j(r),
            Output::Model { json, .. } => json.clone(),
            Output::Check(r) => j(r),
            Output::Info(r) => j(r),
            Output::Coverage(r) => j(r),
            Output::KnownGaps(r) => j(r),
            Output::Events(r) => j(r),
            Output::Projects(r) => j(r),
            Output::List(r) => j(r),
            Output::Show(r) => j(r),
            Output::Trace(r) => j(r),
            Output::Impact(r) => j(r),
            Output::Report(r) => j(r),
            Output::Log(r) => j(r),
            Output::Diff(r) => j(r),
            Output::Set(r) => j(r),
            Output::Create(r) => j(r),
            Output::Link(r) | Output::Unlink(r) => j(r),
            Output::Ref(r) => j(r),
            Output::Obsolete(r) => j(r),
            Output::Review(r) => j(r),
            Output::Doc(r) => j(r),
            Output::EditDoc(r) => j(r),
            Output::Delete(r) => j(r),
            Output::Move(r) => j(r),
            Output::Pins(r) => j(r),
            Output::Pin(r) | Output::Unpin(r) => j(r),
            Output::Split(r) => j(&r.done()),
            Output::UndoSplit(r) => j(r),
        }
    }
}

mod erased {
    pub trait Ser {
        fn json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

fn schema<T: schemars::JsonSchema>() -> Value {
    let s = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    serde_json::to_value(s).unwrap_or(Value::Null)
}

fn any_object() -> Value {
    json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object"})
}

/// What can be read from JSON and has a schema: an operation's arguments, or a list of them.
pub trait Arguments: DeserializeOwned + schemars::JsonSchema {}
impl<T: DeserializeOwned + schemars::JsonSchema> Arguments for T {}

fn args<T: Arguments>(v: Value) -> Result<T> {
    // A missing arguments object means "no arguments".
    let v = if v.is_null() { json!({}) } else { v };
    T::deserialize(&v)
        .map_err(|e| crate::Error::new(ErrorKind::InvalidInput, said::<T>(&e, &v)))
        .context("invalid arguments")
}

/// What is wrong with arguments given as JSON. The argument types refuse a name they do
/// not have (`deny_unknown_fields`): it is named with the one meant, where the change a
/// caller asked for would else be left out without a word. A value of another type than the
/// argument's is told by its name, what is expected and what was given, `v` being what a `T`
/// was read from: serde names neither the argument nor its type in words.
pub fn said<T: Arguments>(e: &serde_json::Error, v: &Value) -> String {
    let e = e.to_string();
    if [
        "invalid type",
        "invalid value",
        "unknown variant",
        "data did not match",
    ]
    .iter()
    .any(|start| e.starts_with(start))
    {
        let schema = schema::<T>();
        let at = e.rfind(" at line ").map_or("", |k| &e[k..]);
        return wrong_type(&schema, &schema, v).map_or(e.clone(), |(place, wrong)| {
            match place.as_str() {
                "" => format!("{wrong}{at}"),
                place => format!("{place}: {wrong}{at}"),
            }
        });
    }
    let Some((name, rest)) =
        (e.strip_prefix("unknown field `")).and_then(|rest| rest.split_once('`'))
    else {
        return e;
    };
    // "expected one of `a`, `b`", "expected `a`" or "there are no fields".
    // One that the schema of none of the objects has is not offered: `force` of `init`, which
    // is not given from here ([`Operation::not_from_here`]), and what only the UIs give.
    let schema = schema::<T>();
    let known: Vec<&str> = (rest.split('`').skip(1).step_by(2))
        .filter(|k| has_property(&schema, k))
        .collect();
    let at = rest.rfind(" at line ").map_or("", |k| &rest[k..]);
    unknown_argument(name, at, &known)
}

/// Whether an object of `schema`, or of its definitions, has the property `name`.
fn has_property(schema: &Value, name: &str) -> bool {
    match schema {
        Value::Object(o) => o
            .iter()
            .any(|(k, v)| k == "properties" && v.get(name).is_some() || has_property(v, name)),
        Value::Array(a) => a.iter().any(|v| has_property(v, name)),
        _ => false,
    }
}

/// The forms a value may take where `schema` is, each without a choice of its own.
fn forms<'a>(root: &'a Value, schema: &'a Value) -> Vec<&'a Value> {
    let schema = resolved(root, schema);
    match schema["anyOf"].as_array() {
        Some(a) => a.iter().flat_map(|f| forms(root, f)).collect(),
        None => vec![schema],
    }
}

/// `schema`, or the one it refers to in `root`.
fn resolved<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some("#") => root,
        Some(r) => root.pointer(r.trim_start_matches('#')).unwrap_or(schema),
        None => schema,
    }
}

/// The first value in `v` that is not of the type its place in `schema` (part of `root`) has:
/// where it is (`` `items` entry 2, `text` ``) and what is wrong.
fn wrong_type(root: &Value, schema: &Value, v: &Value) -> Option<(String, String)> {
    let schema = resolved(root, schema);
    // The object and the list of what may be given: a mistake within is told there.
    let forms = forms(root, schema);
    let may_be = |t: &str| (forms.iter()).find(|f| types_of(root, f).contains(&t));
    if let (Value::Object(m), Some(form)) = (v, may_be("object")) {
        return m.iter().find_map(|(name, v)| {
            let (inner, wrong) = wrong_type(root, form["properties"].get(name)?, v)?;
            let inner = match inner.is_empty() || inner.starts_with(" entry") {
                true => inner,
                false => format!(", {inner}"),
            };
            Some((format!("`{name}`{inner}"), wrong))
        });
    }
    if let (Value::Array(a), Some(form)) = (v, may_be("array")) {
        return (a.iter().enumerate()).find_map(|(n, v)| {
            let (inner, wrong) = wrong_type(root, &form["items"], v)?;
            let inner = match inner.is_empty() {
                true => inner,
                false => format!(", {inner}"),
            };
            Some((format!(" entry {}{inner}", n + 1), wrong))
        });
    }
    // One text for a list of texts.
    if let (Value::String(_), Some(form)) = (v, may_be("array"))
        && texts(root, form)
    {
        return wrong_type(root, &form["items"], v);
    }
    if forms.iter().any(|f| fits(root, f, v)) {
        return None;
    }
    let mut words: Vec<String> = Vec::new();
    for word in forms.iter().flat_map(|f| expected(root, f)) {
        if !words.contains(&word) {
            words.push(word);
        }
    }
    let last = words.pop()?;
    let words = match words.is_empty() {
        true => last,
        false => format!("{} or {last}", words.join(", ")),
    };
    let mut got = v.to_string();
    if got.chars().count() > 60 {
        got = got.chars().take(59).chain(['…']).collect();
    }
    Some((String::new(), format!("expected {words}, got {got}")))
}

/// The JSON types a schema without `anyOf` names, a reference in `root` followed.
fn types_of<'a>(root: &'a Value, schema: &'a Value) -> Vec<&'a str> {
    match &resolved(root, schema)["type"] {
        Value::String(t) => vec![t],
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// Whether `v` may stand where `schema` is; true where the schema does not say.
fn fits(root: &Value, schema: &Value, v: &Value) -> bool {
    if let Some(one_of) = schema["enum"].as_array() {
        return one_of.contains(v);
    }
    let types = types_of(root, schema);
    types.is_empty()
        || types.iter().any(|t| match *t {
            "integer" => {
                let least = schema["minimum"].as_i64().unwrap_or(i64::MIN);
                v.is_u64() || v.as_i64().is_some_and(|n| n >= least)
            }
            "number" => v.is_number(),
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            // Null, as left out, stands for none.
            "array" => v.is_array() || v.is_null(),
            "object" => v.is_object(),
            "null" => v.is_null(),
            _ => true,
        })
}

/// Whether `schema` is a list of texts.
fn texts(root: &Value, schema: &Value) -> bool {
    types_of(root, &schema["items"]) == ["string"]
}

/// What `schema` takes, in words.
fn expected(root: &Value, schema: &Value) -> Vec<String> {
    if let Some(one_of) = schema["enum"].as_array() {
        return (one_of.iter())
            .filter_map(|v| Some(format!("`{}`", v.as_str()?)))
            .collect();
    }
    (types_of(root, schema).into_iter())
        .filter(|t| *t != "null")
        .map(|t| {
            match t {
                "integer" | "number" => "a number",
                "string" => "text",
                "boolean" => "true or false",
                "array" => "a list",
                "object" => "an object",
                t => t,
            }
            .to_string()
        })
        .collect()
}

/// The refusal of the argument `name` (`at` its place in the JSON, if known) where only
/// those in `known` may be given. They are listed beside a suggestion too: a short name is
/// near many.
fn unknown_argument(name: &str, at: &str, known: &[&str]) -> String {
    let meant = crate::diagnostic::suggestion(name, known);
    let known = match (known, meant.is_empty()) {
        ([], _) => "; there are none".into(),
        (_, true) => format!("; there are {}", known.join(", ")),
        (_, false) => format!(" There are {}", known.join(", ")),
    };
    format!("unknown argument '{name}'{at}{meant}{known}")
}

/// Refuse a name in the object `v` that is not in `known`, for arguments read by hand.
pub fn only_known(v: &Value, known: &[&str]) -> Result<()> {
    let unknown = |m: &serde_json::Map<String, Value>| {
        m.keys().find(|k| !known.contains(&k.as_str())).cloned()
    };
    match v.as_object().and_then(unknown) {
        None => Ok(()),
        Some(name) => Err(crate::err!(
            InvalidInput,
            "{}",
            unknown_argument(&name, "", known)
        )),
    }
}

/// All operations, in a stable order.
pub fn operations() -> Vec<Operation> {
    use super::{
        check, coverage, create, history, info, link, list, obsolete, pins, projects, review,
    };
    vec![
        Operation {
            name: "init",
            title: "Start a project",
            description: "Write a starter tyr-model.yaml, commented, where there is no project yet. Change it then with `edit_model`.",
            kind: Kind::Write,
            args_schema: schema::<InitArgs>,
            result_schema: schema::<InitResult>,
            run: Runner::Dir(|at, _, a| Ok(Output::Init(super::init::run(&at.dir(), &args(a)?)?))),
        },
        Operation {
            name: "model",
            title: "Model",
            description: "The project's model: item types and their fields, file types, link types and coverage rules. Read it first.",
            kind: Kind::Read,
            args_schema: schema::<ModelArgs>,
            result_schema: any_object,
            run: Runner::Dir(|at, _, a| {
                let a: ModelArgs = args(a)?;
                if a.schema {
                    let json = crate::model::file_schema();
                    // Compact: the schema is long, and the structured result has it too.
                    let text = serde_json::to_string(&json).unwrap_or_default();
                    return Ok(Output::Model { json, text });
                }
                if a.raw {
                    let raw = super::edit_model::raw(at)?;
                    let json = serde_json::to_value(&raw).unwrap_or_default();
                    return Ok(Output::Model {
                        json,
                        text: raw.text,
                    });
                }
                let m = super::edit_model::model(at)?;
                Ok(Output::Model {
                    json: m.to_json(),
                    text: m.describe(),
                })
            }),
        },
        Operation {
            name: "edit_model",
            title: "Change the model",
            description: "Change tyr-model.yaml as text, keeping comments: `replace`/`with`, `edits` or `content`. Written only when the result is a valid model, else every problem is reported; works on a broken model too.",
            kind: Kind::Write,
            args_schema: schema::<super::edit_model::EditModelArgs>,
            result_schema: schema::<super::edit_model::EditModelResult>,
            run: Runner::Dir(|at, loc, a| {
                Ok(Output::EditModel(super::edit_model::run(
                    at,
                    loc,
                    &args(a)?,
                )?))
            }),
        },
        Operation {
            name: "check",
            title: "Check",
            description: "Validate every item against the model: diagnostics and counts.",
            kind: Kind::Read,
            args_schema: schema::<CheckArgs>,
            result_schema: schema::<CheckResult>,
            run: Runner::Project(|ws, a| {
                let a: CheckArgs = args(a)?;
                Ok(Output::Check(check::run(
                    ws,
                    &CheckArgs { fix: false, ..a },
                )?))
            }),
        },
        Operation {
            name: "info",
            title: "Project information",
            description: "How far the project is, then its numbers: items and links per type, documents, references, external projects, coverage.",
            kind: Kind::Read,
            args_schema: schema::<InfoArgs>,
            result_schema: schema::<InfoResult>,
            run: Runner::Project(|ws, a| Ok(Output::Info(Box::new(info::run(ws, &args(a)?)?)))),
        },
        Operation {
            name: "coverage",
            title: "Coverage",
            description: "How far each required-link rule is met: covered and total per rule, the items its exceptions excuse (`not_needed`), then those without the link; `unavailable` projects are not counted; `doubts`: why the numbers may promise too much.",
            kind: Kind::Read,
            args_schema: schema::<CoverageArgs>,
            result_schema: schema::<CoverageResult>,
            run: Runner::Project(|ws, a| Ok(Output::Coverage(coverage::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "known_gaps",
            title: "Known gaps",
            description: "The missing links and fields the project accepts for now, by reason, or with `add` accept today's: a person's decision, so no MCP tool.",
            kind: Kind::Write,
            args_schema: schema::<KnownGapsArgs>,
            result_schema: schema::<KnownGapsResult>,
            run: Runner::Project(|ws, a| {
                Ok(Output::KnownGaps(super::known_gaps::run(ws, &args(a)?)?))
            }),
        },
        Operation {
            name: "events",
            title: "Events of a run",
            description: "Judge a run by the `<tyr-event>`s in its files: per event type, each target's outcome and each item's status through links, worst first.",
            kind: Kind::Read,
            args_schema: schema::<super::events::EventsArgs>,
            result_schema: schema::<super::events::EventsResult>,
            run: Runner::Project(|ws, a| Ok(Output::Events(super::events::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "projects",
            title: "Projects",
            description: "The opened project and its external projects, with each one's directory and version (tag or commit), and why one is unavailable.",
            kind: Kind::Read,
            args_schema: schema::<ProjectsArgs>,
            result_schema: schema::<ProjectsResult>,
            run: Runner::Project(|ws, a| Ok(Output::Projects(projects::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "list",
            title: "List items",
            description: "List items by a CEL `query`, type, field, link or words; obsolete ones only with `obsolete`. Query variables: id, type, key, title, text, file, obsolete, fields, links, doc and each field; functions reaches, reached_by, related, links_to, linked_from (see the guide).",
            kind: Kind::Read,
            args_schema: schema::<ListArgs>,
            result_schema: schema::<ListResult>,
            run: Runner::Project(|ws, a| Ok(Output::List(list::list(ws, &args(a)?)?))),
        },
        Operation {
            name: "show",
            title: "Show item",
            description: "One item in full: fields, text, links both ways (broken too), references it writes and that name it, queries that list it, its document's fields, and its `hash`.",
            kind: Kind::Read,
            args_schema: schema::<ShowArgs>,
            result_schema: schema::<ShowResult>,
            run: Runner::Project(|ws, a| Ok(Output::Show(list::show(ws, &args(a)?)?))),
        },
        Operation {
            name: "doc",
            title: "Document",
            description: "A file read as a document: prose with line numbers, items as key and title, lists and tables as they show. Without `file`: the documents and counts.",
            kind: Kind::Read,
            args_schema: schema::<DocArgs>,
            result_schema: schema::<DocResult>,
            run: Runner::Project(|ws, a| Ok(Output::Doc(super::document::run_doc(ws, &args(a)?)?))),
        },
        Operation {
            name: "trace",
            title: "Trace item",
            description: "The tree of items upstream and/or downstream of an item, following links by their direction.",
            kind: Kind::Read,
            args_schema: schema::<TraceArgs>,
            result_schema: schema::<TraceResult>,
            run: Runner::Project(|ws, a| Ok(Output::Trace(list::trace(ws, &args(a)?)?))),
        },
        Operation {
            name: "impact",
            title: "Impact of changes",
            description: "Items added, modified or removed between two versions, and every item downstream of them, nearest first, also in the projects this model lists. External projects' changes count too. Needs `vcs: git`.",
            kind: Kind::Read,
            args_schema: schema::<ImpactArgs>,
            result_schema: schema::<ImpactResult>,
            run: Runner::Project(|ws, a| Ok(Output::Impact(history::impact(ws, &args(a)?)?))),
        },
        Operation {
            name: "report",
            title: "Report",
            description: "The evidence in one report: of a baseline (verdicts, item hashes, trace matrices, what is open) or, with `base`, of a change (word diffs, impact, suspect links, findings and gaps introduced, closed or no longer asked for, reviews). Ask for `summary` first. `base` and `since` need `vcs: git`.",
            kind: Kind::Read,
            args_schema: schema::<super::report::ReportArgs>,
            result_schema: schema::<super::report::ReportResult>,
            run: Runner::Project(|ws, a| {
                Ok(Output::Report(Box::new(super::report::report(
                    ws,
                    &args(a)?,
                )?)))
            }),
        },
        Operation {
            name: "log",
            title: "History",
            description: "The commits that changed items, newest first; of one `item`, also gone, how it went. Paged: call again with `next`. Needs `vcs: git`.",
            kind: Kind::Read,
            args_schema: schema::<LogArgs>,
            result_schema: schema::<LogResult>,
            run: Runner::Project(|ws, a| Ok(Output::Log(history::log(ws, &args(a)?)?))),
        },
        Operation {
            name: "diff",
            title: "Compare versions",
            description: "What changed in items between two versions: fields, links and text, changed words marked. Needs `vcs: git`.",
            kind: Kind::Read,
            args_schema: schema::<DiffArgs>,
            result_schema: schema::<DiffResult>,
            run: Runner::Project(|ws, a| {
                Ok(Output::Diff(Box::new(super::diff::diff(ws, &args(a)?)?)))
            }),
        },
        Operation {
            name: "create",
            title: "Create item",
            description: "Create items in `file` (in a source file: above the code at `line`), `after`/`before` an item or `under` a heading; `items` makes several, `prose` turns a document's text into an item, naming what is `left_out`: look with `check` first. It writes no code: write a test's function first.",
            kind: Kind::Write,
            args_schema: schema::<CreateArgs>,
            result_schema: schema::<CreateOutput>,
            run: Runner::Project(|ws, a| {
                // An empty list is a script's that found nothing: no item, and not the one
                // the other arguments would make.
                if a.get("items")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    bail!(InvalidInput, "`items` is empty: nothing was created");
                }
                Ok(Output::Create(create::run_any(ws, &args(a)?)?))
            }),
        },
        Operation {
            name: "set",
            title: "Change fields, title or text",
            description: "Change an item's fields, title or text, or fields of many items, all or nothing: look with `check` first. Values are checked. A new key goes into references. Retire: `obsolete`.",
            kind: Kind::Write,
            args_schema: schema::<SetArgs>,
            result_schema: schema::<SetOutput>,
            run: Runner::Project(|ws, a| Ok(Output::Set(super::set::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "edit_doc",
            title: "Edit document prose",
            description: "Change a Markdown document's prose, never its items: `replace`/`with`, `add`, or `move` a chapter with its items; both by an item or heading.",
            kind: Kind::Write,
            args_schema: schema::<EditDocArgs>,
            result_schema: schema::<EditDocResult>,
            run: Runner::Project(|ws, a| {
                Ok(Output::EditDoc(super::document::run_edit_doc(
                    ws,
                    &args(a)?,
                )?))
            }),
        },
        Operation {
            name: "link",
            title: "Link items",
            description: "Link each item of `from` (or `query`) to each of `to`, all or nothing. One link of a reviewed type records its target as reviewed; several need `review`.",
            kind: Kind::Write,
            args_schema: schema::<LinkArgs>,
            result_schema: schema::<LinkOutput>,
            run: Runner::Project(|ws, a| Ok(Output::Link(link::run_link(ws, &args(a)?)?))),
        },
        Operation {
            name: "unlink",
            title: "Unlink items",
            description: "Remove each link from `from` to `to`: if one is missing, none.",
            kind: Kind::Destructive,
            args_schema: schema::<UnlinkArgs>,
            result_schema: schema::<LinkOutput>,
            run: Runner::Project(|ws, a| Ok(Output::Unlink(link::run_unlink(ws, &args(a)?)?))),
        },
        Operation {
            name: "ref",
            title: "Refer to items",
            description: "Refer to items in `from`'s text: a mention of `to`'s key (`all`: every key) becomes a `<tyr-ref>`, or `list`/`table` add the items to one, which `query` keeps up to date. `remove` takes any out. Not a link: no coverage.",
            kind: Kind::Write,
            args_schema: schema::<RefArgs>,
            result_schema: schema::<RefResult>,
            run: Runner::Project(|ws, a| Ok(Output::Ref(super::reference::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "obsolete",
            title: "Mark obsolete",
            description: "Retire an item without deleting it (`undo`: make it active again). It keeps its id, key and links, is left out of listings and coverage, and is still checked.",
            kind: Kind::Write,
            args_schema: schema::<ObsoleteArgs>,
            result_schema: schema::<ObsoleteResult>,
            run: Runner::Project(|ws, a| Ok(Output::Obsolete(obsolete::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "delete",
            title: "Delete items",
            description: "Remove items never released, or a test's with its function, all or nothing; in a source file only its comment lines, never code. Refused beside code or other text, if linked to, and without `force` if a tag holds one (use `obsolete`) or a reference, list or table names one.",
            kind: Kind::Destructive,
            args_schema: schema::<DeleteArgs>,
            result_schema: schema::<DeleteResult>,
            run: Runner::Project(|ws, a| Ok(Output::Delete(super::delete::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "move",
            title: "Move items",
            description: "Move items to another place or file, keeping ids, links and review fingerprints. Refused where the model does not allow the type there. Sections move with `edit_doc`.",
            kind: Kind::Write,
            args_schema: schema::<super::moving::MoveArgs>,
            result_schema: schema::<super::moving::MoveResult>,
            run: Runner::Project(|ws, a| Ok(Output::Move(super::moving::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "review",
            title: "Review links",
            description: "Mark suspect and unreviewed links of `items` reviewed, after reading both ends; without `items`, list them: `reviewed_version` is the `base` for `diff` of the target. `groups`: links whose targets have only the same small change; `group` marks one after reading it once.",
            kind: Kind::Write,
            args_schema: schema::<ReviewArgs>,
            result_schema: schema::<ReviewResult>,
            run: Runner::Project(|ws, a| Ok(Output::Review(review::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "pins",
            title: "Pinned items",
            description: "The user's pinned items and documents, here and in externals, in their order: a hint of what they work on. Only the user changes them; to suggest items, use `point`.",
            kind: Kind::Read,
            args_schema: schema::<pins::PinsArgs>,
            result_schema: schema::<pins::PinsResult>,
            run: Runner::Project(|ws, a| Ok(Output::Pins(pins::pins(ws, &args(a)?)?))),
        },
        Operation {
            name: "pin",
            title: "Pin items",
            description: "Pin items or documents to the user's list in every UI: new ones last, or at `at` (1 the first), moving one already pinned. The list is the user's, kept in their state directory, not in the project; it changes no project file and works on a read-only project too. Not offered over MCP: an assistant points at items with `point`.",
            kind: Kind::Write,
            args_schema: schema::<pins::PinArgs>,
            result_schema: schema::<pins::PinResult>,
            run: Runner::Project(|ws, a| Ok(Output::Pin(pins::pin(ws, &args(a)?)?))),
        },
        Operation {
            name: "unpin",
            title: "Unpin items",
            description: "Take items off the user's pinned list, or all of them with `all`; a pin no longer in the project by the key it had. Not offered over MCP.",
            kind: Kind::Write,
            args_schema: schema::<pins::UnpinArgs>,
            result_schema: schema::<pins::PinResult>,
            run: Runner::Project(|ws, a| Ok(Output::Unpin(pins::unpin(ws, &args(a)?)?))),
        },
        Operation {
            name: "assign_ids",
            title: "Assign ids",
            description: "Fix what tyr writes: ids for new items, links and references written by key, tags in the model's style, stale references, lists, tables, old fingerprints, values in derived fields. `check` lists every finding.",
            kind: Kind::Write,
            args_schema: schema::<check::AssignIdsArgs>,
            result_schema: schema::<CheckResult>,
            run: Runner::Project(|ws, a| {
                let a: check::AssignIdsArgs = args(a)?;
                Ok(Output::Check(check::run(
                    ws,
                    &CheckArgs {
                        fix: true,
                        // Every finding is `check`'s answer, asked for when wanted.
                        summary: true,
                        paths: a.paths,
                        ..CheckArgs::default()
                    },
                )?))
            }),
        },
    ]
}

/// The operation with this name.
pub fn find(name: &str) -> Result<Operation> {
    operations()
        .into_iter()
        .find(|o| o.name == name)
        .ok_or_else(|| crate::err!(NotFound, "unknown operation '{name}'"))
}

/// A write only the UIs offer, in no registry: no tool, no command and no schema has it, and the
/// command line does the same in several steps (ADR 0064). It runs as every other write does:
/// under the lock, on the files as they are.
pub fn of_uis(name: &str) -> Option<Operation> {
    let (title, run): (_, fn(&mut Workspace, Value) -> Result<Output>) = match name {
        "split" => ("Split an item", |ws, a| {
            Ok(Output::Split(Box::new(super::split::run(ws, &given(a)?)?)))
        }),
        "undo_split" => ("Undo a split", |ws, a| {
            Ok(Output::UndoSplit(super::split::undo::run(ws, &given(a)?)?))
        }),
        _ => return None,
    };
    Some(Operation {
        name: if name == "split" {
            "split"
        } else {
            "undo_split"
        },
        title,
        description: "",
        kind: Kind::Write,
        args_schema: any_object,
        result_schema: any_object,
        run: Runner::Project(run),
    })
}

/// The arguments of one of [`of_uis`], which have no schema.
fn given<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| crate::err!(InvalidInput, "invalid arguments: {e}"))
}

/// Every operation with its schemas, as printed by `tyr schema`.
pub fn describe(only: Option<&str>) -> Result<Value> {
    let ops: Vec<Operation> = match only {
        Some(n) => vec![find(n)?],
        None => operations(),
    };
    Ok(json!({
        "api_version": API_VERSION,
        "operations": ops.iter().map(|o| json!({
            "name": o.name,
            "title": o.title,
            "description": o.description,
            "kind": o.kind,
            "args": (o.args_schema)(),
            "result": (o.result_schema)(),
        })).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests;
