//! `tyr mcp`: an MCP server on stdin/stdout exposing tyr's operations as tools.
//!
//! The tools are the operations of [`tyr_core::api::ops`], named `tyr_<operation>`, with
//! their schemas and descriptions. On stdio each call scans the project, so results reflect
//! edits made outside the server. Over HTTP the server's hub runs them (ADR 0020): a read
//! on its snapshot, after a look at the known files; a write under its gate, published
//! once as the agent's. With `--readonly` the workspace is read-only and only read tools
//! are listed. Tool calls run off the async workers. `tyr_guide` and `tyr_point` are the
//! server's own tools, not operations.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Context, Result};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, Implementation, JsonObject, ListPromptsResult,
    ListToolsResult, PaginatedRequestParams, Prompt, PromptMessage, Role, ServerCapabilities,
    ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

mod answer;
mod guide;

use answer::{Asked, only_its_own};

use crate::render::{LinkText, Styles, Text};
use crate::render::{error_for_tools, for_tools};
use tyr_core::api::ops::{self, Kind, Output};
use tyr_core::api::{Access, At, Opened};
use tyr_core::model::Model;

const PREFIX: &str = crate::render::TOOL_PREFIX;

#[derive(Clone)]
pub struct TyrServer {
    dir: PathBuf,
    access: Access,
    /// The opened project's externals may be written (`--write-externals`, ADR 0013).
    write_externals: bool,
    /// File mode (`--files`, ADR 0017): the assistant edits the files with its own tools;
    /// text results give each item as `file:line-end`.
    files: bool,
    /// The project it opened, once there is one: each call finds it in its own folder, never
    /// in one above it (SW-ARCH-13).
    opened: Arc<Mutex<Option<Opened>>>,
    /// The project that opened this one as its external (`--project`), asked before each write.
    opened_by: Option<tyr_core::api::projects::Opener>,
    /// Over HTTP: the server's hub, which runs the tools on the workspaces it keeps and
    /// publishes the writes as the agent's.
    #[cfg(feature = "mcp-http")]
    hub: Option<Arc<tyr_server::Hub>>,
}

/// Who an MCP call is without a principal (on stdio), in the UIs' activity and requests.
const AGENT: &str = "the agent (MCP)";

/// The refusal of a `project` that is no text.
fn not_text() -> tyr_core::Error {
    tyr_core::err!(
        InvalidInput,
        "`project` must be text: an external's id or its last part (`tyr projects` lists them)"
    )
}

/// Refuses a `project` that is no text, for every tool that takes it: `tyr_list` and
/// `tyr_point`, which keep their own, too.
fn project_is_text(args: &Value) -> tyr_core::Result<()> {
    match args.get("project") {
        None | Some(Value::Null | Value::String(_)) => Ok(()),
        Some(_) => Err(not_text()),
    }
}

/// What stands where the server was started.
enum Here {
    /// A project that opens.
    Project(Box<Model>),
    /// No model file and no index, here or above.
    Nothing,
    /// A model or an index that is there and cannot be read: to be repaired, never started
    /// over. The file, and why.
    Broken(PathBuf, tyr_core::Error),
}

fn here(dir: &Path) -> Here {
    use tyr_core::model::index;
    match (Model::discover_plain(dir), index::locate_plain(dir)) {
        (Ok(m), _) => Here::Project(Box::new(m)),
        (Err(e), Ok(found)) => Here::Broken(found.model_file, e),
        (Err(_), Err(e)) if e.kind == tyr_core::ErrorKind::NotFound => Here::Nothing,
        // An index that names nothing it can open, or two files where one may be.
        (Err(e), Err(_)) => {
            let start = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
            let at = (start.ancestors())
                .map(|d| d.join(index::INDEX_NAME))
                .find(|p| p.is_file());
            Here::Broken(at.unwrap_or(start), e)
        }
    }
}

/// The instructions' part on a model or an index (`file`) that cannot be read, for `error`.
fn broken(file: &Path, error: &tyr_core::Error) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let reason = for_tools(error.message.trim_end_matches('.'));
    if error.gone.is_some() {
        return format!("Now {reason}. Tell the user, and do not start a new project.");
    }
    if error.kind == tyr_core::ErrorKind::Unavailable {
        // The model may be right: nothing to repair here.
        let ask = match error.missing.iter().any(|m| m.why.wants_place()) {
            true => "Ask the user where it is: the command is theirs to run",
            false => "Ask the user to repair that file: it is not this project's model",
        };
        return format!(
            "There is a {name} here, but {reason}\n{ask}. Until then tyr_projects answers, and the other tools with this error. Do not change the model for it, and do not start a new one."
        );
    }
    let what = if !error.missing.is_empty() {
        "Ask the user where the missing project is: that command is theirs to run. Repair the model's own faults with tyr_edit_model"
    } else if tyr_core::model::shared::needs_location(error) {
        "Ask the user where that project is: the command is theirs to run. If it names other problems too, repair those with tyr_edit_model"
    } else if name == tyr_core::model::index::INDEX_NAME {
        "Ask the user which project it is to open"
    } else {
        "Repair it with tyr_edit_model (tyr_model {raw: true} shows it)"
    };
    format!(
        "There is a {name} here, and it cannot be read: {reason}. {what}; until then the other tools answer with this error. Do not start a new one."
    )
}

/// What a call is routed to by its `project` ([`TyrServer::route`]).
struct Route {
    /// The project's directory, for a call run on its own.
    dir: PathBuf,
    access: Access,
    home: Option<tyr_core::api::Home>,
}

impl TyrServer {
    pub fn new(dir: &Path, readonly: bool, write_externals: bool, files: bool) -> TyrServer {
        TyrServer {
            dir: dir.to_path_buf(),
            access: if readonly {
                Access::ReadOnly
            } else {
                Access::ReadWrite
            },
            write_externals,
            // A server that writes nothing asks nobody to edit the files.
            files: files && !readonly,
            opened: Arc::new(Mutex::new(Opened::from(dir))),
            opened_by: None,
            #[cfg(feature = "mcp-http")]
            hub: None,
        }
    }

    /// Read the items of the project it opened: on stdio, before the first call.
    fn know_items(&self) {
        let mut o = self.opened();
        *o = (o.take()).map(|o| o.with_items(&crate::config::locations()));
    }

    fn opened(&self) -> MutexGuard<'_, Option<Opened>> {
        self.opened.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What stands where the server runs: the project it opened, or else what is found from
    /// its directory.
    fn here(&self) -> Here {
        match &*self.opened() {
            None => here(&self.dir),
            Some(o) => match o.model() {
                (_, Ok(m)) => Here::Project(Box::new(m)),
                (file, Err(e)) => Here::Broken(file.to_path_buf(), e),
            },
        }
    }

    /// What is said beside a check of the opened project: what a write cut off left there, and
    /// what the last merge did not keep.
    fn beside_a_check(&self) -> Vec<String> {
        let root = self.root();
        let asked = || tyr_core::api::merge::of_the_last_in(&root, &crate::config::locations());
        #[cfg(feature = "mcp-http")]
        let lost = (self.hub.as_ref()).map_or_else(asked, |hub| hub.not_kept());
        #[cfg(not(feature = "mcp-http"))]
        let lost = asked();
        let left = tyr_core::lock::cut_off::left(&root);
        left.into_iter().chain(lost).collect()
    }

    /// The directory of the project it opened, else its own.
    fn root(&self) -> PathBuf {
        (self.opened().as_ref()).map_or_else(|| self.dir.clone(), |o| o.root().to_path_buf())
    }

