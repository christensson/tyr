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
            let command = h.read_only.as_deref()?;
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
    /// only read (`known_gaps` without `add` or with `check`, `review` with `list`, or with neither `items` nor `group`; `edit_model`, `set` and
    /// `create` with `check`), or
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
            && (flag("list") || args.get("items").is_none_or(none));
        let checks = matches!(self.name, "edit_model" | "set" | "create") && flag("check");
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
    // `force` of `init` is in no schema and not offered: it is not given from here
    // ([`Operation::not_from_here`]).
    let schema = schema::<T>();
    let known: Vec<&str> = (rest.split('`').skip(1).step_by(2))
        .filter(|&k| k != "force" || schema["properties"]["force"].is_object())
        .collect();
    let at = rest.rfind(" at line ").map_or("", |k| &rest[k..]);
    unknown_argument(name, at, &known)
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
            description: "Refer to items in `from`'s text: a mention of `to`'s key becomes a `<tyr-ref>`, or `list`/`table` add the items to a list or table, which `query` keeps up to date. `remove` takes references, lists or tables out. Not a link: no coverage.",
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
            description: "Mark the suspect or unreviewed links of `items` reviewed, after reading both ends; without `items`, list them: `reviewed_version` is the `base` for `diff` of the target. `groups`: links whose targets have only the same small change; `group` marks one after reading it once.",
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
            description: "Fix what tyr writes: ids for new items, links and references written by key, tags in the model's style, stale references, lists, tables, old fingerprints. `check` lists every finding.",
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
mod tests {
    use super::*;
    use crate::api::{check, create, link};
    use std::path::Path;

    /// A temporary copy of `examples/brake`.
    fn example() -> tempfile::TempDir {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                let t = to.join(e.file_name());
                if e.file_type().unwrap().is_dir() {
                    copy(&e.path(), &t);
                } else {
                    std::fs::copy(e.path(), t).unwrap();
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            d.path(),
        );
        d
    }

    /// Every file below `dir` with its content, to see that nothing was written.
    fn contents(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        for e in ignore::WalkBuilder::new(dir).hidden(false).build() {
            let e = e.unwrap();
            if e.file_type().is_some_and(|t| t.is_file()) {
                out.push((e.path().to_path_buf(), std::fs::read(e.path()).unwrap()));
            }
        }
        out.sort();
        out
    }

    /// <tyr-item id="bcb38aeb-b32c-4547-82ea-0acf056cab95" type="unittest">
    /// Over every operation: an argument that is a list of texts takes one text, and one of
    /// another type than its schema's is refused by its name, with what is expected and given;
    /// an entry of a list is told by its number. `review` of one item given as a text is a
    /// write like a list of one.
    /// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
    /// </tyr-item>
    #[test]
    fn arguments_of_another_type_are_named() {
        let d = example();
        for op in operations() {
            let schema = (op.args_schema)();
            for (name, prop) in schema["properties"].as_object().into_iter().flatten() {
                let refused = |v: Value| {
                    // Of the opened example as it is, each on its own.
                    op.run_in(
                        d.path(),
                        Access::ReadOnly,
                        Locations::default(),
                        json!({name: v}),
                    )
                    .err()
                    .map(|e| e.message)
                };
                let is = |t: &str| prop["type"] == t || prop["type"][0] == t;
                let at = format!("invalid arguments: `{name}`: expected ");
                if is("array") && prop["items"]["type"] == "string" {
                    let one: Result<Value> = read_by_name(op.name, json!({name: "x"}));
                    let said = one.err().map_or(String::new(), |e| e.message);
                    assert!(
                        !said.contains("sequence") && !said.contains("a list"),
                        "{} {name}: {said}",
                        op.name
                    );
                }
                if op.kind != Kind::Read {
                    continue;
                }
                for (t, wrong) in [("integer", "x"), ("boolean", "x")] {
                    if is(t) && prop["type"][1] != "string" {
                        let said = refused(json!(wrong)).unwrap_or_default();
                        assert!(
                            said.starts_with(&at) && said.ends_with("got \"x\""),
                            "{} {name}: {said}",
                            op.name
                        );
                    }
                }
                if is("string") {
                    let said = refused(json!(5)).unwrap_or_default();
                    assert!(
                        said.starts_with(&at) && said.ends_with(", got 5"),
                        "{} {name}: {said}",
                        op.name
                    );
                }
            }
        }
        let nested = json!({"items": [{"title": "a"}, {"title": 5}]});
        let e = args::<CreateArgs>(nested).err().unwrap();
        assert_eq!(
            e.message,
            "invalid arguments: `items` entry 2, `title`: expected text, got 5"
        );
        let e = args::<LogArgs>(json!({"depth": "al"})).err().unwrap();
        assert_eq!(
            e.message,
            "invalid arguments: `depth`: expected a number or `all`, got \"al\""
        );
        for wrong in [json!("nope"), json!(["nope"])] {
            let e = args::<crate::api::report::ReportArgs>(json!({"sections": wrong}));
            let said = e.err().unwrap().message;
            assert!(said.starts_with("invalid arguments: `sections`"), "{said}");
            assert!(
                said.contains("`verdict`") && said.ends_with("got \"nope\""),
                "{said}"
            );
        }
        let review = find("review").unwrap();
        assert!(review.writes(&json!({"items": "SW-BRK-1"})));
        assert!(!review.writes(&json!({"items": []})) && !review.writes(&json!({})));
    }

    /// The arguments `v` read as those of the operation `op`, the write ones too.
    fn read_by_name(op: &str, v: Value) -> Result<Value> {
        use crate::api::{moving::MoveArgs, pins, report::ReportArgs};
        let read = match op {
            "check" => args::<CheckArgs>(v).err(),
            "assign_ids" => args::<check::AssignIdsArgs>(v).err(),
            "info" => args::<InfoArgs>(v).err(),
            "coverage" => args::<CoverageArgs>(v).err(),
            "known_gaps" => args::<KnownGapsArgs>(v).err(),
            "events" => args::<crate::api::events::EventsArgs>(v).err(),
            "list" => args::<ListArgs>(v).err(),
            "trace" => args::<TraceArgs>(v).err(),
            "impact" => args::<ImpactArgs>(v).err(),
            "report" => args::<ReportArgs>(v).err(),
            "log" => args::<LogArgs>(v).err(),
            "diff" => args::<DiffArgs>(v).err(),
            "create" => args::<CreateArgs>(v).err(),
            "set" => args::<SetArgs>(v).err(),
            "link" => args::<LinkArgs>(v).err(),
            "unlink" => args::<UnlinkArgs>(v).err(),
            "ref" => args::<RefArgs>(v).err(),
            "delete" => args::<DeleteArgs>(v).err(),
            "move" => args::<MoveArgs>(v).err(),
            "review" => args::<ReviewArgs>(v).err(),
            "pin" => args::<pins::PinArgs>(v).err(),
            "unpin" => args::<pins::UnpinArgs>(v).err(),
            op => panic!("add {op} here: a list of texts among its arguments takes one text"),
        };
        read.map_or(Ok(Value::Null), Err)
    }

