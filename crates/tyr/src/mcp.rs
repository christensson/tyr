//! `tyr mcp`: an MCP server on stdin/stdout exposing tyr's operations as tools.
//!
//! The tools are the operations of [`tyr_core::api::ops`], named `tyr_<operation>`, with
//! their schemas and descriptions. Each call rescans the project, so results reflect edits
//! made outside the server. With `--readonly` the workspace is read-only and only read
//! tools are listed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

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

use crate::render::{LinkText, Styles, Text};
use tyr_core::api::Access;
use tyr_core::api::ops::{self, Kind, Output};
use tyr_core::model::Model;

const PREFIX: &str = "tyr_";

/// The largest result a read tool returns, in bytes; a larger one is refused with advice on
/// narrowing it, since a client would cut it off or fill its context with it.
const MAX_RESULT: usize = 40_000;

#[derive(Clone)]
pub struct TyrServer {
    dir: PathBuf,
    access: Access,
    /// The opened project's externals may be written (`--write-externals`, ADR 0013).
    write_externals: bool,
}

/// The `project` argument the server adds to every tool when there are externals.
const PROJECT_ARG: &str = "Run in this project instead: the id of one of the opened project's externals (or the id's last part), as tyr_projects lists them. The operation then uses that project's model and paths, as if the server ran there.";

impl TyrServer {
    pub fn new(dir: &Path, readonly: bool, write_externals: bool) -> TyrServer {
        TyrServer {
            dir: dir.to_path_buf(),
            access: if readonly {
                Access::ReadOnly
            } else {
                Access::ReadWrite
            },
            write_externals,
        }
    }

    /// Whether the opened project links into others, so that tools take `project`.
    fn has_externals(&self) -> bool {
        Model::discover(&self.dir).is_ok_and(|m| !m.externals.is_empty())
    }

    /// Whether tools offer `project`: when the project has externals, and where there is no
    /// project yet, since the model being written may name some.
    fn takes_project(&self) -> bool {
        Model::discover(&self.dir).map_or(true, |m| !m.externals.is_empty())
    }

    fn tools(&self) -> Vec<Tool> {
        let externals = self.takes_project();
        ops::operations()
            .into_iter()
            .filter(|o| self.access == Access::ReadWrite || o.kind == Kind::Read)
            .map(|o| {
                let ann = ToolAnnotations::with_title(o.title)
                    .read_only(o.kind == Kind::Read)
                    .destructive(o.kind == Kind::Destructive)
                    .idempotent(o.kind != Kind::Write)
                    .open_world(false);
                let mut schema: JsonObject = match (o.args_schema)() {
                    Value::Object(m) => m,
                    _ => JsonObject::new(),
                };
                if externals && o.name != "list" {
                    let props = schema.entry("properties").or_insert_with(|| json!({}));
                    if let Some(props) = props.as_object_mut() {
                        props.insert(
                            "project".into(),
                            json!({"type": "string", "description": PROJECT_ARG}),
                        );
                    }
                }
                Tool::new(
                    format!("{PREFIX}{}", o.name),
                    o.description,
                    Arc::new(schema),
                )
                .annotate(ann)
            })
            .collect()
    }