    /// The server's instructions, for its mode and project.
    fn instructions(&self) -> String {
        let base =
            if self.files {
                // The project's root, which the paths are relative to: below the server's
                // directory when a tyr-index.yaml or -C led there, above it from a
                // sub-directory.
                let root = self.root();
                let root = std::fs::canonicalize(&root).unwrap_or(root);
                let root = root.display().to_string();
                let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
                (INSTRUCTIONS.replacen(THROUGH_TOOLS, &FILE_MODE.replace("{root}", root), 1))
                    .replacen(WRITE_TOOLS, FILE_WRITES, 1)
            } else {
                INSTRUCTIONS.to_string()
            };
        if self.access == Access::ReadOnly {
            let base = format!("{base} This server is read-only: only the read tools are offered.");
            let externals = matches!(self.here(), Here::Project(m) if !m.externals.is_empty());
            return match externals {
                true => format!("{base} {EXTERNALS}"),
                false => base,
            };
        }
        let model = match self.here() {
            Here::Nothing => return format!("{base} {NO_PROJECT}"),
            Here::Broken(file, e) => return format!("{base} {}", broken(&file, &e)),
            Here::Project(m) => m,
        };
        if !model.externals.is_empty() {
            let write = if self.write_externals {
                "This server was started with --write-externals: it writes there too."
            } else {
                "This server was not started with --write-externals: the externals are read-only here."
            };
            format!("{base} {EXTERNALS} {WRITE_EXTERNALS} {write}")
        } else {
            base
        }
    }

    /// Whether tools offer `project`: when the project has externals, and where there is no
    /// project yet, since the model being written may name some.
    fn takes_project(&self) -> bool {
        self.opened().as_mut().is_none_or(Opened::takes_externals)
    }

    fn tools(&self) -> Vec<Tool> {
        let externals = self.takes_project();
        let mut tools: Vec<Tool> = ops::operations()
            .into_iter()
            .filter(|o| self.access == Access::ReadWrite || o.kind == Kind::Read)
            .filter(offered)
            .map(|o| {
                // A hint is left out where MCP's default says it (not read-only, not
                // idempotent), and where MCP says it means nothing (destructive and
                // idempotent of a read-only tool): `tools/list` is read at the start of
                // every session.
                let mut ann = ToolAnnotations::with_title(o.title).open_world(false);
                if o.kind == Kind::Read {
                    ann = ann.read_only(true);
                } else {
                    ann = ann.destructive(o.kind == Kind::Destructive);
                    if o.kind != Kind::Write {
                        ann = ann.idempotent(true);
                    }
                }
                let mut schema: JsonObject = match compact(inline_types((o.args_schema)())) {
                    Value::Object(m) => m,
                    _ => JsonObject::new(),
                };
                // The tool's description says it: not the arguments' type name and doc.
                schema.remove("title");
                schema.remove("description");
                if externals && o.name != "list" {
                    let props = schema.entry("properties").or_insert_with(|| json!({}));
                    if let Some(props) = props.as_object_mut() {
                        // The one argument without a description: the instructions say what
                        // it is, once for all tools (SW-MCP-6).
                        props.insert("project".into(), json!({"type": "string"}));
                    }
                }
                let arguments: Vec<String> = (schema.get("properties"))
                    .and_then(Value::as_object)
                    .map_or(Vec::new(), |p| p.keys().cloned().collect());
                let mut schema = Value::Object(schema);
                name_tools(&mut schema, &arguments);
                let Value::Object(schema) = schema else {
                    unreachable!("an object above")
                };
                Tool::new(
                    format!("{PREFIX}{}", o.name),
                    as_tools(o.description, &arguments),
                    Arc::new(schema),
                )
                .annotate(ann)
            })
            .collect();
        tools.push(guide::tool());
        #[cfg(feature = "webui")]
        tools.push(point_tool());
        tools
    }

    /// Run one tool on its own, scanning the project: (structured result, text). `Err` is
    /// a tool error shown to the model. A request to point at places is made as `actor`.
    pub fn call(
        &self,
        name: &str,
        mut args: Value,
        #[cfg_attr(not(feature = "webui"), allow(unused_variables))] actor: &str,
    ) -> tyr_core::Result<(Value, String)> {
        if name == guide::GUIDE {
            return guide::call(&args);
        }
        project_is_text(&args)?;
        let locations = crate::config::locations();
        // The project it opened, not one above it that a search would find without it.
        let opened = {
            let mut o = self.opened();
            if let Some(o) = &mut *o {
                o.still_there(&locations)?;
            }
            o.clone()
        };
        #[cfg(feature = "webui")]
        if name == POINT {
            return crate::webui::point(&self.root(), args, actor)
                .map(|(v, text)| (v, for_tools(&text)));
        }
        let op = find(name)?;
        op.not_from_here(&args)?;
        only_its_own(&op, &args, self.access)?;
        as_assistant(&op, &mut args);
        let asked = Asked::of(&op, &args, self.files);
        let at = opened.as_ref().map_or(At::From(&self.dir), Opened::at);
        let said = |e| match &opened {
            Some(o) => o.said(e),
            None => e,
        };
        let r = self.route(&op, &mut args, &mut |p| {
            let s = tyr_core::api::projects::served(at, locations.clone(), p).map_err(said)?;
            // Read-only from here (`readonly: true`): a write names the tool on a server
            // started in its own directory.
            let home = s.home_project(&op.name.into());
            Ok((s.id, s.home, s.dir, home))
        })?;
        let own = r.home.is_none();
        let at = match own && op.name != "init" {
            true => at,
            false => At::From(&r.dir),
        };
        let writes = op.writes(&args);
        if writes {
            self.may_write(op.name)?;
        }
        // Asked once more with the write lock held: an entry may have been changed meanwhile.
        let external = (r.home.as_ref())
            .map(|h| tyr_core::api::projects::Opener::new(h, &r.dir, locations.clone()));
        let may = || {
            self.may_write(op.name)?;
            match external.as_ref().and_then(|o| o.refuses(&op.name.into())) {
                Some(why) => Err(tyr_core::err!(ReadOnly, "{why}")),
                None => Ok(()),
            }
        };
        let opened_as = |now: &tyr_core::scan::Project| {
            if own {
                if let Some(o) = &opened {
                    o.still_it(now)?;
                }
                let mut o = self.opened();
                match &mut *o {
                    Some(o) => o.read(now),
                    None => {
                        *o = Opened::from(&now.model.root);
                        if let Some(o) = &mut *o {
                            o.read(now);
                        }
                    }
                }
            }
            Ok(())
        };
        let home = r.home.clone();
        let out = op.run_at(
            at,
            r.access,
            locations.clone(),
            home,
            args,
            &opened_as,
            &may,
        );
        // The model may be another's by what this call wrote (its id), or the first here.
        if own && writes && out.is_ok() {
            let mut o = self.opened();
            match &mut *o {
                Some(o) if op.name != "init" => o.written(),
                _ => *o = Opened::from(&self.dir).map(|o| o.with_items(&locations)),
            }
        }
        asked.answer(out.map_err(said)?)
    }

    /// Refused when the project that opened this one (`--project`) does not let it be changed
    /// from there now.
    fn may_write(&self, op: &'static str) -> tyr_core::Result<()> {
        match self.opened_by.as_ref().and_then(|o| o.refuses(&op.into())) {
            Some(why) => Err(tyr_core::err!(ReadOnly, "{why}")),
            None => Ok(()),
        }
    }

