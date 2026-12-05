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
        if op.name == "create" && !placed(&args) {
            // On the command line an item without a place is printed; here it would be lost.
            return Err(tyr_core::err!(
                InvalidInput,
                "give `file`, `after` or `before` (for every item of `items`), so that the item is written"
            ));
        }
        let out = op.run_in(&self.dir, self.access, crate::config::locations(), args)?;
        let (mut value, text) = (out.to_json(), for_tools(&text(&out)));
        tools_in_json(&mut value);
        let size = value.to_string().len().max(text.len());
        if size > MAX_RESULT && op.kind == Kind::Read {
            return Err(tyr_core::err!(
                InvalidInput,
                "the result is {} kB, more than an answer should hold ({} kB): narrow it with a query, a type or paths, or ask list for select (only some fields), count, group_by or limit; show gives one item in full",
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
    let first = *words.first()?;
    let name = match first {
        "check" if words.contains(&"--fix") => "assign_ids",
        "doc" if words.contains(&"--replace") => "edit_doc",
        n => n,
    };
    if name != first {
        words.retain(|w| *w != "--fix" && *w != "--replace");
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
        Output::Model { text, .. } => text.clone(),
        Output::Check(r) => r.text(&s),
        Output::Stats(r) => r.text(&s),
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
        Output::Obsolete(r) => r.text(&s),
        Output::Review(r) => r.text(&s),
        Output::Doc(r) => r.text(&s),
        Output::EditDoc(r) => r.text(&s),
        Output::Delete(r) => r.text(&s),
    }
}

const INSTRUCTIONS: &str = "\
tyr manages requirements stored as <tyr-item> nodes in Markdown and source-code comments, validated against tyr-model.yaml. Items and documents are written only through these tools, never by hand; tyr-model.yaml is the one file you edit yourself (no tool writes it), and a project of its own needs its own server or the tyr command line.

Order of work: tyr_model first (item types, fields, link types, coverage rules); look with tyr_list; write with tyr_create, tyr_set, tyr_link and tyr_edit_doc; then tyr_check and fix what it reports.

- Refer to items by key (a unique field such as STK-12), id or unique id prefix.
- tyr_create takes `items` to write several in one call (later ones may link to earlier ones), `fields` as an object, and `key: PREFIX-#` for the next free number.
- Change an item's wording with tyr_set {item, replace, with} or {title}; headings and prose between items with tyr_edit_doc; tyr_doc shows a document's outline.
- Retire released items with tyr_obsolete; tyr_delete only removes items nothing links to.
- Keep answers small: tyr_list with select (only some fields), count, group_by or limit; tyr_show for one item in full. Avoid `full` on more than a few items.
- Links of a type with `review: true` become suspect when their target changes; after reading both items, confirm with tyr_review {items, to}.
- Items of another project (a regulations library, say) are read with tyr_list {project}; in its query, linked_from(\"complies_with\") counts the links this project writes to them. Write in each project through its own server.
- `tyr guide` (command line) prints a longer guide: choosing types and fields, phrasing requirements, coverage queries.";

/// Added to the instructions where there is no model yet.
const NO_PROJECT: &str = "There is no tyr-model.yaml here yet: call tyr_init to write a starter model, edit the file (tyr_model with schema: true describes every key), and call tyr_model to check it before creating items.";

impl ServerHandler for TyrServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tyr", env!("CARGO_PKG_VERSION")))
            .with_instructions(if self.access == Access::ReadOnly {
                format!("{INSTRUCTIONS} This server is read-only.")
            } else if Model::discover(&self.dir).is_err() {
                format!("{INSTRUCTIONS} {NO_PROJECT}")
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
                let message = for_tools(&e.message);
                let mut r = CallToolResult::structured_error(json!({
                    "error": {"kind": e.kind, "message": message}
                }));
                r.content = vec![ContentBlock::text(message)];
                r
            }
        };
        Ok(result.into())
    }
}

pub fn run(dir: &Path, readonly: bool) -> Result<()> {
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
        let service = TyrServer::new(dir, readonly)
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
        assert_eq!(super::for_tools("`tyr nope` and `x`"), "`tyr nope` and `x`");
        assert_eq!(
            super::for_tools("not in ```xml tyr blocks; `tyr check --fix` rewrites them"),
            "not in ```xml tyr blocks; `tyr_assign_ids` rewrites them"
        );
    }
}