    /// Run one tool: (structured result, text). `Err` is a tool error shown to the model.
    pub fn call(&self, name: &str, mut args: Value) -> tyr_core::Result<(Value, String)> {
        let op = name
            .strip_prefix(PREFIX)
            .and_then(|n| ops::find(n).ok())
            .ok_or_else(|| tyr_core::err!(NotFound, "unknown tool '{name}'"))?;
        // `project`: run in that project, as if the server had been started there.
        // `list` keeps its own `project`: that project's items seen from here.
        let routed = if op.name == "list" {
            None
        } else {
            args.as_object_mut().and_then(|m| m.remove("project"))
        };
        let (dir, access) = match routed {
            None | Some(Value::Null) => (self.dir.clone(), self.access),
            Some(Value::String(p)) => {
                let s = tyr_core::api::projects::served(&self.dir, crate::config::locations(), &p)?;
                let access = if s.home || self.write_externals {
                    self.access
                } else {
                    Access::ReadOnly
                };
                if access == Access::ReadOnly
                    && self.access == Access::ReadWrite
                    && op.kind != Kind::Read
                {
                    return Err(tyr_core::err!(
                        ReadOnly,
                        "project '{}' is served read-only: it is an external of this one; start the server with `tyr mcp --write-externals` to change it here",
                        s.id
                    ));
                }
                if op.name == "init"
                    && !s.home
                    && let Some(m) = args.as_object_mut()
                {
                    // The new project must have the id the opened one expects.
                    m.entry("id").or_insert_with(|| Value::String(s.id.clone()));
                }
                (s.dir, access)
            }
            Some(_) => {
                return Err(tyr_core::err!(InvalidInput, "`project` is a project id"));
            }
        };
        if op.name == "create" && !placed(&args) {
            // On the command line an item without a place is printed; here it would be lost.
            return Err(tyr_core::err!(
                InvalidInput,
                "give `file`, `after` or `before` (for every item of `items`), so that the item is written"
            ));
        }
        let out = op.run_in(&dir, access, crate::config::locations(), args)?;
        let (mut value, text) = (out.to_json(), for_tools(&text(&out)));
        tools_in_json(&mut value);
        let size = value.to_string().len().max(text.len());
        if size > MAX_RESULT && op.kind == Kind::Read {
            return Err(tyr_core::err!(
                InvalidInput,
                "the result is {} kB, more than an answer should hold ({} kB): narrow it with a query, a type or paths, or ask list for select (only some fields), count, group_by or limit, check for summary, coverage for summary; show gives one item in full",
                size / 1000,
                MAX_RESULT / 1000
            ));
        }
        Ok((value, text))
    }
}

/// Messages are written for the command line; over MCP, a command in backticks
/// (`` `tyr review SW-1 --to SYS-2` ``) is named as its tool (`` `tyr_review (SW-1, to: SYS-2)` ``).
fn for_tools(msg: &str) -> String {
    if !msg.contains("`tyr ") {
        return msg.to_string();
    }
    let mut out = String::new();
    let mut rest = msg;
    while let Some(at) = rest.find("`tyr ") {
        let (before, span) = rest.split_at(at + 1);
        out.push_str(before);
        let Some(end) = span.find('`') else {
            rest = span;
            break;
        };
        let cmd = &span[..end];
        out.push_str(&as_tool(&cmd[4..]).unwrap_or_else(|| cmd.to_string()));
        rest = &span[end..];
    }
    out.push_str(rest);
    out
}

/// `review SW-1 --to SYS-2` as `tyr_review (SW-1, to: SYS-2)`, if it is an operation.
fn as_tool(cmd: &str) -> Option<String> {
    let mut words: Vec<&str> = cmd.split_whitespace().collect();
    // The global `--project ID` before the command is the tool's `project` argument.
    let project = match words.as_slice() {
        ["--project", id, ..] => {
            let id = id.to_string();
            words.drain(..2);
            Some(id)
        }
        _ => None,
    };
    let first = *words.first()?;
    let name = match first {
        "check" if words.contains(&"--fix") => "assign_ids",
        "doc"
            if words
                .iter()
                .any(|w| ["--replace", "--add", "--from"].contains(w)) =>
        {
            "edit_doc"
        }
        "model"
            if words
                .iter()
                .any(|w| ["--replace", "--content", "--check", "--from"].contains(w)) =>
        {
            "edit_model"
        }
        n => n,
    };
    if name == "assign_ids" {
        words.retain(|w| *w != "--fix");
    }
    ops::find(name).ok()?;
    let mut args: Vec<String> = Vec::new();
    let mut rest = words[1..].iter().peekable();
    while let Some(w) = rest.next() {
        match w.strip_prefix("--") {
            Some(flag) => {
                let flag = flag.replace('-', "_");
                match rest.next_if(|v| !v.starts_with("--")) {
                    Some(v) => args.push(format!("{flag}: {v}")),
                    None => args.push(format!("{flag}: true")),
                }
            }
            None => args.push(w.to_string()),
        }
    }
    if let Some(id) = project {
        args.push(format!("project: {id}"));
    }
    Some(if args.is_empty() {
        format!("{PREFIX}{name}")
    } else {
        format!("{PREFIX}{name} ({})", args.join(", "))
    })
}