    /// Where a call runs, from its `project` argument (removed from `args`, but for `list`,
    /// which keeps its own: that project's items seen from here), as if the server had
    /// been started there: `served` gives a project id's (id, whether it is the opened
    /// project, directory, home). Refuses a write this server may not make there, and a
    /// `create` without a place.
    fn route(
        &self,
        op: &ops::Operation,
        args: &mut Value,
        served: &mut dyn FnMut(&str) -> tyr_core::Result<Served>,
    ) -> tyr_core::Result<Route> {
        let routed = if op.name == "list" {
            None
        } else {
            args.as_object_mut().and_then(|m| m.remove("project"))
        };
        let route = match routed {
            None | Some(Value::Null) => Route {
                dir: self.dir.clone(),
                access: self.access,
                home: None,
            },
            Some(Value::String(p)) => {
                let (id, is_home, dir, home) = served(&p)?;
                // Marked `readonly: true` in the opened project's model: not written from
                // here, `--write-externals` or not.
                // A read-only server says its own reason (`--readonly`), as everywhere.
                if let Some(command) = home.as_ref().and_then(|h| h.read_only.as_ref())
                    && self.access == Access::ReadWrite
                    && op.writes(args)
                {
                    return Err(tyr_core::err!(
                        ReadOnly,
                        "{}",
                        tyr_core::api::projects::read_only_here(&id, &dir, command)
                    ));
                }
                let access = if is_home || self.write_externals {
                    self.access
                } else {
                    Access::ReadOnly
                };
                if access == Access::ReadOnly && self.access == Access::ReadWrite && op.writes(args)
                {
                    return Err(tyr_core::err!(
                        ReadOnly,
                        "project '{id}' is served read-only: it is an external of this one; start the server with `tyr mcp --write-externals` to change it here"
                    ));
                }
                if op.name == "init"
                    && !is_home
                    && let Some(m) = args.as_object_mut()
                {
                    // The new project must have the id the opened one expects.
                    m.entry("id").or_insert_with(|| Value::String(id.clone()));
                }
                Route { dir, access, home }
            }
            Some(_) => return Err(not_text()),
        };
        let empty = (args.get("items").and_then(Value::as_array)).is_some_and(Vec::is_empty);
        if op.name == "create" && !empty && !placed(args) {
            // On the command line an item without a place is printed; here it would be lost.
            return Err(tyr_core::err!(
                InvalidInput,
                "give `file`, `after` or `before` (for every item of `items`), so that the item is written"
            ));
        }
        Ok(route)
    }

    /// Run one tool in the server's hub (MCP over HTTP): a read on the snapshot it keeps,
    /// after a look at the known files; a write under its gate, which takes the write lock,
    /// reads what changed, writes, and publishes the result once as the agent's. A call the
    /// hub cannot run (a project it does not serve or could not load, a write in one marked
    /// `readonly: true`) runs on its own instead, as on stdio, and the hub walks after its write.
    #[cfg(feature = "mcp-http")]
    async fn call_in_hub(
        &self,
        hub: &Arc<tyr_server::Hub>,
        name: &str,
        args: Value,
        who: &tyr_server::Principal,
    ) -> tyr_core::Result<(Value, String)> {
        use tyr_core::api::wire::Source;
        let op = find(name)?;
        op.not_from_here(&args)?;
        project_is_text(&args)?;
        only_its_own(&op, &args, self.access)?;
        let mut args = args;
        as_assistant(&op, &mut args);
        let writes = op.writes(&args);
        // Until it is answered, and until its work is done if its client goes away: the
        // terminal UI beside it waits for both before it quits.
        let under_way = writes.then(|| hub.write_under_way());
        // The hub's project, when the hub can run this call in it.
        let routed = match args.get("project") {
            // `_`, the hub's name of the opened project, is no project id here, as on stdio.
            Some(Value::String(p)) if op.name != "list" && p != "_" => hub.project(p).ok(),
            _ => Some(hub.home()),
        };
        let served = routed.filter(|p| {
            // A write in one the opened project's model marks `readonly: true` runs on its own,
            // where `route` refuses it with the model's reason, or not, if the mark is gone.
            let elsewhere = writes && p.readonly_here() && self.access == Access::ReadWrite;
            p.workspace().is_ok() && !elsewhere
        });
        let Some(project) = served else {
            // The hub kept the project meanwhile: as it is there now.
            if let (Some(o), Ok((ws, _))) = (&mut *self.opened(), hub.home().workspace()) {
                o.read(ws.project());
            }
            let server = self.clone();
            let name = name.to_string();
            let actor = who.name.clone();
            let reads = op.stoppable(&args);
            let working = under_way.clone();
            let run = move || {
                let _working = working;
                let _as = tyr_core::lock::trace_as("http");
                server.call(&name, args, &actor)
            };
            let out = match reads {
                true => hub.reading(run).await.flatten(),
                false => blocking(run).await,
            };
            if writes && out.is_ok() {
                let (hub, actor) = (hub.clone(), who.name.clone());
                tokio::spawn(async move { hub.rescan_as(Source::Mcp, &actor).await });
            }
            return out;
        };
        let asked = Asked::of(&op, &args, self.files);
        let id = project.id.clone();
        self.route(&op, &mut args, &mut |_| {
            Ok((project.id.clone(), project.home, project.dir.clone(), None))
        })?;
        if writes && self.access == Access::ReadOnly {
            self.may_write(op.name)?;
            return Err(tyr_core::err!(
                ReadOnly,
                "'{}' changes files, but the workspace is read-only",
                op.name
            ));
        }
        let by = tyr_server::By {
            source: Source::Mcp,
            who,
            look: true,
            form: false,
            access: None,
            saw: Default::default(),
        };
        let working = under_way.clone();
        let (out, _) = hub
            .run_then(&id, op.name, args, &by, move |out| {
                let _working = working;
                asked.answer(out)
            })
            .await;
        out?
    }
}

/// (id, whether it is the opened project, directory, home) of a project a call names.
type Served = (String, bool, PathBuf, Option<tyr_core::api::Home>);

/// The operation of the tool `name`. `pin` and `unpin` are refused: the pinned items are
/// the user's, an assistant points at items instead (ADR 0023, 0032).
fn find(name: &str) -> tyr_core::Result<ops::Operation> {
    let op = (name.strip_prefix(PREFIX))
        .and_then(|n| ops::find(n).ok())
        .ok_or_else(|| tyr_core::err!(NotFound, "unknown tool '{name}'"))?;
    if op.by_people() {
        return Err(tyr_core::err!(
            NotAllowed,
            "accepting a known gap is a person's decision: propose it with its reason and the command (`tyr known-gaps --add`), and read the known ones with `tyr_check`, and their items with `tyr_coverage`"
        ));
    }
    if !offered(&op) {
        return Err(tyr_core::err!(
            NotAllowed,
            "the pinned items are the user's: an assistant does not change them; point the user at the items with `tyr point`, and they pin what they keep"
        ));
    }
    Ok(op)
}

/// Say to the core that an assistant calls: `review` then marks only links that the call names,
/// in every project it reaches. Whatever the call itself says of that is overwritten.
fn as_assistant(op: &ops::Operation, args: &mut Value) {
    if op.name == "review"
        && let Some(m) = args.as_object_mut()
    {
        m.insert("by_assistant".into(), true.into());
    }
}

/// Whether the operation is offered as a tool: all but the writes of the user's own
/// state (`pin`, `unpin`) and what only people run (`known_gaps`).
fn offered(op: &ops::Operation) -> bool {
    !op.by_people() && (!op.personal() || op.kind == Kind::Read)
}

/// Run `f` off the async workers: a tool call reads and writes files, and a slow one must
/// not hold up the other requests.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> tyr_core::Result<T> + Send + 'static,
) -> tyr_core::Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(tyr_core::err!(Internal, "the tool call failed: {e}")))
}

