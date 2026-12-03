//! tyr: Type Your Requirements.
//!
//! Requirements live as `<tyr-item>` nodes in Markdown and source files; a `tyr-model.yaml`
//! at the project root says which item types, fields and links are allowed.

pub mod check;
pub mod cli;
pub mod commands;
pub mod complete;
pub mod edit;
pub mod graph;
pub mod mcp;
pub mod model;
pub mod parse;
pub mod query;
pub mod scan;
pub mod syntax;
pub mod template;
pub mod tui;