    /// <tyr-item id="3054fdc6-a2a9-4089-ad1f-de6f47d8a82a" type="unittest">
    /// The registry has unique names, a kind per operation, and object schemas for
    /// arguments and results; `describe` carries the API version.
    /// <tyr-link type="verifies" target="0649049f-6c02-47b5-addd-a54162fe25dc"></tyr-link>
    /// <tyr-link type="verifies" target="89ca6405-c79f-4dd0-8696-cd188ba604cf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn registry_and_schemas() {
        let ops = operations();
        let mut names: Vec<_> = ops.iter().map(|o| o.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), ops.len(), "duplicate operation names");
        for o in &ops {
            for s in [(o.args_schema)(), (o.result_schema)()] {
                assert_eq!(s["type"], "object", "{}: {s}", o.name);
                assert!(s["$schema"].as_str().unwrap().contains("2020-12"));
            }
            assert!(!o.description.is_empty());
        }
        assert_eq!(find("unlink").unwrap().kind, Kind::Destructive);
        assert_eq!(find("list").unwrap().kind, Kind::Read);
        assert_eq!(find("nope").unwrap_err().kind, ErrorKind::NotFound);
        let d = describe(Some("show")).unwrap();
        assert_eq!(d["api_version"], API_VERSION);
        assert_eq!(d["operations"][0]["args"]["required"][0], "item");
    }

    /// <tyr-item id="c7f4a9d1-52e8-4b06-83ad-1e9b60d5f274" type="unittest">
    /// An id that two items have names neither: every operation refuses it, by the id, a
    /// prefix of it or the key of the copy, naming both places, and writes nothing; the
    /// copy with the first's key is one finding. What the check advises, step by step, ends
    /// in a clean check with the first item untouched, and `check --fix` writes to neither.
    /// <tyr-link type="verifies" target="3c943c1a-272c-4d93-8361-747647f53bd3"></tyr-link>
    /// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_shared_id_names_no_item() {
        const ID: &str = "5fe15014-0a1b-4c2d-8e3f-000000000001";
        let item = |key: &str, text: &str| {
            format!("<tyr-item id=\"{ID}\" type=\"req\" key=\"{key}\">\n{text}\n</tyr-item>\n")
        };
        let first = item("S-1", "The first.");
        let other = "<tyr-item id=\"6aa15014-0a1b-4c2d-8e3f-000000000002\" type=\"req\" key=\"S-3\">\nAnother.\n</tyr-item>\n";
        for (file, line) in [("app.md", 9), ("copy.md", 1)] {
            let d = tempfile::tempdir().unwrap();
            let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
            write(
                "tyr-model.yaml",
                concat!(
                    "files:\n  - {name: markdown, tags: hidden}\n",
                    "items:\n  - name: req\n    fields:\n",
                    "      - {name: key, type: {type: pattern, regex: 'S-\\d+'}, unique: true}\n",
                    "      - {name: note, type: string}\n",
                    "links:\n  - {name: refines, from: req, to: req, review: true}\n",
                ),
            );
            write("app.md", &format!("{first}\n{other}"));
            let copy = |text: &str| {
                let old = if file == "app.md" {
                    format!("{first}\n{other}\n")
                } else {
                    String::new()
                };
                write(file, &format!("{old}{text}"));
            };
            copy(&item("S-2", "The copy."));
            let before = contents(d.path());
            let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            let says = format!(
                "'5fe15014' is the id of 2 items: app.md:1, {file}:{line} (see `tyr check`)"
            );
            for name in [ID, "5fe15014", "S-1", "S-2"] {
                for (op, args) in [
                    ("set", json!({"item": name, "fields": ["note=x"]})),
                    ("set", json!({"item": name, "title": "X"})),
                    (
                        "link",
                        json!({"from": name, "link_type": "refines", "to": "S-3"}),
                    ),
                    ("unlink", json!({"from": name, "to": "S-3"})),
                    ("ref", json!({"from": name, "to": ["S-3"]})),
                    ("obsolete", json!({"item": name})),
                    ("delete", json!({"items": ["S-3", name]})),
                    ("move", json!({"items": [name], "to": "b.md"})),
                    ("move", json!({"items": ["S-3"], "after": name})),
                    ("review", json!({"items": [name]})),
                    (
                        "create",
                        json!({"type": "req", "title": "X", "before": name}),
                    ),
                    (
                        "link",
                        json!({"from": "S-3", "link_type": "refines", "to": name}),
                    ),
                    ("ref", json!({"from": "S-3", "to": [name], "list": true})),
                    ("pin", json!({"items": [name]})),
                    (
                        "create",
                        json!({"type": "req", "file": "app.md", "items": [
                            {"title": "X"}, {"title": "Y", "link": [format!("refines={name}")]}
                        ]}),
                    ),
                    (
                        "create",
                        json!({"type": "req", "file": "app.md", "items": [
                            {"title": "X"}, {"title": "Y", "after": name}
                        ]}),
                    ),
                    (
                        "edit_doc",
                        json!({"file": "app.md", "add": "X", "after": name}),
                    ),
                ] {
                    let e = find(op).unwrap().run(&mut ws, args.clone()).err();
                    let e = e.unwrap_or_else(|| panic!("{op} {args} was done"));
                    assert_eq!(e.kind, ErrorKind::Ambiguous, "{op} {args}: {e}");
                    assert!(e.to_string().contains(&says), "{op} {args}: {e}");
                }
            }
            for (op, args) in [
                ("show", json!({"item": ID})),
                ("trace", json!({"item": ID})),
            ] {
                let e = find(op).unwrap().run(&mut ws, args).err().unwrap();
                assert!(e.to_string().contains(&says), "{op}: {e}");
            }
            let run = |ws: &mut Workspace, op: &str, args: Value| {
                (find(op).unwrap().run(ws, args)).unwrap_or_else(|e| panic!("{op}: {e}"))
            };
            // By a key of its own each can be read.
            run(&mut ws, "show", json!({"item": "S-1"}));
            assert_eq!(contents(d.path()), before);

            let codes = |ws: &Workspace| -> Vec<String> {
                let found = crate::check::check(&ws.snapshot().world());
                found.iter().map(|d| d.code.as_str().to_string()).collect()
            };
            copy(&item("S-1", "The copy."));
            ws.refresh().unwrap();
            assert_eq!(codes(&ws), ["duplicate-id"]);
            // As it says: the id out of the tag, `check --fix`, then the key's own finding.
            copy(&item("S-1", "The copy.").replace(&format!("id=\"{ID}\" "), ""));
            ws.refresh().unwrap();
            run(&mut ws, "assign_ids", json!({}));
            assert_eq!(codes(&ws), ["duplicate-unique-value"]);
            let copied = ws.project().items.iter().find(|i| i.title == "The copy.");
            let id = copied.unwrap().id.clone();
            run(&mut ws, "set", json!({"item": id, "fields": ["key=S-#"]}));
            assert!(codes(&ws).is_empty());
            let text = std::fs::read_to_string(d.path().join("app.md")).unwrap();
            assert!(text.starts_with(&first), "{text}");
            // Items without an id are no copies of each other.
            let none = "<tyr-item type=\"req\" key=\"S-9\">\nNo id.\n</tyr-item>\n";
            copy(&format!("{none}\n{none}"));
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let both = codes(&ws);
            assert_eq!(both, ["missing-id", "missing-id", "duplicate-unique-value"]);
        }
    }

    /// <tyr-item id="7c0e5b92-1d38-4fa6-9e47-b3a8d6120f5c" type="unittest">
    /// No write goes around an unresolved merge conflict: each is refused, naming the first,
    /// with every file as it was, also a move into such a file and out of it; one that takes
    /// a conflict away is done, and `check --fix` repairs the other files and leaves this one.
    /// <tyr-link type="verifies" target="48f7b1d0-a075-4faf-b5dd-9597f56a869d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_only_takes_a_conflict_away() {
        let item = |n: u32, text: &str| {
            format!(
                "<tyr-item id=\"7aa15014-0a1b-4c2d-8e3f-00000000000{n}\" type=\"req\" key=\"R-{n}\">\n{text}\n</tyr-item>\n"
            )
        };
        let conflict = "<<<<<<< HEAD\nOurs.\n=======\nTheirs.\n>>>>>>> light\n";
        for nl in ["\n", "\r\n"] {
            let d = tempfile::tempdir().unwrap();
            let write =
                |f: &str, t: String| std::fs::write(d.path().join(f), t.replace('\n', nl)).unwrap();
            write(
                "tyr-model.yaml",
                concat!(
                    "files:\n  - {name: markdown, tags: hidden}\n",
                    "items:\n  - name: req\n    fields:\n",
                    "      - {name: key, type: string, unique: true}\n",
                    "      - {name: note, type: string}\n",
                    "links:\n  - {name: refines, from: req, to: req}\n",
                )
                .to_string(),
            );
            // One conflict in the prose, one in the text of R-2; R-4 has no id.
            let no_id = "<tyr-item type=\"req\" key=\"R-4\">\nD.\n</tyr-item>\n";
            let prose = format!(
                "# A\n\n{conflict}\n{}\n{}\n{no_id}",
                item(1, "A."),
                item(2, conflict.trim_end())
            );
            write("a.md", prose);
            write(
                "b.md",
                format!("{}\n{}", item(3, "C."), no_id.replace("R-4", "R-5")),
            );
            let before = contents(d.path());
            let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            let run = |ws: &mut Workspace, op: &str, args: Value| {
                ws.refresh().unwrap();
                let r = find(op).unwrap().run(ws, args);
                let _ = ws.refresh();
                r
            };
            for (op, args) in [
                ("set", json!({"item": "R-1", "fields": ["note=x"]})),
                ("set", json!({"item": "R-1", "text": "New."})),
                (
                    "link",
                    json!({"from": "R-1", "link_type": "refines", "to": "R-3"}),
                ),
                ("obsolete", json!({"item": "R-1"})),
                ("delete", json!({"items": ["R-3", "R-1"]})),
                ("move", json!({"items": ["R-3"], "to": "a.md"})),
                ("move", json!({"items": ["R-1"], "to": "b.md"})),
                ("move", json!({"items": ["R-2"], "to": "b.md"})),
                (
                    "create",
                    json!({"type": "req", "file": "a.md", "title": "X"}),
                ),
                (
                    "create",
                    json!({"type": "req", "after": "R-1", "title": "X"}),
                ),
                ("edit_doc", json!({"file": "a.md", "add": "X"})),
            ] {
                let e = run(&mut ws, op, args.clone()).err();
                let e = e.unwrap_or_else(|| panic!("{op} {args} was not refused"));
                assert_eq!(
                    e.kind,
                    crate::ErrorKind::Conflict,
                    "{op} {args}: {}",
                    e.message
                );
                assert!(
                    e.message
                        .contains("holds an unresolved merge conflict; resolve it first"),
                    "{op} {args}: {}",
                    e.message
                );
                assert_eq!(contents(d.path()), before, "{op} {args}");
            }
            let e = run(&mut ws, "obsolete", json!({"item": "R-1"}))
                .err()
                .unwrap();
            assert!(e.message.starts_with("a.md:3 holds"), "{}", e.message);
            // The other file is repaired, this one left; both conflicts are still errors.
            run(&mut ws, "assign_ids", json!({})).unwrap();
            let now = contents(d.path());
            let differ: Vec<_> = (now.iter().zip(&before))
                .filter(|(a, b)| a != b)
                .map(|(a, _)| a.0.clone())
                .collect();
            assert_eq!(
                format!("{differ:?}").matches("b.md").count(),
                1,
                "{differ:?}"
            );
            assert_eq!(differ.len(), 1);
            let conflicts = |ws: &Workspace| {
                (ws.project().diagnostics.iter())
                    .filter(|d| d.code == crate::diagnostic::Code::ConflictMarker)
                    .count()
            };
            assert_eq!(conflicts(&ws), 2);
            // Written over: one conflict less. Then the item with the other cannot be edited
            // but deleted, once the prose is resolved in the file.
            run(&mut ws, "set", json!({"item": "R-2", "text": "Both."})).unwrap();
            assert_eq!(conflicts(&ws), 1);
            let left = std::fs::read_to_string(d.path().join("a.md")).unwrap();
            std::fs::write(
                d.path().join("a.md"),
                left.replace(&conflict.replace('\n', nl), "")
                    .replace("Both.", conflict.replace('\n', nl).trim_end()),
            )
            .unwrap();
            run(&mut ws, "delete", json!({"items": ["R-2"]})).unwrap();
            assert_eq!(conflicts(&ws), 0);
            run(&mut ws, "set", json!({"item": "R-1", "fields": ["note=x"]})).unwrap();
        }
    }

    /// <tyr-item id="e92b7c04-6d1f-4a83-b5e7-48f0a3c916db" type="unittest">
    /// An item in a blockquote is not written: every operation on it or next to it is
    /// refused, a call for several items too before the first is changed, and no byte
    /// changes; no place beside it is offered. The item with a quote in its text, the one
    /// whose wrapped tag ends in a `>` of its own line, and new items at the document's end
    /// are written as ever, and `check --fix` leaves the quoted one.
    /// <tyr-link type="verifies" target="16e8921d-179d-4592-87f2-c1e15386e54a"></tyr-link>
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_in_a_quote_is_not_written() {
        let item = |n: usize, text: &str| {
            format!(
                concat!(
                    "```xml tyr\n<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000{n}\" type=\"req\" key=\"R-{n}\">\n```\n\n",
                    "{text}\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"aaaaaaaa-0000-4000-8000-000000000009\"/>\n</tyr-item>\n```\n"
                ),
                n = n,
                text = text
            )
        };
        let quote = |t: &str| -> String {
            (t.lines())
                .map(|l| format!("> {l}").trim_end().to_string() + "\n")
                .collect()
        };
        let wrapped = concat!(
            "```xml tyr\n<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000009\" type=\"req\" key=\"R-9\"\n",
            "><tyr-field name=\"note\">x</tyr-field>\n```\n\nWrapped.\n\n```xml tyr\n</tyr-item>\n```\n"
        );
        let text = [
            "# Doc\n",
            &item(1, "First.\n\n> A quote in its text."),
            &quote(&item(2, "Quoted.")),
            &item(3, "Third."),
            wrapped,
        ]
        .join("\n");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            concat!(
                "files:\n  - {name: markdown, line_width: 70}\n",
                "items:\n  - name: req\n    fields:\n",
                "      - {name: key, type: string, unique: true}\n",
                "      - {name: note, type: string}\n",
                "      - {name: long, type: markdown}\n",
                "links:\n  - {name: refines, from: req, to: req, review: true}\n",
            ),
        )
        .unwrap();
        std::fs::write(d.path().join("a.md"), &text).unwrap();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let quoted: Vec<String> = (crate::check::check(&ws.snapshot().world()).iter())
            .filter(|d| d.code == crate::diagnostic::Code::ItemInQuote)
            .map(|d| format!("{} {:?}", d.line, d.severity))
            .collect();
        assert_eq!(quoted, ["17 Warning"]);
        let before = contents(d.path());
        for (op, args) in [
            ("set", json!({"item": "R-2", "fields": ["note=x"]})),
            ("set", json!({"item": "R-2", "fields": {"long": "a\n\nb"}})),
            ("set", json!({"item": "R-2", "title": "X"})),
            ("set", json!({"item": "R-2", "text": "X"})),
            (
                "link",
                json!({"from": "R-2", "link_type": "refines", "to": "R-3"}),
            ),
            ("unlink", json!({"from": "R-2", "to": "R-9"})),
            ("ref", json!({"from": "R-2", "to": ["R-3"], "list": true})),
            (
                "ref",
                json!({"from": "a.md", "to": ["R-3"], "list": true, "after": "R-2"}),
            ),
            ("review", json!({"items": ["R-2"]})),
            ("review", json!({"items": ["a.md"]})),
            ("obsolete", json!({"item": "R-2"})),
            ("delete", json!({"items": ["R-2"]})),
            ("delete", json!({"items": ["R-3", "R-2"]})),
            (
                "delete",
                json!({"items": ["R-3", "R-2"], "keep_text": true}),
            ),
            ("move", json!({"items": ["R-2"], "to": "b.md"})),
            ("move", json!({"items": ["R-3", "R-2"], "to": "b.md"})),
            ("move", json!({"items": ["R-1"], "after": "R-2"})),
            ("move", json!({"items": ["R-3"], "before": "R-2"})),
            (
                "create",
                json!({"type": "req", "title": "X", "after": "R-2"}),
            ),
            (
                "create",
                json!({"type": "req", "title": "X", "before": "R-2"}),
            ),
            (
                "create",
                json!({"type": "req", "file": "a.md", "items": [
                    {"title": "X"}, {"title": "Y", "after": "R-2"}
                ]}),
            ),
            (
                "edit_doc",
                json!({"file": "a.md", "add": "X", "after": "R-2"}),
            ),
            (
                "edit_doc",
                json!({"file": "a.md", "add": "X", "before": "R-2"}),
            ),
        ] {
            let e = find(op).unwrap().run(&mut ws, args.clone()).err();
            let e = e.unwrap_or_else(|| panic!("{op} {args} was done"));
            assert_eq!(e.kind, ErrorKind::NotAllowed, "{op} {args}: {e}");
            assert!(
                e.to_string().contains("in a blockquote"),
                "{op} {args}: {e}"
            );
            assert_eq!(contents(d.path()), before, "{op} {args}");
        }
        let outline = crate::api::place::outline(&ws, "a.md").unwrap();
        let places = serde_json::to_string(&outline).unwrap();
        assert!(places.contains("R-1") && places.contains("R-3"), "{places}");
        assert!(!places.contains("R-2"), "{places}");

        let mut run = |op: &str, args: Value| {
            (find(op).unwrap().run(&mut ws, args)).unwrap_or_else(|e| panic!("{op}: {e}"))
        };
        // Its long tag is neither wrapped nor reported as one to wrap.
        run("assign_ids", json!({}));
        let Output::Check(left) = run("check", json!({})) else {
            panic!("no check")
        };
        let long = crate::diagnostic::Code::LongTag;
        assert!(left.diagnostics.iter().flatten().all(|d| d.code != long));
        run("set", json!({"item": "R-1", "fields": ["note=x"]}));
        run("set", json!({"item": "R-9", "fields": ["note=y"]}));
        run(
            "create",
            json!({"type": "req", "title": "Last", "file": "a.md"}),
        );
        run("move", json!({"items": ["R-1"], "after": "R-3"}));
        let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
        assert!(now.contains(&quote(&item(2, "Quoted."))), "{now}");
        assert!(now.contains("name=\"note\">y<"), "{now}");
    }

    /// <tyr-item id="5a7d2e90-1c4b-4b3f-9e68-c20f7d81a5b6" type="unittest">
    /// No operation takes an argument it does not have, in its nested objects neither: the
    /// refusal names it with the one meant or those there are, and nothing is written.
    /// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_arguments_are_refused() {
        fn open_objects(v: &Value, at: &str, out: &mut Vec<String>) {
            if v["properties"].is_object() && v["additionalProperties"] != json!(false) {
                out.push(at.to_string());
            }
            for (k, x) in v.as_object().into_iter().flatten() {
                open_objects(x, &format!("{at}.{k}"), out);
            }
        }
        let mut open = Vec::new();
        for o in operations() {
            let schema = (o.args_schema)();
            assert_eq!(schema["additionalProperties"], false, "{}", o.name);
            open_objects(&schema, o.name, &mut open);
        }
        assert!(
            open.is_empty(),
            "without deny_unknown_fields, so that a misspelt argument is ignored: {open:?}"
        );

        let d = example();
        let before = contents(d.path());
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        for (op, args, says) in [
            (
                "create",
                json!({"type": "test", "file": "tests/test_x.py", "links": ["SW-BRK-1"]}),
                "invalid arguments: unknown argument 'links'; did you mean 'link'?",
            ),
            (
                "create",
                json!({"type": "test", "file": "tests/test_x.py", "items": [
                    {"title": "One"}, {"title": "Two", "txet": "x"}
                ]}),
                "unknown argument 'txet'; did you mean 'text'?",
            ),
            (
                "set",
                json!({"item": "SW-BRK-1", "edits": [{"replace": "a", "with": "b", "all": true}]}),
                "unknown argument 'all'; there are replace, with",
            ),
            (
                "projects",
                json!({"every": true}),
                "unknown argument 'every'; there are all",
            ),
            (
                "init",
                json!({"forc": true}),
                "unknown argument 'forc'; there are id, index",
            ),
            (
                "pins",
                json!({"x": 1}),
                "unknown argument 'x'; there are none",
            ),
        ] {
            let out = find(op).unwrap().run(&mut ws, args);
            let e = out.err().expect(op);
            assert_eq!(e.kind, ErrorKind::InvalidInput);
            assert!(e.to_string().contains(says), "{op}: {e}");
        }
        assert_eq!(contents(d.path()), before);
    }

    /// <tyr-item id="e30abc6d-2d76-4dc1-8e2b-bd2758db39a9" type="unittest">
    /// A read-only workspace refuses every write operation of the registry and every
    /// writing library function, and leaves the files untouched; `review` with `list`, or
    /// without items, only reads and runs, and `pin` and `unpin`, which change the user's
    /// pins and no project file, are not refused.
    /// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn read_only_refuses_writes() {
        let d = example();
        let before = contents(d.path());
        let mut ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let args = |name: &str| match name {
            "create" => json!({"type": "test", "file": "tests/test_x.py", "title": "X"}),
            "link" | "unlink" => json!({"from": "SW-BRK-1", "to": "SYS-BRK-2"}),
            "set" => json!({"item": "SW-BRK-1", "fields": ["status=draft"]}),
            "show" | "trace" | "log" | "diff" | "obsolete" => json!({"item": "SW-BRK-1"}),
            "review" => json!({"items": ["."]}),
            "events" => json!({"paths": ["test-results/run.log"]}),
            "known_gaps" => json!({"add": true, "rules": ["verifies"], "reason": "Later."}),
            _ => json!({}),
        };
        let mut writes = 0;
        for o in operations() {
            let r = o.run(&mut ws, args(o.name));
            if matches!(o.name, "impact" | "log" | "diff") {
                // History needs `vcs:` in the model, which the example does not set.
                assert_eq!(
                    r.err().map(|e| e.kind),
                    Some(ErrorKind::NotAllowed),
                    "{}",
                    o.name
                );
            } else if o.personal() {
                // The user's own pins, not the project's files: not refused.
                let kind = r.err().map(|e| e.kind);
                assert!(kind != Some(ErrorKind::ReadOnly), "{}", o.name);
            } else if o.kind == Kind::Read {
                assert!(r.is_ok(), "{}: {:?}", o.name, r.err());
            } else {
                writes += 1;
                assert_eq!(
                    r.err().map(|e| e.kind),
                    Some(ErrorKind::ReadOnly),
                    "{}",
                    o.name
                );
            }
        }
        assert_eq!(writes, 14); // init, edit_model, edit_doc, ref, delete and move among them
        // Listing the links to review only reads: allowed.
        let review = find("review").unwrap();
        let listed = review.run(&mut ws, json!({"list": true}));
        assert!(listed.is_ok(), "{:?}", listed.err());
        // So does `review` without items, which lists them too.
        assert!(!review.writes(&json!({})) && review.writes(&json!({"items": ["."]})));
        let listed = review.run(&mut ws, json!({}));
        assert!(listed.is_ok(), "{:?}", listed.err());
        // The library functions check too, not only the registry.
        let l = link::LinkOne {
            from: "SW-BRK-1".into(),
            link_type: None,
            to: "SYS-BRK-2".into(),
            ..Default::default()
        };
        assert_eq!(link::link(&ws, &l).unwrap_err().kind, ErrorKind::ReadOnly);
        assert_eq!(link::unlink(&ws, &l).unwrap_err().kind, ErrorKind::ReadOnly);
        let c: create::CreateArgs =
            serde_json::from_value(json!({"type": "test", "file": "tests/test_x.py"})).unwrap();
        assert_eq!(create::run(&ws, &c).unwrap_err().kind, ErrorKind::ReadOnly);
        // Without a file, create only renders the item, which is allowed.
        let c: create::CreateArgs = serde_json::from_value(json!({"type": "test"})).unwrap();
        assert!(create::run(&ws, &c).is_ok());
        let fix = check::run(
            &mut ws,
            &CheckArgs {
                fix: true,
                ..CheckArgs::default()
            },
        );
        assert_eq!(fix.unwrap_err().kind, ErrorKind::ReadOnly);
        assert_eq!(contents(d.path()), before);
    }

    /// <tyr-item id="72cead10-16d1-4ab5-8d42-5725a0012579" type="unittest">
    /// The calls that only read, `review` with `list`, `edit_model` and `set` with `check`, run on a
    /// read-only project, opened `--readonly` or marked `readonly: true` by the project that
    /// opened it, in every way the registry runs a call, and return at once while another
    /// writer holds the project's write lock; `set` there is refused as read-only.
    /// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_reading_calls_run_read_only_without_the_lock() {
        let d = example();
        let before = contents(d.path());
        let dir = d.path().to_path_buf();
        let reads = [
            ("review", json!({"list": true})),
            ("review", json!({"items": ["SW-BRK-1"], "list": true})),
            ("edit_model", json!({"check": true})),
            (
                "set",
                json!({"check": true, "query": "type == \"sw_req\"", "fields": {"status": "review"}}),
            ),
            (
                "edit_model",
                json!({"check": true, "replace": "name: Brake controller", "with": "name: X"}),
            ),
            (
                "create",
                json!({
                    "type": "sys_req", "file": "requirements/system/brake.md", "check": true,
                    "prose": concat!(
                        "This document holds the system requirements of the brake controller. Items are written\n",
                        "as `<tyr-item>` nodes; see the repository README.",
                    ), "fields": {"key": "SYS-BRK-#", "asil": "QM"},
                }),
            ),
        ];
        assert!(reads.iter().all(|(n, a)| !find(n).unwrap().writes(a)));
        let home = Some(super::super::Home {
            dir: dir.clone(),
            vcs: None,
            id: "tyr/brake-example".into(),
            read_only: Some("tui".into()),
        });
        let kind = |r: Result<Output>| r.err().map(|e| (e.kind, e.message));
        for (name, args) in &reads {
            let op = find(name).unwrap();
            let loc = Locations::default;
            let r = op.run_in(&dir, Access::ReadOnly, loc(), args.clone());
            assert!(r.is_ok(), "{name}: {:?}", kind(r));
            let r = op.run_external(&dir, Access::ReadWrite, loc(), home.clone(), args.clone());
            assert!(r.is_ok(), "{name}: {:?}", kind(r));
            let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let r = op.run(&mut ws, args.clone());
            assert!(r.is_ok(), "{name}: {:?}", kind(r));
            let disk = DiskState::walk(ws.snapshot());
            let (r, _) = op.run_from(&mut ws, args.clone(), &disk);
            assert!(r.is_ok(), "{name}: {:?}", kind(r));
        }
        let set = find("set").unwrap();
        let title = || json!({"item": "SW-BRK-1", "title": "Pedal latency"});
        let r = set.run_in(&dir, Access::ReadOnly, Locations::default(), title());
        assert_eq!(kind(r).map(|k| k.0), Some(ErrorKind::ReadOnly));
        let r = set.run_external(&dir, Access::ReadWrite, Locations::default(), home, title());
        let (k, message) = kind(r).unwrap();
        assert_eq!(k, ErrorKind::ReadOnly);
        assert!(message.contains("readonly: true"), "{message}");
        assert_eq!(contents(d.path()), before);

        // With another writer holding the lock, the reads do not wait for it.
        let root = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let root = root.project().model.root.clone();
        let held = crate::lock::WriteLock::acquire(&root).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (name, args) in reads {
                let op = find(name).unwrap();
                let rw = Access::ReadWrite;
                let r = op.run_in(&dir, rw, Locations::default(), args.clone());
                assert!(r.is_ok(), "{name}: {:?}", r.err());
                let mut ws = Workspace::open(&dir, rw).unwrap();
                assert!(op.run(&mut ws, args).is_ok(), "{name}");
            }
            tx.send(()).unwrap();
        });
        // Long enough for a slow machine; only reached when a read waits for the lock.
        let done = rx.recv_timeout(std::time::Duration::from_secs(30));
        drop(held);
        assert!(
            done.is_ok(),
            "a read failed or waited for the write lock: {done:?}"
        );
    }

    /// The writes of every write operation of the registry, in order, on brake and its
    /// customer's project; `false`: the write fails.
    pub(crate) fn writes() -> Vec<(&'static str, Value, bool)> {
        let key = |k: &str| json!({"key": k, "asil": "B"});
        vec![
            (
                "set",
                json!({"item": "SW-BRK-1", "title": "Pedal latency"}),
                true,
            ),
            (
                "set",
                json!({"item": "SW-BRK-2", "fields": ["status=approved"]}),
                true,
            ),
            (
                "set",
                json!({"item": "SYS-BRK-1", "replace": "apply the brakes", "with": "apply both brakes"}),
                true,
            ),
            (
                "set",
                json!({"item": "SYS-BRK-2", "text": "The controller shall light it.\n\nOn two lines."}),
                true,
            ),
            (
                "create",
                json!({"type": "sw_req", "after": "SW-BRK-2", "title": "Brake again", "fields": key("SW-BRK-#")}),
                true,
            ),
            (
                "create",
                json!({"type": "sw_req", "file": "requirements/software/more.md", "title": "More", "fields": key("SW-BRK-#")}),
                true,
            ),
            ("link", json!({"from": "SW-BRK-3", "to": "SYS-BRK-1"}), true),
            (
                "link",
                json!({"from": "SYS-BRK-2", "to": "CUS-BRK-2"}),
                true,
            ),
            (
                "unlink",
                json!({"from": "SW-BRK-3", "to": "SYS-BRK-1"}),
                true,
            ),
            (
                "ref",
                json!({"from": "SW-BRK-1", "to": ["SW-BRK-2"], "list": true}),
                true,
            ),
            ("obsolete", json!({"item": "SW-BRK-3"}), true),
            ("review", json!({"items": ["SW-BRK-1"]}), true),
            (
                "edit_doc",
                json!({"file": "requirements/overview.md", "replace": "holds no requirement of its own", "with": "holds no requirements"}),
                true,
            ),
            (
                "edit_doc",
                json!({"file": "requirements/overview.md", "edits": [
                {"replace": "Brake controller", "with": "Brake unit"},
                {"replace": "no such text", "with": "x"}]}),
                false,
            ),
            (
                "move",
                json!({"items": ["SW-BRK-4"], "after": "SW-BRK-1"}),
                true,
            ),
            (
                "move",
                json!({"items": ["SW-BRK-3"], "to": "requirements/software/moved.md"}),
                true,
            ),
            ("delete", json!({"items": ["SW-BRK-3"]}), true),
            ("assign_ids", json!({}), true),
            (
                "known_gaps",
                json!({"add": true, "rules": ["verifies"], "reason": "The tests follow."}),
                true,
            ),
            (
                "edit_model",
                json!({"replace": "name: Brake controller", "with": "name: Brake unit"}),
                true,
            ),
            ("init", json!({}), false),
        ]
    }

    /// <tyr-item id="0dba614e-4048-4f21-9759-5204f3f95128" type="unittest">
    /// With the folder of an opened project gone, and a project of the same items above it, every
    /// write operation of the registry is refused, by a front end that keeps its workspace as by
    /// one that opens it anew for each call, and so is reading the model's text: no file of the project above
    /// changes and no folder is made. The same when only the model file is gone, and when the folder
    /// holds another project. When the project is back, each runs again.
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_write_leaves_the_opened_project() {
        use crate::Gone;
        let (_d, root) = crate::disk::tests::brake();
        // As a branch without the folder leaves it: the outer project, here with the same items.
        let top = root.parent().unwrap();
        let away = top.join("away");
        let copy = |from: &Path, to: &Path| {
            for (p, bytes) in files_under(from) {
                let to = to.join(p.strip_prefix(from).unwrap());
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, bytes).unwrap();
            }
        };
        copy(&root, &away);
        copy(&away, top);
        let model = root.join("tyr-model.yaml");
        let theirs = concat!(
            "name: Other\nid: demo/other\nversion: 1\nitems:\n  - name: req\nfiles:\n",
            "  - name: markdown\n    extensions: [\".md\"]\n"
        );
        let item = "<tyr-item id=\"99999999-9999-4999-8999-999999999999\" type=\"req\">\n\nX\n\n</tyr-item>\n";
        let mut kept = Workspace::open(&root, Access::ReadWrite)
            .unwrap()
            .at_root()
            .watched();
        kept.refresh().unwrap();
        let disk = DiskState::walk(kept.snapshot());
        let mut anew = crate::api::Opened::from(&root).unwrap();
        anew.read(kept.project());
        let all = writes();
        for gone in [Gone::Folder, Gone::Model, Gone::Another] {
            match gone {
                Gone::Folder => std::fs::remove_dir_all(&root).unwrap(),
                Gone::Model => std::fs::remove_file(&model).unwrap(),
                Gone::Another => {
                    std::fs::remove_dir_all(&root).unwrap();
                    std::fs::create_dir_all(&root).unwrap();
                    std::fs::write(&model, theirs).unwrap();
                    std::fs::write(root.join("x.md"), item).unwrap();
                }
            }
            let (files, folders) = (files_under(top), folders_under(top));
            let read = ("model", json!({"raw": true}), true);
            for (name, args, _) in all.iter().chain([&read]) {
                let op = find(name).unwrap();
                let mut ws = kept.clone();
                let e = op.run(&mut ws, args.clone()).err().unwrap();
                assert_eq!(e.gone, Some(gone), "{name} {args}: {e}");
                let (r, now) = op.run_from(&mut ws, args.clone(), &disk);
                assert_eq!(r.err().unwrap().gone, Some(gone), "{name} {args}");
                assert!(now.same(&disk), "{name}");
                assert_eq!(ws.project().items.len(), kept.project().items.len());
                let e = anew.still_there(&Locations::default()).unwrap_err();
                assert_eq!(e.gone, Some(gone), "{e}");
                // Gone after that look, just before it runs.
                let r = op.run_at(
                    anew.at(),
                    Access::ReadWrite,
                    Locations::default(),
                    None,
                    args.clone(),
                    &|now| anew.still_it(now),
                    &|| Ok(()),
                );
                let by_files = *name == "model" || *name == "edit_model" || *name == "init";
                if gone != Gone::Another || !by_files {
                    assert_eq!(r.err().unwrap().gone, Some(gone), "{name} {args}");
                }
                assert!(files_under(top) == files, "{name} {args}: written");
                assert!(
                    folders_under(top) == folders,
                    "{name} {args}: a folder made"
                );
            }
            // Back, each time as another checkout writes it: with new times.
            let _ = std::fs::remove_dir_all(&root);
            copy(&away, &root);
            kept.refresh().unwrap();
            anew.still_there(&Locations::default()).unwrap();
        }
        let before = files_under(top);
        for (name, args, ok) in &all {
            let r = find(name).unwrap().run(&mut kept, args.clone());
            assert_eq!(r.is_ok(), *ok, "{name} {args}: {:?}", r.err());
        }
        let outer = |f: &std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>| {
            let mut f = f.clone();
            f.retain(|p, _| !p.starts_with(&root));
            f
        };
        assert!(outer(&files_under(top)) == outer(&before));
    }

    /// The folders under `dir`.
    fn folders_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for p in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() {
                out.extend(folders_under(&p));
                out.push(p);
            }
        }
        out
    }

    fn holds_an_empty_folder(dir: &std::path::Path) -> bool {
        (folders_under(dir).iter()).any(|d| std::fs::read_dir(d).unwrap().next().is_none())
    }

    /// Remove the empty folders under `dir`, the innermost first.
    fn remove_empty_folders(dir: &std::path::Path) {
        for d in folders_under(dir) {
            let _ = std::fs::remove_dir(d);
        }
    }

    /// Every file under `dir` with its bytes.
    fn files_under(
        dir: &std::path::Path,
    ) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            match p.is_dir() {
                true => out.extend(files_under(&p)),
                false => drop(out.insert(p.clone(), std::fs::read(&p).unwrap())),
            }
        }
        out
    }

    /// <tyr-item id="a0f56081-ae38-4618-a3fe-2340e353df56" type="unittest">
    /// Every write operation of the registry refuses, as a conflict naming the file, to write
    /// over what another program saved between tyr's read of a file and its replacement, or to
    /// remove it: the save stays, a file made meanwhile too, and no other file changes. Several
    /// items at once, a chapter's move and a new document among them. Run again, each works.
    /// `assign_ids` (`check --fix`) leaves such a file and names it.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_is_written_over_a_save() {
        use crate::store::BEFORE_REPLACE;
        let (_d, root) = crate::disk::tests::brake();
        let bare = "# Bare\n\n<tyr-item type=\"sw_req\" key=\"SW-BRK-0\" asil=\"B\" status=\"draft\">\n\n\
                    Text.\n\n</tyr-item>\n";
        std::fs::write(root.join("requirements/software/bare.md"), bare).unwrap();
        let mut all = writes();
        // Before the document's other changes: each needs the text as it is.
        let more = [
            (
                "set",
                json!({"query": "key != 'SW-BRK-0' && (type == 'sw_req' || type == 'sys_req')", "fields": ["status=draft"]}),
            ),
            (
                "create",
                json!({"type": "sw_req", "file": "requirements/software/new.md",
                "doc_title": "New", "title": "First", "fields": {"key": "SW-BRK-#", "asil": "B"}}),
            ),
            (
                "edit_doc",
                json!({"file": "requirements/software/new.md", "add": "## Chapter\n\nText."}),
            ),
            (
                "edit_doc",
                json!({"file": "requirements/software/new.md", "move": "Chapter",
                "to": "requirements/software/chapter.md"}),
            ),
            (
                "edit_doc",
                json!({"file": "requirements/software/chapter.md", "move": "Chapter",
                "to": "requirements/software/new.md", "under": "New"}),
            ),
            ("delete", json!({"items": ["SW-BRK-3"], "keep_text": true})),
        ];
        all.splice(0..0, more.map(|(name, args)| (name, args, true)));
        let mut met = std::collections::BTreeSet::new();
        for (name, args, ok) in all {
            let op = find(name).unwrap();
            let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().at_root();
            if ok {
                let before = files_under(&root);
                let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
                let save = saved.clone();
                BEFORE_REPLACE.set(Some(Box::new(move |p| {
                    if save.borrow().is_none() {
                        let mut text = std::fs::read(p).unwrap_or_default();
                        text.extend(b"\nSaved meanwhile.\n");
                        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                        std::fs::write(p, &text).unwrap();
                        *save.borrow_mut() = Some((p.to_path_buf(), text));
                    }
                })));
                let r = op.run(&mut ws, args.clone());
                BEFORE_REPLACE.set(None);
                if let Some((path, text)) = saved.take() {
                    met.insert(name);
                    if name == "assign_ids" {
                        // Each file on its own: this one is left and named.
                        let rel = ws.project().model.rel_path(&path);
                        let note = format!("not fixed: {rel} changed meanwhile");
                        let notes = r.unwrap_or_else(|e| panic!("{e}")).to_json()["notes"].clone();
                        assert!(notes.to_string().contains(&note), "{notes}");
                        assert!(std::fs::read(&path).unwrap() == text);
                    } else {
                        let e = r.err().unwrap_or_else(|| panic!("{name} {args}: written"));
                        assert_eq!(e.kind, ErrorKind::Conflict, "{name} {args}: {e}");
                        let rel = ws.project().model.rel_path(&path);
                        assert!(
                            e.message.contains(&format!("{rel} changed meanwhile")),
                            "{e}"
                        );
                        let mut want = before.clone();
                        want.insert(path.clone(), text);
                        assert!(files_under(&root) == want, "{name} {args}");
                    }
                    match before.get(&path) {
                        Some(was) => std::fs::write(&path, was).unwrap(),
                        None => std::fs::remove_file(&path).unwrap(),
                    }
                }
                let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().at_root();
                let r = op.run(&mut ws, args.clone());
                assert!(r.is_ok(), "{name} {args}: {:?}", r.err());
            }
        }
        // `init` replaces no file of a project it finds.
        let every: Vec<_> = (operations().into_iter())
            .filter(|o| o.kind != Kind::Read && !o.personal() && o.name != "init")
            .map(|o| o.name)
            .collect();
        for name in every {
            assert!(met.contains(name), "{name} wrote nothing");
        }
    }

    /// <tyr-item id="301d48f6-67c1-4e6a-8ccf-b9ea91479e15" type="unittest">
    /// Every write operation of the registry but `assign_ids` (`check --fix`), which fixes each
    /// file by itself, is made as a whole or not at all: refused at its second write, or any later
    /// one, because another program saved that file, it leaves every other file as it was, and no
    /// empty folder. A file
    /// it had written and that was saved meanwhile too keeps that text, and the error names it.
    /// <tyr-link type="verifies" target="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn undo_leaves_what_others_wrote() {
        use crate::store::BEFORE_REPLACE;
        let (_d, root) = crate::disk::tests::brake();
        let mut all = writes();
        let more = [
            (
                "set",
                json!({"query": "type == 'sw_req' || type == 'sys_req'", "fields": ["status=draft"]}),
            ),
            (
                "edit_doc",
                json!({"file": "requirements/software/new.md", "edits": [
                    {"add": "# New\n\n## Chapter\n\nText."}, {"replace": "Text.", "with": "More."},
                    {"move": "Chapter", "to": "requirements/deep/er/chapter.md"}]}),
            ),
            (
                "create",
                json!({"type": "sw_req", "items": [
                    {"title": "A", "file": "requirements/software/list/a.md",
                     "fields": {"key": "SW-BRK-#", "asil": "B"}},
                    {"title": "B", "file": "requirements/software/list/b.md",
                     "heading": "B", "fields": {"key": "SW-BRK-#", "asil": "B"}}]}),
            ),
            (
                "move",
                json!({"items": ["SW-BRK-1", "SW-BRK-2"], "to": "requirements/software/new/all.md"}),
            ),
            (
                "create",
                json!({"type": "sw_req", "file": "requirements/software/x.md", "doc_title": "X",
                "title": "X", "fields": {"key": "SW-BRK-71", "asil": "B"}}),
            ),
            (
                "create",
                json!({"type": "sw_req", "file": "requirements/software/y.md", "title": "Y",
                "heading": "Y", "fields": {"key": "SW-BRK-72", "asil": "B"}}),
            ),
            (
                "delete",
                json!({"items": ["SW-BRK-71", "SW-BRK-72"], "keep_text": true}),
            ),
        ];
        all.extend(more.map(|(name, args)| (name, args, true)));
        let mut undone = std::collections::BTreeSet::new();
        for (name, args, ok) in all {
            let op = find(name).unwrap();
            // Which write meets the save, and whether the first file was saved as well.
            for (at, both) in (2..).flat_map(|n| [(n, false), (n, true)]) {
                let before = files_under(&root);
                let met = std::rc::Rc::new(std::cell::RefCell::new((0, Vec::new(), false)));
                if ok && name != "assign_ids" {
                    let (hook, was) = (met.clone(), before.clone());
                    let mut first = None;
                    BEFORE_REPLACE.set(Some(Box::new(move |p| {
                        let (n, saved, wrote) = &mut *hook.borrow_mut();
                        *n += 1;
                        let first = first.get_or_insert(p.to_path_buf());
                        if *n != at {
                            return;
                        }
                        *wrote = std::fs::read(&first).ok() != was.get(first).cloned();
                        for p in std::iter::once(p).chain(both.then_some(first.as_path())) {
                            if saved.iter().all(|(s, _)| s != p) {
                                let mut text = std::fs::read(p).unwrap_or_default();
                                text.extend(b"\nSaved meanwhile.\n");
                                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                                std::fs::write(p, &text).unwrap();
                                saved.push((p.to_path_buf(), text));
                            }
                        }
                    })));
                }
                let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().at_root();
                let r = op.run(&mut ws, args.clone());
                BEFORE_REPLACE.set(None);
                let (_, saved, wrote) = met.take();
                if saved.is_empty() {
                    assert_eq!(r.is_ok(), ok, "{name} {args}: {:?}", r.err());
                    break;
                }
                let e = r.err().unwrap_or_else(|| panic!("{name} {args}: written"));
                let mut want = before.clone();
                want.extend(saved.iter().cloned());
                let now = files_under(&root);
                let differ: Vec<_> = (want.iter().filter(|(p, t)| now.get(*p) != Some(t)))
                    .map(|(p, _)| p)
                    .chain(now.keys().filter(|p| !want.contains_key(*p)))
                    .collect();
                assert!(
                    differ.is_empty(),
                    "{name} {args} {at} {both}: {differ:?}; {e}"
                );
                assert!(!holds_an_empty_folder(&root), "{name} {args}");
                let model = &ws.project().model;
                if both && wrote {
                    let rel = model.rel_path(&saved.last().unwrap().0);
                    let why = format!(
                        "; {rel} was changed meanwhile and is left as it is now; every other file is as it was"
                    );
                    assert!(e.message.ends_with(&why), "{name} {args}: {e}");
                    undone.insert(name);
                }
                for (path, _) in saved {
                    match before.get(&path) {
                        Some(was) => std::fs::write(&path, was).unwrap(),
                        None => std::fs::remove_file(&path).unwrap(),
                    }
                    remove_empty_folders(&root);
                }
            }
        }
        for name in ["create", "delete", "edit_doc", "move", "set"] {
            assert!(undone.contains(name), "{name} undid nothing");
        }
    }

    /// <tyr-item id="9e4d260e-3554-469b-bd38-13a76aa07bcb" type="unittest">
    /// After a list of edits that is refused at its last edit, with a file it had written saved
    /// by another program just before the undo, a kept workspace shows that text, as a full scan
    /// does, also when the refusal is no conflict.
    /// <tyr-link type="verifies" target="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_workspace_reads_what_an_undo_leaves() {
        use crate::disk::tests::{brake, contents};
        use crate::store::BEFORE_REPLACE;
        let (_d, root) = brake();
        crate::disk::tests::fresh(
            Workspace::open(&root, Access::ReadWrite)
                .unwrap()
                .snapshot(),
        );
        let mut ws = (Workspace::open(&root, Access::ReadWrite).unwrap())
            .at_root()
            .watched();
        ws.refresh().unwrap(); // to keep the parses
        let disk = DiskState::walk(ws.snapshot());
        let file = "requirements/software/brake-sw.md";
        let args = json!({"file": file, "edits": [
            {"replace": "# Software requirements: braking", "with": "# Of tyr"},
            {"replace": "not there", "with": "x"}]});
        let mut n = 0;
        BEFORE_REPLACE.set(Some(Box::new(move |p| {
            n += 1;
            // The first write, then its undo.
            if n == 2 {
                let text = std::fs::read_to_string(p).unwrap();
                let text = text.replace("status=\"draft\"", "status=\"review\"");
                std::fs::write(p, text).unwrap();
            }
        })));
        let (r, after) = (find("edit_doc").unwrap()).run_from(&mut ws, args, &disk);
        BEFORE_REPLACE.set(None);
        let e = r.err().expect("refused");
        assert_eq!(e.kind, ErrorKind::NotFound, "{e}");
        let why = format!("; {file} was changed meanwhile and is left as it is now");
        assert!(e.message.contains(&why), "{e}");
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains("status=\"review\"") && text.contains("# Of tyr"));
        let full = super::super::Snapshot::load(&root).unwrap();
        assert_eq!(contents(ws.snapshot()), contents(&full));
        assert!(after.same(&DiskState::walk(ws.snapshot())));
    }

    /// <tyr-item id="91740443-3632-4fc5-9ef9-6b0cf8836515" type="unittest">
    /// Every write operation of the registry, run in a kept workspace that reads again only
    /// the files it wrote with the known ones, leaves the snapshot a full scan gives: items,
    /// documents, references, diagnostics, known files and the external project; so does a
    /// write that fails and puts its files back. Creating into a new file, a move that
    /// empties a file or makes one, a deletion that empties one and a model edit among them.
    /// Run from a kept disk state, each also leaves the state a walk gives, its files
    /// marked known as a pass over every path marks them. With every
    /// file settled, a write into known files reads no file but those written before it.
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_partial_write_refresh_is_a_full_scan() {
        use crate::disk::tests::{brake, contents};
        let writes = writes();
        for o in (operations().iter()).filter(|o| o.kind != Kind::Read && !o.personal()) {
            let covered = writes.iter().any(|w| w.0 == o.name);
            assert!(covered, "no write of {}", o.name);
        }
        for from_disk in [false, true] {
            let (_d, root) = brake();
            let open = || {
                (Workspace::open(&root, Access::ReadWrite).unwrap())
                    .at_root()
                    .watched()
            };
            // Every file settled: only what the writes wrote is read again.
            crate::disk::tests::fresh(open().snapshot());
            let mut ws = open();
            ws.refresh().unwrap(); // to keep the parses
            let mut disk = DiskState::walk(ws.snapshot());
            let start = crate::edit::mark();
            for (name, args, ok) in writes.clone() {
                let op = find(name).unwrap();
                let known = ws.snapshot().project.known_files.clone();
                let from = crate::edit::mark();
                let r = if from_disk {
                    let (r, after) = op.run_from(&mut ws, args.clone(), &disk);
                    let walked = DiskState::walk(ws.snapshot());
                    assert!(after.same(&walked), "{name} {args}: {after:#?}");
                    // Marked as a pass over every path marks it (`DiskState::know`).
                    let mut marked = after.clone();
                    marked.know(ws.snapshot());
                    assert_eq!(after, marked, "{name} {args}");
                    disk = after;
                    r
                } else {
                    op.run(&mut ws, args.clone())
                };
                assert_eq!(r.is_ok(), ok, "{name} {args}: {:?}", r.err());
                let full = super::super::Snapshot::load(&root).unwrap();
                assert_eq!(contents(ws.snapshot()), contents(&full), "{name} {args}");
                // A write into known Markdown files reads no file but those written in
                // this test (the others reused): a file written and not recorded is not
                // read either, and the snapshot then differs from the full scan above.
                let written = crate::edit::written_since(from).unwrap();
                let model = &ws.snapshot().project.model;
                let partial = (written.iter()).all(|p| {
                    let r = model.rel_path(p);
                    p.starts_with(&root) && r.ends_with(".md") && known.contains(&r)
                });
                if partial && !written.is_empty() {
                    let all = crate::edit::written_since(start).unwrap();
                    let size = |p: &std::path::PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
                    let most: u64 = all.iter().map(size).sum();
                    let read = ws.snapshot().project.bytes_scanned;
                    assert!(read <= most, "{name} {args}: read {read} > {most}");
                }
            }
            // The moved items and the model edit are there.
            let p = &ws.snapshot().project;
            let gone = |f: &String| f.ends_with("more.md") || f.ends_with("moved.md");
            assert!(!p.known_files.iter().any(gone));
            assert!(p.items.iter().any(|it| it.title == "More"));
            assert_eq!(p.model.name.as_deref(), Some("Brake unit"));
        }
    }

    /// <tyr-item id="9190c4be-662d-420c-b29c-275d59775963" type="unittest">
    /// A key written outside tyr in place, in a file without tags, is not given again by a
    /// write run from a kept disk state: `SW-BRK-#` gives `SW-BRK-4` after `SW-BRK-3` was
    /// written there, with another length, or with the same length and time just after
    /// the state was taken (racy). The same rewrite of a file stamped long before the
    /// state goes unseen: the gap left on a clock off by more than 2 s.
    /// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_key_tagged_outside_tyr_is_not_taken() {
        use crate::disk::tests::{brake, fresh, open};
        let tagged = "# Notes\n\n```xml tyr\n\
                      <tyr-item id=\"6f1d2c3b-4a5e-4f60-9b7c-8d9e0a1b2c3d\" type=\"sw_req\" \
                      asil=\"B\" status=\"draft\">\n```\n\n### Noted elsewhere\n\n\
                      The brake software shall note.\n\n\
                      ```xml tyr\n<tyr-field name=\"key\">SW-BRK-3</tyr-field>\n</tyr-item>\n```\n";
        let untagged = format!("{:<1$}\n", "# Notes", tagged.len() - 1);
        // How the file is rewritten, and the key a create gives after.
        let cases = [
            ("longer", "SW-BRK-4"),
            ("racy", "SW-BRK-4"),
            ("old", "SW-BRK-3"),
        ];
        for (case, key) in cases {
            let (_d, root) = brake();
            let notes = root.join("requirements/software/notes.md");
            std::fs::write(
                &notes,
                if case == "longer" {
                    "# Notes\n"
                } else {
                    &untagged
                },
            )
            .unwrap();
            let mut ws = Workspace::open(&root, Access::ReadWrite)
                .unwrap()
                .at_root()
                .watched();
            // Taken long after every file's time, or (racy) just after the notes were written.
            let disk = if case == "racy" {
                fresh(ws.snapshot());
                std::fs::write(&notes, &untagged).unwrap();
                DiskState::walk(ws.snapshot())
            } else {
                fresh(ws.snapshot())
            };
            let was = std::fs::metadata(&notes).unwrap().modified().unwrap();
            let dir = std::fs::metadata(notes.parent().unwrap())
                .unwrap()
                .modified()
                .unwrap();
            std::fs::write(&notes, tagged).unwrap();
            if case != "longer" {
                open(&notes).set_modified(was).unwrap();
            }
            open(notes.parent().unwrap()).set_modified(dir).unwrap();
            let args = json!({"type": "sw_req", "after": "SW-BRK-2", "title": "Again",
                "fields": {"key": "SW-BRK-#", "asil": "B"}});
            let (r, _) = find("create").unwrap().run_from(&mut ws, args, &disk);
            let out = r.unwrap().to_json();
            assert_eq!(out["key"], key, "{case}: {out}");
        }
    }

    /// <tyr-item id="888ebc2b-8911-4b4a-bd56-47a1c12be28a" type="unittest">
    /// A write run from a kept disk state walks the tree once, before it, when it writes
    /// files the state has; after a file was renamed and another removed outside tyr, a
    /// link from an item in the renamed file works under its new path, and the snapshot
    /// is a full scan's.
    /// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_renamed_outside_tyr_before_a_write() {
        use crate::disk::tests::{WALKS, brake, contents, fresh};
        let (_d, root) = brake();
        let mut ws = Workspace::open(&root, Access::ReadWrite)
            .unwrap()
            .at_root()
            .watched();
        let disk = fresh(ws.snapshot());
        let sw = root.join("requirements/software");
        std::fs::rename(sw.join("brake-sw.md"), sw.join("renamed.md")).unwrap();
        std::fs::remove_file(root.join("tests/test_light.py")).unwrap();
        let walks = WALKS.with(|n| n.get());
        let link = json!({"from": "SW-BRK-2", "to": "SYS-BRK-1"});
        let (r, disk) = find("link").unwrap().run_from(&mut ws, link, &disk);
        r.unwrap();
        assert_eq!(WALKS.with(|n| n.get()), walks + 1);
        let i = ws.resolve("SW-BRK-2").unwrap();
        assert!(ws.item(i).path.ends_with("renamed.md"));
        let full = super::super::Snapshot::load(&root).unwrap();
        assert_eq!(contents(ws.snapshot()), contents(&full));
        assert!(disk.same(&DiskState::walk(ws.snapshot())));
    }

    /// <tyr-item id="3b0bbcf8-c602-44a4-8f46-e820b332061d" type="unittest">
    /// `expected` is compared with the item as its file holds it, not as the snapshot
    /// does: after another program rewrote the item keeping the file's length and time, a
    /// `set` with the hash read before is refused with `Conflict`, and the file keeps the
    /// other program's text. Hashed from the file, every item gives its snapshot's hash.
    /// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn expected_is_checked_against_the_file() {
        let (_d, root) = crate::disk::tests::brake();
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().at_root();
        for it in &ws.project().items {
            assert_eq!(
                ws.hashes_in_file(&it.path).get(&it.id),
                Some(&it.hash()),
                "{}",
                it.id
            );
        }
        let i = ws.resolve("SW-BRK-2").unwrap();
        let hash = ws.item(i).hash();
        let path = ws.item(i).path.clone();
        let was = std::fs::metadata(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let theirs = text.replace("drive the brake light", "DRIVE THE BRAKE LIGHT");
        assert_eq!(theirs.len(), text.len());
        std::fs::write(&path, &theirs).unwrap();
        (std::fs::File::options().write(true).open(&path).unwrap())
            .set_modified(was.modified().unwrap())
            .unwrap();
        let args = crate::api::set::SetOne {
            item: "SW-BRK-2".into(),
            title: Some("Mine".into()),
            expected: Some(hash.clone()),
            ..Default::default()
        };
        let e = crate::api::set::run_one(&mut ws, &args).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    /// <tyr-item id="5c1e8f3a-7d2b-4e96-a0c4-93b6e2f1d857" type="unittest">
    /// `set` with a title replaces the whole title where it is written: a first sentence
    /// wrapped over the lines of a `//`, `///`, `/* */` or `#` comment (the rest of its last
    /// line moved below it), also a comment's whole text, and a Markdown title holding
    /// emphasis or a link or being the whole text, keeping every other byte (CRLF too); a
    /// new title the text would run on from is refused, writing nothing, unless the model
    /// takes titles by a pattern.
    /// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn set_title_written_over_lines() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(
            root.join("tyr-model.yaml"),
            "items:\n  - name: test\n  - name: named\n    title: {regex: '^Brief: (.+)$'}\n",
        )
        .unwrap();
        let id = |n: u8| format!("{n}{n}{n}{n}{n}{n}{n}{n}-1111-4111-8111-111111111111");
        let open = |n: u8| format!("<tyr-item id=\"{}\" type=\"test\">", id(n));
        // Each file as written, the title to set, and the file after.
        let files = [
            (
                "a.cpp",
                "int x;\n// OPEN\n// Measures the time from a press to the\n// command and checks that it stays\n// below 10 ms.\n// </tyr-item>\nvoid f();\n",
                "Pedal latency",
                "int x;\n// OPEN\n// Pedal latency\n// </tyr-item>\nvoid f();\n",
            ),
            (
                "b.rs",
                "/// OPEN\n/// Checks the brake\n/// light.  Then more\n/// text.\n///\n/// - a list.\n/// </tyr-item>\nfn t() {}\n",
                "Brake light.",
                "/// OPEN\n/// Brake light.\n/// Then more\n/// text.\n///\n/// - a list.\n/// </tyr-item>\nfn t() {}\n",
            ),
            (
                "c.cpp",
                "/*\n * OPEN\n * Wraps a title\n * over lines.\n * </tyr-item>\n */\n",
                "Short.",
                "/*\n * OPEN\n * Short.\n * </tyr-item>\n */\n",
            ),
            (
                "d.py",
                "# OPEN\r\n# Lights the\r\n# lamp.\r\n# </tyr-item>\r\n",
                "Lamp on",
                "# OPEN\r\n# Lamp on\r\n# </tyr-item>\r\n",
            ),
            (
                "e.md",
                "```xml tyr\nOPEN\n```\n\n### Brake **light** [output](x.md) ##\n\nText.\n\n```xml tyr\n</tyr-item>\n```\n",
                "Brake lamp",
                "```xml tyr\nOPEN\n```\n\n### Brake lamp ##\n\nText.\n\n```xml tyr\n</tyr-item>\n```\n",
            ),
            (
                "f.md",
                "```xml tyr\nOPEN\n```\n\nAll *of* it\n\n```xml tyr\n</tyr-item>\n```\n",
                "Whole",
                "```xml tyr\nOPEN\n```\n\nWhole\n\n```xml tyr\n</tyr-item>\n```\n",
            ),
            (
                "g.cpp",
                "// OPEN\n// Brief: Checks the lamp.\n// More text.\n// </tyr-item>\n",
                "Lamp",
                "// OPEN\n// Brief: Lamp\n// More text.\n// </tyr-item>\n",
            ),
        ];
        let mut n = 0;
        for (name, text, _, _) in files {
            n += 1;
            let text = text.replace("OPEN", &open(n));
            let text = if n == 7 {
                text.replace("\"test\"", "\"named\"")
            } else {
                text
            };
            std::fs::write(root.join(name), text).unwrap();
        }
        let set = |n: u8, title: &str| {
            let mut ws = Workspace::open(root, Access::ReadWrite).unwrap().at_root();
            let args = crate::api::set::SetOne {
                item: id(n),
                title: Some(title.into()),
                ..Default::default()
            };
            crate::api::set::run_one(&mut ws, &args)
        };
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        let mut n = 0;
        for (name, _, title, after) in files {
            n += 1;
            set(n, title).unwrap();
            let after = after.replace("OPEN", &open(n));
            let after = if n == 7 {
                after.replace("\"test\"", "\"named\"")
            } else {
                after
            };
            assert_eq!(read(name), after, "{name}");
            let ws = Workspace::open(root, Access::ReadWrite).unwrap().at_root();
            assert_eq!(ws.item(ws.resolve(&id(n)).unwrap()).title, title, "{name}");
        }
        // A title without a full stop, before more of its sentence: refused.
        let before = read("b.rs");
        let e = set(2, "Brake lamp").unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput);
        assert!(e.message.contains("full stop"), "{}", e.message);
        assert_eq!(read("b.rs"), before);
    }

    /// <tyr-item id="4351db2b-d874-4462-9ab6-11207fbec434" type="unittest">
    /// Operations report failures with the matching error kind.
    /// <tyr-link type="verifies" target="4e032bad-5c82-4203-a4cc-806ecb70e3fc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn error_kinds() {
        let d = example();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite)
            .unwrap()
            .at_root();
        let mut kind = |op: &str, a: Value| find(op).unwrap().run(&mut ws, a).err().map(|e| e.kind);
        use ErrorKind::*;
        assert_eq!(kind("show", json!({"item": "REQ-NOPE"})), Some(NotFound));
        assert_eq!(kind("show", json!({})), Some(InvalidInput));
        assert_eq!(kind("show", json!({"item": 3})), Some(InvalidInput));
        assert_eq!(kind("list", json!({"type": ["nope"]})), Some(InvalidInput));
        assert_eq!(
            kind("list", json!({"query": "type =="})),
            Some(InvalidInput)
        );
        assert_eq!(
            kind("create", json!({"type": "test", "file": "../out.py"})),
            Some(NotAllowed)
        );
        assert_eq!(
            kind("create", json!({"type": "test", "file": "docs/x.md"})),
            Some(NotAllowed)
        );
        assert_eq!(
            kind(
                "link",
                json!({"from": "SW-BRK-1", "link_type": "nope", "to": "SYS-BRK-2"})
            ),
            Some(InvalidInput)
        );
        assert_eq!(
            kind("unlink", json!({"from": "SW-BRK-1", "to": "SW-BRK-2"})),
            Some(NotFound)
        );
        assert_eq!(
            kind("model", json!({"x": 1})),
            Some(InvalidInput),
            "unknown keys are refused"
        );
        let e = Workspace::open(
            &d.path().parent().unwrap().join("no-such-dir"),
            Access::ReadOnly,
        );
        assert!(e.is_err());
    }

    /// What a workspace lists and checks, to compare with a fresh one.
    fn shown(ws: &mut Workspace) -> (Value, Value) {
        let list = find("list")
            .unwrap()
            .run(ws, json!({"full": true}))
            .unwrap();
        let check = find("check").unwrap().run(ws, json!({})).unwrap();
        (list.to_json(), check.to_json())
    }

    /// An operation, its arguments, and the most times it may parse the file it writes.
    type Write = (&'static str, Value, usize);

    /// Writes to one file of an example, each with the most times it may parse that
    /// file, counting the scan that opens a one-shot write: the example, the file, the
    /// writes.
    fn writes_to_one_file() -> [(&'static [&'static str], &'static str, Vec<Write>); 2] {
        let sw = "requirements/software/brake-sw.md";
        let stk = "requirements/stakeholder/customer.md";
        [
            (
                &["brake", "brake-customer-reqs"],
                sw,
                vec![
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "fields": ["status=review"]}),
                        2,
                    ),
                    // The second field takes the first's check.
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "fields": ["status=draft", "latency_ms=12"]}),
                        3,
                    ),
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "title": "Brake request latency"}),
                        2,
                    ),
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "title": "Pedal latency",
                        "fields": ["status=review"]}),
                        3,
                    ),
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "replace": "within 10 ms",
                        "with": "within 9 ms"}),
                        2,
                    ),
                    // The title and the edit are tried before the title is written.
                    (
                        "set",
                        json!({"item": "SW-BRK-1", "title": "Pedal to actuator latency",
                        "replace": "within 9 ms", "with": "within 10 ms"}),
                        5,
                    ),
                    // At the end of the file, and after an item.
                    (
                        "create",
                        json!({"type": "sw_req", "file": sw, "title": "Hold",
                        "fields": ["key=SW-BRK-9", "asil=B"]}),
                        2,
                    ),
                    (
                        "create",
                        json!({"type": "sw_req", "after": "SW-BRK-1", "title": "Release",
                        "fields": ["key=SW-BRK-8", "asil=B"]}),
                        2,
                    ),
                    (
                        "create",
                        json!({"type": "sw_req", "file": sw, "title": "Under",
                        "under": "Software requirements: braking", "first": true,
                        "fields": ["key=SW-BRK-7", "asil=B"]}),
                        2,
                    ),
                    (
                        "move",
                        json!({"items": ["SW-BRK-7"],
                        "under": "Software requirements: braking"}),
                        3,
                    ),
                    ("link", json!({"from": "SW-BRK-9", "to": "SYS-BRK-1"}), 2),
                    // It checks the file without the item too.
                    (
                        "move",
                        json!({"items": ["SW-BRK-9"], "before": "SW-BRK-1"}),
                        3,
                    ),
                    ("unlink", json!({"from": "SW-BRK-9", "to": "SYS-BRK-1"}), 2),
                    ("obsolete", json!({"item": "SW-BRK-8"}), 2),
                    (
                        "edit_doc",
                        json!({"file": sw, "replace": "Software requirements: braking",
                        "with": "Software requirements: the brakes"}),
                        2,
                    ),
                    ("delete", json!({"items": ["SW-BRK-9"]}), 2),
                ],
            ),
            (
                // A line width: an attribute set lays the open tag out.
                &["tractor", "tractor-regulations"],
                stk,
                vec![
                    (
                        "set",
                        json!({"item": "STK-FRM-1", "fields": ["status=reviewed"]}),
                        2,
                    ),
                    (
                        "set",
                        json!({"item": "STK-FRM-1", "title": "Fuel cost per unit of work done"}),
                        2,
                    ),
                    ("obsolete", json!({"item": "STK-FRM-1"}), 2),
                    ("obsolete", json!({"item": "STK-FRM-1", "undo": true}), 2),
                ],
            ),
        ]
    }

    /// <tyr-item id="3c2300b8-f07e-4ea6-a904-520cc2de8057" type="unittest">
    /// A one-shot write (the command line, MCP over standard input) parses the file it
    /// writes at most twice, counting the scan that opens it: the edit takes the scan's
    /// parse, and the read after the write the check's (a move three times, a set of two
    /// fields or of a title and a field three, and with a title and a text edit five,
    /// trying both first); it parses no other file again. Set, create (at the end and
    /// after an item), link, move, unlink, obsolete, `edit_doc` and delete then leave the
    /// workspace listing and checking the project as a fresh one does; with a line width
    /// too.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_parses_its_file_twice() {
        for (names, file, writes) in writes_to_one_file() {
            let (_d, root) = crate::disk::tests::examples(names);
            let root = Workspace::open(&root, Access::ReadOnly)
                .unwrap()
                .project()
                .model
                .root
                .clone();
            let parses = |rel: &str| crate::scan::counted_of(&crate::scan::PARSES, &root, rel);
            let taken = || crate::scan::counted_of(&crate::scan::TAKEN, &root, file);
            for (name, args, most) in &writes {
                // Opened as the command line opens it for a write; the write lock's
                // scan is the open.
                let mut ws = Workspace::open_for_write(
                    At::From(&root),
                    Access::ReadWrite,
                    Locations::default(),
                )
                .unwrap();
                let others: Vec<String> = (ws.project().known_files.iter())
                    .filter(|f| *f != file)
                    .cloned()
                    .collect();
                let before: Vec<usize> = others.iter().map(|f| parses(f)).collect();
                let (was, took) = (parses(file), taken());
                find(name).unwrap().run(&mut ws, args.clone()).unwrap();
                let n = parses(file) - was;
                assert!(n <= *most, "{name} {args}: {n} parses");
                assert!(taken() > took, "{name} {args}: no parse taken");
                for (f, b) in others.iter().zip(before) {
                    assert_eq!(parses(f) - b, 1, "{name} {args}: {f} parsed again");
                }
                let fresh = &mut Workspace::open(&root, Access::ReadWrite).unwrap();
                assert_eq!(shown(&mut ws), shown(fresh), "{name} {args}");
            }
            // As MCP over standard input runs it.
            let (name, args, most) = &writes[0];
            let was = parses(file);
            find(name)
                .unwrap()
                .run_in(&root, Access::ReadWrite, Locations::default(), args.clone())
                .unwrap();
            assert!(parses(file) - was <= *most, "{name} {args}");
        }
    }

    /// <tyr-item id="a5bfe7c1-7318-46e8-885c-e118947a5c23" type="unittest">
    /// A front end keeping its parses (ADR 0030) parses the file a write writes once, to
    /// check it, when it wrote that file before: the read of the file, racy then,
    /// compares its bytes with the text the last write checked, and the edit takes that
    /// parse; the first write to a file parses it twice (a move, two fields, a title and
    /// a field, and a title and a text edit once more each, as a one-shot write). The
    /// workspace then lists and checks the project as a fresh one does; with a line width
    /// too. A write changing only prose keeps the snapshot's graph: the whole parse kept
    /// of the file reads as the parse without raw tags kept before.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_watched_write_parses_its_file_once() {
        for (names, file, writes) in writes_to_one_file() {
            let (_d, root) = crate::disk::tests::examples(names);
            // Every file old, so that the first write reads none again.
            crate::disk::tests::fresh(Workspace::open(&root, Access::ReadOnly).unwrap().snapshot());
            let mut ws = Workspace::open(&root, Access::ReadWrite)
                .unwrap()
                .at_root()
                .watched();
            ws.refresh().unwrap();
            let root = ws.project().model.root.clone();
            let parses = || crate::scan::counted_of(&crate::scan::PARSES, &root, file);
            let mut disk = DiskState::walk(ws.snapshot());
            for (n, (name, args, most)) in writes.iter().enumerate() {
                let was = parses();
                let (r, after) = find(name).unwrap().run_from(&mut ws, args.clone(), &disk);
                r.unwrap();
                disk = after;
                // The one-shot write's open stands for the first write's load.
                let most = if n == 0 { *most } else { most - 1 };
                let parsed = parses() - was;
                assert!(parsed <= most, "{name} {args}: {parsed} parses");
                let fresh = &mut Workspace::open(&root, Access::ReadWrite).unwrap();
                assert_eq!(shown(&mut ws), shown(fresh), "{name} {args}");
            }
        }
        // Prose only: the items read as before.
        let (_d, root) = crate::disk::tests::examples(&["tractor", "tractor-regulations"]);
        let mut ws = Workspace::open(&root, Access::ReadWrite)
            .unwrap()
            .at_root()
            .watched();
        let disk = crate::disk::tests::fresh(ws.snapshot());
        ws.refresh().unwrap();
        let graph = ws.graph().clone();
        let args = json!({"file": "requirements/stakeholder/customer.md",
            "replace": "The farmer owns the tractor", "with": "The farmer buys the tractor"});
        let (r, _) = find("edit_doc").unwrap().run_from(&mut ws, args, &disk);
        r.unwrap();
        assert!(
            std::sync::Arc::ptr_eq(&graph, ws.graph()),
            "read as changed"
        );
    }

    /// The text `t` with the ids of the items created in the other run (`ids`: this run's
    /// and the other's) given as the other run gave them.
    fn as_other(t: &str, ids: &[(String, String)]) -> String {
        let mut t = t.to_string();
        for (mine, other) in ids {
            t = t
                .replace(mine.as_str(), other)
                .replace(&mine[..8], &other[..8]);
        }
        t
    }

    /// <tyr-item id="465bc3ea-18f2-4490-a195-849771c64a83" type="unittest">
    /// A one-shot write taking parses made before writes the same bytes, answers the same,
    /// and fails the same as one parsing every file it reads: each write of the list,
    /// and a `replace` not in the text, alone and after a title, and a value the field
    /// does not take; the projects then list and check the same.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_taking_parses_writes_as_one_parsing() {
        for (names, _, mut writes) in writes_to_one_file() {
            let item = writes[0].1["item"].clone();
            for args in [
                json!({"item": item, "replace": "not in the text", "with": "x"}),
                json!({"item": item, "title": "T", "replace": "not in the text", "with": "x"}),
                json!({"item": item, "fields": ["status=bogus"]}),
            ] {
                writes.push(("set", args, 0));
            }
            let (_a, on) = crate::disk::tests::examples(names);
            let (_b, off) = crate::disk::tests::examples(names);
            let mut ids = Vec::new();
            for (name, args, _) in &writes {
                let run = |root: &Path, reuse: bool| {
                    crate::edit::REUSE.with(|r| r.set(reuse));
                    let out = find(name).unwrap().run_in(
                        root,
                        Access::ReadWrite,
                        Locations::default(),
                        args.clone(),
                    );
                    crate::edit::REUSE.with(|r| r.set(true));
                    match out {
                        Ok(o) => Ok(o.to_json()),
                        Err(e) => Err((e.kind, e.message)),
                    }
                };
                let (a, b) = (run(&on, true), run(&off, false));
                if let (Ok(a), Ok(b)) = (&a, &b)
                    && let (Some(x), Some(y)) = (a["id"].as_str(), b["id"].as_str())
                    && *name == "create"
                {
                    ids.push((x.to_string(), y.to_string()));
                }
                let (here, there) = (on.display().to_string(), off.display().to_string());
                let here_dbg = here.escape_debug().to_string();
                let there_dbg = there.escape_debug().to_string();
                let text = |r: &std::result::Result<Value, _>| as_other(&format!("{r:?}"), &ids);
                let norm = |s: String| s.replace(&there_dbg, &here_dbg).replace(&there, &here);
                assert_eq!(text(&a), norm(format!("{b:?}")), "{name} {args}");
                let files = |root: &Path| -> Vec<(std::path::PathBuf, String)> {
                    contents(root)
                        .into_iter()
                        .map(|(p, b)| {
                            (
                                p.strip_prefix(root).unwrap().to_path_buf(),
                                String::from_utf8(b).unwrap(),
                            )
                        })
                        .collect()
                };
                let mine: Vec<_> = files(&on)
                    .into_iter()
                    .map(|(p, t)| (p, as_other(&t, &ids)))
                    .collect();
                assert!(mine == files(&off), "{name} {args}: the files differ");
                let shown_at =
                    |root: &Path| shown(&mut Workspace::open(root, Access::ReadWrite).unwrap());
                let (x, y) = (shown_at(&on), shown_at(&off));
                assert_eq!(
                    as_other(&format!("{x:?}"), &ids),
                    norm(format!("{y:?}")),
                    "{name} {args}"
                );
            }
        }
    }

    /// <tyr-item id="0748d17b-e8b7-4085-8e67-cc6b3aebff40" type="unittest">
    /// A one-shot write sees a file another program rewrote after the scan that opened
    /// it, keeping the file's length and time: the edit compares the bytes, not the
    /// stamp, parses the new text and applies to it. So does a write of a front end
    /// keeping its parses when the file was rewritten so after its last write.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_reads_a_file_rewritten_after_its_parse() {
        let (_d, root) = crate::disk::tests::brake();
        let mut ws =
            Workspace::open_for_write(At::From(&root), Access::ReadWrite, Locations::default())
                .unwrap();
        let _offered = ws.offer_parses();
        let file = root.join("requirements/software/brake-sw.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();
        let other = text.replace("3-sample median", "5-sample median");
        assert_eq!(other.len(), text.len());
        std::fs::write(&file, &other).unwrap();
        crate::disk::tests::open(&file).set_modified(time).unwrap();
        let args = super::super::set::SetOne {
            item: "SW-BRK-1".into(),
            fields: vec!["status=review".into()],
            ..Default::default()
        };
        super::super::set::run_one(&mut ws, &args).unwrap();
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(
            now.contains("5-sample median") && now.contains("status=\"review\""),
            "{now}"
        );
        let fresh = &mut Workspace::open(&root, Access::ReadWrite).unwrap();
        assert_eq!(shown(&mut ws), shown(fresh));

        // Kept watching: between two writes, after the file's parse was kept whole.
        let mut ws = Workspace::open(&root, Access::ReadWrite)
            .unwrap()
            .at_root()
            .watched();
        let disk = crate::disk::tests::fresh(ws.snapshot());
        ws.refresh().unwrap();
        let set =
            |status: &str| json!({"item": "SW-BRK-1", "fields": [format!("status={status}")]});
        let (r, disk) = find("set").unwrap().run_from(&mut ws, set("draft"), &disk);
        r.unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();
        let other = text.replace("5-sample median", "7-sample median");
        std::fs::write(&file, &other).unwrap();
        crate::disk::tests::open(&file).set_modified(time).unwrap();
        let (r, _) = find("set").unwrap().run_from(&mut ws, set("review"), &disk);
        r.unwrap();
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(
            now.contains("7-sample median") && now.contains("status=\"review\""),
            "{now}"
        );
        let fresh = &mut Workspace::open(&root, Access::ReadWrite).unwrap();
        assert_eq!(shown(&mut ws), shown(fresh));
    }
}
