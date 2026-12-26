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

/// What `POST /api/v1/projects/{project}/ops/places` takes: a read for the web UI alone, in
/// no registry (over MCP and on the command line `create` and `move` take the place in
/// words). It answers as an operation does, with the document's
/// [`Outline`](super::place::Outline): every place in it, for a new item or, with
/// [`Outline::without`](super::place::Outline::without), for items being moved.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacesArgs {
    /// A Markdown file of the project.
    pub file: String,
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
    /// An external the opened project's model marks `readonly: true`: its directory, where
    /// it is changed (`tyr -C DIR`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintained_in: Option<String>,
    pub revision: u64,
    /// The model sets version control (`vcs:`), so Impact and Log can be shown.
    pub vcs: bool,
    /// A link type has `review: true`, so Review can be shown.
    pub review: bool,
    /// Why it could not be loaded, when it could not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    /// Its files can't be read now (a model left invalid): what is served is from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<Broken>,
}

/// Why a project that was loaded can't be read any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Broken {
    /// The error, as `tyr check` would give it.
    pub message: String,
    /// When the server first found it so, in seconds since 1970.
    pub since: u64,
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
    /// The requests from assistants it keeps (`tyr point`), so that a window opened later
    /// offers them too.
    #[serde(default)]
    pub requests: Vec<PointRequest>,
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

/// The check's counts after a change, as the UIs show them: a missing link is a gap
/// ([`crate::diagnostic::is_gap`]), neither an error nor a warning here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCounts {
    pub errors: usize,
    pub gaps: usize,
    pub warnings: usize,
}

impl CheckCounts {
    /// Count problems, each given as its code and whether it is an error.
    pub fn of<'a>(problems: impl Iterator<Item = (&'a str, bool)>) -> CheckCounts {
        let mut c = CheckCounts::default();
        for (code, error) in problems {
            match error {
                _ if crate::diagnostic::is_gap(code) => c.gaps += 1,
                true => c.errors += 1,
                false => c.warnings += 1,
            }
        }
        c
    }

    pub fn total(&self) -> usize {
        self.errors + self.gaps + self.warnings
    }
}

pub use super::point::PointRequest;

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
        /// Who made it: the name of the principal the request authenticated as ("you",
        /// "the agent (MCP)"); empty for the disk.
        actor: String,
        /// The project's files that changed, relative to its root.
        files: Vec<String>,
        items: Delta,
        check: CheckCounts,
    },
    /// What is served changed in itself: a project can't be read any more, or can again
    /// ([`ServedProject::broken`]). All of them, as in [`Hello`].
    Projects {
        projects: Vec<ServedProject>,
    },
    /// The version control's state changed (a commit, a checkout): history views are out
    /// of date.
    Vcs {
        project: String,
    },
    /// A request to point the user at places (`tyr point`), new or changed: answered,
    /// a place seen, or marked by a change. A window shows it by its id.
    Point(PointRequest),
    /// A write is waiting for the project's write lock, held by another writer
    /// (ADR 0022): `message` says whom it waits for.
    Waiting {
        project: String,
        message: String,
    },
    /// The user's pinned items of a project changed (ADR 0032): pinned here, or in another
    /// front end, which the server's look at the pins file found. No revision: the project
    /// did not change.
    Pins {
        project: String,
        #[serde(flatten)]
        list: super::pins::PinsResult,
    },
}
