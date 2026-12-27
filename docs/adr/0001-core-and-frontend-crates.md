# ADR 0001: Core library and frontend crate

Status: accepted (2026-12)

## Context

tyr began as one crate with three frontends (CLI, TUI, MCP). The command code used
`rmcp`'s schemars re-export, terminal width from `crossterm`, and lived next to the
`clap` definitions. A REST server or any other client would have had to link all of them.

## Decision

Split the workspace into `crates/tyr-core` (library: model, formats, scanning, checking,
querying, editing, the API) and `crates/tyr` (binary: CLI, completion, TUI, MCP, text
rendering). `tyr-core` must not depend on `clap`, `ratatui`, `crossterm`, `rmcp`, `tokio`
or `anyhow`; a unit test and a CI step enforce this. The TUI and MCP server are cargo
features of the binary. Later crates follow the same layering: `tyr-server` (the web
server, ADR 0020) depends on no UI crate, and `tyr-core` on none of the web stack; CI's
`cargo tree` step checks both.

## Consequences

- A new frontend is a new crate (or module) that depends on `tyr-core` only.
- Text rendering moved out of the result types into `crates/tyr/src/render.rs` and
  `render/`, a file for each operation.
- `cargo build -p tyr --no-default-features` builds a CLI without TUI and MCP.
