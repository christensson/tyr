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
use super::link::{LinkArgs, LinkResult, UnlinkArgs};
use super::list::{ListArgs, ListResult, ShowArgs, ShowResult, TraceArgs, TraceResult};
use super::obsolete::{ObsoleteArgs, ObsoleteResult};
use super::projects::{ProjectsArgs, ProjectsResult};
use super::reference::{RefArgs, RefResult};
use super::review::{ReviewArgs, ReviewResult};
use super::set::{SetArgs, SetResult};
use super::{API_VERSION, Access, Workspace};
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
pub struct NoArgs {}

/// Arguments of `model`.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
pub struct ModelArgs {
    /// Return the JSON Schema of tyr-model.yaml instead of this project's model.
    #[serde(default)]
    pub schema: bool,
    /// Return tyr-model.yaml as written, with its comments: the text `edit_model` changes.
    /// Works when the model is not valid.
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
    Dir(fn(&Path, &Locations, Value) -> Result<Output>),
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
    /// refreshes the workspace first, so it sees every write made before, and again after,
    /// so the workspace shows what it wrote.
    pub fn run(&self, ws: &mut Workspace, args: Value) -> Result<Output> {
        let writes = self.writes(&args);
        if writes {
            self.allowed(ws.access())?;
        }
        let root = ws.project().model.root.clone();
        let _lock = if !writes {
            None
        } else {
            let lock = crate::lock::WriteLock::acquire(&root)?;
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
        let out = match self.run {
            Runner::Project(f) => f(ws, args),
            Runner::Dir(f) => {
                let locations = ws.locations().clone();
                f(&root, &locations, args)
            }
        };
        if writes {
            // A failed write puts its files back; refresh either way. A model left invalid
            // by a write keeps the last snapshot.
            let _ = ws.refresh();
        }
        out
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

    /// [`Operation::run_in`] for a project opened as an external of a project with the
    /// version control `home_vcs` ([`Workspace::with_home_vcs`]).
    pub fn run_external(
        &self,
        dir: &Path,
        access: Access,
        locations: Locations,
        home_vcs: Option<crate::vcs::VcsKind>,
        args: Value,
    ) -> Result<Output> {
        self.allowed(access)?;
        let _lock = if self.kind == Kind::Read {
            None
        } else {
            let root = crate::model::Model::find(dir)
                .ok()
                .and_then(|m| m.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| dir.to_path_buf());
            Some(crate::lock::WriteLock::acquire(&root)?)
        };
        match self.run {
            Runner::Project(f) => {
                let mut ws = Workspace::open_with(dir, access, locations)?
                    .at_root()
                    .with_home_vcs(home_vcs);
                f(&mut ws, args)
            }
            Runner::Dir(f) => f(dir, &locations, args),
        }
    }

    /// Whether the operation needs a project to run in.
    pub fn needs_project(&self) -> bool {
        matches!(self.run, Runner::Project(_))
    }

    /// Whether this call may write: a write operation, unless its arguments only read
    /// (`review` with `list`). A call that only reads runs without the write lock, on a
    /// read-only workspace too, and a server runs it beside others.
    pub fn writes(&self, args: &Value) -> bool {
        let lists =
            self.name == "review" && args.get("list").and_then(Value::as_bool) == Some(true);
        self.kind != Kind::Read && !lists
    }

    fn allowed(&self, access: Access) -> Result<()> {
        if self.kind != Kind::Read && access == Access::ReadOnly {
            bail!(
                ReadOnly,
                "'{}' changes files, but the workspace is read-only",
                self.name
            );
        }
        Ok(())
    }
}

/// The result of an operation, typed, so that a frontend can also render it as text.
pub enum Output {
    Init(InitResult),
    EditModel(super::edit_model::EditModelResult),
    Model { json: Value, text: String },
    Check(CheckResult),
    Info(InfoResult),
    Coverage(CoverageResult),
    Projects(ProjectsResult),
    List(ListResult),
    Show(ShowResult),
    Trace(TraceResult),
    Impact(ImpactResult),
    Log(LogResult),
    Diff(DiffResult),
    Set(SetResult),
    Create(CreateOutput),
    Link(LinkResult),
    Unlink(LinkResult),
    Ref(RefResult),
    Obsolete(ObsoleteResult),
    Review(ReviewResult),
    Doc(DocResult),
    EditDoc(EditDocResult),
    Delete(DeleteResult),
    Move(super::moving::MoveResult),
}

impl Output {
    pub fn to_json(&self) -> Value {
        let j = |v: &dyn erased::Ser| v.json();
        match self {
            Output::Init(r) => j(r),
            Output::EditModel(r) => j(r),
            Output::Model { json, .. } => json.clone(),
            Output::Check(r) => j(r),
            Output::Info(r) => j(r),
            Output::Coverage(r) => j(r),
            Output::Projects(r) => j(r),
            Output::List(r) => j(r),
            Output::Show(r) => j(r),
            Output::Trace(r) => j(r),
            Output::Impact(r) => j(r),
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

fn args<T: DeserializeOwned>(v: Value) -> Result<T> {
    // A missing arguments object means "no arguments".
    let v = if v.is_null() { json!({}) } else { v };
    serde_json::from_value(v)
        .map_err(|e| crate::Error::new(ErrorKind::InvalidInput, e.to_string()))
        .context("invalid arguments")
}

/// All operations, in a stable order.
pub fn operations() -> Vec<Operation> {
    use super::{check, coverage, create, history, info, link, list, obsolete, projects, review};
    vec![
        Operation {
            name: "init",
            title: "Start a project",
            description: "Write a starter tyr-model.yaml, commented, in the project directory: works where there is no project yet. Then change it with `edit_model` (`model` with `schema` describes every key, with `raw` shows the file).",
            kind: Kind::Write,
            args_schema: schema::<InitArgs>,
            result_schema: schema::<InitResult>,
            run: Runner::Dir(|dir, _, a| Ok(Output::Init(super::init::run(dir, &args(a)?)?))),
        },
        Operation {
            name: "model",
            title: "Model",
            description: "The project's model: item types with their fields, file types and paths, and link types with the item types they connect. Read this first to know what is valid. With `schema`, instead the JSON Schema of tyr-model.yaml: every key with what it means, for writing or changing the model.",
            kind: Kind::Read,
            args_schema: schema::<ModelArgs>,
            result_schema: any_object,
            run: Runner::Dir(|dir, _, a| {
                let a: ModelArgs = args(a)?;
                if a.schema {
                    let json = crate::model::file_schema();
                    // Compact: the schema is long, and the structured result has it too.
                    let text = serde_json::to_string(&json).unwrap_or_default();
                    return Ok(Output::Model { json, text });
                }
                if a.raw {
                    let raw = super::edit_model::raw(dir)?;
                    let json = serde_json::to_value(&raw).unwrap_or_default();
                    return Ok(Output::Model {
                        json,
                        text: raw.text,
                    });
                }
                let m = crate::model::Model::discover(dir)?;
                Ok(Output::Model {
                    json: m.to_json(),
                    text: m.describe(),
                })
            }),
        },
        Operation {
            name: "edit_model",
            title: "Change the model",
            description: "Change tyr-model.yaml as text, keeping its comments: `replace` with `with` for a part that occurs once, `edits` for several such replacements in order, or `content` for the whole file. It is written only when the result is a valid model; otherwise every problem is reported and nothing changes. `check` only validates. Works where the current model is broken, to repair it; `model` with `schema` describes every key.",
            kind: Kind::Write,
            args_schema: schema::<super::edit_model::EditModelArgs>,
            result_schema: schema::<super::edit_model::EditModelResult>,
            run: Runner::Dir(|dir, loc, a| {
                Ok(Output::EditModel(super::edit_model::run(
                    dir,
                    loc,
                    &args(a)?,
                )?))
            }),
        },
        Operation {
            name: "check",
            title: "Check",
            description: "Validate every item against the model. Returns diagnostics (file, line, code, message) and counts. With strict, also require a title on every item and apply the item types' wording rules in the model (required_words, forbidden_words, required_paragraphs, one_requirement). With summary, counts per code and severity with three examples each, instead of every diagnostic. With suspect links, hint names the items to trace further down.",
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
            description: "What the project holds, at a glance: its id, root, model file and version control; the check's result in numbers; documents per file type, with items and with only references, lists or tables; items and links per type; suspect and unreviewed links (when the model reviews links); references, lists, tables and queries with the stale and invalid ones; external projects with their items and the links and references written here into them; each coverage rule in numbers (`coverage` lists the items without the link); and how long loading the project took.",
            kind: Kind::Read,
            args_schema: schema::<InfoArgs>,
            result_schema: schema::<InfoResult>,
            run: Runner::Project(|ws, a| Ok(Output::Info(info::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "coverage",
            title: "Coverage",
            description: "How far each required-link rule (`require_incoming`, `require_outgoing`) is met: covered and total items per rule, then the items without the link. `summary` gives the numbers only; `rules` keeps the rules of those link names, `types` the items of those types and the rules they are subject to, `paths` the items in those files.",
            kind: Kind::Read,
            args_schema: schema::<CoverageArgs>,
            result_schema: schema::<CoverageResult>,
            run: Runner::Project(|ws, a| Ok(Output::Coverage(coverage::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "projects",
            title: "Projects",
            description: "The opened project and the external projects its model declares (`externals`), with each one's directory, where that was learnt, and why it is unavailable if it is. `all` adds the projects the location files know that this project does not use.",
            kind: Kind::Read,
            args_schema: schema::<ProjectsArgs>,
            result_schema: schema::<ProjectsResult>,
            run: Runner::Project(|ws, a| Ok(Output::Projects(projects::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "list",
            title: "List items",
            description: "List items, filtered by a CEL query and/or type, field and linked_to filters; `full` adds each item's fields, text and outgoing links. Obsolete items are left out unless `obsolete` is true or the query uses the `obsolete` variable. Query variables per item: id, type, file, line, title, text, key (else the short id), obsolete (bool), fields (map), links (list of {type, target}), doc (the item's document: key, name, dir, title and its fields, as doc.owner), and each field name; a multiple field is a list: \"uk\" in market, size(market) > 1, market.exists(m, m.startsWith(\"e\")) (an unset one is []). Search text with a regex: text.matches(\"(?i)brake|trailer\"). Functions: reaches(item[, link]), reached_by(item[, link]), related(item), links_to(link), linked_from(link). Example: type == \"sw_req\" && !linked_from(\"verifies\"). `type: [\"tyr-doc\"]` lists the documents instead (files with items, references, lists or a `<tyr-doc>` tag): key (the path), name, dir, title and the fields the model's `documents:` declares, filtered by paths, `field` and a query over those.",
            kind: Kind::Read,
            args_schema: schema::<ListArgs>,
            result_schema: schema::<ListResult>,
            run: Runner::Project(|ws, a| Ok(Output::List(list::list(ws, &args(a)?)?))),
        },
        Operation {
            name: "show",
            title: "Show item",
            description: "One item in full: fields, text, links upstream and downstream (broken ones included), and the `<tyr-ref>` references it writes (`refs`) and that name it (`referenced_by`), and the `<tyr-query>` queries whose lists show it (`listed_by`), when there are any, and the document it is in with that document's fields (`doc`). Items are referred to by id, unique id prefix, or unique field value (such as a requirement key).",
            kind: Kind::Read,
            args_schema: schema::<ShowArgs>,
            result_schema: schema::<ShowResult>,
            run: Runner::Project(|ws, a| Ok(Output::Show(list::show(ws, &args(a)?)?))),
        },
        Operation {
            name: "doc",
            title: "Document",
            description: "A file read as a document: its prose (headings, introductions, paragraphs) with line numbers and its items as key and title, in file order, with the items a `<tyr-list>` names and its `<tyr-query>` queries find where the list stands (`listed`; a query that lists nothing says why as `text`), and each `<tyr-table>` with its columns and rows (`table`); with `item_text`, each item's text too, so that it reads as a reader sees it, and the values its layout places (`placed`: `left`, `right`, `before`, `after`, each `{name, value}`; not for a table's rows). With `file`, also the document's own `fields`, `id` and `layout` (its `<tyr-doc>` tag). Without `file`: the documents (files with items, references, lists or a `<tyr-doc>` tag), with their counts of items, references, lists and tables, and their fields.",
            kind: Kind::Read,
            args_schema: schema::<DocArgs>,
            result_schema: schema::<DocResult>,
            run: Runner::Project(|ws, a| Ok(Output::Doc(super::document::run_doc(ws, &args(a)?)?))),
        },
        Operation {
            name: "trace",
            title: "Trace item",
            description: "Tree of items upstream and/or downstream of an item, following links by their direction in the model.",
            kind: Kind::Read,
            args_schema: schema::<TraceArgs>,
            result_schema: schema::<TraceResult>,
            run: Runner::Project(|ws, a| Ok(Output::Trace(list::trace(ws, &args(a)?)?))),
        },
        Operation {
            name: "impact",
            title: "Impact of changes",
            description: "Items added, modified or removed between two versions (default: the last commit and the working tree), and every item downstream of them, nearest first: the items a change may affect. Changed items of external projects count too (compared in their own repositories), with the items here that link to them. A change only to fields marked `suspect: false` affects nothing downstream (`affects: false`). Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<ImpactArgs>,
            result_schema: schema::<ImpactResult>,
            run: Runner::Project(|ws, a| Ok(Output::Impact(history::impact(ws, &args(a)?)?))),
        },
        Operation {
            name: "log",
            title: "History",
            description: "With `item`: the commits that changed that item, newest first, following it when lines above it move, and whether it has uncommitted changes. Without: the commits, newest first and without merges, that added, modified or removed items in the project or in `paths`, each with those items, after the items with uncommitted changes; for the whole project, also the commits that changed the model (`model`: a line per change) and the external projects' commits, read through their own version control (items marked with `project`; `notes` say which could not be read). With `patch` (or any of `only`, `fields`, `context`, `ignore_whitespace`): each commit also carries the diffs of what it changed, as `diff` gives them, and commits that changed nothing in the selected parts are left out. It looks back `depth` commits of the history (default 1000, `\"all\"` to its beginning), and stops at `limit` commits listed: `looked_at` and `read_to` say how far it read, and `next`, when the history goes on, continues it: call again with the same arguments and that `next`. Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<LogArgs>,
            result_schema: schema::<LogResult>,
            run: Runner::Project(|ws, a| Ok(Output::Log(history::log(ws, &args(a)?)?))),
        },
        Operation {
            name: "diff",
            title: "Compare versions",
            description: "What changed in items between two versions: fields by name (old and new value), links added and removed, and the text as a line diff with the changed words marked. With `item`: that item, also when it has been removed since, also an external project's, through its project's version control. Without: every item that changed in the project or in `paths`; for the whole project also what changed in the model (`model`, a line per change) and the external projects' items that changed (marked with `project`): their uncommitted changes, and for versions given, those of a repository they share with this project (`notes` name the others and why). The versions are `base` (default: the last commit) and `head` (default: the working tree), or `commit` for what one commit changed. `only` and `fields` limit what is compared; `summary` gives per item only what changed (field names, links, whether the text changed), for many items. Needs version control set in the model (`vcs: git`).",
            kind: Kind::Read,
            args_schema: schema::<DiffArgs>,
            result_schema: schema::<DiffResult>,
            run: Runner::Project(|ws, a| Ok(Output::Diff(super::diff::diff(ws, &args(a)?)?))),
        },
        Operation {
            name: "create",
            title: "Create item",
            description: "Create items from their type's template. Give `file` (relative to the project root; appended, created if missing), or `after` or `before` an item. Fields as `fields`, an object `{name: value}` or a list `[\"name=value\"]`; a multiple field takes a list or `name=a,b`; a value ending in `#` (`SW-BRK-#`) takes the next free number, and a numbered key may be left out. `items: [{...}, ...]` makes several in one call, in order, each seeing the ones before it (links may name them); `type` and `file` given outside apply to all. `heading` writes a section heading before an item; `doc_title` and `intro` start a new document, so that a whole document is one call. Returns each new id and key.",
            kind: Kind::Write,
            args_schema: schema::<CreateArgs>,
            result_schema: schema::<CreateOutput>,
            run: Runner::Project(|ws, a| Ok(Output::Create(create::run_any(ws, &args(a)?)?))),
        },
        Operation {
            name: "set",
            title: "Change fields, title or text",
            description: "Change an item: its fields, its title and its text. `fields` holds name=value pairs, and an empty value removes the field; a multiple field takes `name=a,b` for all its values, `name+=c` to add and `name-=a` to remove (adding a value it has, or removing one it lacks, changes nothing); each value is checked against the model (enumerated values, patterns, numbers, uniqueness) before anything is written, and a required field cannot be removed. `title` replaces the title where it is written. `replace` and `with` change the text: `replace` must occur exactly once in the item between its tags (give enough words to make it unique); in a source comment, line breaks need no comment marker. `edits: [{replace, with}, …]` makes several such changes in one call, all or nothing; `text` replaces the whole text. The result gives the changed lines. The rest of the file is kept byte for byte. `id`, `type` and `obsolete` are not fields (use `obsolete` to retire an item). `item` may also name a document by its path (where no item matches): `fields` then sets the document's own fields, which the model declares under `documents:` and its `<tyr-doc>` tag holds (written at the top of the file when missing).",
            kind: Kind::Write,
            args_schema: schema::<SetArgs>,
            result_schema: schema::<SetResult>,
            run: Runner::Project(|ws, a| Ok(Output::Set(super::set::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "edit_doc",
            title: "Edit document prose",
            description: "Change the prose of a Markdown document, never its items: the title, introduction, section headings and paragraphs between items. `replace` with `with` changes text outside every item that occurs once in the file. `add` writes a paragraph or heading: before or after an item or a heading of `file` (`before`, `after`; after a heading: at the end of its section), or at the end of `file`, which is created if missing (start a new document with its title and introduction this way, then create items in it). `move` with a heading moves that section (up to the next heading of the same or a higher level, with its items, which keep their ids and fingerprints) `before` or `after` an item or heading, in `file` or in the document `to` (created if missing; at its end without `before`/`after`). `edits: [{...}, ...]` makes several edits in one call, all or nothing, as `set` does with an item.",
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
            description: "Add a link from `from` to `to`, written into `from`. `link_type` may be omitted when the model allows only one link type between the two item types. A link of a reviewed type records the target as reviewed; `unreviewed: true` leaves that out, for a link brought in from another tool where it needed a review.",
            kind: Kind::Write,
            args_schema: schema::<LinkArgs>,
            result_schema: schema::<LinkResult>,
            run: Runner::Project(|ws, a| Ok(Output::Link(link::link(ws, &args(a)?)?))),
        },
        Operation {
            name: "unlink",
            title: "Unlink items",
            description: "Remove the link(s) from `from` to `to`; only of `link_type` when given.",
            kind: Kind::Destructive,
            args_schema: schema::<UnlinkArgs>,
            result_schema: schema::<LinkResult>,
            run: Runner::Project(|ws, a| {
                let a: UnlinkArgs = args(a)?;
                Ok(Output::Unlink(link::unlink(ws, &a.into())?))
            }),
        },
        Operation {
            name: "ref",
            title: "Refer to items",
            description: "Write a `<tyr-ref>` to `to` into the text of `from` (an item, or a Markdown document's file for its text outside items), with its text written as `check` with `fix` writes it. By default the target's key (or `mention`) where it is mentioned in the text, once and as a word of its own, becomes the reference. With `list`, the items are added to the last `<tyr-list>` in `from` (a new one at the end of its text), where documents show them as blocks; items it lists already are left out. `query` (with `sort`, `limit`) adds a `<tyr-query>` whose items the list shows, kept up to date; `table`, or `columns` for a new table, puts the items and the query in a `<tyr-table>`, a row each. `show: key-title` shows the title too. A new list or table in a document goes at its end, or `before`/`after` an item or a heading (after a heading: at the end of its section). `remove` takes references out: those to `to` (a mention keeps its text; a list's or table's entry goes, and a list or table left empty goes whole), with `line` too only in the list or table on that line; or with `line` alone that list or table, whole (`doc` with `outline` gives its line). Answers with `findings`: what the write changed in the check about `from`. A reference is not a link: it counts for no coverage rule.",
            kind: Kind::Write,
            args_schema: schema::<RefArgs>,
            result_schema: schema::<RefResult>,
            run: Runner::Project(|ws, a| Ok(Output::Ref(super::reference::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "obsolete",
            title: "Mark obsolete",
            description: "Retire an item without deleting it (`obsolete=\"true\"` on its tag), or make it active again with `undo`. Obsolete items keep their id, key and links, are left out of list, trace, info and coverage by default, and are still checked. Returns the active items that still link to it, and `findings`: what the write changed in the check about the item and the items and documents around it (references to it, links either way).",
            kind: Kind::Write,
            args_schema: schema::<ObsoleteArgs>,
            result_schema: schema::<ObsoleteResult>,
            run: Runner::Project(|ws, a| Ok(Output::Obsolete(obsolete::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "delete",
            title: "Delete items",
            description: "Remove items from their Markdown files, tags and text: for samples or drafts that were never released. `items` is one or a list, deleted all or nothing in any order. Refused while an item not deleted with them links to one (the linking items are named), or a reference, list or table names one (the places are named; `force` deletes anyway, leaving them dangling). A released item is retired with `obsolete` instead. Answers with `findings`: what the write changed in the check about the items and documents around.",
            kind: Kind::Destructive,
            args_schema: schema::<DeleteArgs>,
            result_schema: schema::<DeleteResult>,
            run: Runner::Project(|ws, a| Ok(Output::Delete(super::delete::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "move",
            title: "Move items",
            description: "Put items elsewhere: `before` (in Markdown) or `after` an item (in the same file or another), or at the end of the file `to` (created if missing; with `before` or `after`, the item named must be in it). `items` is one or a list, kept in that order. An item keeps its id, fields, links and text, so links to it and their review fingerprints stay as they were: between Markdown files its bytes move as they are; into or out of a source file it is written again in that file's comment style. Refused where the model does not allow the item's type, when the item shares its comment with other text, and when it would not read the same where it lands. All or nothing. Sections (a heading with its prose and items) move with edit_doc and `move`.",
            kind: Kind::Write,
            args_schema: schema::<super::moving::MoveArgs>,
            result_schema: schema::<super::moving::MoveResult>,
            run: Runner::Project(|ws, a| Ok(Output::Move(super::moving::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "review",
            title: "Review links",
            description: "Mark links reviewed after their targets changed: write each target's current fingerprint (`reviewed=\"sha256:…\"`) on the links of `items` (items or paths; `.` for the project) whose type has `review: true` in the model and that are suspect (the target changed since the fingerprint was written) or unreviewed (no fingerprint). `link` and `to` narrow the links. With `list`, only list them (the whole project without `items`); with version control a suspect link then carries `reviewed_version`, the commit its target was reviewed against, to give `diff` as `base` (for the target) to see what changed since. A link whose target is obsolete or that the model does not allow is not reviewed (it is retargeted or removed); it comes back in `skipped` with the reason. Refused when no link type is reviewed.",
            kind: Kind::Write,
            args_schema: schema::<ReviewArgs>,
            result_schema: schema::<ReviewResult>,
            run: Runner::Project(|ws, a| Ok(Output::Review(review::run(ws, &args(a)?)?))),
        },
        Operation {
            name: "assign_ids",
            title: "Assign ids",
            description: "Give a new UUIDv4 to every item that has no id, rewrite Markdown tags in the style the model asks for, wrap long opening tags, write the id as the target of a link written by key or short id (and with `link_text: true` each link's target key as its text), with `plain_keys: fix` write keys typed as plain text as references, rewrite stale references (their text, and the id of a target named by key or short id), the items stale `<tyr-query>` queries find and the rows of stale `<tyr-table>` tables, write self-closing tags in documentation comments paired, then check the project. `paths` limits the changes and the report to some files, such as the one just edited.",
            kind: Kind::Write,
            args_schema: schema::<check::AssignIdsArgs>,
            result_schema: schema::<CheckResult>,
            run: Runner::Project(|ws, a| {
                let a: check::AssignIdsArgs = args(a)?;
                Ok(Output::Check(check::run(
                    ws,
                    &CheckArgs {
                        fix: true,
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

    /// <tyr-item id="e30abc6d-2d76-4dc1-8e2b-bd2758db39a9" type="unittest">
    /// A read-only workspace refuses every write operation of the registry and every
    /// writing library function, and leaves the files untouched; `review` with `list`
    /// only reads and runs.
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
        assert_eq!(writes, 13); // init, edit_model, edit_doc, ref, delete and move among them
        // Listing the links to review only reads: allowed.
        let review = find("review").unwrap();
        let listed = review.run(&mut ws, json!({"list": true}));
        assert!(listed.is_ok(), "{:?}", listed.err());
        // The library functions check too, not only the registry.
        let l = link::LinkArgs {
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
            None,
            "unknown keys are ignored"
        );
        let e = Workspace::open(
            &d.path().parent().unwrap().join("no-such-dir"),
            Access::ReadOnly,
        );
        assert!(e.is_err());
    }
}
