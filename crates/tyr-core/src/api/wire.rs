//! What the web server and the browser app exchange besides the operations' own arguments
//! and results (ADR 0020): the envelope of an operation's answer, errors, and the events
//! on the WebSocket. Plain serde types, used on both sides.

use serde::{Deserialize, Serialize};

use super::delta::Delta;

/// Version of the HTTP API: the path prefix is `/api/v{API}`.
pub const HTTP_API: u32 = 1;

/// The answer to `POST /api/v1/projects/{project}/ops/{name}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpAnswer {
    /// The operation's result as `--format json` gives it; absent on error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
    /// The project's revision the answer was computed at (after a write: the one it made).
    pub revision: u64,
}

/// An operation's error: its kind as JSON names it (`not-found`, `conflict`, …) and message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub kind: String,
    pub message: String,
}

/// A project the server serves.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServedProject {
    /// Its id, `_` for an opened project without one; used in the API's paths.
    pub id: String,
    /// What to call it: its model's name, else its id.
    pub name: String,
    /// The opened project, not one of its externals.
    pub home: bool,
    /// Served read-only: writes are refused.
    pub readonly: bool,
    pub revision: u64,
    /// The model sets version control (`vcs:`), so Impact and Log can be shown.
    pub vcs: bool,
    /// A link type has `review: true`, so Review can be shown.
    pub review: bool,
    /// Why it could not be loaded, when it could not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

/// `GET /api/v1/hello`, and the first event on the WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    /// Changes on every start of the server: a client seeing a new one loads everything
    /// again.
    pub instance: String,
    /// The build of the served app; a client of another build asks to reload the page.
    pub build: String,
    pub projects: Vec<ServedProject>,
    /// Who the server takes the user to be.
    pub user: String,
    /// The server also serves MCP (`--mcp`), for showing its address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<String>,
}

/// Where a change came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A write through this server's web API.
    Web,
    /// A write through this server's MCP endpoint.
    Mcp,
    /// Files changed on disk: an editor, the command line, another program.
    Disk,
}

/// The check's counts after a change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCounts {
    pub errors: usize,
    pub warnings: usize,
}

/// A request from an agent to show the user something (`navigate`); the user decides.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigateRequest {
    /// Its id, for answering it.
    pub request: String,
    pub project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective: Option<String>,
    /// Plain text, at most 300 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Who asks: "the agent (MCP)", "the command line".
    pub from: String,
}

/// An event on `GET /api/v1/events` (a WebSocket), tagged by `type`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Hello(Hello),
    /// A project's items or files changed.
    Changed {
        project: String,
        revision: u64,
        source: Source,
        /// Who made it, when known ("you", "MCP").
        actor: String,
        /// The project's files that changed, relative to its root.
        files: Vec<String>,
        items: Delta,
        check: CheckCounts,
    },
    /// The version control's state changed (a commit, a checkout): history views are out
    /// of date.
    Vcs {
        project: String,
    },
    Navigate(NavigateRequest),
    /// A navigation request was answered (in this or another window).
    Answered {
        request: String,
        answer: String,
    },
}
