//! `tyr mcp`: an MCP server on stdin/stdout exposing tyr's commands as tools.
//!
//! Each call rescans the project, so results reflect edits made outside the server. With
//! `--readonly` the write tools are not registered at all.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use rmcp::handler::server::common::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::commands;
use crate::model::Model;

/// Arguments of tools that take none.
#[derive(Debug, Default, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct NoArgs {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Read,
    Write,
    Destructive,
}

struct ToolDef {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    kind: Kind,
    schema: fn() -> Arc<JsonObject>,
}

fn tool_defs() -> Vec<ToolDef> {
    use commands::{create::CreateArgs, link::LinkArgs, list::*};
    vec![
        ToolDef {
            name: "tyr_model",
            title: "Model",
            description: "The project's model: item types with their fields, file types and paths, and link types with the item types they connect. Read this first to know what is valid.",
            kind: Kind::Read,
            schema: schema_for_type::<NoArgs>,
        },
        ToolDef {
            name: "tyr_check",
            title: "Check",
            description: "Validate every item against the model. Returns diagnostics (file, line, code, message) and counts.",
            kind: Kind::Read,
            schema: schema_for_type::<NoArgs>,
        },
        ToolDef {
            name: "tyr_stats",
            title: "Statistics",
            description: "Item and link counts per type, and coverage of required links with the uncovered items.",
            kind: Kind::Read,
            schema: schema_for_type::<NoArgs>,
        },
        ToolDef {
            name: "tyr_list",
            title: "List items",
            description: "List items, filtered by a CEL query and/or type, field and linked_to filters. Query variables per item: id, type, file, line, title, data, key, fields (map), links (list of {type, target}), and each field name. Functions: reaches(item[, link]), reached_by(item[, link]), related(item), links_to(link), linked_from(link). Example: type == \"sw_req\" && !linked_from(\"verifies\").",
            kind: Kind::Read,
            schema: schema_for_type::<ListArgs>,
        },
        ToolDef {
            name: "tyr_show",
            title: "Show item",
            description: "One item in full: fields, text and links in both directions. Items are referred to by id, unique id prefix, or unique field value (such as a requirement key).",
            kind: Kind::Read,
            schema: schema_for_type::<ShowArgs>,
        },
        ToolDef {
            name: "tyr_trace",
            title: "Trace item",
            description: "Tree of items upstream and/or downstream of an item, following links by their direction in the model.",
            kind: Kind::Read,
            schema: schema_for_type::<TraceArgs>,
        },
        ToolDef {
            name: "tyr_create",
            title: "Create item",
            description: "Create a new item from its type's template. Give `file` (relative to the project root; appended, created if missing) or `after` (insert after that item). Required fields must be given as name=value. Returns the new id.",
            kind: Kind::Write,
            schema: schema_for_type::<CreateArgs>,
        },
        ToolDef {
            name: "tyr_link",
            title: "Link items",
            description: "Add a link from `from` to `to`, written into `from`. `link_type` may be omitted when the model allows only one link type between the two item types.",
            kind: Kind::Write,
            schema: schema_for_type::<LinkArgs>,
        },
        ToolDef {
            name: "tyr_unlink",
            title: "Unlink items",
            description: "Remove the link(s) from `from` to `to`; only of `link_type` when given.",
            kind: Kind::Destructive,
            schema: schema_for_type::<LinkArgs>,
        },
        ToolDef {
            name: "tyr_assign_ids",
            title: "Assign ids",
            description: "Give a new UUIDv4 to every item that has no id, then check the project.",
            kind: Kind::Write,
            schema: schema_for_type::<NoArgs>,
        },
    ]
}

/// Names of the tools exposed in a mode.
pub fn tool_names(readonly: bool) -> Vec<&'static str> {
    tool_defs()
        .into_iter()
        .filter(|t| !readonly || t.kind == Kind::Read)
        .map(|t| t.name)
        .collect()
}

#[derive(Clone)]
pub struct TyrServer {
    dir: PathBuf,
    readonly: bool,
}

impl TyrServer {
    pub fn new(dir: &Path, readonly: bool) -> TyrServer {
        TyrServer {
            dir: dir.to_path_buf(),
            readonly,
        }
    }

