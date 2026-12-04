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
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

use crate::render::{LinkText, Styles, Text};
use tyr_core::api::ops::{self, Kind, Output};
use tyr_core::api::{Access, Workspace};
use tyr_core::model::Model;

const PREFIX: &str = "tyr_";

#[derive(Clone)]
pub struct TyrServer {
    dir: PathBuf,
    access: Access,
}

impl TyrServer {
    pub fn new(dir: &Path, readonly: bool) -> TyrServer {
        TyrServer {
            dir: dir.to_path_buf(),
            access: if readonly {
                Access::ReadOnly
            } else {
                Access::ReadWrite
            },
        }
    }

    fn tools(&self) -> Vec<Tool> {
        ops::operations()
            .into_iter()
            .filter(|o| self.access == Access::ReadWrite || o.kind == Kind::Read)
            .map(|o| {
                let ann = ToolAnnotations::with_title(o.title)
                    .read_only(o.kind == Kind::Read)
                    .destructive(o.kind == Kind::Destructive)
                    .idempotent(o.kind != Kind::Write)
                    .open_world(false);
                let schema: JsonObject = match (o.args_schema)() {
                    Value::Object(m) => m,
                    _ => JsonObject::new(),
                };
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
    pub fn call(&self, name: &str, args: Value) -> tyr_core::Result<(Value, String)> {
        let op = name
            .strip_prefix(PREFIX)
            .and_then(|n| ops::find(n).ok())
            .ok_or_else(|| tyr_core::err!(NotFound, "unknown tool '{name}'"))?;
        let mut ws =
            Workspace::open_with(&self.dir, self.access, crate::config::locations())?.at_root();
        let out = op.run(&mut ws, args)?;
        Ok((out.to_json(), text(&out)))
    }
}

/// The text content of a tool result.
fn text(out: &Output) -> String {
    let s = Styles::PLAIN;
    match out {
        Output::Model { text, .. } => text.clone(),
        Output::Check(r) => r.text(&s),
        Output::Stats(r) => r.text(&s),
        Output::Projects(r) => r.text(&s),
        Output::List(r) if r.items.is_empty() => "no items match\n".to_string(),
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
        Output::Obsolete(r) => r.text(&s),
        Output::Review(r) => r.text(&s),
    }
}

const INSTRUCTIONS: &str = "tyr manages requirements stored as <tyr-item> nodes in Markdown and source-code comments, validated against tyr-model.yaml. Call tyr_model first to learn the item types, fields and link types. Refer to items by id, unique id prefix, or unique field value (e.g. a requirement key). After changes, run tyr_check.";

impl ServerHandler for TyrServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tyr", env!("CARGO_PKG_VERSION")))
            .with_instructions(if self.access == Access::ReadOnly {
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
            Err(e) => {
                // The kind lets a client react without parsing the message.
                let mut r = CallToolResult::structured_error(json!({
                    "error": {"kind": e.kind, "message": e.message}
                }));
                r.content = vec![ContentBlock::text(e.message)];
                r
            }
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
