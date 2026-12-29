# ADR 0003: Operations registry

Status: accepted (2026-12). Amended by ADR 0013: init is an operation; by ADR 0032:
personal operations; by ADR 0034: the guide is tested against the help; by ADR 0065:
`known_gaps` is run by people only and is no MCP tool.

## Context

Adding a command meant editing the clap definitions, the dispatch in `main.rs`, a second
dispatch and tool table in `mcp.rs`, and completion. Read-only mode existed only in MCP.
The CLI and MCP returned differently shaped JSON for `list`.

## Decision

`tyr_core::api::ops::operations()` lists every operation with name, title, description,
kind (`Read`, `Write`, `Destructive`), JSON Schemas (draft 2020-12, from `schemars`) of its
arguments and result, and a function that runs it on a `Workspace` with JSON arguments.

- The MCP server lists and calls its tools from the registry.
- `tyr schema` prints the registry.
- The HTTP server derives one route per operation from it (ADR 0020).
- The CLI keeps hand-written clap commands for good ergonomics, and a test checks that
  every operation has one.

`Workspace::open(dir, Access)` replaces `Session`. Write operations check the access in
the core.

## Consequences

- One place to add an operation: generic frontends offer it from there. The text of a new
  kind of result is written by hand, in `crates/tyr/src/render/`, and the MCP server names
  it (`text` in `mcp.rs`).
- Every result is a JSON object; `list` returns `{items}` (a breaking change for scripts
  that read the bare array) and gains `full`. `API_VERSION` is raised on breaking changes.
- `init` is an operation too (first in `operations()`), so that an assistant can create an
  external project (ADR 0013); it runs before there is a project.
- Some operations are *personal* (ADR 0032: `pins`, `pin`, `unpin`): they change only the
  user's own state, so they take no project write lock and run on a read-only workspace;
  the MCP server offers only the reading one.
- Commands about the binary or the user's settings rather than a project (`guide`,
  `completions`, `config`, `self-test`) are not operations (ADR 0040). The MCP server's
  `tyr_guide` is therefore a tool of its own, as `tyr_point` is.
- Two writes are in no registry: splitting an item with the links to it, and taking that
  back, which only the UIs offer (ADR 0064, amended 2026-12). The command line does the same
  in several.
