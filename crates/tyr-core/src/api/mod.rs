//! The service API of tyr: every operation a frontend can perform, as typed library
//! functions over a [`Workspace`].
//!
//! Arguments are plain structs (deserializable, with a JSON Schema); results are plain,
//! serializable data. The CLI renders results as text or JSON, the MCP server returns them as
//! tool results, the TUI calls the same functions, and a REST server would do the same. None
//! of those contain command logic. [`ops`] lists the operations generically, for frontends
//! that expose all of them (MCP, a REST server, `tyr schema`).

pub mod check;
pub mod create;
pub mod history;
pub mod link;
pub mod list;
pub mod obsolete;
pub mod ops;
pub mod scope;
pub mod stats;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::graph::{Graph, item_key};
use crate::model::Model;
use crate::scan::{Item, Project};
use crate::{Result, bail};

/// Version of the operations' argument and result formats. Raised when a change could
/// break a client.
pub const API_VERSION: u32 = 1;

/// Whether a workspace may change files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// The scanned state of a project at one moment: items, their link graph and the problems
/// found while reading. Immutable and shareable between threads; a [`Workspace`] replaces it
/// as a whole on [`Workspace::refresh`].
pub struct Snapshot {
    pub project: Project,
    pub graph: Arc<Graph>,
    /// How long building this snapshot took.
    pub timing: LoadTiming,
}

/// Time spent building a [`Snapshot`], by phase.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadTiming {
    /// Finding and validating the model file.
    pub model: Duration,
    /// Walking the project, reading files and parsing items.
    pub scan: Duration,
    /// Building the link graph and the lookup indexes.
    pub index: Duration,
}

impl LoadTiming {
    pub fn total(&self) -> Duration {
        self.model + self.scan + self.index
    }
}

impl Snapshot {
    pub fn load(start: &Path) -> Result<Snapshot> {
        let t0 = Instant::now();
        let model = Model::discover(start)?;
        let t1 = Instant::now();
        let project = Project::scan(model);
        let t2 = Instant::now();
        let graph = Arc::new(Graph::new(&project));
        let timing = LoadTiming {
            model: t1 - t0,
            scan: t2 - t1,
            index: t2.elapsed(),
        };
        Ok(Snapshot {
            project,
            graph,
            timing,
        })
    }
}

/// An open project: the current [`Snapshot`], the access granted, and the directory that
/// relative paths in arguments are resolved against.
pub struct Workspace {
    start: PathBuf,
    cwd: PathBuf,
    access: Access,
    snapshot: Arc<Snapshot>,
}

impl Workspace {
    /// Find the project containing `start` (walking up to its model file) and scan it.
    /// Relative paths in arguments are resolved against `start`.
    pub fn open(start: &Path, access: Access) -> Result<Workspace> {
        Ok(Workspace {
            start: start.to_path_buf(),
            cwd: start.to_path_buf(),
            access,
            snapshot: Arc::new(Snapshot::load(start)?),
        })
    }

    /// Resolve relative paths in arguments against the project root instead, as frontends
    /// without a working directory (MCP, REST) do.
    pub fn at_root(mut self) -> Workspace {
        self.cwd = self.project().model.root.clone();
        self
    }

    /// Scan the project again.
    pub fn refresh(&mut self) -> Result<()> {
        self.snapshot = Arc::new(Snapshot::load(&self.start)?);
        Ok(())
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub fn project(&self) -> &Project {
        &self.snapshot.project
    }

    pub fn graph(&self) -> &Arc<Graph> {
        &self.snapshot.graph
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn access(&self) -> Access {
        self.access
    }

    /// Fail with [`crate::ErrorKind::ReadOnly`] unless files may be changed.
    pub fn require_write(&self, what: &str) -> Result<()> {
        if self.access == Access::ReadOnly {
            bail!(ReadOnly, "cannot {what}: the workspace is read-only");
        }
        Ok(())
    }

    pub fn resolve(&self, reference: &str) -> Result<usize> {
        self.graph().resolve(&self.project().items, reference)
    }

    pub fn item(&self, i: usize) -> &Item {
        &self.project().items[i]
    }

    pub fn summary(&self, i: usize) -> ItemSummary {
        ItemSummary::new(self.project(), self.item(i))
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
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
    /// Retired (`obsolete="true"`); omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obsolete: bool,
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
            obsolete: it.obsolete,
        }
    }
}

/// Split `name=value`.
pub fn split_field(s: &str) -> Result<(String, String)> {
    match s.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().to_string(), v.to_string())),
        _ => bail!(InvalidInput, "expected name=value, got '{s}'"),
    }
}
