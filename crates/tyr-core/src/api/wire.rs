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

/// What a form of the web UI saw of the file its write goes into, in the address of the request
/// (`…/ops/move?there=reqs/a.md`) and so no argument of the operation: `move`, `create` and
/// `edit_doc` make a file that is missing, which is right only where a new one was asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saw {
    /// This file was there: refused once it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub there: Option<String>,
    /// This file is to be a new one: refused once it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
}

/// How the refusal of a write into a new file ends that is there by now: the form then
/// knows it, and writes into it when asked again.
pub const THERE_BY_NOW: &str = " is there by now: enter writes into it";

/// What `POST /api/v1/projects/{project}/ops/places` takes: a read for the web UI alone, in
/// no registry (over MCP and on the command line `create` and `move` take the place in
/// words). It answers as an operation does, with the document's
/// [`Outline`](super::place::Outline): every place in it, for a new item or, with
/// [`Outline::without`](super::place::Outline::without), for items being moved.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacesArgs {
    /// A Markdown or source file of the project.
    pub file: String,
    /// The new item its places are for: in a source file the answer says where it
    /// [starts](super::place::Outline::start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<ForNew>,
}

/// What `POST /api/v1/projects/{project}/ops/save_report` takes: a report of the project as the
/// text of a file, for the web UI's Report dialog alone ([`SavedReport`]). The options are those
/// of `tyr report` with the same names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SaveReportArgs {
    pub form: crate::written::Form,
    /// A change since this version; without, a baseline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The version a baseline is of; without, the files as they are.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    pub strict: bool,
    /// With the results of a run: of `files`.
    pub run: bool,
    /// The files of the run in one line, as Results takes them; without, those of the start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
}

/// A report to be saved as a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedReport {
    /// A name for the file, good on every system.
    pub name: String,
    /// Every byte of it, as `tyr report --out` writes it.
    pub text: String,
    /// The report's last line: its verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// Made with changes that no commit has.
    pub uncommitted: bool,
    /// The command that writes the same file, run where the server was started.
    pub command: crate::shell::Word,
}

/// A new item that a place in a file is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForNew {
    #[serde(rename = "type")]
    pub item_type: String,
    /// The id of the item it is asked for from, to go after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The id of the item it is asked for from, to be downstream of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/files` takes: a read for the web UI alone as
/// `places` is. It answers with the paths of the files a new item may go in, the likeliest first
/// ([`super::downstream::offered`]).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesArgs {
    #[serde(rename = "type")]
    pub item_type: String,
    /// The item the new one is to be downstream of: its id or key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/downstream` takes: a read for the web UI alone as
/// `places` is. It answers with the item's [`Way`]s, the likeliest first
/// ([`super::downstream::likely`]).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DownstreamArgs {
    /// The item a new one is to be downstream of: its id or key.
    pub item: String,
}

/// What `POST /api/v1/projects/{project}/ops/deleting` takes: a read for the web UI alone as
/// `places` is. It answers with what deleting the item would do, or why it cannot be deleted
/// ([`super::delete::look`]); with `keep_text`, what turning it back into text would drop
/// ([`super::delete::look_keeping`]): with nothing in `says` nothing is asked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeletingArgs {
    /// The item's id or key.
    pub item: String,
    /// Its text is to stay (`delete`'s `keep_text`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_text: bool,
    /// The `hash` the item had when it was made of the text, where the form saw that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/judged` takes: a read for the web UI alone as
/// `places` is. It answers with what Review shows of a link beside its item and what changed
/// ([`Judged`](super::review::card::Judged)).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgedArgs {
    /// The id of the item the link is written in.
    pub item: String,
    /// The link's type.
    pub link: String,
    /// The id of its target, `PROJECT:ID` for one of another project.
    pub target: String,
}

/// The links to review that the web UI's Review shows: those of the items `query` finds, all
/// without one. `POST …/ops/groups` answers with their groups
/// ([`Shown`](super::review::shown::Shown)), `…/ops/narrow` with those links, else with what
/// the list can be narrowed to ([`Narrowed`](super::review::shown::Narrowed)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NarrowArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/reviewed` takes: a question for the web UI alone.
/// It answers with the links of the item and those to it whose review stands, or with those of
/// the project ([`Reviewed`](super::review::when::Reviewed)).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/model_lines` takes: a question for the web UI
/// alone, about the text of a model file as its Source shows or edits it, which may be no
/// valid model. It answers with [`ModelLines`] ([`crate::model::lines`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelLinesArgs {
    pub text: String,
    /// What was said of that text, line by line: where each is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// An entry of it: where it begins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<ModelEntry>,
}

