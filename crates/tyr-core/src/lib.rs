//! tyr-core: the library behind tyr (Type Your Requirements).
//!
//! Requirements live as `<tyr-item>` nodes in Markdown and source files; a `tyr-model.yaml`
//! at the project root says which item types, fields and links are allowed. This crate
//! reads, checks, queries and edits them. It has no user interface: the `tyr` binary (CLI,
//! TUI, MCP server) and any other frontend build on [`api`]. See
//! `docs/architecture.md`.

#[cfg(test)]
mod alloc_count;
pub mod api;
pub mod autolink;
pub mod check;
pub mod derive;
pub mod diagnostic;
pub mod diff;
pub mod disk;
pub mod edit;
pub mod error;
pub mod formats;
pub mod graph;
pub mod linktext;
pub mod lock;
pub mod markdown;
pub mod model;
pub mod parse;
pub mod pins;
pub mod query;
pub mod query_builder;
pub mod refs;
pub mod resolver;
pub mod review;
pub mod scan;
pub mod store;
pub mod template;
pub mod vcs;

pub use error::{Context, Error, ErrorKind, Result};

#[cfg(test)]
mod tests {
    /// <tyr-item id="ab2d58bf-2014-45c5-be75-c3a0eb08469b" type="unittest">
    /// The core library depends on no command-line, terminal, MCP or async-runtime crate.
    /// <tyr-link type="verifies" target="31769c08-a089-4af4-a364-45b8131b458c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_frontend_dependencies() {
        let toml = include_str!("../Cargo.toml");
        let deps = toml
            .split("\n[")
            .find(|s| s.starts_with("dependencies]"))
            .expect("a [dependencies] table");
        let names: Vec<&str> = deps
            .lines()
            .skip(1)
            .filter_map(|l| l.split(['=', '.']).next())
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.starts_with('#'))
            .collect();
        assert!(names.contains(&"serde"), "{names:?}");
        for banned in [
            "clap",
            "clap_complete",
            "ratatui",
            "crossterm",
            "rmcp",
            "tokio",
            "anstream",
            "anyhow",
        ] {
            assert!(!names.contains(&banned), "tyr-core depends on {banned}");
        }
    }
}