/// [`blocking`] for a call that only reads: it stops when this future is dropped, once its
/// client cancelled it.
async fn blocking_read<T: Send + 'static>(
    f: impl FnOnce() -> tyr_core::Result<T> + Send + 'static,
) -> tyr_core::Result<T> {
    let waiting = tyr_core::stop::Waiting::default();
    let flag = waiting.flag();
    blocking(move || {
        tyr_core::stop::with(&flag, f)
            .unwrap_or_else(|| Err(tyr_core::err!(Busy, "the call was cancelled")))
    })
    .await
}

/// Whether the call of tool `name` may be stopped before it ends: an operation that only
/// reads.
fn stoppable(name: &str, args: &Value) -> bool {
    find(name).is_ok_and(|op| op.stoppable(args))
}

/// `text` with each item's place `file:line` written as `file:line-end`, the lines to read
/// and edit, from the items (`file`, `line`, `end_line`) of the result `value`; items of
/// another project (with `project`) are left as they are: their files are not this
/// project's, and file mode does not edit them.
fn with_ranges(text: &str, value: &Value) -> String {
    fn places(v: &Value, out: &mut HashMap<(String, u64), u64>) {
        match v {
            Value::Object(m) => {
                let external = m.get("project").is_some_and(|p| !p.is_null());
                if let (Some(f), Some(l), Some(e)) = (
                    m.get("file").and_then(Value::as_str),
                    m.get("line").and_then(Value::as_u64),
                    m.get("end_line").and_then(Value::as_u64),
                ) && e >= l
                    && l > 0
                    && !f.is_empty()
                    && !external
                {
                    out.insert((f.to_string(), l), e);
                }
                m.values().for_each(|v| places(v, out));
            }
            Value::Array(a) => a.iter().for_each(|v| places(v, out)),
            _ => {}
        }
    }
    let mut ends = HashMap::new();
    places(value, &mut ends);
    if ends.is_empty() {
        return text.to_string();
    }
    // One pass: at each `:` followed by digits, the path is the run of characters before
    // it up to a space or a delimiter.
    let delimiter = |c: char| c.is_whitespace() || "`'\"()[]<>,;".contains(c);
    let mut out = String::with_capacity(text.len() + 64);
    let mut done = 0;
    for (i, _) in text.match_indices(':') {
        let digits = text[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || i < done {
            continue;
        }
        let end = i + 1 + digits;
        // Not a range already, nor followed by a column, nor part of a longer word.
        let after = &text[end..];
        let column = after.starts_with(':') && after[1..].starts_with(|c: char| c.is_ascii_digit());
        if column || after.starts_with(|c: char| c == '-' || c.is_alphanumeric()) {
            continue;
        }
        let start = (text[..i].char_indices().rev())
            .find(|&(_, c)| delimiter(c))
            .map_or(0, |(p, c)| p + c.len_utf8());
        let (file, line) = (&text[start..i], &text[i + 1..end]);
        let Ok(line) = line.parse::<u64>() else {
            continue;
        };
        if let Some(e) = ends.get(&(file.to_string(), line)) {
            out.push_str(&text[done..end]);
            out.push_str(&format!("-{e}"));
            done = end;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// The keys of a structured result that hold tyr's own messages, which name commands.
/// Everything else (item text, fields, titles, document prose, the model as written) is
/// the project's and is given as written.
const MESSAGE_KEYS: &[&str] = &[
    "message",
    "hint",
    "own_hint",
    "findings",
    "notes",
    "reason",
    "externals",
    "no_key",
];

/// The keys whose values are the project's own: item fields (a field may be named
/// `notes`), selected or grouped values and an item's data, never looked into.
const CONTENT_KEYS: &[&str] = &["fields", "values", "rows", "data"];

/// [`for_tools`] on tyr's own messages in a structured result ([`MESSAGE_KEYS`]).
/// An argument schema as `tools/list` gives it, every agent reading it at the start of a
/// session: without what a client needs not be told (the dialect, a default of false,
/// none or empty, an integer's format), an optional value's type without `null` (in
/// `type` or `anyOf`), and descriptions on one line. `tyr schema` keeps the full form.
fn compact(v: Value) -> Value {
    match v {
        // `anyOf: [X, {type: null}]` is X; the property's own keys (its description) win.
        Value::Object(mut m) if is_optional(&m) => {
            if let Some(Value::Array(a)) = m.remove("anyOf")
                && let Some(Value::Object(x)) = a.into_iter().find(|x| x != &null_type())
            {
                for (k, v) in x {
                    m.entry(k).or_insert(v);
                }
            }
            compact(Value::Object(m))
        }
        Value::Object(m) => Value::Object(
            m.into_iter()
                .filter(|(k, x)| match k.as_str() {
                    "$schema" | "format" => false,
                    "minimum" => x != &json!(0),
                    // Refused, and said so, when one is given.
                    "additionalProperties" => !x.is_boolean(),
                    "default" => {
                        !matches!(x, Value::Null | Value::Bool(false))
                            && x != &json!([])
                            && x != &json!("")
                    }
                    _ => true,
                })
                .map(|(k, x)| {
                    let x = match (k.as_str(), x) {
                        ("type", Value::Array(t)) => {
                            let t: Vec<Value> = t.into_iter().filter(|t| t != "null").collect();
                            match t.as_slice() {
                                [one] => one.clone(),
                                _ => Value::Array(t),
                            }
                        }
                        ("description", Value::String(d)) => Value::String(d.replace('\n', " ")),
                        (_, x) => compact(x),
                    };
                    (k, x)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(compact).collect()),
        x => x,
    }
}

/// `text` with each operation it names in backticks as its tool: `` `obsolete` `` as
/// `` `tyr_obsolete` ``, the name an agent can call. One that is among the tool's own
/// `arguments` stays (`list`'s `obsolete`).
fn as_tools(text: &str, arguments: &[String]) -> String {
    let mut out = String::new();
    for (k, part) in text.split('`').enumerate() {
        if k > 0 {
            out.push('`');
        }
        if k % 2 == 1 && !arguments.iter().any(|a| a == part) && is_tool(part) {
            out.push_str(PREFIX);
        }
        out.push_str(part);
    }
    out
}

/// Whether `name` is an operation offered as a tool, or `point`.
fn is_tool(name: &str) -> bool {
    name == "point" || ops::find(name).is_ok_and(|o| offered(&o))
}

/// [`as_tools`] of every description in `schema`.
fn name_tools(schema: &mut Value, arguments: &[String]) {
    match schema {
        Value::Object(m) => {
            for (k, v) in m {
                match v {
                    Value::String(d) if k == "description" => *d = as_tools(d, arguments),
                    v => name_tools(v, arguments),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| name_tools(v, arguments)),
        _ => {}
    }
}

/// `schema` with every argument type written where it is used, and no `$defs`: shorter,
/// as each is used once or twice in a tool, and read by the clients that do not follow a
/// `$ref`. A type's own doc is left out: the property using it describes it. The
/// arguments themselves (`$ref: "#"`, a batch's items) stay a reference. No type may
/// contain itself (it would not end), nor be only a `$ref` to another (left as it is).
fn inline_types(mut schema: Value) -> Value {
    fn inline(v: &mut Value, defs: &JsonObject) {
        if let Some(m) = v.as_object_mut()
            && let Some(name) =
                (m.get("$ref").and_then(Value::as_str)).and_then(|r| r.strip_prefix("#/$defs/"))
            && let Some(Value::Object(def)) = defs.get(name)
        {
            m.remove("$ref");
            for (k, x) in def {
                if k != "description" {
                    m.entry(k.clone()).or_insert_with(|| x.clone());
                }
            }
        }
        match v {
            Value::Object(m) => m.values_mut().for_each(|x| inline(x, defs)),
            Value::Array(a) => a.iter_mut().for_each(|x| inline(x, defs)),
            _ => {}
        }
    }
    if let Some(Value::Object(defs)) = schema.as_object_mut().and_then(|m| m.remove("$defs")) {
        inline(&mut schema, &defs);
    }
    schema
}

/// Whether a schema is `anyOf` one schema or `null`.
fn is_optional(m: &JsonObject) -> bool {
    matches!(m.get("anyOf"), Some(Value::Array(a)) if a.len() == 2 && a.contains(&null_type()))
}

fn null_type() -> Value {
    json!({"type": "null"})
}

fn tools_in_json(v: &mut Value) {
    fn rename(v: &mut Value) {
        match v {
            Value::String(s) if s.contains("`tyr ") => *s = for_tools(s),
            Value::Array(a) => a.iter_mut().for_each(rename),
            _ => {}
        }
    }
    match v {
        Value::Array(a) => a.iter_mut().for_each(tools_in_json),
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                if CONTENT_KEYS.contains(&k.as_str()) {
                    continue;
                } else if MESSAGE_KEYS.contains(&k.as_str()) {
                    rename(x);
                } else {
                    tools_in_json(x);
                }
            }
        }
        _ => {}
    }
}

/// A `create` call that says where each item goes.
fn placed(args: &Value) -> bool {
    let here = |a: &Value| {
        ["file", "after", "before", "like"]
            .iter()
            .any(|k| a[*k].is_string())
    };
    match args["items"].as_array() {
        Some(items) if !items.is_empty() => here(args) || items.iter().all(here),
        _ => here(args),
    }
}

/// The text content of a tool result.
fn text(out: &Output) -> String {
    let s = Styles::TOOLS;
    match out {
        Output::Init(r) => r.text(&s),
        Output::EditModel(r) => r.text(&s),
        Output::Model { text, .. } => text.clone(),
        Output::Check(r) => r.text(&s),
        Output::Info(r) => r.text(&s),
        Output::Coverage(r) => r.text(&s),
        Output::KnownGaps(r) => r.text(&s),
        Output::Events(r) => r.text(&s),
        Output::Projects(r) => r.text(&s),
        Output::List(r) if r.items.is_empty() && r.rows.is_none() && r.count.is_none() => {
            "no items match\n".to_string()
        }
        Output::List(r) => r.text(&s),
        Output::Show(r) => r.text(&s),
        Output::Trace(r) => r.text(&s),
        Output::Impact(r) => r.text(&s),
        Output::Report(r) => r.text(&s),
        Output::Log(r) => r.text(&s),
        Output::Diff(r) => r.text(&s),
        Output::Set(r) => r.text(&s),
        Output::Create(r) => r.text(&s),
        Output::Link(r) => r.text(&s, false),
        Output::Unlink(r) => r.text(&s, true),
        Output::Ref(r) => r.text(&s),
        Output::Obsolete(r) => r.text(&s),
        Output::Review(r) => r.text(&s),
        Output::Doc(r) => r.text(&s),
        Output::EditDoc(r) => r.text(&s),
        Output::Delete(r) => r.text(&s),
        Output::Move(r) => r.text(&s),
        Output::Pins(r) => r.text(&s),
        Output::Pin(r) => crate::render::pin_text(r, &s, false),
        Output::Unpin(r) => crate::render::pin_text(r, &s, true),
        // No tool answers with it (`ops::of_uis`).
        Output::Split(_) | Output::UndoSplit(_) => String::new(),
    }
}

const INSTRUCTIONS: &str = "\
tyr manages requirements stored as <tyr-item> nodes in Markdown and source-code comments, validated against tyr-model.yaml. Everything is written through these tools, never by hand: the model too, with tyr_edit_model (tyr_model {raw: true} shows the file as written).

Order of work: tyr_model first (item types, fields, link types, coverage rules); look with tyr_list; write with tyr_create, tyr_set, tyr_link, tyr_ref and tyr_edit_doc; every write answers with `findings`, what it changed in the check (fix those); tyr_check at the end also reports missing links to new items.

- `project` is an external's id (tyr_projects lists them). tyr_list {project} reads its items; in the query, linked_from(\"complies_with\") counts the links this project writes to them.
- Refer to items by key (STK-12), id or unique id prefix.
- tyr_create takes `items` to write several in one call (later may link to earlier), `fields` as an object, and `key: PREFIX-#` for the next free number. tyr writes no code: write the test function first.
- Document text into items: tyr_create {file, items: [{prose, fields}]}, `check` first; name the `left_out`.
- Change wording with tyr_set {items, replace, with} or {title}, many items with {query, fields}; `check` previews either; headings and prose between items with tyr_edit_doc; tyr_doc shows a document's outline.
- Retire released items with tyr_obsolete (then tyr_link {instead_of}); tyr_delete removes unlinked ones; tyr_move and tyr_edit_doc {move} reorganize, keeping ids.
- Keep answers small: tyr_list with select, count, group_by or limit; tyr_check {summary: true}, tyr_coverage {summary: true} or tyr_info for counts; tyr_diff {summary: true} for changes; tyr_show for one item. Avoid `full` on many.
- Links whose type has `review: true` become suspect when the target changes; several new ones wait. Read both items, then confirm with tyr_review {items, to}.
- tyr_guide holds a longer guide by section (types and fields, phrasing requirements, coverage queries).";

/// The opening of the instructions in file mode, instead of "Everything is written through
/// these tools".
const FILE_MODE: &str = "This server runs in file mode: edit the items' files with your own file tools. Answers give each item of this project as `file:line-end` in their text and as `file`, `line` and `end_line` in their data, relative to the project root {root}: the lines of its tags (in Markdown the ```xml tyr fences lie just outside): read those lines, edit them, then call tyr_assign_ids, which gives new items their ids, turns links and references written by key into ids and rewrites what tyr writes, and tyr_check. tyr_guide {section: \"Editing files by hand\"} describes the file format. Use the tools where tyr is needed: tyr_review to confirm a link after reading both items (never write `reviewed=` yourself), tyr_edit_model for the model, and tyr_create when you want the next free key (`key: PREFIX-#`).";

/// The writing part of the order of work, which file mode replaces with [`FILE_WRITES`].
const WRITE_TOOLS: &str = "write with tyr_create, tyr_set, tyr_link, tyr_ref and tyr_edit_doc; every write answers with `findings`, what it changed in the check (fix those); tyr_check at the end also reports missing links to new items.";

/// The order of work's writing part in file mode.
const FILE_WRITES: &str = "edit the files, then tyr_assign_ids and tyr_check after each change, and fix what it reports; the write tools answer with `findings`, what the write changed in the check (fix those); tyr_check also reports missing links to new items.";

/// The sentence of the instructions that file mode replaces.
const THROUGH_TOOLS: &str = "Everything is written through these tools, never by hand: the model too, with tyr_edit_model (tyr_model {raw: true} shows the file as written).";

/// Added to the instructions where the project has externals.
const EXTERNALS: &str = "This project has externals: every tool but tyr_list and tyr_guide also takes `project` (an external's id or its last part) and runs in that project with its own model.";

/// Added after [`EXTERNALS`] unless the server is read-only.
const WRITE_EXTERNALS: &str = "tyr_init {project} starts one; writing there needs a server started with --write-externals, never in one tyr_projects marks readonly, and its findings name this project's links to what it changed.";

/// The name of the prompt that holds `tyr guide`.
const GUIDE_PROMPT: &str = "tyr-guide";

/// Added to the instructions where there is no model yet.
const NO_PROJECT: &str = "There is no tyr-model.yaml here yet: call tyr_init to write a starter model (with `index` for one in a directory below, opened from here), change it with tyr_edit_model (tyr_model with schema: true describes every key, with raw: true shows the file), then create items.";

impl ServerHandler for TyrServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .enable_prompts()
                .build(),
        )
        .with_server_info(Implementation::new("tyr", env!("CARGO_PKG_VERSION")))
        .with_instructions(self.instructions())
    }

    /// The guide for assistants (`tyr guide`), as a prompt: it costs nothing until a client
    /// or its user asks for it.
    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(vec![Prompt::new(
            GUIDE_PROMPT,
            Some(
                "How to model, write and check requirements with tyr: the same text as `tyr guide`",
            ),
            None,
        )]))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        if request.name != GUIDE_PROMPT {
            return Err(ErrorData::invalid_params(
                format!(
                    "unknown prompt '{}' (there is {GUIDE_PROMPT})",
                    request.name
                ),
                None,
            ));
        }
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, crate::guide())])
                .with_description("The tyr guide for assistants")
                .into(),
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = serde_json::Value::Object(request.arguments.unwrap_or_default());
        // The model is read off the async workers too.
        let server = self.clone();
        let takes = move || {
            let server = server.clone();
            blocking(move || Ok(server.takes_project()))
        };
        let before = takes().await.unwrap_or(false);
        let name = request.name.to_string();
        let reads = stoppable(&name, &args);
        // Of the opened project: what a write cut off left there and what the last merge did
        // not keep are said beside a check, whose result is made of the project's files alone.
        let checks = name == "tyr_check" && args.get("project").is_none_or(Value::is_null);
        // Over HTTP the server's hub runs the operations; the server's own tools run as on
        // stdio (`tyr_point` asks the UIs over HTTP, perhaps this server among them).
        #[cfg(feature = "mcp-http")]
        let hub = self.hub.as_ref().filter(|_| !is_own(&name));
        // Over HTTP, the principal the server's guard authenticated the request as.
        #[cfg(feature = "mcp-http")]
        let who = (context.extensions)
            .get::<tyr_server::axum::http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<tyr_server::Principal>())
            .cloned();
        let called = async {
            #[cfg(feature = "mcp-http")]
            if let Some(hub) = hub {
                let who = who.unwrap_or_else(tyr_server::Principal::agent);
                return self.call_in_hub(hub, &name, args, &who).await;
            }
            #[cfg(feature = "mcp-http")]
            let actor = who.map_or_else(|| AGENT.to_string(), |w| w.name);
            #[cfg(not(feature = "mcp-http"))]
            let actor = AGENT.to_string();
            let server = self.clone();
            let run = move || server.call(&name, args, &actor);
            match reads {
                true => blocking_read(run).await,
                false => blocking(run).await,
            }
        };
        // Cancelled, a read stops, since what waits for it is dropped; a write goes on.
        let called = tokio::select! {
            called = called => called,
            _ = context.ct.cancelled(), if reads => {
                return Err(ErrorData::internal_error("the call was cancelled", None));
            }
        };
        let result = match called {
            Ok((mut value, mut text)) => {
                if checks {
                    let server = self.clone();
                    let beside = blocking(move || Ok(server.beside_a_check())).await;
                    let beside = beside.unwrap_or_default().join("\n");
                    if !beside.is_empty() {
                        text = format!("{text}{beside}\n");
                        if value.is_object() {
                            value["note"] = beside.into();
                        }
                    }
                }
                let content = vec![ContentBlock::text(text)];
                // Null: the text alone, the data being too large. No structured result then:
                // a client that has one may not show the text.
                match value {
                    Value::Null => CallToolResult::success(content),
                    value => {
                        let mut r = CallToolResult::structured(value);
                        r.content = content;
                        r
                    }
                }
            }
            Err(e) => {
                // The kind lets a client react without parsing the message.
                let message = error_for_tools(&e.message);
                let mut r = CallToolResult::structured_error(json!({
                    "error": {"kind": e.kind, "message": message}
                }));
                r.content = vec![ContentBlock::text(message)];
                r
            }
        };
        // A model that now names externals (or no longer does) changes the tool schemas.
        if takes().await.unwrap_or(before) != before {
            let _ = context.peer.notify_tool_list_changed().await;
        }
        Ok(result.into())
    }
}