/// An entry of the model by the list it stands in (`items`, `links`), its name, and which
/// of that name it is, from 0: a link type may have several rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEntry {
    pub section: String,
    pub name: String,
    #[serde(default)]
    pub nth: usize,
}

/// Lines of a model file, 1-based.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLines {
    /// For each line of the message, those it is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Vec<usize>>,
    /// The entry's; none when the text has no such entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<usize>,
}

/// What `POST /api/v1/projects/{project}/ops/images` takes: images to show, by the files whose
/// text names them; a read for the web UI alone. It answers with an [`ImageSays`] for each
/// address, in their order ([`super::images::look`]). The picture itself is at
/// `GET /api/v1/projects/{project}/images/{file}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImagesArgs {
    pub of: Vec<ImagesOf>,
}

/// The images that one file's text names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImagesOf {
    /// The file they are named in, which their addresses are relative to.
    pub file: String,
    /// The addresses as written.
    pub addresses: Vec<String>,
}

/// What is known of an image before it is loaded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSays {
    Shown(Picture),
    /// Why it can't be shown, to say in its place.
    Not(String),
}

/// An image of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// Its path in the project.
    pub file: String,
    /// Its size in CSS pixels, so that its place is kept free while it loads.
    pub width: f64,
    pub height: f64,
    /// Another one once the file changed.
    pub version: String,
}

/// What a new item downstream of another may be.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Way {
    #[serde(rename = "type")]
    pub item_type: String,
    /// Its link to the item, or (`down`) the item's to it.
    pub link: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub down: bool,
    /// The file it most likely goes in; none where no file holds such an item yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// What `POST /api/v1/projects/{project}/ops/chapter` answers, a read for the web UI alone as
/// `places` is: it takes `edit_doc`'s arguments
/// ([`ChapterArgs`](super::place::ChapterArgs) for a move). A
/// [`ChapterLook`](super::chapter::ChapterLook) in the words the browser shows as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChapterSays {
    /// To give back as `expected` with the write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// What it would do, a line each.
    pub says: Vec<String>,
    /// The links it would lose, a line each.
    pub links: Vec<String>,
    /// It stands there already.
    pub unchanged: bool,
}

impl From<super::chapter::ChapterLook> for ChapterSays {
    fn from(look: super::chapter::ChapterLook) -> ChapterSays {
        ChapterSays {
            says: look.lines(),
            links: look.links.iter().map(|l| l.line(false)).collect(),
            expected: look.expected,
            unchanged: look.unchanged,
        }
    }
}

/// What `POST /api/v1/projects/{project}/ops/find` takes: the items to choose one from, in
/// the project and those its model lists. Like `places` a read for the web UI alone, whose
/// index holds the items of one project: [`find`](super::find::find).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FindArgs {
    /// Words of the item, or its key, id or `PROJECT:KEY`; none: the items as they stand,
    /// those with a key first.
    pub words: String,
    /// Only items that an item of each of these types may link to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
    /// With `from`: by a link of this type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The items the link is written on, each by its id: left out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<String>,
    /// The item the link leads to now, by its id, `PROJECT:ID` in another project: left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// How many to give at most; none: 50.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// The answer to [`FindArgs`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FindResult {
    /// Best first; `project` is set for an item of another project.
    pub items: Vec<super::ItemSummary>,
    /// The `hash` of each of `items`, in their order: a form sends that of the one chosen as
    /// `to_read` of `link`, or in `links_read` of `create`.
    #[serde(default)]
    pub hashes: Vec<String>,
    /// How many more match.
    #[serde(default)]
    pub more: usize,
    /// The listed projects that are not available, so not looked in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
    /// Why nothing is given: the words name an item that can't be chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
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
    /// The model defines event types, so Check can show Results (SW-WEB-65).
    pub events: bool,
    /// Why it could not be loaded, when it could not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    /// Its files can't be read now (a model left invalid): what is served is from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<Broken>,
    /// The items the server still has of its folder that went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Kept>,
}