    fn tools(&self) -> Vec<Tool> {
        tool_defs()
            .into_iter()
            .filter(|t| !self.readonly || t.kind == Kind::Read)
            .map(|t| {
                let ann = ToolAnnotations::with_title(t.title)
                    .read_only(t.kind == Kind::Read)
                    .destructive(t.kind == Kind::Destructive)
                    .idempotent(t.kind != Kind::Write)
                    .open_world(false);
                Tool::new(t.name, t.description, (t.schema)()).annotate(ann)
            })
            .collect()
    }

    /// Run one tool. `Err` is a tool error shown to the model, not a protocol error.
    pub fn call(&self, name: &str, args: serde_json::Value) -> Result<(serde_json::Value, String)> {
        use commands::*;
        let def = tool_defs()
            .into_iter()
            .find(|t| t.name == name && (!self.readonly || t.kind == Kind::Read))
            .with_context(|| format!("unknown tool '{name}'"))?;
        let s = Styles::PLAIN;
        if def.name == "tyr_model" {
            let m = Model::discover(&self.dir)?;
            return Ok((m.to_json(), m.describe()));
        }
        let mut session = Session::load(&self.dir)?;
        // Relative paths in tool arguments are relative to the project root.
        session.cwd = session.project.model.root.clone();
        fn parse<T: DeserializeOwned>(v: serde_json::Value) -> Result<T> {
            serde_json::from_value(v).context("invalid arguments")
        }
        Ok(match def.name {
            "tyr_check" => {
                let r = check::run(&mut session, &check::CheckArgs { fix: false })?;
                (json(&r), r.text(&s))
            }
            "tyr_assign_ids" => {
                let r = check::run(&mut session, &check::CheckArgs { fix: true })?;
                (json(&r), r.text(&s))
            }
            "tyr_stats" => {
                let r = stats::run(&session, &stats::StatsArgs {})?;
                (json(&r), r.text(&s))
            }
            "tyr_list" => {
                let r = list::list(&session, &parse(args)?)?;
                let text = if r.items.is_empty() {
                    "no items match\n".to_string()
                } else {
                    r.text(&s)
                };
                (json(&r), text)
            }
            "tyr_show" => {
                let r = list::show(&session, &parse(args)?)?;
                (json(&r), r.text(&s))
            }
            "tyr_trace" => {
                let r = list::trace(&session, &parse(args)?)?;
                (json(&r), r.text(&s))
            }
            "tyr_create" => {
                let r = create::run(&session, &parse(args)?)?;
                (json(&r), r.text(&s))
            }
            "tyr_link" => {
                let r = link::link(&session, &parse(args)?)?;
                (json(&r), r.text(&s, false))
            }
            "tyr_unlink" => {
                let r = link::unlink(&session, &parse(args)?)?;
                (json(&r), r.text(&s, true))
            }
            other => anyhow::bail!("unknown tool '{other}'"),
        })
    }
}

fn json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

const INSTRUCTIONS: &str = "tyr manages requirements stored as <tyr-item> nodes in Markdown and source-code comments, validated against tyr-model.yaml. Call tyr_model first to learn the item types, fields and link types. Refer to items by id, unique id prefix, or unique field value (e.g. a requirement key). After changes, run tyr_check.";

impl ServerHandler for TyrServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tyr", env!("CARGO_PKG_VERSION")))
            .with_instructions(if self.readonly {
                format!("{INSTRUCTIONS} This server is read-only.")
            } else {
                INSTRUCTIONS.to_string()
            })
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
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = serde_json::Value::Object(request.arguments.unwrap_or_default());
        let result = match self.call(&request.name, args) {
            Ok((value, text)) => {
                let mut r = CallToolResult::structured(value);
                r.content = vec![ContentBlock::text(text)];
                r
            }
            Err(e) => CallToolResult::error(vec![ContentBlock::text(format!("{e:#}"))]),
        };
        Ok(result.into())
    }
}

pub fn run(dir: &Path, readonly: bool) -> Result<()> {
    // Fail early, with a readable message, when there is no project here.
    let model = Model::discover(dir)?;
    eprintln!(
        "tyr mcp: serving {} ({}) on stdio",
        model.root.display(),
        if readonly { "read-only" } else { "read-write" }
    );
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .context("cannot start the async runtime")?;
    rt.block_on(async {
        let service = TyrServer::new(dir, readonly)
            .serve(rmcp::transport::stdio())
            .await
            .context("MCP initialisation failed")?;
        service.waiting().await.context("MCP server stopped")?;
        anyhow::Ok(())
    })
}