#[cfg(feature = "webui")]
const POINT: &str = "tyr_point";

/// Whether the tool `name` is the server's own, not an operation: `tyr_guide`, `tyr_point`.
#[cfg(feature = "mcp-http")]
fn is_own(name: &str) -> bool {
    name == guide::GUIDE || (cfg!(feature = "webui") && name == "tyr_point")
}

/// `tyr_point`: not an operation of the core (it needs the running UI), so its schema is
/// written here, with the names `tyr point` has; the kinds of places come from the core.
#[cfg(feature = "webui")]
fn point_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "item": {"type": "string", "description": "One item to point at."},
            "file": {"type": "string", "description": "A document to point at, by its path in the project."},
            "line": {"type": "integer", "minimum": 1, "description": "The line of `file` to show."},
            "perspective": {"type": "string", "enum": tyr_core::api::point::PERSPECTIVES, "description": "The perspective to show it in (alone: that perspective)."},
            "targets": tyr_core::api::point::targets_schema(),
            "message": {"type": "string", "description": "What you did and why to look (Markdown, at most 2000 characters)."},
            "project": {"type": "string"},
            "status": {"type": "string", "description": "A request's id: what the user did with it."},
            "withdraw": {"type": "string", "description": "A request's id: take it back."}
        }
    });
    let Value::Object(schema) = schema else {
        unreachable!()
    };
    Tool::new(
        POINT,
        concat!(
            "Point the user's open UIs at the places to look at after your work (`targets` in order, each with a note), with a `message` saying what you did. ",
            "Once, at the end; nothing moves without the user. ",
            "Do not wait: `status` with the answer's id tells later what they did."
        ),
        Arc::new(schema),
    )
    .annotate(
        ToolAnnotations::with_title("Point the user at places in the UI")
            .read_only(true)
            .open_world(false),
    )
}