/// [`for_tools`] on every string of a structured result.
fn tools_in_json(v: &mut Value) {
    match v {
        Value::String(s) if s.contains("`tyr ") => *s = for_tools(s),
        Value::Array(a) => a.iter_mut().for_each(tools_in_json),
        Value::Object(o) => o.values_mut().for_each(tools_in_json),
        _ => {}
    }
}

/// A `create` call that says where each item goes.
fn placed(args: &Value) -> bool {
    let here = |a: &Value| {
        ["file", "after", "before"]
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
    let s = Styles::PLAIN;
    match out {
        Output::Init(r) => r.text(&s),
        Output::EditModel(r) => r.text(&s),
        Output::Model { text, .. } => text.clone(),
        Output::Check(r) => r.text(&s),
        Output::Info(r) => r.text(&s),
        Output::Coverage(r) => r.text(&s),
        Output::Projects(r) => r.text(&s),
        Output::List(r) if r.items.is_empty() && r.rows.is_none() && r.count.is_none() => {
            "no items match\n".to_string()
        }
        Output::List(r) => r.text(&s),
        Output::Show(r) => r.text(&s),
        Output::Trace(r) => r.text(&s),
        Output::Impact(r) => r.text(&s),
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
    }
}

const INSTRUCTIONS: &str = "\
tyr manages requirements stored as <tyr-item> nodes in Markdown and source-code comments, validated against tyr-model.yaml. Everything is written through these tools, never by hand: the model too, with tyr_edit_model (tyr_model {raw: true} shows the file as written).

Order of work: tyr_model first (item types, fields, link types, coverage rules); look with tyr_list; write with tyr_create, tyr_set, tyr_link, tyr_ref and tyr_edit_doc; create, set, link and unlink answer with `findings`, what the write changed in the check (fix those); tyr_check once at the end.

- Refer to items by key (a unique field such as STK-12), id or unique id prefix.
- tyr_create takes `items` to write several in one call (later ones may link to earlier ones), `fields` as an object, and `key: PREFIX-#` for the next free number.
- Change an item's wording with tyr_set {item, replace, with} or {title}; headings and prose between items with tyr_edit_doc; tyr_doc shows a document's outline.
- Retire released items with tyr_obsolete; tyr_delete removes items nothing else links to, several in one call.
- Keep answers small: tyr_list with select (only some fields), count, group_by or limit; tyr_check {summary: true} and tyr_coverage {summary: true} (or tyr_info) for counts only; tyr_diff {summary: true} for what changed in many items; tyr_show for one item in full. Avoid `full` on more than a few items.
- Links of a type with `review: true` become suspect when their target changes; after reading both items, confirm with tyr_review {items, to}.
- Items of another project (a regulations library, say) are read with tyr_list {project}; in its query, linked_from(\"complies_with\") counts the links this project writes to them.
- The prompt tyr-guide (or `tyr guide` on the command line) holds a longer guide: choosing types and fields, phrasing requirements, coverage queries.";

/// Added to the instructions where the project has externals.
const EXTERNALS: &str = "This project has externals: every tool but tyr_list also takes `project` and runs in that project with its own model (tyr_init {project} starts it); writing there needs a server started with --write-externals.";

/// The name of the prompt that holds `tyr guide`.
const GUIDE_PROMPT: &str = "tyr-guide";

/// Added to the instructions where there is no model yet.
const NO_PROJECT: &str = "There is no tyr-model.yaml here yet: call tyr_init to write a starter model, change it with tyr_edit_model (tyr_model with schema: true describes every key, with raw: true shows the file), then create items.";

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
        .with_instructions(if self.access == Access::ReadOnly {
            format!("{INSTRUCTIONS} This server is read-only: only the read tools are offered.")
        } else if Model::discover(&self.dir).is_err() {
            format!("{INSTRUCTIONS} {NO_PROJECT}")
        } else if self.has_externals() {
            let write = if self.write_externals {
                "This server was started with --write-externals: it writes there too."
            } else {
                "This server was not started with --write-externals: the externals are read-only here."
            };
            format!("{INSTRUCTIONS} {EXTERNALS} {write}")
        } else {
            INSTRUCTIONS.to_string()
        })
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
        let before = self.takes_project();
        let result = match self.call(&request.name, args) {
            Ok((value, text)) => {
                let mut r = CallToolResult::structured(value);
                r.content = vec![ContentBlock::text(text)];
                r
            }
            Err(e) => {
                // The kind lets a client react without parsing the message.
                let message = for_tools(&e.message);
                let mut r = CallToolResult::structured_error(json!({
                    "error": {"kind": e.kind, "message": message}
                }));
                r.content = vec![ContentBlock::text(message)];
                r
            }
        };
        // A model that now names externals (or no longer does) changes the tool schemas.
        if self.takes_project() != before {
            let _ = context.peer.notify_tool_list_changed().await;
        }
        Ok(result.into())
    }
}

