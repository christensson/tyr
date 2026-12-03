//! tyr-core: the library behind tyr (Type Your Requirements).
//!
//! Requirements live as `<tyr-item>` nodes in Markdown and source files; a `tyr-model.yaml`
//! at the project root says which item types, fields and links are allowed. This crate
//! reads, checks, queries and edits them. It has no user interface: the `tyr` binary (CLI,
//! TUI, MCP server) and any other frontend build on [`commands`]. See
//! `docs/architecture.md`.

pub mod check;
pub mod commands;
pub mod edit;
pub mod graph;
pub mod model;
pub mod parse;
pub mod query;
pub mod scan;
pub mod syntax;
pub mod template;