/// The items of a project whose folder went, held in memory until they are back or let go
/// ([`super::kept`]): all while it is gone, then those that are not back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// How many can be saved.
    pub items: usize,
    /// When the folder was found gone, in seconds since 1970.
    pub since: u64,
    /// Of a project that is back, what it lacks: "without 1 item and with 2 changed: S-9, S-22,
    /// S-23"; empty while it is gone.
    pub lacks: String,
}

/// The body of `POST …/ops/let_go`: the [`Kept`] the user saw, by its time and its number of items.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LetGo {
    pub since: u64,
    pub items: usize,
}

/// Why a project that was loaded can't be read any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Broken {
    /// The error, as `tyr check` would give it.
    pub message: String,
    /// When the server first found it so, in seconds since 1970.
    pub since: u64,
    /// The project is not in its folder now, rather than there with a model that can't be
    /// read: there is no model to repair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<crate::Gone>,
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
    /// The window its event stream is, by which it asks for the results of files of its own;
    /// 0 without a stream.
    #[serde(default)]
    pub window: u64,
    /// The server runs on Windows: the commands shown are for the shells there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub windows: bool,
    /// The result files the server was started with, as one line quoted for a shell.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub events: String,
    /// The version it was told to judge them at (`--head`); empty: the project as it is now.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub events_head: String,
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

    /// What there is more of than in `was`, and then less of: "1 more error, 2 fewer
    /// warnings". None where there is more of nothing.
    pub fn more_than(&self, was: &CheckCounts) -> Option<String> {
        let kinds = [
            (self.errors, was.errors, "error"),
            (self.gaps, was.gaps, "gap"),
            (self.warnings, was.warnings, "warning"),
        ];
        let say = |(a, b, word): (usize, usize, &str), how: &str| {
            let n = a.checked_sub(b).filter(|n| *n > 0)?;
            Some(format!("{n} {how} {word}{}", if n == 1 { "" } else { "s" }))
        };
        let mut said: Vec<String> = kinds.iter().filter_map(|k| say(*k, "more")).collect();
        if said.is_empty() {
            return None;
        }
        said.extend((kinds.iter()).filter_map(|&(now, was, w)| say((was, now, w), "fewer")));
        Some(said.join(", "))
    }
}

pub use super::point::PointRequest;

/// An event on `GET /api/v1/events` (a WebSocket), tagged by `type`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Hello(Hello),
    /// A project's items or files changed, or those of a project it uses: then its links and
    /// its check may differ, though `files` and `items` are empty.
    Changed {
        project: String,
        revision: u64,
        source: Source,
        /// Who made it: the name of the principal the request authenticated as ("you",
        /// "the agent (MCP)"); empty for the disk.
        actor: String,
        /// The project's own files that changed, relative to its root. Those of a project it
        /// uses are in that project's event.
        files: Vec<String>,
        items: Delta,
        /// The projects it uses, by id, that it reads otherwise now
        /// ([`externals_changed`](super::delta::externals_changed)).
        externals: Vec<String>,
        /// Its model says something else than before: its own file, or one it takes
        /// definitions from.
        model: bool,
        check: CheckCounts,
    },
    /// What is served changed in itself: a project can't be read any more, or can again
    /// ([`ServedProject::broken`]), its model changed which perspectives or views it
    /// supports ([`ServedProject::vcs`], [`ServedProject::review`],
    /// [`ServedProject::events`]), or the opened project's model gained an external, or
    /// one became available. All of them, as in [`Hello`].
    Projects {
        projects: Vec<ServedProject>,
    },
    /// The version control's state changed (a commit, a checkout): history views are out
    /// of date.
    Vcs {
        project: String,
    },
    /// What the last write to the project left when it was cut off is told, is another now or
    /// is told no more, though no file it reads need have changed: what Check shows
    /// ([`Shown`](super::check::shown::Shown)) is out of date.
    Check {
        project: String,
    },
    /// The result files named for the project changed since they were judged, or were judged
    /// anew: a window that shows them asks for them again
    /// ([`Shown`](super::events::results::Shown)). `stale`: why what it shows is out of date.
    Results {
        project: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stale: Option<String>,
        /// The windows that named these files ([`Hello::window`]); none: they are those the
        /// server was started with, shown by every window that named none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        windows: Vec<u64>,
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