pub fn run(dir: &Path, readonly: bool, write_externals: bool) -> Result<()> {
    // Without a project the server still starts, so that an assistant can create one with
    // tyr_init; a read-only server could do nothing there, so it fails early instead.
    let mode = if readonly { "read-only" } else { "read-write" };
    match Model::discover(dir) {
        Ok(model) => eprintln!(
            "tyr mcp: serving {} ({mode}) on stdio",
            model.root.display()
        ),
        Err(e) if readonly => return Err(e.into()),
        Err(_) => eprintln!(
            "tyr mcp: no project in {} yet; serving tyr_init ({mode}) on stdio",
            dir.display()
        ),
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let service = TyrServer::new(dir, readonly, write_externals)
            .serve(rmcp::transport::stdio())
            .await
            .context("MCP initialisation failed")?;
        service.waiting().await.context("MCP server stopped")?;
        anyhow::Ok(())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn hints_name_tools() {
        assert_eq!(
            super::for_tools("item has no id (run `tyr check --fix` to assign one)"),
            "item has no id (run `tyr_assign_ids` to assign one)"
        );
        assert_eq!(
            super::for_tools("review it (`tyr review SW-1 --to SYS-2`) or `tyr obsolete`"),
            "review it (`tyr_review (SW-1, to: SYS-2)`) or `tyr_obsolete`"
        );
        assert_eq!(
            super::for_tools("`tyr doc FILE --add TEXT` or `tyr model --check`"),
            "`tyr_edit_doc (FILE, add: TEXT)` or `tyr_edit_model (check: true)`"
        );
        assert_eq!(
            super::for_tools(
                "`tyr model --content TEXT` or `tyr set ITEM --replace OLD --with NEW`"
            ),
            "`tyr_edit_model (content: TEXT)` or `tyr_set (ITEM, replace: OLD, with: NEW)`"
        );
        assert_eq!(
            super::for_tools("start it: `tyr --project regs init`"),
            "start it: `tyr_init (project: regs)`"
        );
        assert_eq!(super::for_tools("`tyr nope` and `x`"), "`tyr nope` and `x`");
        assert_eq!(
            super::for_tools("not in ```xml tyr blocks; `tyr check --fix` rewrites them"),
            "not in ```xml tyr blocks; `tyr_assign_ids` rewrites them"
        );
    }
}