/// `tyr mcp`; `opened_by`: the project that opened this one as its external (`--project`).
pub fn run(
    dir: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    opened_by: Option<tyr_core::api::projects::Opener>,
) -> Result<()> {
    // Without a project the server still starts, so that an assistant can create one with
    // tyr_init, and with one that cannot be read, so that it can repair it; a read-only
    // server could do nothing there, so it fails early instead.
    let mode = if readonly { "read-only" } else { "read-write" };
    match Model::discover(dir) {
        Ok(model) => eprintln!(
            "tyr mcp: serving {} ({mode}) on stdio",
            model.root.display()
        ),
        Err(e) if readonly => return Err(e.into()),
        Err(_) => match here(dir) {
            Here::Broken(_, e) if e.kind == tyr_core::ErrorKind::Unavailable => eprintln!(
                "tyr mcp: {}\nServing ({mode}) on stdio meanwhile; the tools answer once it can be read",
                e.message
            ),
            Here::Broken(file, e) => eprintln!(
                "tyr mcp: {} cannot be read: {}; serving it for repair ({mode}) on stdio",
                file.display(),
                e.message
            ),
            _ => eprintln!(
                "tyr mcp: no project in {} yet; serving tyr_init ({mode}) on stdio",
                dir.display()
            ),
        },
    }
    // Time too: rmcp waits a while for answers still being sent when the input closes.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let mut server = TyrServer::new(dir, readonly, write_externals, files);
        server.opened_by = opened_by;
        server.know_items();
        let service = server
            .serve(rmcp::transport::stdio())
            .await
            .context("MCP initialisation failed")?;
        service.waiting().await.context("MCP server stopped")?;
        anyhow::Ok(())
    })
}

