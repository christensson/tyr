//! Commands as library functions: typed arguments in, serializable results out.
//!
//! The CLI renders results as text or JSON, the MCP server returns them as tool results and
//! the TUI calls the same functions. None of those contain command logic.

pub mod check;
pub mod create;
pub mod link;
pub mod list;
pub mod stats;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::graph::{Graph, item_key};
use crate::scan::{Item, Project};

/// A scanned project plus its link graph.
pub struct Session {
    pub project: Project,
    pub graph: Arc<Graph>,
    /// Directory relative paths given by the user are resolved against.
    pub cwd: PathBuf,
}

impl Session {
    pub fn load(cwd: &Path) -> Result<Session> {
        let project = Project::load(cwd)?;
        let graph = Arc::new(Graph::new(&project));
        Ok(Session {
            project,
            graph,
            cwd: cwd.to_path_buf(),
        })
    }

    pub fn reload(&mut self) -> Result<()> {
        *self = Session::load(&self.cwd)?;
        Ok(())
    }

    pub fn resolve(&self, reference: &str) -> Result<usize> {
        self.graph.resolve(&self.project.items, reference)
    }

    pub fn item(&self, i: usize) -> &Item {
        &self.project.items[i]
    }

    pub fn summary(&self, i: usize) -> ItemSummary {
        ItemSummary::new(&self.project, &self.project.items[i])
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemSummary {
    pub id: String,
    pub short_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub file: String,
    pub line: usize,
}

impl ItemSummary {
    pub fn new(project: &Project, it: &Item) -> ItemSummary {
        ItemSummary {
            id: it.id.clone(),
            short_id: it.short_id().to_string(),
            key: item_key(project, it),
            item_type: it.item_type.clone(),
            title: it.title.clone(),
            file: it.file.clone(),
            line: it.line,
        }
    }
}

/// Split `name=value`.
pub fn split_field(s: &str) -> Result<(String, String)> {
    match s.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().to_string(), v.to_string())),
        _ => bail!("expected name=value, got '{s}'"),
    }
}
