# ADR 0003: Operations registry

Status: accepted (2026-12)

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
- A REST server would derive its routes from it.
- The CLI keeps hand-written clap commands for good ergonomics, and a test checks that
  every operation has one.

`Workspace::open(dir, Access)` replaces `Session`. Write operations check the access in
the core.

## Consequences

- One place to add an operation; generic frontends need no change.
- Every result is a JSON object; `list` returns `{items}` (a breaking change for scripts
  that read the bare array) and gains `full`. `API_VERSION` is raised on breaking changes.
- `init` is not an operation. It runs before there is a project and is CLI-only.