/// MCP over Streamable HTTP, for mounting at `/mcp` of the server (`tyr mcp --port`,
/// `tyr webui --mcp`, `tyr tui --mcp`): the tools run in the server's `hub`.
#[cfg(feature = "mcp-http")]
pub fn http_router(
    dir: &Path,
    readonly: bool,
    write_externals: bool,
    files: bool,
    hub: Arc<tyr_server::Hub>,
) -> tyr_server::axum::Router {
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };
    // `--readonly` covers the assistant too, whichever front end the server is started by.
    let readonly = readonly || hub.readonly();
    let mut server = TyrServer::new(dir, readonly, write_externals, files);
    server.opened_by = hub.opened_by.clone();
    server.hub = Some(hub);
    // The server checks Host and Origin itself, for every route.
    let config = StreamableHttpServerConfig::default().disable_allowed_hosts();
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    tyr_server::axum::Router::new().fallback_service(service)
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="240e559b-83ec-438b-aca6-3c69c91e6b02" type="unittest">
    /// A read whose client cancels its call (`notifications/cancelled`) stops while the
    /// connection stays open, on stdio and in the hub that serves MCP over HTTP.
    /// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
    /// </tyr-item>
    #[tokio::test]
    async fn a_cancelled_read_stops() {
        use rmcp::ServiceExt;
        use serde_json::json;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
        )
        .unwrap();
        let item =
            "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\">\nR\n</tyr-item>\n";
        std::fs::write(d.path().join("r.md"), item).unwrap();
        // Up to the limit of steps: many seconds in a test's build.
        let l = format!("[{}]", vec!["1"; 60].join(","));
        let q = format!("{l}.all(a, {l}.all(b, {l}.all(c, {l}.all(d, a + b + c + d > 0))))");
        let root = tyr_core::store::canonical(d.path()).unwrap();
        let on_stdio = super::TyrServer::new(&root, true, false, false);
        #[cfg(feature = "mcp-http")]
        let in_hub = {
            let hub = tyr_server::Hub::open(&root, true, false, Default::default()).unwrap();
            super::TyrServer {
                hub: Some(std::sync::Arc::new(hub)),
                ..on_stdio.clone()
            }
        };
        #[cfg(feature = "mcp-http")]
        let servers = [on_stdio, in_hub];
        #[cfg(not(feature = "mcp-http"))]
        let servers = [on_stdio];
        for (n, server) in servers.into_iter().enumerate() {
            let (ours, theirs) = tokio::io::duplex(1 << 16);
            let served =
                tokio::spawn(async move { server.serve(theirs).await.unwrap().waiting().await });
            let (from, mut to) = tokio::io::split(ours);
            let mut lines = tokio::io::BufReader::new(from).lines();
            let call = json!({"name": "tyr_list", "arguments": {"query": q}});
            for m in [
                json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": call}),
            ] {
                to.write_all(format!("{m}\n").as_bytes()).await.unwrap();
            }
            assert!(
                lines
                    .next_line()
                    .await
                    .unwrap()
                    .unwrap()
                    .contains("\"id\":1")
            );
            // Under way: a call cancelled before it reads would show nothing.
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(
                tyr_core::stop::stopped(),
                n,
                "stopped before it was cancelled"
            );
            let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 2}});
            to.write_all(format!("{cancel}\n").as_bytes())
                .await
                .unwrap();
            let end = std::time::Instant::now() + Duration::from_secs(30);
            while tyr_core::stop::stopped() == n {
                assert!(
                    std::time::Instant::now() < end,
                    "the cancelled read goes on"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(!served.is_finished(), "the connection closed");
            drop((lines, to));
        }
    }

    /// <tyr-item id="c7a17227-a1df-4b0e-a0a7-c89627f8a3bc" type="unittest">
    /// The sentences file mode replaces are in the instructions, and its text names the root.
    /// <tyr-link type="verifies" target="4936565d-16c7-4fe8-87a7-608f961f8deb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn file_mode_replaces_a_sentence() {
        assert!(super::INSTRUCTIONS.contains(super::THROUGH_TOOLS));
        assert!(super::INSTRUCTIONS.contains(super::WRITE_TOOLS));
        assert!(super::FILE_MODE.contains("{root}"));
    }

    /// <tyr-item id="009f44f4-1b8d-45d3-800a-14084b449afe" type="unittest">
    /// The advice on links and models reads as tools over MCP, also with several commands in
    /// one message; an index that names a project it cannot open is not "no project" either.
    /// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
    /// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
    /// </tyr-item>
    #[test]
    fn advice_names_tools() {
        for (says, over_mcp) in [
            (
                "Is that copy up to date (`tyr projects`)? Then see what changed (`tyr review \
                 --list --to demo/lib:L-1`); if the link still holds, confirm it (`tyr review \
                 A-1 --to demo/lib:L-1`)",
                "Is that copy up to date (`tyr_projects`)? Then see what changed (`tyr_review \
                 (list: true, to: demo/lib:L-1)`); if the link still holds, confirm it \
                 (`tyr_review (A-1, to: demo/lib:L-1)`)",
            ),
            (
                "point it at the item that replaced it (`tyr link A-2 verifies NEW --instead-of \
                 R-1`)",
                "point it at the item that replaced it (`tyr_link (A-2, verifies, NEW, \
                 instead_of: R-1)`)",
            ),
            (
                "`tyr link --instead-of=-R-1 -- -T-1 NEW`, `tyr unlink --query 'key in [\"A\", \
                 \"B\"]' -- -R-1`",
                "`tyr_link (instead_of: -R-1, -T-1, NEW)`, `tyr_unlink (query: 'key in [\"A\", \
                 \"B\"]', -R-1)`",
            ),
            (
                "or remove the link, which ends this trace (`tyr unlink A-2 verifies 1a2b`)",
                "or remove the link, which ends this trace (`tyr_unlink (A-2, verifies, 1a2b)`)",
            ),
            (
                "not reviewed yet (`tyr review --list`); `tyr review .` confirms them all",
                "not reviewed yet (`tyr_review (list: true)`); `tyr review .` confirms them all",
            ),
            (
                "mend it with `tyr doc a.md --line 3 --replace '(b.md#x) ' --with '(b.md#y) '`",
                "mend it with `tyr_edit_doc (a.md, line: 3, replace: '(b.md#x) ', with: '(b.md#y) ')`",
            ),
            (
                "or remove it (`tyr ref notes.md --remove 1a2b`)",
                "or remove it (`tyr_ref (notes.md, remove: 1a2b)`)",
            ),
        ] {
            assert_eq!(crate::render::for_tools(says), over_mcp);
        }
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-index.yaml"), "projects: [gone]\n").unwrap();
        let text = super::TyrServer::new(d.path(), false, false, false).instructions();
        assert!(
            text.contains("There is a tyr-index.yaml here, and it cannot be read: ")
                && text.contains("Ask the user which project it is to open; until then")
                && !text.contains("There is no tyr-model.yaml"),
            "{text}"
        );
    }

    /// <tyr-item id="5f2e4444-60d1-402c-a724-67cc88ab8901" type="unittest">
    /// File mode's instructions name the project's root: the directory a
    /// `tyr-index.yaml` names, or the project above a sub-directory, not the server's
    /// own; without a project, the instructions offer `tyr_init` with `index`.
    /// <tyr-link type="verifies" target="6b4ed0c4-364e-4ac7-a293-8dd583a733a4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn file_mode_names_the_project_root() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path().canonicalize().unwrap();
        let empty = super::TyrServer::new(&top, false, false, true).instructions();
        assert!(
            empty.contains("with `index` for one in a directory below"),
            "{empty}"
        );
        let root = top.join("sw").join("reqs");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        std::fs::write(top.join("tyr-index.yaml"), "projects: [sw/reqs]\n").unwrap();
        let root = root.display().to_string();
        let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
        for dir in [top.clone(), top.join("sw/reqs/docs")] {
            let text = super::TyrServer::new(&dir, false, false, true).instructions();
            assert!(
                text.contains(&format!("relative to the project root {root}:")),
                "{text}"
            );
        }
    }

    /// <tyr-item id="53d4d2fa-bac3-4d0e-ba9b-a7fe0adc8d4f" type="unittest">
    /// An item's place in a text result becomes `file:line-end`, a one-line item's too,
    /// only where it stands alone (not inside a longer path or number, not before a column,
    /// not twice), and not for an item of another project.
    /// <tyr-link type="verifies" target="4936565d-16c7-4fe8-87a7-608f961f8deb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ranges_in_text() {
        let v = serde_json::json!({"items": [
            {"file": "a.md", "line": 3, "end_line": 9},
            {"file": "b/a.md", "line": 3, "end_line": 4},
            {"file": "c.rs", "line": 7, "end_line": 7},
            {"file": "x.md", "line": 2, "end_line": 5, "project": "acme/regs"}
        ]});
        assert_eq!(
            super::with_ranges(
                "a.md:3 b/a.md:3 a.md:30 xa.md:3 a.md:3-9 (a.md:3) a.md:3:1 c.rs:7. x.md:2 é a.md:3",
                &v
            ),
            "a.md:3-9 b/a.md:3-4 a.md:30 xa.md:3 a.md:3-9 (a.md:3-9) a.md:3:1 c.rs:7-7. x.md:2 é a.md:3-9"
        );
    }

    /// <tyr-item id="98a0df07-567c-480f-b296-c6592a036919" type="unittest">
    /// A hint's backticked `tyr` command becomes its tool with the arguments named, as an
    /// assistant calls it, also one whose words are written for the shells of Windows.
    /// <tyr-link type="verifies" target="2c49e243-6cda-4ded-9dcb-d8c052611aff"></tyr-link>
    /// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hints_name_tools() {
        assert_eq!(
            crate::render::for_tools("item has no id (run `tyr check --fix` to assign one)"),
            "item has no id (run `tyr_assign_ids` to assign one)"
        );
        assert_eq!(
            crate::render::for_tools("review it (`tyr review SW-1 --to SYS-2`) or `tyr obsolete`"),
            "review it (`tyr_review (SW-1, to: SYS-2)`) or `tyr_obsolete`"
        );
        assert_eq!(
            crate::render::for_tools("`tyr doc FILE --add TEXT` or `tyr model --check`"),
            "`tyr_edit_doc (FILE, add: TEXT)` or `tyr_edit_model (check: true)`"
        );
        assert_eq!(
            crate::render::for_tools(
                "R-4 stays agreed (`tyr set R-4 status=in_review` sets it back)"
            ),
            "R-4 stays agreed (`tyr_set (R-4, status=in_review)` sets it back)"
        );
        assert_eq!(
            crate::render::for_tools(
                "`tyr model --content TEXT` or `tyr set ITEM --replace OLD --with NEW`"
            ),
            "`tyr_edit_model (content: TEXT)` or `tyr_set (ITEM, replace: OLD, with: NEW)`"
        );
        assert_eq!(
            crate::render::for_tools(
                "one of the two (`tyr delete z.md:25` or `tyr delete z.md:8`)"
            ),
            "one of the two (`tyr_delete (z.md:25)` or `tyr_delete (z.md:8)`)"
        );
        assert_eq!(
            crate::render::for_tools("start it: `tyr --project regs init`"),
            "start it: `tyr_init (project: regs)`"
        );
        // Without a command, the argument any tool takes.
        assert_eq!(
            crate::render::for_tools("do it there (`tyr --project acme/regs`)"),
            "do it there (`project: acme/regs`)"
        );
        // A command in another directory is the tool of a server started there.
        assert_eq!(
            crate::render::for_tools(
                "open it with `tyr -C sw/reqs check`, or `tyr init --index sw/reqs`"
            ),
            "open it with `tyr_check` on `tyr -C sw/reqs mcp`, or `tyr_init (index: sw/reqs)`"
        );
        assert_eq!(
            crate::render::for_tools("(`tyr -C \"a b\" init` starts one) or `tyr -C PATH`"),
            "(`tyr_init` on `tyr -C \"a b\" mcp` starts one) or `tyr -C PATH mcp`"
        );
        for dir in [r"'/w/$a b'", r"'/it'\''s! b'", r#""/a \"b\" c""#] {
            assert_eq!(
                crate::render::for_tools_from(&format!("`tyr -C {dir} check`"), false),
                format!("`tyr_check` on `tyr -C {dir} mcp`")
            );
        }
        // Written for the shells of Windows, the words are shown as elsewhere; in a command
        // that stays one, as they are there.
        for (windows, shown) in [
            (
                "`tyr set A-1 title=\"costs \"$\"5\" --project a/b`",
                "`tyr_set (A-1, 'title=costs $5', project: a/b)`",
            ),
            (
                "`tyr link \"--instead-of=-a b\" A-1 NEW`",
                "`tyr_link (instead_of: \"-a b\", A-1, NEW)`",
            ),
            (
                "`tyr -C C\":\\my \"$\"a\" check`",
                "`tyr_check` on `tyr -C C\":\\my \"$\"a\" mcp`",
            ),
            (
                "`tyr set A-1 --text= --check`",
                "`tyr_set (A-1, text: \"\", check: true)`",
            ),
            (r"`tyr -C d:\ check`", r"`tyr_check` on `tyr -C d:\ mcp`"),
            (
                "`tyr known-gaps --add A-1 --reason=\"costs \"$\"5\"`",
                "`tyr known-gaps --add A-1 --reason='costs $5'`",
            ),
        ] {
            assert_eq!(crate::render::for_tools_from(windows, true), shown);
        }
        // A name that reads as a flag, as it is quoted for either system.
        for windows in [false, true] {
            assert_eq!(
                crate::render::for_tools_from("`tyr show \"--1 a\"`", windows),
                "`tyr_show (\"--1 a\")`"
            );
        }
        assert_eq!(
            crate::render::for_tools("`tyr point --status 3f9a1c2e` says"),
            "`tyr_point (status: 3f9a1c2e)` says"
        );
        // The user's own files, which no tool changes.
        for own in [
            "`tyr projects add --local a/b PATH`",
            "`tyr -C ../p projects add --local a/b PATH`",
        ] {
            assert_eq!(crate::render::for_tools(own), own);
        }
        assert_eq!(
            crate::render::for_tools("`tyr projects --all`"),
            "`tyr_projects (all: true)`"
        );
        // A flag that tyr names is the argument; the project's text stays as written.
        assert_eq!(
            crate::render::error_for_tools(
                "2 headings read 'With `--line`'; say which with `--line`, such as 7"
            ),
            "2 headings read 'With `--line`'; say which with `line`, such as 7"
        );
        assert_eq!(
            crate::render::error_for_tools("a heading: `--under` puts an item there"),
            "a heading: `under` puts an item there"
        );
        assert_eq!(
            crate::render::for_tools("`tyr nope` and `x`"),
            "`tyr nope` and `x`"
        );
        assert_eq!(
            crate::render::for_tools("not in ```xml tyr blocks; `tyr check --fix` rewrites them"),
            "not in ```xml tyr blocks; `tyr_assign_ids` rewrites them"
        );
    }
}
