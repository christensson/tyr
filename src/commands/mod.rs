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

use anstyle::{AnsiColor, Style};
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

    /// `REQ-1 1a2b3c4d sw_req  Title`
    pub fn one_line(&self, s: &Styles) -> String {
        let key = self
            .key
            .as_deref()
            .map(|k| format!("{} ", s.key(k)))
            .unwrap_or_default();
        format!(
            "{key}{} {}  {}",
            s.id(&self.short_id),
            s.ty(&self.item_type),
            self.title
        )
    }
}

/// Text styling. With `color: false` every helper returns plain text.
#[derive(Clone, Copy)]
pub struct Styles {
    pub color: bool,
}

impl Styles {
    pub const PLAIN: Styles = Styles { color: false };

    fn paint(&self, style: Style, t: &str) -> String {
        if self.color {
            format!("{style}{t}{style:#}")
        } else {
            t.to_string()
        }
    }
    pub fn id(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default(), t)
    }
    pub fn key(&self, t: &str) -> String {
        self.paint(AnsiColor::Cyan.on_default().bold(), t)
    }
    pub fn ty(&self, t: &str) -> String {
        self.paint(AnsiColor::Magenta.on_default(), t)
    }
    pub fn dim(&self, t: &str) -> String {
        self.paint(Style::new().dimmed(), t)
    }
    pub fn bold(&self, t: &str) -> String {
        self.paint(Style::new().bold(), t)
    }
    pub fn err(&self, t: &str) -> String {
        self.paint(AnsiColor::Red.on_default().bold(), t)
    }
    pub fn warn(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default().bold(), t)
    }
    pub fn ok(&self, t: &str) -> String {
        self.paint(AnsiColor::Green.on_default().bold(), t)
    }
    pub fn link(&self, t: &str) -> String {
        self.paint(AnsiColor::Blue.on_default(), t)
    }
}

/// Split `name=value`.
pub fn split_field(s: &str) -> Result<(String, String)> {
    match s.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().to_string(), v.to_string())),
        _ => bail!("expected name=value, got '{s}'"),
    }
}

/// Width available for output, if stdout is a terminal.
pub fn terminal_width() -> Option<usize> {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        return None;
    }
    ratatui::crossterm::terminal::size()
        .ok()
        .map(|(w, _)| w as usize)
}

/// Truncate to `max` characters, ending in `…` when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}
