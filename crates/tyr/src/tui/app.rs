//! TUI state and key handling, free of terminal I/O so it can be tested.

use std::path::{Path, PathBuf};

use anyhow::Result;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use tyr_core::model::WebLink;

use std::collections::HashSet;

use super::check::{self, Check};
use super::diff::{DiffView, Versions};
use super::document::{DocView, Laid, OutlineRow, Shown};
use super::fuzzy;
use super::impact::Impact;
use super::log::{History, Subject};
use super::review::ReviewView;
use super::tree::Tree;
use tyr_core::api::create::CreateArgs;
use tyr_core::api::link::LinkArgs;
use tyr_core::api::point::{Answer, Place, PointRequest};
use tyr_core::api::scope::Scope;
use tyr_core::api::{Workspace, create, link, obsolete, set};
use tyr_core::disk::DiskState;
use tyr_core::graph::{ItemRef, item_key};
use tyr_core::model::{Direction, FieldKind};
use tyr_core::query::Query;

/// Why there is no Impact.
const NO_VCS: &str =
    "Impact needs version control: add `vcs: git` to the model to compare versions";
/// Why there is no log, nor diff.
const NO_LOG: &str = "Log needs version control: add `vcs: git` to the model to see the history";
const NO_REVIEW: &str =
    "Review needs a reviewed link type: add `review: true` to a link type in tyr-model.yaml";

/// The title of the base picker.
const BASE_TITLE: &str = "Impact: changes since";
/// The base picker's value for typing a version.
const TYPE_BASE: &str = "\u{1}type";
/// The most commits the base picker lists.
const BASE_COMMITS: usize = 100;

/// How long a write waits for the project's write lock: on the UI thread, so briefly.
pub(crate) const WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Why nothing can be changed in this session.
const READ_ONLY: &str = "read-only session (started with --readonly)";

#[cfg(test)]
thread_local! {
    /// Run by [`App::reload_written`] before it reads a write back: a test's other writer.
    pub static BEFORE_READ_BACK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

/// A write's status line with what it changed in the check (`findings`): the first line as
/// `check` prints it, and how many more there are, which the Check perspective (4) lists.
pub fn with_findings(done: String, findings: &[String]) -> String {
    match findings {
        [] => done,
        [one] => format!("{done} · {one}"),
        [one, more @ ..] => format!("{done} · {one} (+{} more: 4 Check)", more.len()),
    }
}
/// Marks a search option that is a document (its path follows), not an item's id.
pub(super) const DOC_OPT: &str = "\u{1}doc:";
/// The value of a picker line going to the pin at this place in the list.
pub(super) const PIN_OPT: &str = "\u{1}pin:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Up,
    Down,
}

/// What the left pane shows: the same item, links and text beside each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perspective {
    /// The tree of all items.
    Browse,
    /// One file read as a document, its items marked, with an outline.
    Document,
    /// Items found by words or a query, several chosen and read together.
    Search,
    /// What `tyr check` finds: errors, gaps in coverage, warnings.
    Check,
    /// The links to review, each beside what changed in its target since it was reviewed
    /// (with a link type that has `review: true`).
    Review,
    /// What changed since a base version and what it affects downstream (with version control).
    Impact,
    /// The commits, the one selected and what changed (with version control).
    Log,
}

/// A filter of the tree that a query cannot express.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    /// Items with a problem check finds.
    Problems,
    /// Items added or modified since Impact's base.
    Changed,
    /// Items with suspect or unreviewed links (with `review: true` in the model).
    ToReview,
}

/// Which pane arrow keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The tree of all items.
    Tree,
    /// The upstream and downstream lists (which one: [`App::active`]).
    Lists,
    /// The document of the Document perspective.
    Doc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    /// Navigation on top, text below.
    Horizontal,
    /// Navigation left, text right.
    Vertical,
}

/// A neighbour of the focused item.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The neighbour: an item of this project or of an external one.
    pub item: ItemRef,
    pub link: String,
    /// True if the link is written on the focused item.
    pub outgoing: bool,
    /// `suspect` or `unreviewed`, for a link of a reviewed type that needs review.
    pub review: Option<&'static str>,
}

/// One choice in a picker.
#[derive(Debug, Clone)]
pub struct Opt {
    pub label: String,
    /// Text searched by the fuzzy filter.
    pub search: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub title: String,
    pub input: String,
    pub options: Vec<Opt>,
    /// Indices into `options`, best match first.
    pub filtered: Vec<usize>,
    pub selected: usize,
    /// A checklist (for a multiple field): which options are ticked, by option index.
    /// Space ticks the selected option; enter answers the ticked values, separated by
    /// commas.
    pub checked: Option<Vec<bool>>,
    /// Headers shown before options (by index) while nothing is typed: the sections of a
    /// long list. They cannot be chosen.
    pub headers: Vec<(usize, String)>,
}

impl Picker {
    pub fn new(title: impl Into<String>, options: Vec<Opt>) -> Picker {
        let mut p = Picker {
            title: title.into(),
            input: String::new(),
            filtered: Vec::new(),
            options,
            selected: 0,
            checked: None,
            headers: Vec::new(),
        };
        p.refilter();
        p
    }

    /// A checklist of `options`, those whose value is in `ticked` ticked.
    pub fn checklist(title: impl Into<String>, options: Vec<Opt>, ticked: &[String]) -> Picker {
        let checked = options.iter().map(|o| ticked.contains(&o.value)).collect();
        Picker {
            checked: Some(checked),
            ..Picker::new(title, options)
        }
    }

    /// The answer: the selected option's value, or for a checklist the ticked values.
    pub fn answer(&self) -> Option<String> {
        match &self.checked {
            Some(c) => Some(
                self.options
                    .iter()
                    .zip(c)
                    .filter(|(_, on)| **on)
                    .map(|(o, _)| o.value.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            None => self.current().map(|o| o.value.clone()),
        }
    }

    pub fn refilter(&mut self) {
        let mut scored: Vec<(i64, usize)> = self
            .options
            .iter()
            .enumerate()
            .filter_map(|(i, o)| fuzzy::score(&self.input, &o.search).map(|s| (s, i)))
            .collect();
        // Stable: equal scores keep option order.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.filtered = scored.into_iter().map(|(_, i)| i).collect();
        self.selected = 0;
    }

    pub fn current(&self) -> Option<&Opt> {
        self.filtered.get(self.selected).map(|&i| &self.options[i])
    }
}

#[derive(Debug, Clone)]
pub struct Input {
    pub title: String,
    pub hint: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub enum Prompt {
    Pick(Picker),
    Input(Input),
}

/// What a multi-step dialog builds.
#[derive(Debug, Clone, PartialEq)]
pub enum WizardKind {
    /// Add a link from the focused item.
    Link,
    /// New item downstream of the focused item.
    Child,
    /// New item of the same type after the focused item.
    Sibling,
    /// Set or remove a field of the focused item.
    SetField,
    /// Remove one of the focused item's own links.
    Unlink,
    /// Mark the focused item obsolete, or bring it back.
    Obsolete,
    /// The version the Impact compares with.
    ImpactBase,
    /// Turn a mention of an item's key in the focused item's text into a reference.
    RefMention,
    /// Add an item to a `<tyr-list>` in the focused item's text.
    RefList,
    /// List the items a query finds (`<tyr-query>`) in the focused item's text.
    RefQuery,
    /// Add a `<tyr-table>` of the items a query finds to the focused item's text.
    RefTable,
    /// Move the focused item before or after another item.
    Move,
    /// Remove the list or table whose query shows the focused item, in Document.
    RemoveList,
}

/// Where the open document shows an item it does not hold ([`App::shown_in_doc`]).
#[derive(Debug, Clone)]
struct DocShown {
    project: usize,
    file: String,
    /// The line of the list or table that shows it.
    line: usize,
    table: bool,
    /// Named by a reference in it (else found by its query): only that entry goes.
    named: bool,
    /// The references written in it, which removing it whole takes along.
    written: usize,
}

impl DocShown {
    /// The actions menu's words for taking it out.
    fn label(&self) -> String {
        let l = self.line;
        match (self.named, self.table) {
            (true, false) => format!("take it out of this list (line {l})"),
            (true, true) => format!("take its row out of this table (line {l})"),
            (false, false) => format!("remove the list whose query finds it (line {l})…"),
            (false, true) => format!("remove the table whose query finds it (line {l})…"),
        }
    }
}

/// One entry of the actions menu.
#[derive(Debug, Clone)]
pub struct MenuItem {
    pub key: char,
    pub label: String,
    /// Why the action cannot be used now, if it cannot.
    pub blocked: Option<String>,
    /// For a setting of the view menu: whether it is on.
    pub on: Option<bool>,
}

/// What can be done to the focused item (space).
#[derive(Debug, Clone)]
pub struct ActionsMenu {
    pub title: String,
    pub items: Vec<MenuItem>,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub struct Wizard {
    pub kind: WizardKind,
    /// Id of the item the wizard started from.
    pub origin: String,
    pub answers: Vec<String>,
    pub prompt: Prompt,
}

/// The prompt for the tree filter: a CEL query, as in `tyr list`.
#[derive(Debug, Clone, Default)]
pub struct FilterPrompt {
    pub value: String,
    /// Why the last query was refused; the prompt stays open with it.
    pub error: Option<String>,
    /// Position in the query history while browsing it with ↑↓.
    pub recall: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Mode {
    Browse,
    Search(Picker),
    Wizard(Wizard),
    Filter(FilterPrompt),
    /// The actions menu for the focused item.
    Actions(ActionsMenu),
    /// The view menu (`z`): what the current perspective shows, and how.
    View(ActionsMenu),
    /// The quick filters of the tree, and the way to a query.
    QuickFilter(Picker),
    /// The versions the Impact can compare with, from the log (empty while it is read).
    BasePicker(Picker),
    /// The focused item's links, to open one.
    LinkPicker(Picker),
    /// What agents pointed the user at (`tyr point`, with `tyr tui --mcp`): enter opens
    /// one.
    Requests(Picker),
    /// One request: its message and places; enter goes to a place, `n` to the next one.
    Request(RequestView),
    /// Find in what the view shows (Ctrl+F): the item's text in Browse, the document in
    /// Document.
    Find(super::find::Find),
    /// The query builder of Search (`b`).
    Builder(Box<super::builder::BuilderPopup>),
    /// The columns of Search's grid, a checklist.
    Columns(Picker),
    /// The focused item's fields of several lines, read whole (space v).
    Reader(Reader),
    /// The changes since the TUI started (`A`).
    Activity(super::activity::View),
    /// The pinned items (`'`): enter goes to one.
    Pins(super::pins::View),
    Help,
}

/// A field of several lines as the reader shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LongValue {
    pub name: String,
    /// Markdown as a reader sees it (autolinks made links), or the plain text.
    pub value: String,
    pub markdown: bool,
    /// In plain text: the autolinks the field names, found in it (ADR 0031).
    pub links: Vec<tyr_core::autolink::Found>,
}

/// The fields of several lines of an item, read whole (ADR 0027): the item pane shows
/// their first lines only.
#[derive(Debug, Clone)]
pub struct Reader {
    /// The item, as the title names it.
    pub name: String,
    pub fields: Vec<LongValue>,
    pub scroll: u16,
    /// The last line it can scroll to, written by the drawing.
    pub max: std::rc::Rc<std::cell::Cell<u16>>,
}

/// A field of several lines to edit in your editor (ADR 0027): the item, its hash when
/// the edit started (a change meanwhile is refused), the field and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldEdit {
    pub item: String,
    pub name: String,
    pub hash: String,
    pub field: String,
    pub markdown: bool,
    pub value: String,
}

/// Something the event loop must do outside the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    /// Open the file in an editor at the line and column, then rescan.
    Edit(PathBuf, usize, usize),
    /// Something slow is to be read: the event loop draws, then calls [`App::load`] once
    /// no key is waiting.
    Load,
    /// Put the text on the terminal's clipboard.
    Copy(String),
    /// Open a web address in the browser.
    Open(String),
    /// Edit a field's value in your editor, then write it (`set`).
    EditField(FieldEdit),
    /// Turn the terminal's mouse capture on or off.
    Mouse(bool),
}

/// Where things were drawn, for the mouse: written by each draw.
#[derive(Debug, Clone, Default)]
pub struct Hits {
    /// The header tabs.
    pub tabs: Vec<(Rect, Perspective)>,
    /// The rows of the left pane, and the index of the first one shown.
    pub left: Option<(Rect, usize)>,
    pub up: Option<(Rect, usize)>,
    pub down: Option<(Rect, usize)>,
    /// The text pane.
    pub text: Option<Rect>,
    /// The rows of the item pane that show a link, with its address.
    pub links: Vec<(Rect, String)>,
    /// The document's text area and its first row shown.
    pub doc: Option<(Rect, usize)>,
    /// The document's items, with their first and last row.
    pub doc_items: Vec<(ItemRef, usize, usize)>,
    /// The Log perspective's commit pane items, and the index of the first one shown.
    pub commit: Option<(Rect, usize)>,
    /// The Log perspective's diff pane.
    pub diff: Option<Rect>,
    /// Search's grid rows (and the first shown), the items read (and the first line
    /// shown), their rows, and the divider between them.
    pub search_grid: Option<(Rect, usize)>,
    pub search_read: Option<(Rect, usize)>,
    pub search_items: Vec<(ItemRef, usize, usize)>,
    pub search_divider: Option<Rect>,
}

pub struct App {
    pub ws: Workspace,
    /// The item shown: one of this project, or of an external one (read-only).
    pub focus: Option<ItemRef>,
    pub history: Vec<String>,
    /// Items gone back from, for going forward again (`Alt+→`).
    pub forward: Vec<String>,
    pub up: Vec<Entry>,
    pub down: Vec<Entry>,
    pub active: Side,
    pub sel_up: usize,
    pub sel_down: usize,
    pub split: Split,
    pub mode: Mode,
    pub status: String,
    /// With `tyr tui --mcp`: where its MCP endpoint is, for `P`.
    pub mcp: Option<String>,
    /// What agents pointed the user at (`tyr point`), oldest first; those answered stay
    /// listed after the others.
    pub requests: Vec<PointRequest>,
    /// The last text looked for with Ctrl+F, offered again.
    pub find_last: String,
    /// Answers given since the event loop last sent them: `{request, seen?, answer?}`.
    pub answers: Vec<serde_json::Value>,
    /// The request whose places the user is going through: `!` comes back to it.
    pub touring: Option<String>,
    pub scroll: u16,
    pub tree: Tree,
    pub pane: Pane,
    /// Show item text through a visualization (Markdown) instead of as plain text.
    pub rendered: bool,
    /// The CEL query the tree is filtered by.
    pub filter: Option<String>,
    /// The paths the tree is limited to (`tyr tui PATH…`).
    pub scope: Scope,
    /// Queries used in this session, oldest first.
    pub filter_history: Vec<String>,
    /// The scope as given, for operations that take paths.
    pub scope_paths: Vec<String>,
    /// The TUI was started on an item the user named.
    started_on_item: bool,
    /// Whether mouse clicks and the wheel are used (`M` turns it off and on).
    pub mouse: bool,
    /// Where things were drawn last, for the mouse.
    pub hits: std::cell::RefCell<Hits>,
    /// What the left pane shows.
    pub perspective: Perspective,
    /// What `tyr check` finds, computed again after every rescan.
    pub check: Check,
    /// The selected row of the Check pane.
    pub check_sel: usize,
    /// What changed since a base version; only with version control.
    pub impact: Option<Impact>,
    /// A filter of the tree chosen from the quick filters, instead of a query.
    pub quick: Option<Quick>,
    /// The files the project was read from, with when they last changed (see
    /// [`App::files_changed`]).
    disk: DiskState,
    /// How often the idle look walks the whole tree (`watch.walk_every`, ADR 0030).
    pub walk_every: std::time::Duration,
    /// How long a write waits for the project's write lock ([`WAIT`]; a test shortens it).
    pub lock_wait: std::time::Duration,
    /// When the tree was last walked.
    walked: std::time::Instant,
    /// Where the files written by the write under way start ([`App::write_lock`]).
    write_from: Option<tyr_core::edit::Mark>,
    /// What the write under way found changed outside when it took the lock, said after
    /// its own message ([`App::after_write`]).
    said: Option<String>,
    /// Drawn on a terminal ([`super::show`]): a write waiting for the lock says so on the
    /// screen at once ([`super::say_now`]).
    pub on_screen: bool,
    /// Something was written on the screen past the last draw: the next one repaints all.
    pub repaint: bool,
    /// The files version control changes on a commit, checkout or pull, for this project
    /// and each external one with `vcs:` ([`tyr_core::vcs::watch_paths_of`]); found at
    /// each scan, since finding them runs the version control program.
    vcs_paths: Vec<PathBuf>,
    /// When each of `vcs_paths` last changed (see [`App::files_changed`]).
    vcs_disk: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    /// How far the text pane can scroll, as last drawn.
    pub text_max: std::cell::Cell<u16>,
    /// The layout for the terminal's width has been chosen (see [`App::fit`]).
    fitted: bool,
    /// How far the help is scrolled.
    pub help_scroll: u16,
    /// How far the help can scroll, as last drawn.
    pub help_max: std::cell::Cell<u16>,
    /// The view the help was opened over.
    under_help: Option<Mode>,
    /// The document the Document perspective shows.
    pub doc: Option<DocView>,
    /// The log and diff of the Log perspective; kept when another perspective is shown.
    pub hist: Option<History>,
    /// The links of the Review perspective; kept when another perspective is shown.
    pub rev: Option<ReviewView>,
    /// How many links need review (suspect or unreviewed), counted at every scan.
    pub to_review: usize,
    /// The perspectives left, newest last, for Esc to go back to.
    pub back: Vec<Perspective>,
    /// The Search perspective; kept when another perspective is shown.
    pub search: super::search::SearchView,
    /// Whether the tree was shown before Search hid it.
    pub tree_before_search: Option<bool>,
    /// The changes since the TUI started, and the items marked ● (`A`).
    pub activity: super::activity::Tracker,
    /// The user's pinned items in this project (`p`, `'`; ADR 0032).
    pub pins: super::pins::State,
}

/// What [`App::reread`] reads.
enum Reread {
    /// Everything, after a walk.
    All,
    /// The files that changed, found so in this state of the disk.
    Changed(DiskState, tyr_core::disk::Changes),
    /// Nothing: the workspace was read at this state of the disk.
    Read(DiskState),
}

/// The neighbours of item `r` in one direction, also across projects, sorted by link
/// type, project, file and line.
pub fn neighbours(ws: &Workspace, r: ItemRef, dir: Direction) -> Vec<Entry> {
    let snap = ws.snapshot();
    let w = snap.world();
    let mut v: Vec<Entry> = w
        .neighbours(r, dir)
        .into_iter()
        .map(|e| Entry {
            item: e.other,
            link: w.link(&e).link_type.clone(),
            outgoing: e.outgoing,
            review: tyr_core::review::edge_word(&w, r, &e),
        })
        .collect();
    v.sort_by(|a, b| {
        let key = |e: &Entry| {
            let it = w.item(e.item);
            (e.link.clone(), e.item.project, it.file.clone(), it.line)
        };
        key(a).cmp(&key(b))
    });
    v
}

/// The neighbours of `r` in its own project, for the tree.
pub fn project_neighbours(ws: &Workspace, r: ItemRef, dir: Direction) -> Vec<Entry> {
    neighbours(ws, r, dir)
        .into_iter()
        .filter(|e| e.item.project == r.project)
        .collect()
}

/// The keys of a diff that work from any pane of the perspective showing it: the layout
/// (`s`), rendered or plain (`v`, the item pane's setting too) and the next or previous
/// change (`n` `N`). The other settings are in the view menu ([`diff_setting`]). `None`
/// for other keys.
fn diff_key(
    d: &mut DiffView,
    rendered: &mut bool,
    status: &mut String,
    key: KeyEvent,
) -> Option<Action> {
    match key.code {
        KeyCode::Char('s') => return diff_setting(d, 's', status),
        KeyCode::Char('v') => {
            *rendered = !*rendered;
            d.rendered = *rendered;
            d.scroll = 0;
            *status = if *rendered {
                "text: rendered"
            } else {
                "text: plain"
            }
            .into();
        }
        KeyCode::Char('n') => {
            if !d.jump(true) {
                *status = "no change further down".into();
            }
        }
        KeyCode::Char('N') => {
            if !d.jump(false) {
                *status = "no change further up".into();
            }
        }
        _ => return None,
    }
    Some(Action::None)
}

/// Change a setting of a diff: the parts (`f` `l` `x`), the layout (`s`), words or lines
/// (`W`) and whitespace (`w`). `None` for another key.
fn diff_setting(d: &mut DiffView, c: char, status: &mut String) -> Option<Action> {
    match c {
        'f' | 'l' | 'x' => {
            let show = &mut d.show;
            let part = match c {
                'f' => &mut show.fields,
                'l' => &mut show.links,
                _ => &mut show.text,
            };
            *part = !*part;
        }
        's' => {
            let side = !d.is_side_by_side(d.seen.get().0);
            d.side_by_side = Some(side);
            d.scroll = 0;
            *status = if side { "side by side" } else { "inline" }.into();
        }
        'W' => {
            d.words = !d.words;
            d.scroll = 0;
            *status = if d.words {
                "compared by words"
            } else {
                "compared by lines"
            }
            .into();
        }
        'w' => {
            d.ignore_whitespace = !d.ignore_whitespace;
            d.loading = true;
            return Some(Action::Load);
        }
        _ => return None,
    }
    Some(Action::None)
}

/// Scroll a diff pane with the arrows, Ctrl+U Ctrl+D (as PgUp PgDn), Home and End.
fn diff_scroll_key(d: &mut DiffView, key: KeyEvent) {
    let page = 10;
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => d.scroll_by(-1),
        KeyCode::Down | KeyCode::Char('j') => d.scroll_by(1),
        KeyCode::PageUp => d.scroll_by(-page),
        KeyCode::PageDown => d.scroll_by(page),
        KeyCode::Home | KeyCode::Char('g') => d.scroll = 0,
        KeyCode::End | KeyCode::Char('G') => d.scroll_by(i32::from(u16::MAX)),
        _ => {}
    }
}

/// In a perspective of panes of its own (Log, Review), the keys of browsing that move
/// the focus or change the tree do nothing: neither is shown. `None` for the rest, which
/// work as everywhere: the actions, the editor, links, search, help, quit, back.
fn none_or_swallow(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Up
        | KeyCode::Down
        | KeyCode::Left
        | KeyCode::Right
        | KeyCode::Enter
        | KeyCode::Home
        | KeyCode::End
        | KeyCode::PageUp
        | KeyCode::PageDown
        | KeyCode::Backspace
        | KeyCode::Char('h' | 'j' | 'k' | 'l' | 'g' | 'G' | 'f' | 'F' | 'n' | 'N' | 'P') => {
            Some(Action::None)
        }
        _ => None,
    }
}

impl App {
    pub fn new(ws: Workspace, start: Option<&str>) -> Result<App> {
        // Watched: each rescan reuses the parses of the files that did not change.
        let ws = super::pins::with_opened(ws.watched());
        let pins_root = tyr_core::api::pins::list_root(&ws);
        let focus = match start {
            Some(r) => Some(ws.resolve_any(r)?),
            None => (!ws.project().items.is_empty()).then_some(ItemRef::local(0)),
        };
        let mut app = App {
            ws,
            focus: None,
            history: Vec::new(),
            forward: Vec::new(),
            up: Vec::new(),
            down: Vec::new(),
            active: Side::Down,
            sel_up: 0,
            sel_down: 0,
            split: Split::Horizontal,
            mode: Mode::Browse,
            status: String::new(),
            mcp: None,
            requests: Vec::new(),
            find_last: String::new(),
            touring: None,
            answers: Vec::new(),
            scroll: 0,
            tree: Tree::new(),
            pane: Pane::Lists,
            rendered: true,
            filter: None,
            scope: Scope::all(),
            filter_history: Vec::new(),
            scope_paths: Vec::new(),
            started_on_item: start.is_some(),
            mouse: true,
            hits: std::cell::RefCell::new(Hits::default()),
            perspective: Perspective::Browse,
            check: Check::default(),
            check_sel: 0,
            impact: None,
            quick: None,
            disk: DiskState::default(),
            walk_every: std::time::Duration::from_secs(crate::config::WALK_EVERY),
            lock_wait: WAIT,
            walked: std::time::Instant::now(),
            write_from: None,
            said: None,
            on_screen: false,
            repaint: false,
            vcs_paths: Vec::new(),
            vcs_disk: Vec::new(),
            text_max: std::cell::Cell::new(0),
            fitted: false,
            help_scroll: 0,
            help_max: std::cell::Cell::new(u16::MAX),
            under_help: None,
            doc: None,
            hist: None,
            rev: None,
            to_review: 0,
            back: Vec::new(),
            search: Default::default(),
            tree_before_search: None,
            activity: Default::default(),
            pins: super::pins::State::load(&pins_root),
        };
        app.tree.rebuild(&app.ws);
        app.recheck();
        app.to_review = app.count_to_review();
        if app.has_vcs() {
            app.impact = Some(Impact::compute(&app.ws, None, &[]));
        }
        app.disk = app.disk_state();
        app.watch_history();
        app.activity.start(app.ws.snapshot());
        if let Some(f) = focus {
            app.set_focus_ref(f, false);
        }
        if app.focus.is_none() {
            app.status = "no items yet: press c to create one".into();
        } else if start.is_none() {
            app.status = "press / to search, ? for help".into();
        }
        Ok(app)
    }

    fn neighbours(&self, i: ItemRef, dir: Direction) -> Vec<Entry> {
        let mut v = neighbours(&self.ws, i, dir);
        if !self.tree.show_obsolete {
            v.retain(|e| !self.ws.item_ref(e.item).obsolete);
        }
        v
    }

    /// Why nothing is written: `--readonly`, or the opening project's model marking this
    /// one `readonly: true` (`tyr --project ID tui`).
    fn read_only(&self) -> String {
        (self.ws.read_only_why()).map_or_else(|| READ_ONLY.to_string(), str::to_string)
    }

    /// Why an item or document of external project `id` is not changed from here, with the
    /// command that changes it there: `tyr --project ID tui`, or for one this project's
    /// model marks `readonly: true`, `tyr -C DIR tui` in its own directory.
    fn change_elsewhere(&self, id: &str) -> String {
        let words = self.ws.tyr_in(id);
        match self.ws.project().model.readonly_external(id) {
            true => format!(
                "belongs to project {id}, read-only from this one: change it in its own directory (`tyr {words}tui`)"
            ),
            false => format!("belongs to project {id}: change it there (`tyr {words}tui`)"),
        }
    }

    /// The focused item's index for a command that changes it; for an item of another
    /// project, says why not.
    fn own_focus(&mut self) -> Option<usize> {
        match self.focus {
            Some(r) if !r.is_local() => {
                let s = self.ws.summary_ref(r);
                self.status = format!(
                    "{} {}",
                    s.key.unwrap_or(s.short_id),
                    self.change_elsewhere(s.project.as_deref().unwrap_or_default())
                );
                None
            }
            Some(r) => Some(r.item),
            None => {
                self.status = "no item in focus".into();
                None
            }
        }
    }

    /// Show or hide obsolete items in the tree, the link panes and the pickers.
    pub fn toggle_obsolete(&mut self) {
        let on = !self.tree.show_obsolete;
        self.tree.set_show_obsolete(&self.ws, on);
        if let Some(r) = self.focus {
            self.focus_only(r, false);
        }
        self.status = if on {
            "showing obsolete items (z o hides them)".into()
        } else {
            "obsolete items hidden (z o shows them)".into()
        };
    }

    /// Focus item `i` of this project, and show it in the tree.
    pub fn set_focus(&mut self, i: usize, record: bool) {
        self.set_focus_ref(ItemRef::local(i), record);
    }

    /// Focus an item of this project or of an external one, and show it in the tree (under
    /// its project's row when there are several).
    pub fn set_focus_ref(&mut self, r: ItemRef, record: bool) {
        self.focus_only(r, record);
        if self.tree.visible {
            self.tree.reveal(&self.ws, r);
        }
    }

    /// Focus item `i` without moving the tree's selection (the tree itself asks).
    pub(super) fn focus_only(&mut self, i: ItemRef, record: bool) {
        if record && let Some(f) = self.focus {
            if f == i {
                return;
            }
            self.history.push(self.ws.item_ref(f).id.clone());
            // Going somewhere new: there is no forward any more, as in a browser.
            self.forward.clear();
        }
        // A document opened without an item to focus stays open until the focus moves.
        if self.focus != Some(i)
            && let Some(d) = &mut self.doc
        {
            d.kept = false;
        }
        self.focus = Some(i);
        self.up = self.neighbours(i, Direction::Up);
        self.down = self.neighbours(i, Direction::Down);
        self.sel_up = 0;
        self.sel_down = 0;
        self.scroll = 0;
        if self.up.is_empty() && !self.down.is_empty() {
            self.active = Side::Down;
        } else if self.down.is_empty() && !self.up.is_empty() {
            self.active = Side::Up;
        }
    }

    /// The item with this id, here or in an external project.
    pub fn by_id(&self, id: &str) -> Option<ItemRef> {
        if let Some(&i) = self.ws.graph().by_id.get(id) {
            return Some(ItemRef::local(i));
        }
        let snap = self.ws.snapshot();
        let w = snap.world();
        (1..w.members.len()).find_map(|k| {
            let item = *w.member(k)?.graph.by_id.get(id)?;
            Some(ItemRef { project: k, item })
        })
    }

    fn focus_id(&mut self, id: &str, record: bool) {
        if let Some(r) = self.by_id(id) {
            self.set_focus_ref(r, record);
        }
    }

    pub fn focused_id(&self) -> Option<String> {
        self.focus.map(|f| self.ws.item_ref(f).id.clone())
    }

    /// Check the project again, in the tree's scope, with the Check's options.
    pub fn recheck(&mut self) {
        let options = std::mem::take(&mut self.check.options);
        self.check = Check::compute(&self.ws, &self.scope, &self.scope_paths, &options);
    }

    /// Show the Check perspective with `options`: what `tyr check` or `tyr coverage` shows.
    pub fn open_check(&mut self, options: check::Options) {
        self.check.options = options;
        self.recheck();
        self.check_sel = 0;
        self.set_perspective(Perspective::Check);
        // The footer's keys, C among them, instead of the hint for browsing; an unknown
        // rule or type is said (and ends a start from the command line); else where to look
        // when links are suspect, as `tyr check` says it.
        self.status = (self.check.coverage_error.clone())
            .or_else(|| self.check.hint.clone())
            .unwrap_or_default();
    }

    /// Show the Impact perspective compared with `base` (default: the last commit), or say
    /// why it cannot be shown.
    pub fn open_impact(&mut self, base: Option<String>) {
        if !self.has_vcs() {
            self.status = NO_VCS.into();
            return;
        }
        match self.set_impact_base(base) {
            Ok(msg) => {
                self.set_perspective(Perspective::Impact);
                self.status = msg;
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// Why perspective `p`, which the TUI was started in, could not be shown, once it has
    /// read what it shows (`tyr log --tui` without version control, `tyr impact --tui`
    /// with an unknown base, `tyr coverage --tui` with an unknown rule).
    pub fn start_error(&self, p: Perspective) -> Option<String> {
        let failed = self.perspective != p
            || match p {
                Perspective::Log => self.history().is_none_or(|h| h.error.is_some()),
                Perspective::Review => self.rev.is_none(),
                Perspective::Impact => self.impact.as_ref().is_none_or(|r| r.error.is_some()),
                Perspective::Check => self.check.coverage_error.is_some(),
                Perspective::Browse | Perspective::Document | Perspective::Search => false,
            };
        if !failed {
            return None;
        }
        Some(match p {
            Perspective::Check => self
                .check
                .coverage_error
                .clone()
                .unwrap_or_else(|| self.status.clone()),
            _ => self.status.clone(),
        })
    }

    /// Switch the Check between the problems and the coverage of each rule (`C`).
    fn toggle_coverage(&mut self) {
        self.check.options.coverage = !self.check.options.coverage;
        if self.check.options.coverage {
            // Computed only while shown.
            self.recheck();
        }
        self.check_sel = 0;
        self.status.clear();
        self.set_perspective(Perspective::Check);
    }

    /// Rescan the project after a change made here (a write, your editor) and keep the
    /// focus on the same item when it still exists.
    pub fn reload(&mut self) -> Result<()> {
        self.reread(false, Reread::All).map(drop)
    }

    /// After a write made here under [`App::write_lock`]: the files it wrote are read again
    /// and taken as read in the disk state of the walk before it, without another walk
    /// ([`Workspace::refresh_after_write`]). Without the walk before, as [`App::reload`].
    /// Called with the lock still held: a write landing after it is another's.
    pub fn reload_written(&mut self) -> Result<()> {
        let Some(from) = self.write_from.take() else {
            return self.reload();
        };
        #[cfg(test)]
        BEFORE_READ_BACK.with_borrow_mut(|f| f.as_mut().map(|f| f()));
        let (read, now) = self.ws.refresh_after_write(&self.disk, from, false);
        read?;
        self.reread(false, Reread::Read(now)).map(drop)
    }

    /// [`App::reload_written`] when a write started that it has not read yet: one that
    /// failed after writing a file (a create whose link was refused) is read too.
    fn reload_unread(&mut self) -> Result<()> {
        match self.write_from {
            Some(_) => self.reload_written(),
            None => Ok(()),
        }
    }

    /// Rescan for changes made outside the TUI (on disk, by an agent): they are listed
    /// in the activity and their items marked. What the status line is to say of them.
    pub fn rescan(&mut self) -> Result<Option<String>> {
        self.reread(true, Reread::All)
    }

    /// Read the project again; `outside`: the changes were made outside the TUI; `now`:
    /// what to read.
    fn reread(&mut self, outside: bool, now: Reread) -> Result<Option<String>> {
        let keep = self.focused_id();
        let chosen = self.search_ids();
        // A document's row stays selected (focusing the item again would reveal it).
        let doc_row = (self.tree_doc().is_some())
            .then(|| self.tree.selected().map(|r| r.key.clone()))
            .flatten();
        let kept = self.doc.as_ref().is_some_and(|d| d.kept);
        // Found changed by a look or a walk: only the files that changed are read, the
        // others' parses reused (ADR 0030); else everything.
        // Without `now`, the tree is walked before reading, so that a write landing
        // meanwhile shows at the next look or walk.
        let now = match now {
            Reread::Changed(now, changes) => {
                self.ws.refresh_files(&now, &changes)?;
                now
            }
            Reread::Read(now) => now,
            Reread::All => {
                self.walked = std::time::Instant::now();
                let now = self.disk_state();
                self.ws.refresh()?;
                now
            }
        };
        let said = (self.activity).record(self.ws.snapshot(), outside, tyr_server_now());
        self.focus = None;
        // Before the filter: the quick filter of changed items reads Impact.
        self.recompute_impact();
        // Item indices changed: run the filter again.
        if let Err(e) = self.refilter() {
            self.filter = None;
            self.tree.set_filter(&self.ws, None);
            self.status = format!("filter removed: {e}");
        }
        self.tree.rebuild(&self.ws);
        self.recheck();
        self.to_review = self.count_to_review();
        // The log and the diff are read again; without version control there are none.
        if !self.has_vcs() {
            self.hist = None;
            if self.perspective == Perspective::Log {
                self.perspective = Perspective::Browse;
            }
        } else if let Some(h) = &mut self.hist {
            h.log.loading = true;
            h.diff.loading = true;
        }
        // The links to review are listed again; without a reviewed link type there are none.
        if !self.reviews_links() {
            self.rev = None;
            if self.perspective == Perspective::Review {
                self.perspective = Perspective::Browse;
            }
        } else if let Some(r) = &mut self.rev {
            r.loading = true;
        }
        // A file that gained its first tag is looked at from now on.
        let mut now = now;
        now.know(self.ws.snapshot());
        self.disk = now;
        self.watch_history();
        let rows = self.check.rows();
        self.check_sel = Self::problem_row(&rows, self.check_sel, false).unwrap_or(0);
        if let Some(d) = &mut self.doc
            && let Err(e) = d.reopen(&self.ws)
        {
            self.doc = None;
            self.status = format!("{e:#}");
        }
        match keep.and_then(|id| self.by_id(&id)) {
            Some(r) => self.set_focus_ref(r, false),
            None => {
                self.up.clear();
                self.down.clear();
                if !self.ws.project().items.is_empty() {
                    self.set_focus(0, false);
                }
            }
        }
        if let Some(k) = doc_row {
            self.tree.select_row(&k);
        }
        // A document kept open without items stays open: the focus did not move.
        if kept && let Some(d) = &mut self.doc {
            d.kept = true;
        }
        self.rerun_search(chosen);
        Ok(said)
    }

    fn list_mut(&mut self) -> (&Vec<Entry>, &mut usize) {
        match self.active {
            Side::Up => (&self.up, &mut self.sel_up),
            Side::Down => (&self.down, &mut self.sel_down),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Action {
        let (before, depth) = (self.perspective, self.back.len());
        let focused = self.focused_id();
        let a = self.handle_key_inner(key);
        self.left_perspective(before, depth);
        let a = self.follow(a);
        self.sync_doc();
        // After a link followed too.
        self.looked_at(focused);
        self.sync_search();
        // The Log's diff shows the text as the item pane does, however it was opened.
        if let Some(h) = &mut self.hist {
            h.diff.rendered = self.rendered;
        }
        a
    }

    fn handle_key_inner(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Action::Quit;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match mode {
            Mode::Browse => self.browse_key(key),
            Mode::Help => {
                // The keys that move in a list scroll the help; Esc, q and ? close it.
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                // The help is short: no need to know its length here (the drawing stops
                // at its end).
                let end = 400;
                let by: Option<i16> = match key.code {
                    KeyCode::Up | KeyCode::Char('k') if !ctrl => Some(-1),
                    KeyCode::Down | KeyCode::Char('j') if !ctrl => Some(1),
                    KeyCode::PageUp => Some(-10),
                    KeyCode::PageDown => Some(10),
                    KeyCode::Char('u') if ctrl => Some(-10),
                    KeyCode::Char('d') if ctrl => Some(10),
                    KeyCode::Home | KeyCode::Char('g') => Some(-end),
                    KeyCode::End | KeyCode::Char('G') => Some(end),
                    _ => None,
                };
                match (by, key.code) {
                    (Some(by), _) => {
                        let max = self.help_max.get();
                        self.help_scroll =
                            self.help_scroll.min(max).saturating_add_signed(by).min(max);
                    }
                    (None, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?')) => {
                        self.help_scroll = 0;
                        self.mode = self.under_help.take().unwrap_or(Mode::Browse);
                        return Action::None;
                    }
                    _ => {}
                }
                self.mode = Mode::Help;
                Action::None
            }
            Mode::Actions(m) => self.actions_key(m, key),
            Mode::Reader(r) => self.reader_key(r, key),
            Mode::Activity(v) => self.activity_key(v, key),
            Mode::Pins(v) => self.pins_key(v, key),
            Mode::View(m) => self.view_key(m, key),
            Mode::Requests(mut p) => match key.code {
                KeyCode::Esc => Action::None,
                KeyCode::Enter => {
                    if let Some(id) = p.current().map(|o| o.value.clone()) {
                        self.open_request(&id);
                    }
                    Action::None
                }
                _ => {
                    picker_key(&mut p, key);
                    self.mode = Mode::Requests(p);
                    Action::None
                }
            },
            Mode::Request(v) => self.request_key(v, key),
            Mode::LinkPicker(mut p) => match key.code {
                KeyCode::Esc => Action::None,
                KeyCode::Enter => match p.current() {
                    Some(o) => Action::Open(o.value.clone()),
                    None => {
                        self.mode = Mode::LinkPicker(p);
                        Action::None
                    }
                },
                _ => {
                    picker_key(&mut p, key);
                    self.mode = Mode::LinkPicker(p);
                    Action::None
                }
            },
            Mode::BasePicker(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(o) = p.current() {
                            let v = o.value.clone();
                            self.choose_base(&v);
                        } else {
                            self.mode = Mode::BasePicker(p);
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::BasePicker(p);
                    }
                }
                Action::None
            }
            Mode::QuickFilter(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(o) = p.current() {
                            let v = o.value.clone();
                            self.choose_filter(&v);
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::QuickFilter(p);
                    }
                }
                Action::None
            }
            Mode::Search(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(o) = p.current() {
                            // A document: its first item focused, shown in Document.
                            if let Some(file) = o.value.strip_prefix(DOC_OPT) {
                                return self.open_document(file);
                            }
                            if let Some(n) = o.value.strip_prefix(PIN_OPT) {
                                let pin = n
                                    .parse()
                                    .ok()
                                    .and_then(|n: usize| self.pinned().get(n).cloned());
                                return match pin {
                                    Some(p) => self.go_to_pin(&p),
                                    None => Action::None,
                                };
                            }
                            let id = o.value.clone();
                            self.focus_id(&id, true);
                            // The Log and the Review show no item of their own: the item
                            // found is shown in Browse, as Enter on a row there does.
                            if matches!(self.perspective, Perspective::Log | Perspective::Review) {
                                return self.set_perspective(Perspective::Browse);
                            }
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::Search(p);
                    }
                }
                Action::None
            }
            Mode::Filter(fp) => {
                self.filter_key(fp, key);
                Action::None
            }
            Mode::Find(f) => self.find_key(f, key),
            Mode::Builder(b) => self.builder_key(b, key),
            Mode::Columns(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        let ticked = p.answer().unwrap_or_default();
                        let s = &mut self.search;
                        s.columns = ticked
                            .split(',')
                            .filter(|c| !c.is_empty())
                            .map(str::to_string)
                            .collect();
                        s.rerun(&self.ws);
                        self.status = if s.columns.is_empty() {
                            "columns: Key and Title".into()
                        } else {
                            format!("columns: Key, Title, {}", s.columns.join(", "))
                        };
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::Columns(p);
                    }
                }
                Action::None
            }
            Mode::Wizard(mut w) => {
                match key.code {
                    KeyCode::Esc => self.status = "cancelled".into(),
                    KeyCode::Enter => {
                        let answer = match &w.prompt {
                            Prompt::Pick(p) => p.answer(),
                            Prompt::Input(i) => Some(i.value.trim().to_string()),
                        };
                        match answer {
                            Some(a) => {
                                w.answers.push(a);
                                // A field of several lines is written in your editor.
                                if let Some(e) = self.long_field_edit(&w) {
                                    return Action::EditField(e);
                                }
                                self.advance(w);
                            }
                            None => self.mode = Mode::Wizard(w),
                        }
                    }
                    _ => {
                        match &mut w.prompt {
                            Prompt::Pick(p) => picker_key(p, key),
                            Prompt::Input(i) => input_key(&mut i.value, key),
                        }
                        self.mode = Mode::Wizard(w);
                    }
                }
                Action::None
            }
        }
    }

    fn browse_key(&mut self, key: KeyEvent) -> Action {
        self.status.clear();
        if self.perspective == Perspective::Search {
            // The tree, shown with t, takes the keys until Tab goes back to Search.
            let in_tree = self.pane == Pane::Tree && self.tree.visible;
            if in_tree && key.code == KeyCode::Tab {
                self.pane = Pane::Lists;
                return Action::None;
            }
            if !in_tree && let Some(a) = self.search_key(key) {
                return a;
            }
        }
        // The reading pane (item text, document, diff) scrolls from any pane: PgUp PgDn a
        // page, Ctrl+E Ctrl+Y (or Ctrl+↑ Ctrl+↓, which macOS may take) a line. Ctrl+D
        // Ctrl+U page the focused pane, as PgUp PgDn did there: they go on as those.
        // AltGr comes as Ctrl+Alt on Windows: a character typed with it is no chord.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        let key = match (ctrl, key.code) {
            (false, KeyCode::PageDown) => return self.scroll_reading(1, true),
            (false, KeyCode::PageUp) => return self.scroll_reading(-1, true),
            (true, KeyCode::Char('e') | KeyCode::Down) => return self.scroll_reading(1, false),
            (true, KeyCode::Char('y') | KeyCode::Up) => return self.scroll_reading(-1, false),
            (true, KeyCode::Char('d')) => KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
            (true, KeyCode::Char('u')) => KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE),
            // As Backspace: also swallowed where no item is walked (Log, Review).
            (true, KeyCode::Char('o')) => KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
            (true, KeyCode::Char('f')) => return self.open_find(),
            // No other chord is used: Ctrl+E is not e.
            (true, _) => return Action::None,
            _ => key,
        };
        if self.perspective == Perspective::Document && self.document_key(key) {
            return Action::None;
        }
        if self.perspective == Perspective::Log
            && let Some(action) = self.log_key(key)
        {
            return action;
        }
        if self.perspective == Perspective::Review
            && let Some(action) = self.review_key(key)
        {
            return action;
        }
        if self.pane == Pane::Tree && self.tree.visible {
            let used = match self.perspective {
                Perspective::Browse => self.tree_key(key),
                Perspective::Check => self.check_key(key),
                Perspective::Impact => match self.impact_key(key) {
                    Some(action) => return action,
                    None => false,
                },
                Perspective::Document => self.outline_key(key),
                Perspective::Search => self.tree_key(key),
                Perspective::Log | Perspective::Review => false,
            };
            if used {
                return Action::None;
            }
        }
        match key.code {
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Esc => return self.back_perspective(),
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('A') => self.open_activity(),
            KeyCode::Char('p') => self.toggle_pin(),
            KeyCode::Char('\'') => self.open_pins(),
            KeyCode::Char('z') => self.open_view_menu(),
            // Where the tree is: its layout current, traced from the focused item.
            KeyCode::Char('.') => {
                if matches!(self.perspective, Perspective::Browse | Perspective::Search) {
                    self.trace_here()
                } else {
                    self.status = "`.` traces the focused item in Browse and Search".into();
                }
            }
            KeyCode::Char('y') => return self.copy_focused(false),
            KeyCode::Char('Y') => return self.copy_focused(true),
            KeyCode::Left if key.modifiers.contains(KeyModifiers::ALT) => self.go_back(),
            KeyCode::Right if key.modifiers.contains(KeyModifiers::ALT) => self.go_forward(),
            KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Char('g')
            | KeyCode::Char('G')
            | KeyCode::PageUp
            | KeyCode::PageDown
                if !self.lists_ready() => {}
            KeyCode::Up | KeyCode::Char('k') => {
                let (_, sel) = self.list_mut();
                *sel = sel.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let (list, sel) = self.list_mut();
                let len = list.len();
                if *sel + 1 < len {
                    *sel += 1;
                }
            }
            KeyCode::Home | KeyCode::Char('g') => *self.list_mut().1 = 0,
            KeyCode::End | KeyCode::Char('G') => {
                let (list, sel) = self.list_mut();
                *sel = list.len().saturating_sub(1);
            }
            // Ctrl+U Ctrl+D (see above): a page of the active list.
            KeyCode::PageUp => {
                let (_, sel) = self.list_mut();
                *sel = sel.saturating_sub(10);
            }
            KeyCode::PageDown => {
                let (list, sel) = self.list_mut();
                *sel = (*sel + 10).min(list.len().saturating_sub(1));
            }
            KeyCode::Tab => self.next_pane(true),
            KeyCode::BackTab => self.next_pane(false),
            KeyCode::Char('t') => self.toggle_tree(),
            KeyCode::Char('v') => {
                self.rendered = !self.rendered;
                self.status = if self.rendered {
                    "text: rendered"
                } else {
                    "text: plain"
                }
                .into();
            }
            KeyCode::Left | KeyCode::Char('h') => self.walk(Side::Up),
            KeyCode::Right | KeyCode::Char('l') => self.walk(Side::Down),
            KeyCode::Enter => self.walk(self.active),
            KeyCode::Backspace => self.go_back(),
            KeyCode::Char('s') => {
                self.split = match self.split {
                    Split::Horizontal => Split::Vertical,
                    Split::Vertical => Split::Horizontal,
                }
            }
            KeyCode::Char('/') => {
                // Items of external projects can be looked up too.
                let external = self.external_items(|_| true);
                let mut p = self.item_picker("Go to", None, &external);
                // Documents first, as in the web UI: there are fewer of them.
                p.options.splice(0..0, self.doc_opts());
                // The pinned items before all, while nothing is typed.
                let pins = self.pin_opts();
                if !pins.is_empty() {
                    p.headers = vec![(0, "Pinned".into()), (pins.len(), "All".into())];
                    p.options.splice(0..0, pins);
                }
                p.refilter();
                self.mode = Mode::Search(p)
            }
            KeyCode::Char('P') => self.show_projects(),
            KeyCode::Char('!') => self.show_requests(),
            KeyCode::Char('u') => return self.open_link(),
            KeyCode::Char('M') => {
                self.mouse = !self.mouse;
                self.status = if self.mouse {
                    "mouse on: click links and rows; Shift-drag selects text".into()
                } else {
                    "mouse off: drag to select text; M turns it back on".into()
                };
                return Action::Mouse(self.mouse);
            }
            KeyCode::Char('1') => return self.set_perspective(Perspective::Browse),
            KeyCode::Char('2') => {
                // On a file row of the tree: that document.
                let doc = self.tree_doc();
                let a = self.set_perspective(Perspective::Document);
                if let Some((k, path)) = doc {
                    self.show_document(k, &path);
                }
                return a;
            }
            KeyCode::Char('3') => return self.set_perspective(Perspective::Search),
            KeyCode::Char('4') => return self.set_perspective(Perspective::Check),
            KeyCode::Char('5') => {
                if self.perspective != Perspective::Review {
                    return self.set_perspective(Perspective::Review);
                }
            }
            KeyCode::Char('6') => return self.set_perspective(Perspective::Impact),
            KeyCode::Char('7') => {
                if self.perspective != Perspective::Log {
                    return self.set_perspective(Perspective::Log);
                }
            }
            KeyCode::Char(' ') => self.open_actions(),
            KeyCode::Char('d') => return self.open_diff(),
            KeyCode::Char('f') => self.open_filters(),
            KeyCode::Char('F') => {
                if self.filter.is_some() || self.quick.is_some() {
                    self.clear_filter();
                } else {
                    self.status = "no filter to clear".into();
                }
            }
            KeyCode::Char('r') => match self.rescan() {
                Ok(said) => {
                    self.status = said.unwrap_or_else(|| {
                        let n = self.ws.project().items.len();
                        format!("rescanned: {n} item{}", crate::render::plural(n))
                    })
                }
                Err(e) => self.status = format!("rescan failed: {e:#}"),
            },
            KeyCode::Char('e') => {
                if let Some(f) = self.focus {
                    let it = self.ws.item_ref(f);
                    return Action::Edit(it.path.clone(), it.line, it.col);
                }
            }
            KeyCode::Char('a') => self.start(WizardKind::Link),
            KeyCode::Char('c') => self.start(WizardKind::Child),
            KeyCode::Char('n') => self.start(WizardKind::Sibling),
            _ => {}
        }
        Action::None
    }

    /// After a key or a click: a perspective left other than by going back (`before`,
    /// with `depth` perspectives to go back to then) is the one Esc returns to.
    fn left_perspective(&mut self, before: Perspective, depth: usize) {
        if self.perspective == before || self.back.len() < depth {
            return;
        }
        // Each perspective once, where it was left last: every way back ends.
        self.back.retain(|p| *p != before);
        self.back.push(before);
    }

    /// Back to the perspective left last (`Esc`). The Log comes back as it was left.
    fn back_perspective(&mut self) -> Action {
        let Some(p) = self.back.pop() else {
            self.status = "nothing to go back to: q quits".into();
            return Action::None;
        };
        if p == Perspective::Log
            && let Some(h) = &mut self.hist
        {
            self.perspective = Perspective::Log;
            if !self.tree.visible && h.pane == super::log::Pane::Log {
                h.pane = super::log::Pane::Diff;
            }
            return if h.pending() {
                Action::Load
            } else {
                Action::None
            };
        }
        self.set_perspective(p)
    }

    /// Scroll the reading pane, from any pane: the item text, the document, or the diff
    /// (in the Review, the target or its diff). `page`: by pages, else by lines.
    fn scroll_reading(&mut self, by: isize, page: bool) -> Action {
        match self.perspective {
            Perspective::Search => {
                let rows = self.search.read_size.get().1.saturating_sub(1).max(1) as isize;
                self.scroll_search(if page { by * rows } else { by });
            }
            Perspective::Document => {
                let rows = self
                    .doc
                    .as_ref()
                    .map_or(10, |d| d.size.get().1.saturating_sub(2).max(1) as isize);
                self.scroll_doc(if page { by * rows } else { by });
            }
            Perspective::Log => {
                if let Some(h) = &mut self.hist {
                    h.diff.scroll_by((if page { by * 10 } else { by }) as i32);
                }
            }
            Perspective::Review => {
                let Some(r) = &mut self.rev else {
                    return Action::None;
                };
                let n = if page { by * 10 } else { by };
                match &mut r.diff {
                    Some(d) => d.scroll_by(n as i32),
                    None => {
                        let max = r.target_max.get();
                        r.target_scroll = r
                            .target_scroll
                            .min(max)
                            .saturating_add_signed(n as i16)
                            .min(max);
                    }
                }
            }
            Perspective::Browse | Perspective::Check | Perspective::Impact => {
                let n = if page { by * 10 } else { by };
                let max = self.text_max.get();
                self.scroll = self
                    .scroll
                    .min(max)
                    .saturating_add_signed(n as i16)
                    .min(max);
            }
        }
        Action::None
    }

    /// Copy the focused item's key (else its id), or its id (`y`, `Y`, the actions menu).
    fn copy_focused(&mut self, id: bool) -> Action {
        let Some(f) = self.focus else {
            self.status = "no item in focus".into();
            return Action::None;
        };
        let s = self.ws.summary_ref(f);
        let text = if id { s.id } else { s.key.unwrap_or(s.id) };
        self.status = format!("copied {text} (where the terminal allows it)");
        Action::Copy(text)
    }

    /// The diff the current perspective shows, if any.
    fn shown_diff(&mut self) -> Option<&mut DiffView> {
        match self.perspective {
            Perspective::Log => self.hist.as_mut().map(|h| &mut h.diff),
            Perspective::Review => self.rev.as_mut().and_then(|r| r.diff.as_mut()),
            _ => None,
        }
    }

    /// The view menu (`z`): the settings of the current perspective, each with its key
    /// and whether it is on.
    pub fn open_view_menu(&mut self) {
        let setting = |key: char, label: &str, on: bool| MenuItem {
            key,
            label: label.into(),
            blocked: None,
            on: Some(on),
        };
        let mut items = Vec::new();
        let left = match self.perspective {
            Perspective::Browse => "the tree",
            Perspective::Document => "the outline",
            Perspective::Search => "the tree",
            Perspective::Check => "the problems",
            Perspective::Impact => "the changes",
            Perspective::Review => "the list",
            Perspective::Log => "the log",
        };
        items.push(setting('t', &format!("show {left}"), self.tree.visible));
        match self.perspective {
            Perspective::Browse => {
                // Three layouts in turn: an action naming the one shown.
                items.push(MenuItem {
                    key: 'm',
                    label: format!(
                        "tree by trace, by files, current (now {})",
                        self.tree.mode.label()
                    ),
                    blocked: None,
                    on: None,
                });
                // Actions, as vim's z R and z M.
                for (key, label) in [
                    ('R', "unfold the whole tree"),
                    ('M', "fold the tree around the focused item"),
                ] {
                    items.push(MenuItem {
                        key,
                        label: label.into(),
                        blocked: None,
                        on: None,
                    });
                }
            }
            Perspective::Check => {
                items.push(setting(
                    'c',
                    "coverage of each rule (else the problems)",
                    self.check.options.coverage,
                ));
            }
            Perspective::Document => {
                let only = self.doc.as_ref().is_some_and(|d| d.items_only);
                items.push(setting('i', "items only (hide the text around them)", only));
            }
            Perspective::Log => {
                let all = self
                    .hist
                    .as_ref()
                    .is_some_and(|h| h.log.subject == Subject::Project);
                items.push(setting('a', "log of all items (else of this item)", all));
            }
            Perspective::Search => {
                items.push(MenuItem {
                    key: 'c',
                    label: "columns of the matches…".into(),
                    blocked: None,
                    on: None,
                });
                items.push(setting(
                    'a',
                    "read every chosen item (else the first 50)",
                    self.search.show_all,
                ));
            }
            Perspective::Impact | Perspective::Review => {}
        }
        // Search finds obsolete items only when its query names `obsolete`, as `tyr list`.
        if !matches!(
            self.perspective,
            Perspective::Log | Perspective::Review | Perspective::Search
        ) {
            items.push(setting('o', "show obsolete items", self.tree.show_obsolete));
        }
        items.push(setting(
            'v',
            "text rendered (else as written)",
            self.rendered,
        ));
        let layout = match self.perspective {
            Perspective::Document => {
                let below = self
                    .doc
                    .as_ref()
                    .is_some_and(|d| d.below.unwrap_or(d.below_by_width.get()));
                Some(("item below the document (else beside)", below))
            }
            Perspective::Log | Perspective::Review => None,
            _ => Some((
                "panes side by side (else stacked)",
                self.split == Split::Vertical,
            )),
        };
        if let Some((label, on)) = layout {
            items.push(setting('s', label, on));
        }
        if matches!(self.perspective, Perspective::Log | Perspective::Review) {
            // The Review without the reviewed version shows the target as it is.
            let none = (self.perspective == Perspective::Review
                && self.rev.as_ref().is_some_and(|r| r.diff.is_none()))
            .then(|| "no change to compare: the target is shown as it is now".to_string());
            let d = self.shown_diff().map(|d| {
                (
                    d.is_side_by_side(d.seen.get().0),
                    d.show,
                    d.words,
                    d.ignore_whitespace,
                )
            });
            let (side, show, words, ws) = d.unwrap_or_default();
            for (key, label, on) in [
                ('s', "diff side by side (else inline)", side),
                ('f', "diff: fields", show.fields),
                ('l', "diff: links", show.links),
                ('x', "diff: text", show.text),
                (
                    'W',
                    "diff: compare the text by words (else by lines)",
                    words,
                ),
                ('w', "diff: ignore changes in whitespace", ws),
            ] {
                let mut item = setting(key, label, on);
                item.blocked = none.clone();
                items.push(item);
            }
        }
        self.mode = Mode::View(ActionsMenu {
            title: "View".into(),
            items,
            selected: 0,
        });
    }

    fn view_key(&mut self, mut m: ActionsMenu, key: KeyEvent) -> Action {
        self.status.clear();
        let pick = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('z') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => {
                m.selected = m.selected.saturating_sub(1);
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                m.selected = (m.selected + 1).min(m.items.len().saturating_sub(1));
                None
            }
            KeyCode::Enter => m.items.get(m.selected).map(|i| i.key),
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                m.items.iter().find(|i| i.key == c).map(|i| i.key)
            }
            _ => None,
        };
        let Some(c) = pick else {
            self.mode = Mode::View(m);
            return Action::None;
        };
        if let Some(why) = m
            .items
            .iter()
            .find(|i| i.key == c)
            .and_then(|i| i.blocked.clone())
        {
            self.status = why;
            self.mode = Mode::View(m);
            return Action::None;
        }
        self.apply_view(c)
    }

    /// `.`: the tree in its layout current, the trace of the focused item.
    fn trace_here(&mut self) {
        let Some(f) = self.focus else {
            self.status = "nothing to trace: focus an item".into();
            return;
        };
        self.tree.visible = true;
        self.tree.mode = super::tree::TreeMode::Current;
        self.tree.trace_from(&self.ws, f);
        let s = self.ws.summary_ref(f);
        self.status = format!(
            "current: the trace of {} (z m for the tree)",
            s.key.unwrap_or(s.short_id)
        );
    }

    /// Change setting `c` of the view menu.
    fn apply_view(&mut self, c: char) -> Action {
        match c {
            // Keys of their own too: as those, in whatever pane is active.
            't' | 's' | 'v' => {
                return self.browse_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
            'm' => {
                self.tree.switch_mode(&self.ws, self.focus);
                self.status = if self.tree.mode == super::tree::TreeMode::Current {
                    "current: the trace of the focused item (. traces from another)".into()
                } else {
                    format!("tree by {}", self.tree.mode.label())
                };
            }
            'R' => {
                self.tree.unfold_all(&self.ws);
                self.status = "the whole tree unfolded (z M folds it)".into();
            }
            'M' => {
                self.tree.fold_all(&self.ws, self.focus);
                self.status = "the tree folded around the focused item (z R unfolds it)".into();
            }
            'o' => self.toggle_obsolete(),
            'c' if self.perspective == Perspective::Search => {
                let opts = super::search::columns_offered(&self.ws)
                    .into_iter()
                    .map(|c| Opt {
                        label: c.clone(),
                        search: c.clone(),
                        value: c,
                    })
                    .collect();
                // In the order shown: the ones added first, in their order.
                let mut p = Picker::checklist("Columns (space ticks)", opts, &self.search.columns);
                p.title = "Columns of the matches (space ticks, enter applies)".into();
                self.mode = Mode::Columns(p);
            }
            'a' if self.perspective == Perspective::Search => {
                self.search.show_all = !self.search.show_all;
                self.status = if self.search.show_all {
                    "every chosen item is read".into()
                } else {
                    "the first 50 chosen items are read".into()
                };
            }
            'c' => self.toggle_coverage(),
            'i' => {
                if let Some(d) = &mut self.doc {
                    d.items_only = !d.items_only;
                    self.status = if d.items_only {
                        "items only: the text around them is hidden (z i shows it)".into()
                    } else {
                        "the whole document (z i shows items only)".into()
                    };
                    d.shown = None;
                }
            }
            'a' => return self.switch_log_subject(),
            _ => {
                let mut status = String::new();
                let action = self
                    .shown_diff()
                    .and_then(|d| diff_setting(d, c, &mut status));
                if !status.is_empty() {
                    self.status = status;
                }
                return action.unwrap_or(Action::None);
            }
        }
        Action::None
    }

    /// The Log of this item or of all items (`z a`).
    fn switch_log_subject(&mut self) -> Action {
        let Some(h) = self.hist.as_mut() else {
            return Action::None;
        };
        if !h.log.switch() {
            self.status = "no item of this project is focused: this is the log of all items".into();
            return Action::None;
        }
        h.diff.item = match &h.log.subject {
            Subject::Item(id) => Some(id.clone()),
            Subject::Project => None,
        };
        h.diff.result = None;
        h.diff.note.clear();
        self.status = "reading history…".into();
        Action::Load
    }

    /// Open the Log perspective (`6`): the log of the focused item, or of all items
    /// in the tree's scope when no item of this project is focused. A log already open
    /// on the same item, or on all items, is shown as it was left.
    fn open_log(&mut self) -> Action {
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        let item = match self.focus {
            Some(f) if f.is_local() => Some(self.ws.item_ref(f).id.clone()),
            Some(f) => {
                self.status = format!("{}: this is the log of all items here", self.elsewhere(f));
                None
            }
            None => None,
        };
        if let Some(h) = &mut self.hist {
            let same = match &h.log.subject {
                Subject::Project => true,
                Subject::Item(id) => item.as_ref() == Some(id),
            };
            if same {
                if item.is_some() {
                    h.log.item = item;
                }
                self.perspective = Perspective::Log;
                self.tree.visible = true;
                h.pane = super::log::Pane::Log;
                return Action::None;
            }
        }
        let subject = item.clone().map_or(Subject::Project, Subject::Item);
        let diff = DiffView::new(item.clone(), Versions::WorkingTree);
        self.open_history(subject, item, diff, false, false)
    }

    /// Show the Log perspective on `subject`, `diff` beside it. With `match_rows`, the
    /// versions of `diff` are compared and selected in the log once it is read; else
    /// what the newest row changed. With `explain`, an item with no uncommitted change
    /// shows its last commit, with a note.
    pub fn open_history(
        &mut self,
        subject: Subject,
        item: Option<String>,
        mut diff: DiffView,
        match_rows: bool,
        explain: bool,
    ) -> Action {
        diff.paths = self.scope_paths.clone();
        diff.loading = true;
        diff.result = None;
        diff.rendered = self.rendered;
        // The layout and parts chosen in the last log stay.
        if let Some(old) = &self.hist {
            diff.side_by_side = old.diff.side_by_side;
            diff.show = old.diff.show;
            diff.ignore_whitespace = old.diff.ignore_whitespace;
            diff.words = old.diff.words;
        }
        let mut h = History::new(subject, item, diff);
        h.match_rows = match_rows;
        h.explain = explain;
        if !self.tree.visible {
            h.pane = super::log::Pane::Diff;
        }
        self.hist = Some(h);
        self.perspective = Perspective::Log;
        if self.status.is_empty() {
            self.status = "reading history…".into();
        }
        Action::Load
    }

    /// Where the history of external item `f` is: `CUS-1 is in project acme/x: run tyr
    /// log CUS-1 there`.
    fn elsewhere(&self, f: ItemRef) -> String {
        let sum = self.ws.summary_ref(f);
        let name = sum.key.unwrap_or(sum.short_id);
        format!(
            "{name} is in project {}: run `tyr log {name}` there for its history",
            sum.project.unwrap_or_default()
        )
    }

    /// The diff of the focused item (`d`): its uncommitted changes, else its last commit.
    fn open_diff(&mut self) -> Action {
        let Some(f) = self.focus else {
            self.status = "no item to compare".into();
            return Action::None;
        };
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        if !f.is_local() {
            self.status = self.elsewhere(f);
            return Action::None;
        }
        let id = self.ws.item_ref(f).id.clone();
        let diff = DiffView::new(Some(id.clone()), Versions::WorkingTree);
        self.open_history(Subject::Item(id.clone()), Some(id), diff, true, true)
    }

    #[cfg(test)]
    pub fn focus_key_for_test(&mut self, r: &str) {
        let f = self.ws.resolve_any(r).unwrap();
        self.set_focus_ref(f, false);
    }

    /// Choose the layout for a terminal `width` columns wide, once, before the first draw:
    /// under 120 columns the tree starts hidden, under 80 the split is vertical. The user's
    /// own choices (t, s) are not overridden afterwards.
    pub fn fit(&mut self, width: u16) {
        if self.fitted {
            return;
        }
        self.fitted = true;
        // Started in Check or Impact (`tyr check --tui`), the left pane is what was asked
        // for: it stays.
        let wanted = matches!(self.perspective, Perspective::Check | Perspective::Impact);
        if width < 120 && !wanted {
            self.tree.visible = false;
            if self.pane == Pane::Tree {
                self.pane = Pane::Lists;
            }
            // Without the log, the keys act on the diff.
            if let Some(h) = &mut self.hist
                && h.pane == super::log::Pane::Log
            {
                h.pane = super::log::Pane::Diff;
            }
        }
        if width < 80 {
            self.split = Split::Vertical;
        }
    }

    /// The state of the Log perspective, when it is shown.
    pub fn history(&self) -> Option<&History> {
        self.hist
            .as_ref()
            .filter(|_| self.perspective == Perspective::Log)
    }

    /// The state of the Review perspective, when it is shown.
    pub fn review(&self) -> Option<&ReviewView> {
        self.rev
            .as_ref()
            .filter(|_| self.perspective == Perspective::Review)
    }

    /// Whether something slow is still to be read (see [`App::load`]).
    pub fn pending(&self) -> bool {
        self.history().is_some_and(History::pending)
            || self.review().is_some_and(ReviewView::pending)
            || matches!(&self.mode, Mode::BasePicker(p) if p.options.is_empty())
    }

    /// Read the links to review, and what changed in the selected one's target. A list
    /// that cannot be read closes the perspective with the reason.
    fn load_review(&mut self) {
        let Some(r) = &mut self.rev else {
            return;
        };
        if r.loading {
            if let Err(e) = r.load(&mut self.ws, &self.scope_paths) {
                self.status = e.message;
                self.rev = None;
                let p = self.back.pop().unwrap_or(Perspective::Browse);
                self.set_perspective(p);
                return;
            }
            if self.status == "reading links to review…" {
                self.status.clear();
            }
            self.follow_review();
        }
        let Some(d) = self.rev.as_mut().and_then(|r| r.diff.as_mut()) else {
            return;
        };
        if d.loading
            && let Err(e) = d.load(&self.ws)
        {
            d.note = e.message.clone();
            self.status = e.message;
        }
    }

    /// Focus the item the selected link is written in, so that the item keys act on it.
    fn follow_review(&mut self) {
        let id = self
            .rev
            .as_ref()
            .and_then(|r| r.current())
            .map(|l| l.item.id.clone());
        if let Some(r) = id.and_then(|id| self.by_id(&id))
            && self.focus != Some(r)
        {
            self.focus_only(r, false);
        }
        if let Some(d) = self.rev.as_mut().and_then(|r| r.diff.as_mut()) {
            d.rendered = self.rendered;
        }
    }

    /// Read what the current view waits for. A log that cannot be read closes with the
    /// reason; a comparison that fails says why in the diff pane.
    pub fn load(&mut self) {
        if let Mode::BasePicker(p) = &self.mode
            && p.options.is_empty()
        {
            match self.base_options() {
                Ok(picker) => {
                    self.status.clear();
                    self.mode = Mode::BasePicker(picker);
                }
                Err(e) => {
                    self.status =
                        format!("cannot read the history ({}): type a version", e.message);
                    self.type_base();
                }
            }
        }
        if self.perspective == Perspective::Review {
            self.load_review();
            return;
        }
        if self.perspective != Perspective::Log {
            return;
        }
        let Some(h) = &mut self.hist else {
            return;
        };
        if h.log.loading {
            let first = h.log.rows.is_empty();
            let older = h.log.older;
            match h.log.load(&self.ws, &self.scope_paths) {
                Ok(()) => {
                    if self.status == "reading history…" {
                        self.status.clear();
                    }
                    // A page that found nothing still moved the date back: say so, and
                    // that the same key reads on.
                    if older && h.log.added == Some(0) {
                        let back = (h.log.read_to.as_deref())
                            .map(|d| format!(" back to {}", &d[..d.len().min(10)]))
                            .unwrap_or_default();
                        self.status = if h.log.more() {
                            format!("no older commit changed an item{back}: ↓ reads on")
                        } else {
                            format!(
                                "no older commit changed an item{back}: the beginning of the history"
                            )
                        };
                    }
                    if first {
                        h.settle();
                    } else {
                        h.follow();
                    }
                }
                // An older page that cannot be read: the pages read stay.
                Err(e) if older => {
                    h.log.loading = false;
                    h.log.older = false;
                    h.log.selected = h.log.rows.len().saturating_sub(1);
                    self.status = format!("cannot read older history: {}", e.message);
                }
                Err(e) => {
                    self.status = e.message;
                    self.hist = None;
                    let p = self.back.pop().unwrap_or(Perspective::Browse);
                    self.set_perspective(p);
                    return;
                }
            }
        }
        if h.diff.loading {
            match h.diff.load(&self.ws) {
                Ok(()) => h.error = None,
                Err(e) => {
                    h.diff.note = e.message.clone();
                    h.error = Some(e.message.clone());
                    self.status = e.message;
                }
            }
        }
    }

    /// Move the log's selection by `by` rows (positive: older) and compare what it now
    /// says. With `tell`, say so when there is no row further that way.
    fn move_head(&mut self, by: isize, tell: bool) -> Action {
        let Some(h) = &mut self.hist else {
            return Action::None;
        };
        let before = h.log.selected;
        if h.log.step(by) {
            return Action::Load;
        }
        if tell && h.log.selected == before {
            self.status = if by > 0 {
                "this is the oldest version in the log"
            } else {
                "this is the newest version in the log"
            }
            .into();
        }
        h.follow();
        if h.pending() {
            Action::Load
        } else {
            Action::None
        }
    }

    /// Keys of the Log perspective: `None` for keys it leaves to browsing.
    fn log_key(&mut self, key: KeyEvent) -> Option<Action> {
        use super::log::Pane as LogPane;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let visible = self.tree.visible;
        let h = self.hist.as_mut()?;
        let page = 10;
        // Keys of every pane.
        match key.code {
            // A mark the user set goes first; else back, as everywhere.
            KeyCode::Esc if h.esc_clears() && h.log.clear_mark() => {
                h.follow();
                self.status = "mark removed".into();
                return Some(Action::Load);
            }
            KeyCode::Esc => return None,
            KeyCode::Char('m') => {
                h.mark_given = false;
                self.status = if h.log.toggle_mark() {
                    "marked: move ↑↓ to compare it with another version"
                } else {
                    "mark removed"
                }
                .into();
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Char('<') | KeyCode::Char(',') => return Some(self.move_head(1, true)),
            KeyCode::Char('>') | KeyCode::Char('.') => return Some(self.move_head(-1, true)),
            KeyCode::Char('J') | KeyCode::Char('K') => {
                h.mark_given = false;
                h.log.move_mark(if key.code == KeyCode::Char('J') {
                    1
                } else {
                    -1
                });
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Down | KeyCode::Up if shift => {
                h.mark_given = false;
                h.log
                    .move_mark(if key.code == KeyCode::Down { 1 } else { -1 });
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let mut order = vec![LogPane::Commit, LogPane::Diff];
                if visible {
                    order.insert(0, LogPane::Log);
                }
                let at = order.iter().position(|p| *p == h.pane).unwrap_or(0);
                let n = order.len();
                let next = if key.code == KeyCode::Tab {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                h.pane = order[next];
                return Some(Action::None);
            }
            KeyCode::Char('t') => {
                self.tree.visible = !visible;
                h.pane = match (visible, h.pane) {
                    (true, LogPane::Log) => LogPane::Diff,
                    (true, pane) => pane,
                    (false, _) => LogPane::Log,
                };
                return Some(Action::None);
            }
            // In the log of all items: the item selected in the commit pane, in its own log
            // with the same versions.
            KeyCode::Char('d') => {
                let item = (h.log.subject == Subject::Project)
                    .then(|| h.diff.result.as_ref()?.items.get(h.item_sel))
                    .flatten()
                    .map(|d| d.item.id.clone());
                let Some(id) = item else {
                    self.status = match h.log.subject {
                        Subject::Item(_) => "this is the item's diff already",
                        Subject::Project => "select an item in the commit pane first (tab)",
                    }
                    .into();
                    return Some(Action::None);
                };
                let mut diff = h.diff.clone();
                diff.item = Some(id.clone());
                return Some(self.open_history(
                    Subject::Item(id.clone()),
                    Some(id),
                    diff,
                    true,
                    false,
                ));
            }
            _ => {}
        }
        if let Some(action) = diff_key(&mut h.diff, &mut self.rendered, &mut self.status, key) {
            return Some(action);
        }
        match h.pane {
            LogPane::Log => match key.code {
                KeyCode::Up | KeyCode::Char('k') => return Some(self.move_head(-1, false)),
                KeyCode::Down | KeyCode::Char('j') => return Some(self.move_head(1, false)),
                KeyCode::PageUp => return Some(self.move_head(-page, false)),
                KeyCode::PageDown => {
                    // Never past the commits read: the next step down reads more.
                    let last = h.log.rows.len().saturating_sub(1);
                    let by = (last.saturating_sub(h.log.selected) as isize).min(page);
                    return Some(self.move_head(by, false));
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    let by = -(h.log.selected as isize);
                    return Some(self.move_head(by, false));
                }
                KeyCode::End | KeyCode::Char('G') => {
                    let last = h.log.rows.len().saturating_sub(1);
                    let by = last.saturating_sub(h.log.selected) as isize;
                    return Some(self.move_head(by, false));
                }
                KeyCode::Enter => h.pane = LogPane::Diff,
                _ => {}
            },
            LogPane::Commit => {
                let n = h.diff.result.as_ref().map_or(0, |r| r.items.len());
                let to = match key.code {
                    KeyCode::Up | KeyCode::Char('k') => Some(h.item_sel.saturating_sub(1)),
                    KeyCode::Down | KeyCode::Char('j') => Some(h.item_sel + 1),
                    KeyCode::PageUp => Some(h.item_sel.saturating_sub(page as usize)),
                    KeyCode::PageDown => Some(h.item_sel + page as usize),
                    KeyCode::Home | KeyCode::Char('g') => Some(0),
                    KeyCode::End | KeyCode::Char('G') => Some(usize::MAX),
                    _ => None,
                };
                if let Some(to) = to {
                    h.item_sel = to.min(n.saturating_sub(1));
                    h.diff.scroll_to_item(h.item_sel);
                    return Some(Action::None);
                }
                if key.code == KeyCode::Enter {
                    return Some(self.go_to_compared());
                }
            }
            LogPane::Diff => {
                diff_scroll_key(&mut h.diff, key);
            }
        }
        // Keys of browsing that move the focus or change the tree do nothing here:
        // neither is shown.
        none_or_swallow(key)
    }

    /// Go to the item selected in the commit pane, in the Browse perspective.
    fn go_to_compared(&mut self) -> Action {
        let Some(h) = &self.hist else {
            return Action::None;
        };
        let Some(d) = h.diff.result.as_ref().and_then(|r| r.items.get(h.item_sel)) else {
            self.status = "no item to go to".into();
            return Action::None;
        };
        let (id, name) = (
            d.item.id.clone(),
            d.item
                .key
                .clone()
                .unwrap_or_else(|| d.item.short_id.clone()),
        );
        match self.by_id(&id) {
            Some(r) => {
                self.set_focus_ref(r, true);
                self.set_perspective(Perspective::Browse)
            }
            None => {
                self.status = format!("{name} is not in the project any more");
                Action::None
            }
        }
    }

    /// Open the Review perspective (`4`): the links to review, as they were left when it
    /// was open before, else from the first.
    fn open_review(&mut self) -> Action {
        if !self.reviews_links() {
            self.status = NO_REVIEW.into();
            return Action::None;
        }
        self.perspective = Perspective::Review;
        // As the Log: the list stays hidden where the tree is (under 120 columns at start).
        let list = self.tree.visible;
        // The focused item's link (SW-TUI-15).
        let want = self.focused_id();
        match &mut self.rev {
            Some(r) => {
                if r.loading {
                    r.want = want;
                } else if let Some(id) = want {
                    r.select_item(&id);
                }
                r.pane = if list {
                    super::review::Pane::List
                } else {
                    super::review::Pane::Item
                };
                self.follow_review();
                if self.review().is_some_and(ReviewView::pending) {
                    return Action::Load;
                }
                Action::None
            }
            None => {
                let mut r = ReviewView::new();
                r.want = want;
                if !list {
                    r.pane = super::review::Pane::Item;
                }
                self.rev = Some(r);
                self.status = "reading links to review…".into();
                Action::Load
            }
        }
    }

    /// Keys of the Review perspective: `None` for keys it leaves to browsing.
    fn review_key(&mut self, key: KeyEvent) -> Option<Action> {
        use super::review::Pane as RevPane;
        let visible = self.tree.visible;
        let r = self.rev.as_mut()?;
        let page = 10;
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                let mut order = vec![RevPane::Item, RevPane::Diff];
                if visible {
                    order.insert(0, RevPane::List);
                }
                let at = order.iter().position(|p| *p == r.pane).unwrap_or(0);
                let n = order.len();
                let next = if key.code == KeyCode::Tab {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                r.pane = order[next];
                return Some(Action::None);
            }
            KeyCode::Char('t') => {
                self.tree.visible = !visible;
                r.pane = match (visible, r.pane) {
                    (true, RevPane::List) => RevPane::Item,
                    (true, pane) => pane,
                    (false, _) => RevPane::List,
                };
                return Some(Action::None);
            }
            KeyCode::Char('R') => return Some(self.review_one()),
            KeyCode::Enter => return Some(self.go_to_reviewed()),
            KeyCode::Char('d') => return Some(self.review_log()),
            // The text rendered or plain, in the item pane, the target and the diff.
            KeyCode::Char('v') if r.diff.is_none() => {
                self.rendered = !self.rendered;
                self.status = if self.rendered {
                    "text: rendered"
                } else {
                    "text: plain"
                }
                .into();
                return Some(Action::None);
            }
            _ => {}
        }
        match &mut r.diff {
            Some(d) => {
                if let Some(action) = diff_key(d, &mut self.rendered, &mut self.status, key) {
                    return Some(action);
                }
            }
            None => {
                if let KeyCode::Char('s' | 'n' | 'N') = key.code {
                    let r = self.rev.as_ref()?;
                    self.status = match r.no_diff_reason() {
                        Some(_) => "no change to compare: the target is shown as it is now".into(),
                        None => "no link selected".into(),
                    };
                    return Some(Action::None);
                }
            }
        }
        let r = self.rev.as_mut()?;
        let step = match (r.pane, key.code) {
            (RevPane::List, KeyCode::Up | KeyCode::Char('k')) => Some(-1),
            (RevPane::List, KeyCode::Down | KeyCode::Char('j')) => Some(1),
            (RevPane::List, KeyCode::PageUp) => Some(-page),
            (RevPane::List, KeyCode::PageDown) => Some(page),
            (RevPane::List, KeyCode::Home | KeyCode::Char('g')) => Some(-(r.rows.len() as isize)),
            (RevPane::List, KeyCode::End | KeyCode::Char('G')) => Some(r.rows.len() as isize),
            _ => None,
        };
        if let Some(by) = step {
            if r.step(by) {
                self.follow_review();
                return Some(Action::Load);
            }
            return Some(Action::None);
        }
        let (scroll, max) = match (r.pane, &mut r.diff) {
            (RevPane::Diff, Some(d)) => {
                diff_scroll_key(d, key);
                return none_or_swallow(key);
            }
            (RevPane::Diff, None) => (&mut r.target_scroll, r.target_max.get()),
            _ => (&mut r.item_scroll, r.item_max.get()),
        };
        if r.pane != RevPane::List {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => *scroll = (*scroll).min(max).saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1).min(max),
                KeyCode::PageUp => *scroll = (*scroll).min(max).saturating_sub(page as u16),
                KeyCode::PageDown => *scroll = scroll.saturating_add(page as u16).min(max),
                KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                KeyCode::End | KeyCode::Char('G') => *scroll = max,
                _ => {}
            }
        }
        none_or_swallow(key)
    }

    /// Mark the selected link reviewed (`R`), as `tyr review ITEM --to TARGET --link TYPE`
    /// does, and move to the next one.
    fn review_one(&mut self) -> Action {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return Action::None;
        }
        let Some(r) = &self.rev else {
            return Action::None;
        };
        let Some(l) = r.current().cloned() else {
            self.status = "nothing to review".into();
            return Action::None;
        };
        let before = r.links.len();
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![l.item.id.clone()],
            link_type: Some(l.link_type.clone()),
            to: Some(l.target.id.clone()),
            list: false,
        };
        let done = self.locked(|app| {
            tyr_core::api::review::run(&mut app.ws, &args).map_err(anyhow::Error::from)
        });
        let what = format!(
            "{} {} → {}",
            super::review::name(&l.item),
            l.link_type,
            super::review::name(&l.target)
        );
        let msg = match done {
            Ok(d) => with_findings(
                match before.saturating_sub(d.links.len()) {
                    0 => format!("reviewed {what}; nothing left to review"),
                    1 => format!("reviewed {what}; 1 left"),
                    n => format!("reviewed {what}; {n} left"),
                },
                &d.findings,
            ),
            Err(e) => format!("{what}: {e:#}"),
        };
        self.status = self.after_write(msg);
        Action::Load
    }

    /// Go to the item the selected link is written in, in the Browse perspective (`Enter`).
    fn go_to_reviewed(&mut self) -> Action {
        let Some(l) = self.rev.as_ref().and_then(|r| r.current()) else {
            self.status = "no link selected".into();
            return Action::None;
        };
        let (id, name) = (l.item.id.clone(), super::review::name(&l.item));
        match self.by_id(&id) {
            Some(r) => {
                self.set_focus_ref(r, true);
                self.set_perspective(Perspective::Browse)
            }
            None => {
                self.status = format!("{name} is not in the project any more");
                Action::None
            }
        }
    }

    /// The selected link's target in the Log perspective (`d`), with the version it was
    /// reviewed against marked, when that is known. A target of another project has its
    /// history there, when it has one (`review --list` says whether: `history`), whatever
    /// this project's version control.
    fn review_log(&mut self) -> Action {
        let Some(l) = self.rev.as_ref().and_then(|r| r.current()).cloned() else {
            self.status = "no link selected".into();
            return Action::None;
        };
        if let Some(f) = self.by_id(&l.target.id).filter(|f| !f.is_local()) {
            self.status = match l.history {
                Some(true) => self.elsewhere(f),
                // As the core reads it: not known to have one.
                _ => {
                    let sum = self.ws.summary_ref(f);
                    format!(
                        "{} has no history: project {} has no version control",
                        sum.key.unwrap_or(sum.short_id),
                        sum.project.unwrap_or_default()
                    )
                }
            };
            return Action::None;
        }
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        let id = l.target.id.clone();
        let (versions, match_rows) = match &l.reviewed_version {
            Some(c) => (
                Versions::Range {
                    base: c.id.clone(),
                    head: None,
                },
                true,
            ),
            None => (Versions::WorkingTree, false),
        };
        let diff = DiffView::new(Some(id.clone()), versions);
        self.open_history(Subject::Item(id.clone()), Some(id), diff, match_rows, false)
    }

    /// Show `p` in the left pane, and make it the active pane.
    pub fn set_perspective(&mut self, p: Perspective) -> Action {
        if p == Perspective::Search {
            self.enter_search();
            return Action::None;
        }
        if self.perspective == Perspective::Search {
            self.leave_search();
        }
        if p == Perspective::Impact && self.impact.is_none() {
            self.status = NO_VCS.into();
            return Action::None;
        }
        if p == Perspective::Log {
            return self.open_log();
        }
        if p == Perspective::Review {
            return self.open_review();
        }
        // Check and Impact select the focused item's row (SW-TUI-15): the selected one when
        // it is the item's, else its first; with none they keep the row selected last and
        // focus its item, so that the row selected and the item shown never differ.
        let focus = self.focus.filter(|f| f.is_local()).map(|f| f.item);
        self.perspective = p;
        self.tree.visible = true;
        self.pane = Pane::Tree;
        match p {
            Perspective::Search => unreachable!("shown by enter_search"),
            Perspective::Document => {
                // The document holding the focused item, scrolled to it.
                self.pane = Pane::Doc;
                if let Some(d) = &mut self.doc {
                    d.shown = None;
                }
                self.sync_doc();
            }
            Perspective::Browse => {
                self.tree.rebuild(&self.ws);
                if let Some(f) = self.focus {
                    self.tree.reveal(&self.ws, f);
                }
            }
            Perspective::Impact => {
                if let Some(r) = &self.impact
                    && let Some(e) = &r.error
                {
                    self.status = e.clone();
                }
                if let Some(r) = &mut self.impact {
                    let of_focus = |row: Option<&super::impact::Row>| {
                        focus.is_some()
                            && matches!(row, Some(super::impact::Row::Item { local, .. }) if *local == focus)
                    };
                    if !of_focus(r.rows.get(r.selected))
                        && let Some(row) = (0..r.rows.len()).find(|&k| of_focus(r.rows.get(k)))
                    {
                        r.selected = row;
                    }
                }
                self.follow_impact();
            }
            Perspective::Check => {
                if self.check.options.coverage {
                    self.status = self.check.coverage_summary();
                } else if self.check.problems.is_empty() {
                    self.status = "no problems: check finds nothing".into();
                } else if let Some(h) = &self.check.hint {
                    // Where to look further down, as `tyr check` ends with it.
                    self.status = h.clone();
                }
                let rows = self.check.rows();
                let focus = self.focus;
                let of_focus = |r: usize| focus.is_some() && self.check.row_item(&rows, r) == focus;
                if !of_focus(self.check_sel)
                    && let Some(row) = (0..rows.len()).find(|&r| of_focus(r))
                {
                    self.check_sel = row;
                }
                self.check_sel = Self::problem_row(&rows, self.check_sel, true).unwrap_or(0);
                self.follow_check();
            }
            Perspective::Log | Perspective::Review => {}
        }
        Action::None
    }

    /// Keys of the Check pane. Returns false for keys it does not use.
    fn check_key(&mut self, key: KeyEvent) -> bool {
        let rows = self.check.rows();
        let last = rows.len().saturating_sub(1);
        // Headings are passed over: the selection is always on a problem.
        let (to, down) = match key.code {
            KeyCode::Up | KeyCode::Char('k') => (self.check_sel.saturating_sub(1), false),
            KeyCode::Down | KeyCode::Char('j') => ((self.check_sel + 1).min(last), true),
            KeyCode::PageUp => (self.check_sel.saturating_sub(10), false),
            KeyCode::PageDown => ((self.check_sel + 10).min(last), true),
            KeyCode::Home | KeyCode::Char('g') => (0, true),
            KeyCode::End | KeyCode::Char('G') => (last, false),
            // To the item's links, to fix what is missing.
            KeyCode::Enter => {
                self.pane = Pane::Lists;
                return true;
            }
            _ => return false,
        };
        self.check_sel = Self::problem_row(&rows, to, down).unwrap_or(self.check_sel);
        self.follow_check();
        true
    }

    /// The problem row at `k`, else the nearest one in the direction moved, else the other.
    fn problem_row(rows: &[check::Row], k: usize, down: bool) -> Option<usize> {
        let forward = (k..rows.len()).find(|&r| Check::is_problem(rows, r));
        let back = (0..=k.min(rows.len().saturating_sub(1)))
            .rev()
            .find(|&r| Check::is_problem(rows, r));
        if down {
            forward.or(back)
        } else {
            back.or(forward)
        }
    }

    /// Whether the model names a version control system.
    pub fn has_vcs(&self) -> bool {
        self.ws.project().model.vcs.is_some()
    }

    /// Keys of the Impact pane: `None` for keys it does not use, else what to do.
    fn impact_key(&mut self, key: KeyEvent) -> Option<Action> {
        let r = self.impact.as_mut()?;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => r.step(-1),
            KeyCode::Down | KeyCode::Char('j') => r.step(1),
            KeyCode::PageUp => r.step(-10),
            KeyCode::PageDown => r.step(10),
            KeyCode::Home | KeyCode::Char('g') => r.step(-(r.rows.len() as isize)),
            KeyCode::End | KeyCode::Char('G') => r.step(r.rows.len() as isize),
            KeyCode::Enter => {
                self.pane = Pane::Lists;
                return Some(Action::None);
            }
            // What changed in the selected item since the base.
            KeyCode::Char('d') => {
                let Some((item, _)) = r.current() else {
                    self.status = "no item selected".into();
                    return Some(Action::None);
                };
                let versions = match &r.base {
                    Some(b) => Versions::Range {
                        base: b.clone(),
                        head: None,
                    },
                    None => Versions::WorkingTree,
                };
                let id = item.id.clone();
                let v = DiffView::new(Some(id.clone()), versions);
                return Some(self.open_history(
                    Subject::Item(id.clone()),
                    Some(id),
                    v,
                    true,
                    false,
                ));
            }
            // Compare with another version.
            // Pick the version to compare with from the log.
            KeyCode::Char('b') => {
                self.status = "reading history…".into();
                self.mode = Mode::BasePicker(Picker::new(BASE_TITLE, Vec::new()));
                return Some(Action::Load);
            }
            _ => return None,
        }
        self.follow_impact();
        Some(Action::None)
    }

    /// The versions the Impact can compare with: the last commit, the commits that changed
    /// items in its scope (newest first), and a way to type one; the current one marked
    /// and selected.
    fn base_options(&self) -> tyr_core::Result<Picker> {
        let log = tyr_core::api::history::log(
            &self.ws,
            &tyr_core::api::history::LogArgs {
                paths: self.scope_paths.clone(),
                limit: Some(BASE_COMMITS),
                ..Default::default()
            },
        )?;
        let base = self.impact.as_ref().and_then(|r| r.base.clone());
        let is_base = |id: &str| match &base {
            None => id.is_empty(),
            Some(b) => !id.is_empty() && (id.starts_with(b.as_str()) || b.starts_with(id)),
        };
        let mark = |now: bool| if now { "● " } else { "  " };
        let now = |now: bool| if now { "  (now)" } else { "" };
        let mut options = vec![Opt {
            label: format!(
                "{}the last commit{}",
                mark(base.is_none()),
                now(base.is_none())
            ),
            search: "the last commit".into(),
            value: String::new(),
        }];
        for c in &log.commits {
            let id = &c.commit.id[..c.commit.id.len().min(8)];
            let date = &c.commit.date[..c.commit.date.len().min(10)];
            let n = c.changed.len();
            let here = is_base(&c.commit.id);
            let text = format!(
                "{id}  {date}  {}  {}  {n} item{}",
                c.commit.summary,
                c.commit.author,
                if n == 1 { "" } else { "s" }
            );
            options.push(Opt {
                label: format!("{}{text}{}", mark(here), now(here)),
                search: text,
                value: id.to_string(),
            });
        }
        options.push(Opt {
            label: "  Type a branch, tag or commit…".into(),
            search: "type a branch tag or commit".into(),
            value: TYPE_BASE.into(),
        });
        let mut p = Picker::new(BASE_TITLE, options);
        if let Some(k) = p.options.iter().position(|o| o.label.starts_with('●')) {
            p.selected = p.filtered.iter().position(|&i| i == k).unwrap_or(0);
        }
        Ok(p)
    }

    /// Use the version chosen in the base picker.
    fn choose_base(&mut self, value: &str) {
        if value == TYPE_BASE {
            self.type_base();
            return;
        }
        let base = Some(value.to_string()).filter(|v| !v.is_empty());
        self.status = match self.set_impact_base(base) {
            Ok(msg) => msg,
            Err(e) => format!("error: {e:#}"),
        };
    }

    /// Ask for a version to compare with, typed in.
    fn type_base(&mut self) {
        let w = Wizard {
            kind: WizardKind::ImpactBase,
            origin: String::new(),
            answers: Vec::new(),
            prompt: Prompt::Input(Input {
                title: "Impact: changes since".into(),
                hint: "a branch, tag or commit; empty: the last commit".into(),
                value: self
                    .impact
                    .as_ref()
                    .and_then(|r| r.base.clone())
                    .unwrap_or_default(),
            }),
        };
        self.mode = Mode::Wizard(w);
    }

    /// Compare the Impact with `base` (the last commit when `None`). On failure the
    /// Impact stays as it was.
    fn set_impact_base(&mut self, base: Option<String>) -> Result<String> {
        let r = Impact::compute(&self.ws, base.clone(), &self.scope_paths);
        if let Some(e) = &r.error {
            anyhow::bail!("{e}");
        }
        let n = r.changes();
        self.impact = Some(r);
        self.follow_impact();
        Ok(format!(
            "{n} item{} changed since {}",
            if n == 1 { "" } else { "s" },
            base.as_deref().unwrap_or("the last commit")
        ))
    }

    /// Focus the item of the selected Impact row, when the project has it.
    fn follow_impact(&mut self) {
        if let Some((_, Some(i))) = self.impact.as_ref().and_then(|r| r.current())
            && self.focus != Some(ItemRef::local(i))
        {
            self.focus_only(ItemRef::local(i), false);
        }
    }

    /// The walk of what a scan reads, with when each last changed, for this project and
    /// each external one loaded with it ([`DiskState::walk`]): a new, changed or removed
    /// file shows in it, with or without items so far.
    fn disk_state(&self) -> DiskState {
        DiskState::walk(self.ws.snapshot())
    }

    /// The files as they are now, when they changed since the last scan: a look at the
    /// model, the directories and the files with tags, or a walk through the whole tree
    /// when `walk` says so, `walk_every` passed since the last, or the look found a
    /// directory changed (ADR 0030).
    fn disk_now(&mut self, walk: bool) -> Option<DiskState> {
        let walk = walk || self.walked.elapsed() >= self.walk_every;
        let looked = if walk {
            None
        } else {
            let now = self.disk.look(&|_| false)?;
            let c = self.disk.changes(&now);
            (!c.walk && !c.model).then_some(now)
        };
        let now = looked.unwrap_or_else(|| {
            self.walked = std::time::Instant::now();
            self.disk_state()
        });
        (!now.same(&self.disk)).then_some(now)
    }

    /// Find the files version control changes on a commit, and note when each last
    /// changed. The model may have gained or lost its version control since the last scan.
    fn watch_history(&mut self) {
        let snap = self.ws.snapshot();
        let mut paths: Vec<PathBuf> = snap
            .world()
            .members
            .iter()
            .flatten()
            .flat_map(|m| tyr_core::vcs::watch_paths_of(&m.project.model))
            .collect();
        paths.sort();
        paths.dedup();
        self.vcs_disk = tyr_core::vcs::watch_state(&paths);
        self.vcs_paths = paths;
    }

    /// Compute Impact again (its base is HEAD unless one was chosen); without version
    /// control there is none.
    fn recompute_impact(&mut self) {
        self.impact = self.has_vcs().then(|| {
            let old = self.impact.as_ref();
            let base = old.and_then(|r| r.base.clone());
            let mut r = Impact::compute(&self.ws, base, &self.scope_paths);
            // Keep the selection where it was, when that is still an item.
            if let Some(sel) = old.map(|o| o.selected)
                && matches!(r.rows.get(sel), Some(super::impact::Row::Item { .. }))
            {
                r.selected = sel;
            }
            r
        });
        if self.impact.is_none() && self.perspective == Perspective::Impact {
            self.perspective = Perspective::Browse;
        }
    }

    /// The history changed (a commit, checkout or pull) while no item file did: Impact,
    /// the Log, its diff and the links to review are read again. Unless a dialog is open
    /// or nothing has version control; true when it read them.
    pub fn history_changed(&mut self) -> bool {
        if !self.may_rescan() || self.vcs_paths.is_empty() {
            return false;
        }
        self.vcs_disk = tyr_core::vcs::watch_state(&self.vcs_paths);
        self.recompute_impact();
        if matches!(self.quick, Some(Quick::Changed)) {
            let _ = self.refilter();
        }
        if let Some(h) = &mut self.hist {
            h.log.loading = true;
            h.diff.loading = true;
        }
        if let Some(r) = &mut self.rev {
            r.loading = true;
        }
        self.status = "history changed: read again".into();
        true
    }

    /// Take the project's write lock for a write (ADR 0022), and rescan first when another
    /// program changed files since the last scan, so the write sees them: after a walk,
    /// not a look, so that a file without tags rewritten in place to hold a key is read
    /// before a key is allocated (ADR 0030). A file whose stamp was racy at the last scan
    /// is read again, though its stamp is the same.
    ///
    /// The lock is waited for on the UI thread, so for at most `lock_wait` ([`WAIT`]; less when
    /// `TYR_LOCK_WAIT` says so): a writer still
    /// waiting after [`tyr_core::lock::NOTICE`] says whom it waits for in the status line
    /// at once, and one still waiting at the limit fails, naming the holder.
    fn write_lock(&mut self) -> Result<tyr_core::lock::WriteLock> {
        self.said = None;
        let root = self.ws.project().model.root.clone();
        let told = std::cell::Cell::new(false);
        let on_screen = self.on_screen;
        // Never longer, whatever `TYR_LOCK_WAIT` says: the UI would freeze.
        let limit = self.lock_wait.min(tyr_core::lock::limit(self.lock_wait));
        let lock = tyr_core::lock::WriteLock::wait(&root, limit, &|h| {
            if on_screen {
                super::say_now(&h.waiting());
            }
            told.set(true);
        });
        self.repaint |= told.get();
        let lock = lock?;
        self.walked = std::time::Instant::now();
        let now = self.disk_state();
        let changes = self.disk.changes_for_write(&now);
        if !changes.is_empty()
            && let Some(said) = self.reread(true, Reread::Changed(now, changes))?
        {
            self.status = said.clone();
            self.said = Some(said);
        }
        // Read again after the write: what it writes from here.
        self.ws.writes_from_here();
        self.write_from = Some(tyr_core::edit::mark());
        Ok(lock)
    }

    /// Run the write `op` under the write lock, and read back what it wrote before the lock
    /// is let go, also after a failed one (it may have written before failing): a write
    /// of another landing after it is then read as theirs, not yours.
    fn locked<T>(&mut self, op: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let _lock = self.write_lock()?;
        // The edit takes the parse of a file it wrote before, while the file holds it.
        let offered = self.ws.offer_parses();
        let done = op(self);
        drop(offered);
        let read = self.reload_unread();
        done.and_then(|d| read.map(|()| d))
    }

    /// The status line of a write that says `msg`: the changes made outside that its lock
    /// found follow, so that its own message does not hide them.
    fn after_write(&mut self, msg: String) -> String {
        match self.said.take() {
            Some(said) => format!("{msg} · {said}"),
            None => msg,
        }
    }

    /// Rescan when files changed on disk since the last scan, unless a dialog is open;
    /// when only the history changed (a commit), read what depends on it again
    /// ([`App::history_changed`]). True when it did either. A look, or a walk when one is
    /// due ([`App::disk_now`]).
    pub fn files_changed(&mut self) -> bool {
        self.files_changed_by(false)
    }

    /// [`App::files_changed`]; `walk`: walk the tree in any case (the server said that
    /// something changed, maybe a file without tags so far).
    pub fn files_changed_by(&mut self, walk: bool) -> bool {
        if !self.may_rescan() {
            return false;
        }
        let Some(now) = self.disk_now(walk) else {
            // What the server reported was read already (a write's rescan, `r`): its
            // items are not to be put down to the agent later.
            self.activity.expected_read();
            return tyr_core::vcs::watch_state(&self.vcs_paths) != self.vcs_disk
                && self.history_changed();
        };
        let changes = self.disk.changes(&now);
        match self.reread(true, Reread::Changed(now, changes)) {
            Ok(said) => {
                self.status = said.unwrap_or_else(|| "files changed on disk: rescanned".into())
            }
            Err(e) => self.status = format!("rescan failed: {e:#}"),
        }
        true
    }

    /// Whether a rescan may come now: no dialog is open, or only the list of changes,
    /// which shows them as they come.
    pub fn may_rescan(&self) -> bool {
        matches!(self.mode, Mode::Browse | Mode::Activity(_))
    }

    /// After a key or a click: the item focused now, if another than `before`, was looked
    /// at, and loses its mark of a change. A rescan keeping the focus is no look.
    fn looked_at(&mut self, before: Option<String>) {
        if let Some(f) = self.focus.filter(|f| f.is_local()) {
            let id = self.ws.item_ref(f).id.clone();
            if before.as_ref() != Some(&id) {
                self.activity.looked_at(&id);
            }
        }
    }

    /// Focus the item of the selected Check row, when it has one.
    fn follow_check(&mut self) {
        let rows = self.check.rows();
        if let Some(r) = self.check.row_item(&rows, self.check_sel)
            && self.focus != Some(r)
        {
            self.focus_only(r, false);
        }
    }

    /// The focused item's links: its url fields, by name, in the order of the model.
    pub fn links(&self) -> Vec<(String, WebLink)> {
        let Some(f) = self.focus else {
            return Vec::new();
        };
        self.ws
            .item_ref(f)
            .fields
            .iter()
            .filter_map(|(name, v)| WebLink::from_json(v).map(|l| (name.clone(), l)))
            .collect()
    }

    /// Follow a reference instead of opening it in a browser: `tyr:ID` (or
    /// `tyr:PROJECT:ID`) focuses the item, `tyr-file:PATH` opens the document in the
    /// Document perspective. Other actions pass.
    pub fn follow(&mut self, a: Action) -> Action {
        let Action::Open(url) = &a else { return a };
        // The document that holds the item, opened on it.
        if let Some(target) = url.strip_prefix("tyr-home:tyr:") {
            match self.ws.resolve_any(target) {
                Ok(r) => {
                    let file = self.ws.item_ref(r).file.clone();
                    if self.open_doc(r.project, &file) {
                        self.focus_only(r, true);
                        if let Some(d) = &mut self.doc {
                            d.shown = None;
                        }
                    }
                }
                Err(e) => self.status = e.message,
            }
            return Action::None;
        }
        if let Some(target) = url.strip_prefix("tyr:") {
            match self.ws.resolve_any(target) {
                Ok(r) => self.set_focus_ref(r, true),
                Err(e) => self.status = e.message,
            }
            return Action::None;
        }
        if let Some(file) = url.strip_prefix("tyr-file:") {
            let file = file.to_string();
            if self.perspective != Perspective::Document {
                self.set_perspective(Perspective::Document);
            }
            if !self.open_doc(0, &file) {
                return Action::None;
            }
            // The item stays in focus where the document lists it.
            let stops = self.doc_stops();
            match self.focus.filter(|f| stops.contains(f)) {
                Some(_) => {
                    if let Some(d) = &mut self.doc {
                        d.shown = None;
                    }
                }
                None => {
                    if let Some(r) = stops.first().copied() {
                        self.focus_only(r, true);
                    }
                }
            }
            return Action::None;
        }
        a
    }

    /// The focused item's references, as links: `ref → NAME` for each it writes, `ref ←
    /// WHERE` for each that names it; with the address [`Self::follow`] goes to.
    pub fn ref_links(&self) -> Vec<(String, String)> {
        let Some(f) = self.focus else {
            return Vec::new();
        };
        let snap = self.ws.snapshot();
        let w = snap.world();
        let Some(m) = w.member(f.project) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for r in tyr_core::refs::refs_in(m.project, f.item) {
            let target = tyr_core::refs::target_in(&w, f.project, &r.target, r.project.as_deref());
            out.push(match target {
                tyr_core::refs::Target::Found { item, .. } => (
                    format!(
                        "ref → {}",
                        tyr_core::refs::label(&w, item, tyr_core::refs::Show::KeyTitle)
                    ),
                    tyr_core::refs::address(&w, item),
                ),
                _ => (
                    format!(
                        "ref → {}",
                        tyr_core::refs::broken(&r.target, r.project.as_deref())
                    ),
                    String::new(),
                ),
            });
        }
        for r in tyr_core::refs::referrers(&w, f) {
            let at = format!("{}:{}", r.file, r.line);
            out.push(match r.item {
                Some(i) => {
                    let host = ItemRef::local(i);
                    (
                        format!(
                            "ref ← {}",
                            tyr_core::refs::label(&w, host, tyr_core::refs::Show::KeyTitle)
                        ),
                        tyr_core::refs::address(&w, host),
                    )
                }
                None => (format!("ref ← {at}"), format!("tyr-file:{}", r.file)),
            });
        }
        // Lists whose query finds it.
        for q in tyr_core::refs::listing_queries(&w, f) {
            out.push(match q.item {
                Some(i) => {
                    let host = ItemRef::local(i);
                    (
                        format!(
                            "query ← {}",
                            tyr_core::refs::label(&w, host, tyr_core::refs::Show::KeyTitle)
                        ),
                        tyr_core::refs::address(&w, host),
                    )
                }
                None => (
                    format!("query ← {}:{}", q.file, q.line),
                    format!("tyr-file:{}", q.file),
                ),
            });
        }
        out
    }

    /// The references `u` goes to from the focused item: what it refers to and what refers to it, and,
    /// for an item the open document lists, the document that holds it.
    pub fn references(&self) -> Vec<(String, String)> {
        let Some(f) = self.focus else {
            return Vec::new();
        };
        let mut out: Vec<(String, String)> = Vec::new();
        if self.perspective == Perspective::Document
            && let Some(d) = &self.doc
        {
            let it = self.ws.item_ref(f);
            if d.project != f.project || d.doc.file != it.file {
                let name = self.ws.summary_ref(f);
                let name = name.key.unwrap_or(name.short_id);
                let snap = self.ws.snapshot();
                out.push((
                    format!("{name} is held in {}:{}", it.file, it.line),
                    format!("tyr-home:{}", tyr_core::refs::address(&snap.world(), f)),
                ));
            }
        }
        // The document open already is no place to go.
        let here = (self.perspective == Perspective::Document)
            .then(|| {
                self.doc
                    .as_ref()
                    .map(|d| format!("tyr-file:{}", d.doc.file))
            })
            .flatten();
        out.extend(
            self.ref_links()
                .into_iter()
                .filter(|(_, url)| !url.is_empty() && Some(url) != here.as_ref()),
        );
        out
    }

    /// `u`: open the focused item's web link or go to its reference, or pick one of several.
    /// The focused item's autolinks (ADR 0031): in its text, then in its fields of several
    /// lines, each address once, as (label, address).
    pub fn autolinks(&self) -> Vec<(String, String)> {
        let Some(f) = self.focus else {
            return Vec::new();
        };
        let snap = self.ws.snapshot();
        let mut out: Vec<(String, String)> = Vec::new();
        for l in tyr_core::refs::item_autolinks(&snap.world(), f) {
            if !out.iter().any(|(_, u)| *u == l.url) {
                out.push((format!("autolink → {}  {}", l.text, l.url), l.url));
            }
        }
        out
    }

    fn open_link(&mut self) -> Action {
        let links = self.links();
        let auto = self.autolinks();
        let refs = self.references();
        let options: Vec<Opt> = (links.iter())
            .map(|(name, l)| (format!("{name}: {}  {}", l.title, l.url), l.url.clone()))
            .chain(auto)
            .chain(refs)
            .map(|(label, value)| Opt {
                search: label.clone(),
                label,
                value,
            })
            .collect();
        match options.as_slice() {
            [] => {
                self.status = "this item has no web links, autolinks or references".into();
                Action::None
            }
            [one] => Action::Open(one.value.clone()),
            _ => {
                self.mode =
                    Mode::LinkPicker(Picker::new("Open a link or go to a reference", options));
                Action::None
            }
        }
    }

    /// A mouse click or wheel turn, by where things were drawn last.
    pub fn handle_mouse(&mut self, ev: MouseEvent) -> Action {
        let (before, depth) = (self.perspective, self.back.len());
        let focused = self.focused_id();
        let a = self.handle_mouse_inner(ev);
        self.left_perspective(before, depth);
        let a = self.follow(a);
        self.sync_doc();
        self.looked_at(focused);
        self.sync_search();
        a
    }

    fn handle_mouse_inner(&mut self, ev: MouseEvent) -> Action {
        if !self.mouse || !matches!(self.mode, Mode::Browse) {
            return Action::None;
        }
        if self.perspective == Perspective::Search && self.search_mouse(ev) {
            return Action::None;
        }
        let at = Position::new(ev.column, ev.row);
        let hits = self.hits.borrow().clone();
        let row_in = |r: Option<(Rect, usize)>| {
            r.filter(|(rect, _)| rect.contains(at))
                .map(|(rect, offset)| offset + (at.y - rect.y) as usize)
        };
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.status.clear();
                if let Some((_, p)) = hits.tabs.iter().find(|(r, _)| r.contains(at)) {
                    if *p != self.perspective {
                        return self.set_perspective(*p);
                    }
                } else if let Some((_, url)) = hits.links.iter().find(|(r, _)| r.contains(at)) {
                    return Action::Open(url.clone());
                } else if let Some(row) = row_in(hits.doc) {
                    self.click_doc(row, &hits.doc_items);
                } else if let Some(row) = row_in(hits.commit) {
                    if let Some(h) = &mut self.hist {
                        h.pane = super::log::Pane::Commit;
                        let n = h.diff.result.as_ref().map_or(0, |r| r.items.len());
                        if row < n {
                            h.item_sel = row;
                            h.diff.scroll_to_item(row);
                        }
                    }
                } else if hits.diff.is_some_and(|r| r.contains(at)) {
                    if let Some(h) = &mut self.hist {
                        h.pane = super::log::Pane::Diff;
                    }
                } else if let Some(row) = row_in(hits.left) {
                    self.click_left(row);
                } else if let Some(row) = row_in(hits.up) {
                    self.click_list(Side::Up, row);
                } else if let Some(row) = row_in(hits.down) {
                    self.click_list(Side::Down, row);
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = ev.kind == MouseEventKind::ScrollUp;
                if self.perspective == Perspective::Log
                    && let Some(h) = &mut self.hist
                {
                    use super::log::Pane as LogPane;
                    let over = |r: Option<(Rect, usize)>| r.is_some_and(|(r, _)| r.contains(at));
                    let pane = if hits.diff.is_some_and(|r| r.contains(at)) {
                        LogPane::Diff
                    } else if over(hits.commit) {
                        LogPane::Commit
                    } else if over(hits.left) {
                        LogPane::Log
                    } else {
                        return Action::None;
                    };
                    h.pane = pane;
                    if pane == LogPane::Diff {
                        h.diff.scroll_by(if up { -3 } else { 3 });
                        return Action::None;
                    }
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    return self.browse_key(KeyEvent::new(k, KeyModifiers::NONE));
                }
                if self.perspective == Perspective::Review
                    && let Some(r) = &mut self.rev
                {
                    use super::review::Pane as RevPane;
                    let pane = if hits.diff.is_some_and(|r| r.contains(at)) {
                        RevPane::Diff
                    } else if hits.text.is_some_and(|r| r.contains(at)) {
                        RevPane::Item
                    } else if hits.left.is_some_and(|(r, _)| r.contains(at)) {
                        RevPane::List
                    } else {
                        return Action::None;
                    };
                    r.pane = pane;
                    if let (RevPane::Diff, Some(d)) = (pane, &mut r.diff) {
                        d.scroll_by(if up { -3 } else { 3 });
                        return Action::None;
                    }
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    let key = KeyEvent::new(k, KeyModifiers::NONE);
                    if pane == RevPane::List {
                        return self.browse_key(key);
                    }
                    for _ in 0..3 {
                        self.browse_key(key);
                    }
                    return Action::None;
                }
                if hits.doc.is_some_and(|(r, _)| r.contains(at)) {
                    self.scroll_doc(if up { -3 } else { 3 });
                    return Action::None;
                }
                if hits.text.is_some_and(|r| r.contains(at)) {
                    self.scroll = if up {
                        self.scroll.min(self.text_max.get()).saturating_sub(3)
                    } else {
                        self.scroll.saturating_add(3).min(self.text_max.get())
                    };
                    return Action::None;
                }
                let target = if hits.left.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Tree, self.active))
                } else if hits.up.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Lists, Side::Up))
                } else if hits.down.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Lists, Side::Down))
                } else {
                    None
                };
                if let Some((pane, side)) = target {
                    self.pane = pane;
                    self.active = side;
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    return self.browse_key(KeyEvent::new(k, KeyModifiers::NONE));
                }
            }
            _ => {}
        }
        Action::None
    }

    // -----------------------------------------------------------------------------------------
    // Document

    /// Whether the document leaves item `r` out: an obsolete one while those are hidden.
    pub fn doc_hidden(&self, r: ItemRef) -> bool {
        !self.tree.show_obsolete && self.ws.item_ref(r).obsolete
    }

    /// Whether an active filter does not match item `r` (dimmed in the document).
    pub fn doc_unmatched(&self, r: ItemRef) -> bool {
        self.tree.filtered() && !self.tree.is_match(r)
    }

    /// The open document laid out at the width it was last drawn with.
    pub fn doc_laid(&self, width: usize) -> Option<Laid> {
        let d = self.doc.as_ref()?;
        let hidden = |r| self.doc_hidden(r);
        let unmatched = |r| self.doc_unmatched(r);
        Some(super::document::lay_out(
            d,
            &Shown {
                ws: &self.ws,
                focus: self.focus,
                rendered: self.rendered,
                hidden: &hidden,
                unmatched: &unmatched,
            },
            width,
        ))
    }

    /// The outline of the open document.
    pub fn outline(&self) -> Vec<OutlineRow> {
        match &self.doc {
            Some(d) => d.outline(&self.ws, &|r| self.doc_hidden(r)),
            None => Vec::new(),
        }
    }

    /// Keep the Document perspective on the focused item: open its file when it is in
    /// another, scroll it into view when the focus moved, and select it in the outline.
    pub fn sync_doc(&mut self) {
        if self.perspective != Perspective::Document {
            return;
        }
        let Some(f) = self.focus else {
            // No item: the first file of the project, if any.
            if self.doc.is_none()
                && let Some(it) = self.ws.project().items.first()
            {
                let file = it.file.clone();
                self.open_doc(0, &file);
            }
            return;
        };
        let file = self.ws.item_ref(f).file.clone();
        // An item the open document shows (also through a list) keeps it open.
        // So does a document without items opened while the focus is elsewhere.
        let same = self.doc.as_ref().is_some_and(|d| {
            (d.project == f.project && d.doc.file == file) || d.items().contains(&f) || d.kept
        });
        if !same {
            self.open_doc(f.project, &file);
        }
        if self.doc.as_ref().is_some_and(|d| d.shown != Some(f)) {
            self.scroll_to_item(f);
            let rows = self.outline();
            if let Some(d) = &mut self.doc {
                d.shown = Some(f);
                let at = |r: &OutlineRow| *r == OutlineRow::Item(f) || *r == OutlineRow::Listed(f);
                // An item shown twice (in a list and a table) keeps the row selected.
                if !rows.get(d.outline_sel).is_some_and(at)
                    && let Some(p) = rows.iter().position(at)
                {
                    d.outline_sel = p;
                }
            }
        }
    }

    /// Open `file` of project `project` as the document, shown as the one before it was
    /// (items only, the Item pane's place, the size); whether it opened.
    pub fn open_doc(&mut self, project: usize, file: &str) -> bool {
        match DocView::open(&self.ws, project, file) {
            Ok(mut d) => {
                if let Some(old) = &self.doc {
                    d.items_only = old.items_only;
                    d.below = old.below;
                    d.size.set(old.size.get());
                }
                self.doc = Some(d);
                true
            }
            Err(e) => {
                self.status = format!("{e:#}");
                false
            }
        }
    }

    /// Open the document at `path` of project `k` in Document, with its first item
    /// focused; one without items keeps the focus where it is (and stays open).
    pub fn show_document(&mut self, project: usize, path: &str) {
        let snap = self.ws.snapshot();
        let first = snap
            .world()
            .member(project)
            .and_then(|m| m.project.items.iter().position(|it| it.file == path));
        // Opened first: the item may be one the open document lists too.
        if !self.open_doc(project, path) {
            return;
        }
        match first {
            Some(item) => self.focus_only(ItemRef { project, item }, true),
            // A document of references only: the first item it lists.
            None => match self.doc_stops().first().copied() {
                Some(r) => self.focus_only(r, true),
                // Nothing in it: the focus stays, and so does this document.
                None => {
                    let f = self.focus;
                    if let Some(d) = &mut self.doc {
                        d.shown = f;
                        d.kept = true;
                    }
                }
            },
        }
    }

    /// `L` in Document: scroll the selected item back into view (as ↑ ↓ do), leaving the
    /// selection where it is.
    fn show_selected(&mut self) {
        let Some(f) = self.focus else {
            self.status = "no item is selected".into();
            return;
        };
        if !self.doc.as_ref().is_some_and(|d| d.items().contains(&f)) {
            self.status = "the selected item is not in this document".into();
            return;
        }
        self.scroll_to_item(f);
        self.scroll_doc(0);
    }

    /// Where the selected item is while it is out of the document's view, as last drawn:
    /// `Some(true)` above, `Some(false)` below (by its first place); `None` in view or not
    /// in the document.
    pub fn selected_away(&self) -> Option<bool> {
        let f = self.focus?;
        let hits = self.hits.borrow();
        let (area, top) = hits.doc?;
        let bottom = top + area.height as usize;
        // An item shown twice (held and listed) is in view if either place is; else its
        // first place says where.
        let mut places = hits.doc_items.iter().filter(|(r, _, _)| *r == f).peekable();
        let &(_, _, first_end) = *places.peek()?;
        if places.any(|&(_, start, end)| end >= top && start < bottom) {
            None
        } else {
            Some(first_end < top)
        }
    }

    /// Scroll the document so that item `r` is in view, near the top with some context
    /// above it, unless it is in view already.
    fn scroll_to_item(&mut self, r: ItemRef) {
        let Some(d) = &self.doc else { return };
        let (w, h) = d.size.get();
        let Some(laid) = self.doc_laid(w as usize) else {
            return;
        };
        let Some(&(_, start, end)) = laid.items.iter().find(|(x, _, _)| *x == r) else {
            return;
        };
        let h = h.max(1) as usize;
        let d = self.doc.as_mut().expect("open");
        if start < d.scroll || end >= d.scroll + h {
            d.scroll = start.saturating_sub(2);
        }
    }

    /// Scroll the document by `by` rows, within its length.
    fn scroll_doc(&mut self, by: isize) {
        let Some(d) = &self.doc else { return };
        let (w, h) = d.size.get();
        let total = self.doc_laid(w as usize).map_or(0, |l| l.lines.len());
        let max = total.saturating_sub(h as usize);
        let d = self.doc.as_mut().expect("open");
        d.scroll = d.scroll.min(max).saturating_add_signed(by).min(max);
    }

    /// The items `↑` `↓` go between: those shown that a filter does not dim.
    /// An item shown twice (held and listed, or listed twice) is one stop, at its first place.
    fn doc_stops(&self) -> Vec<ItemRef> {
        let mut stops: Vec<ItemRef> = Vec::new();
        if let Some(d) = &self.doc {
            for r in d.items() {
                if !self.doc_hidden(r) && !self.doc_unmatched(r) && !stops.contains(&r) {
                    stops.push(r);
                }
            }
        }
        stops
    }

    /// Keys of the Document perspective that act whatever pane is active (scrolling and
    /// what is shown), and those of the document pane. Returns false for others.
    fn document_key(&mut self, key: KeyEvent) -> bool {
        let page = self
            .doc
            .as_ref()
            .map_or(10, |d| d.size.get().1.saturating_sub(2).max(1) as isize);
        match key.code {
            KeyCode::Char('s') => {
                if let Some(d) = &mut self.doc {
                    let now = d.below.unwrap_or(d.below_by_width.get());
                    d.below = Some(!now);
                    self.status = if now { "item beside" } else { "item below" }.into();
                }
            }
            // From any pane, as the web UI's `L`: the selected item back into view.
            KeyCode::Char('L') => self.show_selected(),
            _ if self.pane != Pane::Doc => return false,
            // Ctrl+U Ctrl+D (as PgUp PgDn) in the document pane: a page.
            KeyCode::PageDown => self.scroll_doc(page),
            KeyCode::PageUp => self.scroll_doc(-page),
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Down | KeyCode::Char('j') => {
                let stops = self.doc_stops();
                let down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'));
                let at = self.focus.and_then(|f| stops.iter().position(|&r| r == f));
                let to = match (at, down) {
                    (Some(a), true) => stops.get(a + 1),
                    (Some(a), false) => a.checked_sub(1).and_then(|a| stops.get(a)),
                    (None, _) => stops.first(),
                };
                match to {
                    Some(&r) => self.focus_only(r, false),
                    None => {
                        self.status = if down {
                            "the last item"
                        } else {
                            "the first item"
                        }
                        .into()
                    }
                }
            }
            KeyCode::Home | KeyCode::End | KeyCode::Char('g') | KeyCode::Char('G') => {
                let first = matches!(key.code, KeyCode::Home | KeyCode::Char('g'));
                let stops = self.doc_stops();
                let to = if first { stops.first() } else { stops.last() };
                if let Some(&r) = to {
                    self.focus_only(r, false);
                }
                if let Some(d) = &mut self.doc {
                    d.scroll = if first { 0 } else { usize::MAX };
                }
                self.scroll_doc(0);
                if let Some(d) = &mut self.doc {
                    d.shown = self.focus;
                }
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Right | KeyCode::Char('l') => {
                let side = if matches!(key.code, KeyCode::Left | KeyCode::Char('h')) {
                    Side::Up
                } else {
                    Side::Down
                };
                self.walk(side);
                // Walking scrolls the document to the item; the keys stay here.
                self.pane = Pane::Doc;
            }
            KeyCode::Enter => self.pane = Pane::Lists,
            _ => return false,
        }
        true
    }

    /// Select row `row` of the outline: an item is focused, a heading scrolled to, and a
    /// file opened when `open` (Enter, a click).
    fn outline_select(&mut self, row: usize, open: bool) {
        let rows = self.outline();
        let Some(r) = rows.get(row).cloned() else {
            return;
        };
        if let Some(d) = &mut self.doc {
            d.outline_sel = row;
        }
        match r {
            OutlineRow::Item(i) | OutlineRow::Listed(i) => {
                if self.focus != Some(i) {
                    self.focus_only(i, false);
                }
            }
            OutlineRow::Heading { line, .. } => {
                let Some(d) = &self.doc else { return };
                let w = d.size.get().0 as usize;
                let row = self.doc_laid(w).and_then(|l| {
                    l.anchors
                        .iter()
                        .filter(|(at, _)| *at <= line)
                        .map(|(_, r)| *r)
                        .next_back()
                });
                if let (Some(row), Some(d)) = (row, &mut self.doc) {
                    d.scroll = row;
                }
                self.scroll_doc(0);
            }
            OutlineRow::File {
                path, open: false, ..
            } if open => {
                // In the open document's project, its first item focused.
                let project = self.doc.as_ref().map_or(0, |d| d.project);
                self.show_document(project, &path);
            }
            OutlineRow::File { .. } => {}
        }
    }

    /// Keys of the outline (the left pane of the Document perspective).
    fn outline_key(&mut self, key: KeyEvent) -> bool {
        let n = self.outline().len();
        let sel = self
            .doc
            .as_ref()
            .map_or(0, |d| d.outline_sel)
            .min(n.saturating_sub(1));
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.outline_select(sel.saturating_sub(1), false),
            KeyCode::Down | KeyCode::Char('j') => {
                self.outline_select((sel + 1).min(n.saturating_sub(1)), false)
            }
            KeyCode::Home | KeyCode::Char('g') => self.outline_select(0, false),
            KeyCode::End | KeyCode::Char('G') => self.outline_select(n.saturating_sub(1), false),
            // Ctrl+U Ctrl+D (as PgUp PgDn): a page.
            KeyCode::PageUp => self.outline_select(sel.saturating_sub(10), false),
            KeyCode::PageDown => self.outline_select((sel + 10).min(n.saturating_sub(1)), false),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => match self.outline().get(sel) {
                Some(OutlineRow::File { .. }) => self.outline_select(sel, true),
                Some(OutlineRow::Item(_) | OutlineRow::Listed(_)) if key.code == KeyCode::Enter => {
                    self.pane = Pane::Lists
                }
                _ => self.pane = Pane::Doc,
            },
            _ => return false,
        }
        true
    }

    /// A click on row `row` of the document: select the item there; a second click on the
    /// selected one goes to its links.
    fn click_doc(&mut self, row: usize, items: &[(ItemRef, usize, usize)]) {
        let Some(&(r, _, _)) = items.iter().find(|(_, a, b)| (*a..=*b).contains(&row)) else {
            self.pane = Pane::Doc;
            return;
        };
        if self.focus == Some(r) && self.pane == Pane::Doc {
            self.pane = Pane::Lists;
        } else {
            self.pane = Pane::Doc;
            self.focus_only(r, false);
            // Clicked where it is: no scrolling.
            if let Some(d) = &mut self.doc {
                d.shown = Some(r);
            }
        }
    }

    /// A click on row `row` of the left pane: select it, as the arrows would.
    fn click_left(&mut self, row: usize) {
        self.pane = Pane::Tree;
        match self.perspective {
            Perspective::Browse | Perspective::Search => {
                if row < self.tree.rows.len() {
                    self.tree.sel = row;
                    // A row "N more" shows the rows it stands for.
                    self.tree.show_more(&self.ws);
                    if let Some(i) = self.tree.selected().and_then(|r| r.item())
                        && self.focus != Some(i)
                    {
                        self.focus_only(i, false);
                    } else {
                        self.project_row_status();
                    }
                }
            }
            Perspective::Check => {
                if Check::is_problem(&self.check.rows(), row) {
                    self.check_sel = row;
                    self.follow_check();
                }
            }
            Perspective::Impact => {
                if let Some(r) = &mut self.impact
                    && matches!(r.rows.get(row), Some(super::impact::Row::Item { .. }))
                {
                    r.selected = row;
                    self.follow_impact();
                }
            }
            Perspective::Document => {
                if row < self.outline().len() {
                    self.outline_select(row, true);
                }
            }
            Perspective::Log => {
                if let Some(h) = &mut self.hist
                    && row < h.log.rows.len()
                {
                    h.pane = super::log::Pane::Log;
                    h.log.selected = row;
                    h.follow();
                }
            }
            Perspective::Review => {
                if let Some(r) = &mut self.rev {
                    r.pane = super::review::Pane::List;
                    if row != r.sel && matches!(r.rows.get(row), Some(super::review::Row::Link(_)))
                    {
                        r.sel = row;
                        r.follow();
                        self.follow_review();
                    }
                }
            }
        }
    }

    /// A click on row `row` of a link list: select it, or walk to it when it already was.
    fn click_list(&mut self, side: Side, row: usize) {
        let (len, sel) = match side {
            Side::Up => (self.up.len(), self.sel_up),
            Side::Down => (self.down.len(), self.sel_down),
        };
        if row >= len {
            return;
        }
        if self.pane == Pane::Lists && self.active == side && sel == row {
            self.walk(side);
            return;
        }
        self.pane = Pane::Lists;
        self.active = side;
        match side {
            Side::Up => self.sel_up = row,
            Side::Down => self.sel_down = row,
        }
    }

    /// Why the focused item cannot be changed from here, if it cannot.
    fn write_blocked(&self) -> Option<String> {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            return Some(self.read_only());
        }
        match self.focus {
            None => Some("no item in focus".into()),
            Some(r) if !r.is_local() => {
                let s = self.ws.summary_ref(r);
                Some(self.change_elsewhere(s.project.as_deref().unwrap_or_default()))
            }
            Some(_) => None,
        }
    }

    /// Whether the model reviews links: some link type has `review: true`.
    pub fn reviews_links(&self) -> bool {
        !self.ws.project().model.reviewed_types().is_empty()
    }

    /// How many links of the project need review: suspect or unreviewed, as `tyr review
    /// --list` lists them.
    fn count_to_review(&self) -> usize {
        if !self.reviews_links() {
            return 0;
        }
        let w = self.ws.snapshot().world();
        let p = self.ws.project();
        (0..p.items.len())
            .filter(|&i| self.scope.contains(&p.items[i].file))
            .map(|i| {
                let r = ItemRef::local(i);
                let mut edges: Vec<_> = w.edges(r).into_iter().filter(|e| e.outgoing).collect();
                edges.sort_by_key(|e| e.link);
                edges.dedup_by_key(|e| e.link);
                edges
                    .iter()
                    .filter(|e| tyr_core::review::edge_word(&w, r, e).is_some())
                    .count()
            })
            .sum()
    }

    /// How many links written in `r` are suspect, and how many unreviewed.
    pub fn link_reviews(&self, r: ItemRef) -> (usize, usize) {
        let w = self.ws.snapshot().world();
        let (mut suspect, mut unreviewed) = (0, 0);
        for e in w.edges(r).iter().filter(|e| e.outgoing) {
            match tyr_core::review::edge_word(&w, r, e) {
                Some("suspect") => suspect += 1,
                Some(_) => unreviewed += 1,
                None => {}
            }
        }
        (suspect, unreviewed)
    }

    /// Where the open document (in Document) shows `r` without holding it: named in a
    /// list or table, or found by its query. None when the document holds it, or shows it
    /// not at all.
    fn shown_in_doc(&self, r: ItemRef) -> Option<DocShown> {
        if self.perspective != Perspective::Document {
            return None;
        }
        let v = self.doc.as_ref()?;
        let snap = self.ws.snapshot();
        let w = snap.world();
        let p = &w.member(v.project)?.project;
        // Whether a reference in list `li` names `r`.
        let names = |li: usize| {
            (p.refs.iter()).any(|rf| {
                rf.list == Some(li)
                    && matches!(
                        tyr_core::refs::target_in(&w, v.project, &rf.target, rf.project.as_deref()),
                        tyr_core::refs::Target::Found { item, .. } if item == r
                    )
            })
        };
        let shown = |li: usize, table: bool, named: bool| {
            Some(DocShown {
                project: v.project,
                file: v.doc.file.clone(),
                line: p.lists[li].line,
                table,
                named,
                written: tyr_core::refs::written_in(p, li),
            })
        };
        use tyr_core::api::document::Part;
        for part in &v.doc.parts {
            match part {
                Part::Item { index } if v.project == r.project && *index == r.item => {
                    return None;
                }
                Part::Listed { r: x } if v.listed_item(*x) == Some(r) => {
                    return shown(p.refs[*x].list?, false, true);
                }
                Part::Found { q, item } if *item == r => {
                    let li = p.queries[*q].list;
                    return shown(li, false, names(li));
                }
                Part::Table { li, rows } if super::document::table_items(rows).any(|t| t == r) => {
                    return shown(*li, true, names(*li));
                }
                _ => {}
            }
        }
        None
    }

    /// Take the focused item out of the open document's list or table (`space d`), as
    /// `tyr ref FILE ITEM --remove --line N` does; a list or table its query fills is
    /// removed whole, as `tyr ref FILE --remove --line N` does, after asking.
    fn remove_from_doc(&mut self) {
        let Some(shown) = self.focus.and_then(|f| self.shown_in_doc(f)) else {
            return;
        };
        if !shown.named {
            return self.start(WizardKind::RemoveList);
        }
        let done = self.locked(Self::remove_shown);
        let msg = done.unwrap_or_else(|e| format!("{e:#}"));
        self.status = self.after_write(msg);
    }

    /// The removal [`App::remove_from_doc`] chose, under the write lock: what it did.
    fn remove_shown(&mut self) -> Result<String> {
        let Some(f) = self.focus else {
            anyhow::bail!("no item in focus");
        };
        let Some(shown) = self.shown_in_doc(f) else {
            anyhow::bail!("the document no longer shows it");
        };
        let id = self.ws.item_ref(f).id.clone();
        let args = tyr_core::api::reference::RefArgs {
            from: shown.file.clone(),
            to: if shown.named { vec![id] } else { Vec::new() },
            remove: true,
            line: Some(shown.line),
            ..Default::default()
        };
        let r = tyr_core::api::reference::run(&mut self.ws, &args)?;
        self.reload_written()?;
        let (refs, lists) = r.removed.map_or((0, 0), |x| (x.refs, x.lists));
        let kind = if shown.table { "table" } else { "list" };
        let what = match (shown.named, lists) {
            (false, _) => format!("a {kind}"),
            (true, 0) => format!("{refs} reference{}", if refs == 1 { "" } else { "s" }),
            (true, _) => format!("a {kind} it emptied"),
        };
        // The item left the document: the document stays open, as one opened while the
        // focus is elsewhere.
        let open = self.doc.as_ref().is_some_and(|d| d.doc.file == shown.file);
        if (open || self.open_doc(shown.project, &shown.file))
            && let Some(d) = &mut self.doc
        {
            d.shown = Some(f);
            d.kept = true;
        }
        Ok(with_findings(
            format!("removed {what} from {}", shown.file),
            &r.findings,
        ))
    }

    /// Mark the focused item's links reviewed, as `tyr review ITEM` does.
    fn review_links(&mut self) {
        let Some(id) = self.focused_id() else {
            return;
        };
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![id],
            ..Default::default()
        };
        let done = self.locked(|app| {
            tyr_core::api::review::run(&mut app.ws, &args).map_err(anyhow::Error::from)
        });
        let msg = match done {
            Ok(r) => {
                let n = r.links.len();
                let name = r.links.first().map(|l| l.item.name()).unwrap_or_default();
                let done = match n {
                    0 => "nothing to review".to_string(),
                    1 => format!("reviewed 1 link of {name}"),
                    n => format!("reviewed {n} links of {name}"),
                };
                let told = match r.skipped.first() {
                    // As `tyr review` says it: the link is retargeted or removed instead.
                    Some(k) => format!(
                        "{done}; not reviewed: {} → {}: {}{}",
                        k.link_type,
                        k.target.name(),
                        k.reason,
                        match r.skipped.len() {
                            1 => String::new(),
                            n => format!(", and {} more (`tyr review --list`)", n - 1),
                        }
                    ),
                    None => done,
                };
                with_findings(told, &r.findings)
            }
            Err(e) => format!("{e:#}"),
        };
        self.status = self.after_write(msg);
    }

    /// The actions menu for the focused item.
    fn open_actions(&mut self) {
        if let Some((k, path)) = self.tree_doc() {
            return self.open_doc_actions(k, &path);
        }
        let Some(f) = self.focus else {
            self.status = "no item in focus: press c to create one".into();
            return;
        };
        let it = self.ws.item_ref(f);
        let sum = self.ws.summary_ref(f);
        let name = sum.key.clone().unwrap_or(sum.short_id.clone());
        let blocked = self.write_blocked();
        let fields: Vec<String> = self
            .ws
            .project()
            .model
            .item_type(&it.item_type)
            .map(|d| d.fields.iter().map(|f| f.name.clone()).collect())
            .unwrap_or_default();
        let field_list = match fields.len() {
            0 => String::new(),
            1..=3 => format!(" ({})", fields.join(", ")),
            _ => format!(" ({}, …)", fields[..3].join(", ")),
        };
        let no_links = it
            .links
            .is_empty()
            .then(|| "it has no links of its own".to_string());
        let obsolete = if it.obsolete {
            "bring back (no longer obsolete)"
        } else {
            "mark obsolete"
        };
        let w = |b: Option<String>| blocked.clone().or(b);
        // Only for a type with fields of several lines (ADR 0027).
        let long = (self.ws.project().model.item_type(&it.item_type))
            .is_some_and(|d| d.fields.iter().any(|f| f.kind.is_long()));
        let items = vec![
            MenuItem {
                on: None,
                key: 's',
                label: format!("set a field{field_list}"),
                blocked: w(fields.is_empty().then(|| "its type has no fields".into())),
            },
            MenuItem {
                on: None,
                key: 'a',
                label: "add a link".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'x',
                label: "remove a link".into(),
                blocked: w(no_links),
            },
            MenuItem {
                on: None,
                key: 'c',
                label: "new item downstream (child)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'n',
                label: "new item after this one (sibling)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'o',
                label: obsolete.into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'm',
                label: "move it before or after another item".into(),
                blocked: w((!f.is_local()).then(|| "it is in another project".to_string())),
            },
            MenuItem {
                on: None,
                key: 'f',
                label: "refer to an item it mentions".into(),
                blocked: w(self
                    .mentioned(f)
                    .is_empty()
                    .then(|| "its text mentions no item by key".to_string())),
            },
            MenuItem {
                on: None,
                key: 'l',
                label: "list an item in its text (<tyr-list>)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'w',
                label: "list the items a query finds (<tyr-query>)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 't',
                label: "add a table of the items a query finds (<tyr-table>)".into(),
                blocked: w(None),
            },
        ];
        let mut items = items;
        // In Document, an item the open document lists (not holds): out of its list.
        if let Some(shown) = self.shown_in_doc(f) {
            let blocked = if self.ws.access() == tyr_core::api::Access::ReadOnly {
                Some(self.read_only())
            } else if shown.project != 0 {
                let id = self.project_id(shown.project).unwrap_or_default();
                Some(format!("the document {}", self.change_elsewhere(&id)))
            } else {
                None
            };
            items.push(MenuItem {
                on: None,
                key: 'd',
                label: shown.label(),
                blocked,
            });
        }
        if long {
            items.insert(
                1,
                MenuItem {
                    on: None,
                    key: 'v',
                    label: "read its fields of several lines".into(),
                    blocked: self
                        .long_values(f)
                        .is_empty()
                        .then(|| "it has no field of several lines with a value".to_string()),
                },
            );
        }
        // Only when the model reviews links.
        if self.reviews_links() {
            let (suspect, unreviewed) = self.link_reviews(f);
            let mut counts = Vec::new();
            if suspect > 0 {
                counts.push(format!("{suspect} suspect"));
            }
            if unreviewed > 0 {
                counts.push(format!("{unreviewed} unreviewed"));
            }
            items.push(MenuItem {
                on: None,
                key: 'r',
                label: if counts.is_empty() {
                    "review links".into()
                } else {
                    format!("review links ({})", counts.join(", "))
                },
                blocked: w(counts
                    .is_empty()
                    .then(|| "its links are reviewed".to_string())),
            });
        }
        items.extend([
            MenuItem {
                on: None,
                key: 'p',
                label: match self.is_pinned(f) {
                    true => "unpin it".into(),
                    false => "pin it".into(),
                },
                blocked: None,
            },
            MenuItem {
                on: None,
                key: 'u',
                label: "open a web link or go to a reference".into(),
                blocked: (self.links().is_empty()
                    && self.autolinks().is_empty()
                    && self.references().is_empty())
                .then(|| "it has no web links, autolinks or references".to_string()),
            },
            MenuItem {
                on: None,
                key: 'e',
                label: "open in your editor".into(),
                blocked: None,
            },
            MenuItem {
                on: None,
                key: 'y',
                label: format!("copy {name}"),
                blocked: None,
            },
            MenuItem {
                on: None,
                key: 'Y',
                label: "copy its id".into(),
                blocked: None,
            },
        ]);
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("Actions for {name}"),
            items,
            selected: 0,
        });
    }

    /// The actions for the document of a file row: setting its fields.
    fn open_doc_actions(&mut self, k: usize, path: &str) {
        // The document's own project's model.
        let snap = self.ws.snapshot();
        let fields: Vec<String> = (snap.world().member(k))
            .map(|m| {
                (m.project.model.documents.fields.iter())
                    .map(|f| f.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let field_list = match fields.len() {
            0 => String::new(),
            1..=3 => format!(" ({})", fields.join(", ")),
            _ => format!(" ({}, …)", fields[..3].join(", ")),
        };
        let blocked = if self.ws.access() == tyr_core::api::Access::ReadOnly {
            Some(self.read_only())
        } else if k != 0 {
            Some(self.change_elsewhere(&self.project_id(k).unwrap_or_default()))
        } else if fields.is_empty() {
            Some("the model gives documents no fields (documents: fields:)".to_string())
        } else {
            None
        };
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("Actions for {path}"),
            items: vec![
                MenuItem {
                    on: None,
                    key: 's',
                    label: format!("set a field{field_list}"),
                    blocked,
                },
                MenuItem {
                    on: None,
                    key: 'p',
                    label: match self.doc_pinned(k, path) {
                        true => "unpin the document".into(),
                        false => "pin the document".into(),
                    },
                    blocked: None,
                },
            ],
            selected: 0,
        });
    }

    fn actions_key(&mut self, mut m: ActionsMenu, key: KeyEvent) -> Action {
        self.status.clear();
        let pick = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char(' ') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => {
                m.selected = m.selected.saturating_sub(1);
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                m.selected = (m.selected + 1).min(m.items.len().saturating_sub(1));
                None
            }
            KeyCode::Enter => m.items.get(m.selected).map(|i| i.key),
            KeyCode::Char(c) => m.items.iter().find(|i| i.key == c).map(|i| i.key),
            _ => None,
        };
        let Some(c) = pick else {
            self.mode = Mode::Actions(m);
            return Action::None;
        };
        let item = m.items.iter().find(|i| i.key == c).cloned();
        if let Some(why) = item.and_then(|i| i.blocked) {
            self.status = why;
            self.mode = Mode::Actions(m);
            return Action::None;
        }
        match c {
            'u' => return self.open_link(),
            'v' => self.open_reader(),
            's' => self.start(WizardKind::SetField),
            'a' => self.start(WizardKind::Link),
            'x' => self.start(WizardKind::Unlink),
            'c' => self.start(WizardKind::Child),
            'n' => self.start(WizardKind::Sibling),
            'o' => self.start(WizardKind::Obsolete),
            'f' => self.start(WizardKind::RefMention),
            'l' => self.start(WizardKind::RefList),
            'w' => self.start(WizardKind::RefQuery),
            't' => self.start(WizardKind::RefTable),
            'm' => self.start(WizardKind::Move),
            'r' => self.review_links(),
            'd' => self.remove_from_doc(),
            'e' => {
                if let Some(f) = self.focus {
                    let it = self.ws.item_ref(f);
                    return Action::Edit(it.path.clone(), it.line, it.col);
                }
            }
            'y' => return self.copy_focused(false),
            'Y' => return self.copy_focused(true),
            'p' => self.toggle_pin(),
            _ => {}
        }
        Action::None
    }

    /// Keys of the tree pane. Returns false for keys the tree does not use, which then
    /// work as everywhere else.
    fn tree_key(&mut self, key: KeyEvent) -> bool {
        let ws = &self.ws;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.tree.up(1),
            KeyCode::Down | KeyCode::Char('j') => self.tree.down(1),
            KeyCode::Home | KeyCode::Char('g') => self.tree.first(),
            KeyCode::End | KeyCode::Char('G') => self.tree.last(),
            KeyCode::Right | KeyCode::Char('l') => self.tree.right(ws),
            KeyCode::Left | KeyCode::Char('h') => self.tree.left(ws),
            // To the item's links, as in Check and Impact; a folder row has none: it folds.
            KeyCode::Enter => match self.tree.selected().and_then(|r| r.item()) {
                Some(_) => {
                    self.pane = Pane::Lists;
                    return true;
                }
                None => self.tree.toggle(ws),
            },
            // Ctrl+U Ctrl+D (as PgUp PgDn): a page.
            KeyCode::PageUp => self.tree.up(10),
            KeyCode::PageDown => self.tree.down(10),
            _ => return false,
        }
        // The rest of the screen follows the tree's selection; a project row that shows
        // nothing says why in the status.
        if let Some(i) = self.tree.selected().and_then(|r| r.item())
            && self.focus != Some(i)
        {
            self.focus_only(i, false);
        } else {
            self.project_row_status();
        }
        true
    }

    /// A selected project row that shows nothing says why in the status.
    fn project_row_status(&mut self) {
        if let Some(super::tree::RowKind::Project {
            name,
            note: Some(note),
            ..
        }) = self.tree.selected().map(|r| &r.kind)
        {
            self.status = format!("{name}: {note}");
        }
    }

    /// Keys of the filter prompt.
    fn filter_key(&mut self, mut fp: FilterPrompt, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Enter => {
                let q = fp.value.trim().to_string();
                if q.is_empty() {
                    if self.filter.is_some() {
                        self.clear_filter();
                    }
                    return;
                }
                match self.apply_filter(&q) {
                    Ok(()) => return,
                    // The parser's message spans lines (source and caret): its first line
                    // says enough in a one-line prompt.
                    Err(e) => {
                        let first = e.lines().next().unwrap_or_default();
                        fp.error = Some(first.replace("ERROR: <input>:", "at ").trim().to_string());
                    }
                }
            }
            KeyCode::Up | KeyCode::Down if !self.filter_history.is_empty() => {
                let n = self.filter_history.len();
                let pos = match (fp.recall, key.code) {
                    (None, KeyCode::Up) => Some(n - 1),
                    (None, _) => None,
                    (Some(p), KeyCode::Up) => Some(p.saturating_sub(1)),
                    (Some(p), _) => (p + 1 < n).then_some(p + 1),
                };
                fp.recall = pos;
                fp.value = pos
                    .map(|p| self.filter_history[p].clone())
                    .unwrap_or_default();
                fp.error = None;
            }
            _ => {
                input_key(&mut fp.value, key);
                fp.error = None;
            }
        }
        self.mode = Mode::Filter(fp);
    }

    /// The quick filters: by type, by status, items with a problem, items changed; and
    /// the way to write a query.
    fn open_filters(&mut self) {
        if self.tree.mode == super::tree::TreeMode::Current && self.tree.visible {
            self.status = "current shows the whole trace: the filter is the tree's (z m)".into();
            return;
        }
        let p = self.ws.project();
        let opt = |label: String, value: String| Opt {
            search: label.clone(),
            label,
            value,
        };
        let mut options = vec![opt(
            "Write a query…  (CEL, as in tyr list)".into(),
            "query".into(),
        )];
        if self.filter.is_some() || self.quick.is_some() {
            options.push(opt("Remove the filter".into(), "remove".into()));
        }
        let problems = (0..p.items.len())
            .filter(|&i| self.check.mark(i).is_some())
            .count();
        if problems > 0 {
            options.push(opt(
                format!("Items with a problem ({problems})"),
                "problems".into(),
            ));
        }
        if self.reviews_links() {
            let n = (0..p.items.len())
                .filter(|&i| self.link_reviews(ItemRef::local(i)) != (0, 0))
                .count();
            if n > 0 {
                options.push(opt(format!("Links to review ({n})"), "review".into()));
            }
        }
        if let Some(r) = &self.impact
            && !r.changed.is_empty()
        {
            options.push(opt(
                format!(
                    "Changed since {} ({})",
                    r.base.as_deref().unwrap_or("the last commit"),
                    r.changed.len()
                ),
                "changed".into(),
            ));
        }
        let mut types: std::collections::BTreeMap<&str, usize> = Default::default();
        let mut statuses: std::collections::BTreeMap<(String, String), usize> = Default::default();
        for it in p.items.iter().filter(|it| !it.obsolete) {
            *types.entry(it.item_type.as_str()).or_default() += 1;
            if let Some(def) = p.model.item_type(&it.item_type)
                && let Some(f) = def
                    .fields
                    .iter()
                    .find(|f| f.name.eq_ignore_ascii_case("status"))
                && let Some(v) = it.fields.get(&f.name)
            {
                let v = tyr_core::graph::value_text(v);
                *statuses.entry((f.name.clone(), v)).or_default() += 1;
            }
        }
        for (t, n) in types {
            options.push(opt(
                format!("Type: {t} ({n})"),
                format!("cel:type == \"{t}\""),
            ));
        }
        for ((field, v), n) in statuses {
            options.push(opt(
                format!("{field}: {v} ({n})"),
                format!("cel:{field} == \"{v}\""),
            ));
        }
        self.mode = Mode::QuickFilter(Picker::new("Filter the tree", options));
    }

    /// Apply the quick filter chosen.
    fn choose_filter(&mut self, value: &str) {
        match value {
            "query" => {
                self.mode = Mode::Filter(FilterPrompt {
                    value: self.filter.clone().unwrap_or_default(),
                    ..FilterPrompt::default()
                })
            }
            "remove" => self.clear_filter(),
            "problems" | "changed" | "review" => {
                self.filter = None;
                self.quick = Some(match value {
                    "problems" => Quick::Problems,
                    "changed" => Quick::Changed,
                    _ => Quick::ToReview,
                });
                self.after_filter();
            }
            q => {
                let q = q.strip_prefix("cel:").unwrap_or(q);
                if let Err(e) = self.apply_filter(q) {
                    self.status = e;
                }
            }
        }
    }

    /// The tree after a filter changed: shown, active, the first match focused.
    fn after_filter(&mut self) {
        if let Err(e) = self.refilter() {
            self.status = e;
            return;
        }
        self.tree.visible = true;
        self.perspective = Perspective::Browse;
        self.pane = Pane::Tree;
        let n = self.tree.match_count().unwrap_or(0);
        self.status = match n {
            0 => "no items match the filter".into(),
            1 => "1 item matches".into(),
            n => format!("{n} items match"),
        };
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, true);
        }
    }

    /// What the tree is filtered by, in words.
    pub fn filter_label(&self) -> Option<String> {
        match self.quick {
            Some(Quick::Problems) => Some("items with a problem".into()),
            Some(Quick::ToReview) => Some("links to review".into()),
            Some(Quick::Changed) => Some(format!(
                "changed since {}",
                self.impact
                    .as_ref()
                    .and_then(|r| r.base.clone())
                    .unwrap_or_else(|| "the last commit".into())
            )),
            None => self.filter.clone(),
        }
    }

    /// The items the scope and the filter let through, or `None` when neither is set.
    ///
    /// A query runs in every loaded project, as `tyr list --project ID -q` does; one it
    /// cannot run in an external project is noted there. The scope's paths and the quick
    /// filters are this project's: under a scope alone the external projects stay whole, and
    /// a quick filter matches nothing in them.
    fn filter_matches(&self) -> std::result::Result<Option<super::tree::Filter>, String> {
        if self.filter.is_none() && self.quick.is_none() && self.scope.is_all() {
            return Ok(None);
        }
        let p = self.ws.project();
        let mut found: Vec<usize> = (0..p.items.len())
            .filter(|&i| self.scope.contains(&p.items[i].file))
            .collect();
        let snap = self.ws.snapshot();
        let w = snap.world();
        let mut matches: HashSet<ItemRef> = HashSet::new();
        let mut whole: HashSet<usize> = HashSet::new();
        let mut notes: std::collections::BTreeMap<usize, String> = Default::default();
        let query = match &self.filter {
            Some(q) => Some(Query::compile(q).map_err(|e| e.message)?),
            None => None,
        };
        if let Some(q) = &query {
            found = q
                .filter(&w, 0, self.ws.graph(), &found)
                .map_err(|e| e.message)?;
        }
        for k in 1..w.members.len() {
            let Some(loaded) = snap.externals[k - 1].loaded() else {
                continue;
            };
            match (&query, self.quick) {
                (Some(q), None) => {
                    let all: Vec<usize> = (0..loaded.project.items.len()).collect();
                    match q.filter(&w, k, &loaded.graph, &all) {
                        Ok(v) => {
                            matches.extend(v.into_iter().map(|item| ItemRef { project: k, item }))
                        }
                        Err(e) => {
                            notes.insert(k, format!("the filter does not apply: {}", e.message));
                        }
                    }
                }
                (None, None) => {
                    whole.insert(k);
                }
                // The quick filters are about this project.
                (_, Some(_)) => {}
            }
        }
        match self.quick {
            Some(Quick::Problems) => found.retain(|&i| self.check.mark(i).is_some()),
            Some(Quick::ToReview) => {
                found.retain(|&i| self.link_reviews(ItemRef::local(i)) != (0, 0))
            }
            Some(Quick::Changed) => {
                let changed = self.impact.as_ref().map(|r| &r.changed);
                found.retain(|&i| changed.is_some_and(|c| c.contains(&p.items[i].id)));
            }
            None => {}
        }
        matches.extend(found.into_iter().map(ItemRef::local));
        Ok(Some(super::tree::Filter::new(matches, whole, notes)))
    }

    /// Limit the tree to `paths` (relative to the workspace's directory).
    pub fn set_scope(&mut self, paths: &[String]) -> Result<()> {
        let was_scoped = !self.scope.is_all();
        self.scope = Scope::resolve(&self.ws, paths)?;
        self.scope_paths = paths.to_vec();
        if let Some(r) = &self.impact {
            self.impact = Some(Impact::compute(&self.ws, r.base.clone(), paths));
        }
        // Check and Review show what the paths hold, as `tyr check PATH` and
        // `tyr review --list PATH` do.
        if was_scoped || !self.scope.is_all() {
            self.recheck();
            self.to_review = self.count_to_review();
        }
        if let Some(r) = &mut self.rev {
            r.loading = true;
        }
        self.refilter().map_err(|e| anyhow::anyhow!(e))?;
        // The item the TUI was started on stays focused: selected in the tree when the
        // paths hold it, else shown beside a tree that does not.
        if let Some(f) = self.focus.filter(|_| self.started_on_item) {
            let it = self.ws.item_ref(f);
            // The scope's paths are this project's: an external item is always in the tree.
            if !f.is_local() || self.scope.contains(&it.file) {
                self.tree.reveal(&self.ws, f);
            } else if !self.scope.is_all() {
                let s = self.ws.summary_ref(f);
                self.status = format!(
                    "{} is outside the paths the tree is limited to",
                    s.key.unwrap_or(s.short_id)
                );
            }
            return Ok(());
        }
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, false);
        }
        Ok(())
    }

    /// Recompute the tree's filter from the app's settings.
    fn refilter(&mut self) -> std::result::Result<(), String> {
        let m = self.filter_matches()?;
        self.tree.set_filter(&self.ws, m);
        Ok(())
    }

    /// Filter the tree by the CEL query `q`. On error nothing changes.
    pub fn apply_filter(&mut self, q: &str) -> std::result::Result<(), String> {
        let old = self.filter.replace(q.to_string());
        let old_quick = self.quick.take();
        if let Err(e) = self.refilter() {
            self.filter = old;
            self.quick = old_quick;
            return Err(e);
        }
        self.perspective = Perspective::Browse;
        self.filter_history.retain(|h| h != q);
        self.filter_history.push(q.to_string());
        if !self.tree.visible {
            self.tree.visible = true;
        }
        self.pane = Pane::Tree;
        let n = self.tree.match_count().unwrap_or(0);
        self.status = match n {
            0 => "no items match the filter".into(),
            1 => "1 item matches".into(),
            n => format!("{n} items match"),
        };
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, true);
        }
        Ok(())
    }

    fn clear_filter(&mut self) {
        self.filter = None;
        self.quick = None;
        // The scope, if any, stays.
        let _ = self.refilter();
        if let Some(f) = self.focus {
            self.tree.reveal(&self.ws, f);
        }
        self.status = "filter cleared".into();
    }

    /// Show or hide the tree; showing it moves the keys there.
    fn toggle_tree(&mut self) {
        self.tree.visible = !self.tree.visible;
        if self.tree.visible {
            self.pane = Pane::Tree;
            self.tree.rebuild(&self.ws);
            if let Some(f) = self.focus {
                self.tree.reveal(&self.ws, f);
            }
        } else if self.perspective == Perspective::Document {
            self.pane = Pane::Doc;
        } else {
            self.pane = Pane::Lists;
        }
    }

    /// `Tab`: tree → upstream → downstream → tree (`Shift+Tab` goes back). Without the tree,
    /// it switches between the two lists.
    fn next_pane(&mut self, forward: bool) {
        if self.perspective == Perspective::Document {
            // outline → document → upstream → downstream.
            let order = [
                (Pane::Tree, self.active),
                (Pane::Doc, self.active),
                (Pane::Lists, Side::Up),
                (Pane::Lists, Side::Down),
            ];
            let at = match (self.pane, self.active) {
                (Pane::Tree, _) => 0,
                (Pane::Doc, _) => 1,
                (Pane::Lists, Side::Up) => 2,
                (Pane::Lists, Side::Down) => 3,
            };
            let mut next = at;
            loop {
                next = if forward {
                    (next + 1) % 4
                } else {
                    (next + 3) % 4
                };
                if order[next].0 != Pane::Tree || self.tree.visible {
                    break;
                }
            }
            self.pane = order[next].0;
            self.active = order[next].1;
            return;
        }
        let order = [
            (Pane::Tree, Side::Up),
            (Pane::Lists, Side::Up),
            (Pane::Lists, Side::Down),
        ];
        let at = match (self.pane, self.active) {
            (Pane::Tree | Pane::Doc, _) => 0,
            (Pane::Lists, Side::Up) => 1,
            (Pane::Lists, Side::Down) => 2,
        };
        let mut next = at;
        loop {
            next = if forward {
                (next + 1) % 3
            } else {
                (next + 2) % 3
            };
            if order[next].0 == Pane::Lists || self.tree.visible {
                break;
            }
        }
        self.pane = order[next].0;
        if self.pane == Pane::Lists {
            self.active = order[next].1;
        }
    }

    /// Focus the selected item of one side's list.
    /// Whether the active link list has entries for `↑` `↓`. An empty one hands the keys
    /// to the other list; with both empty the status says so.
    fn lists_ready(&mut self) -> bool {
        let (here, there) = match self.active {
            Side::Up => (&self.up, &self.down),
            Side::Down => (&self.down, &self.up),
        };
        if !here.is_empty() {
            return true;
        }
        if there.is_empty() {
            self.status = "no linked items".into();
            return false;
        }
        self.active = match self.active {
            Side::Up => Side::Down,
            Side::Down => Side::Up,
        };
        true
    }

    /// Back to the item before (`Backspace`, `Alt+←`).
    fn go_back(&mut self) {
        let Some(id) = self.history.pop() else {
            self.status = "no earlier item".into();
            return;
        };
        if let Some(now) = self.focused_id() {
            self.forward.push(now);
        }
        self.focus_id(&id, false);
    }

    /// Forward again to the item gone back from (`Alt+→`).
    fn go_forward(&mut self) {
        let Some(id) = self.forward.pop() else {
            self.status = "nothing to go forward to".into();
            return;
        };
        if let Some(now) = self.focused_id() {
            self.history.push(now);
        }
        self.focus_id(&id, false);
    }

    fn walk(&mut self, side: Side) {
        let (list, sel) = match side {
            Side::Up => (&self.up, self.sel_up),
            Side::Down => (&self.down, self.sel_down),
        };
        let Some(e) = list.get(sel) else {
            self.status = format!(
                "nothing {}stream",
                if side == Side::Up { "up" } else { "down" }
            );
            return;
        };
        let target = e.item;
        let from = self.focus;
        self.set_focus_ref(target, true);
        // Select where we came from on the other side, so the opposite key walks back; the
        // keys are now in the link lists, also when the walk started in the left pane.
        self.active = side;
        self.pane = Pane::Lists;
        if let Some(from) = from {
            match side {
                Side::Up => {
                    if let Some(p) = self.down.iter().position(|e| e.item == from) {
                        self.sel_down = p;
                    }
                }
                Side::Down => {
                    if let Some(p) = self.up.iter().position(|e| e.item == from) {
                        self.sel_up = p;
                    }
                }
            }
        }
    }

    /// The search's documents: the files of this project that hold items, by path, with
    /// "doc" where an item has its type.
    fn doc_opts(&self) -> Vec<Opt> {
        let mut files: Vec<&str> = self
            .ws
            .project()
            .items
            .iter()
            .map(|i| i.file.as_str())
            .collect();
        files.sort_unstable();
        files.dedup();
        files
            .into_iter()
            .map(|f| Opt {
                label: format!("doc  {f}"),
                // `_`, `-` and `.` read as spaces too: "long name" finds Long_Name.md.
                search: format!("{f} {} doc", f.replace(['_', '-', '.'], " ")),
                value: format!("{DOC_OPT}{f}"),
            })
            .collect()
    }

    /// `file` in the Document perspective, its first item focused.
    pub(super) fn open_document(&mut self, file: &str) -> Action {
        let first = self
            .ws
            .project()
            .items
            .iter()
            .filter(|i| i.file == file)
            .min_by_key(|i| i.line)
            .map(|i| i.id.clone());
        if let Some(id) = first {
            self.focus_id(&id, true);
        }
        let a = self.set_perspective(Perspective::Document);
        if self.doc.as_ref().is_none_or(|d| d.doc.file != file) {
            self.open_doc(0, file);
        }
        a
    }

    /// A picker line for an item of this project or of an external one.
    fn item_opt(&self, r: ItemRef) -> Opt {
        let it = self.ws.item_ref(r);
        let sum = self.ws.summary_ref(r);
        let key = sum.key.unwrap_or_default();
        let project = match &sum.project {
            Some(p) => format!("  [{p}]"),
            None => String::new(),
        };
        Opt {
            label: format!(
                "{}{}  {}  {}{project}",
                if key.is_empty() {
                    String::new()
                } else {
                    format!("{key}  ")
                },
                it.short_id(),
                it.item_type,
                it.title
            ),
            search: format!(
                "{key} {} {} {} {}{project}",
                it.title,
                it.item_type,
                it.short_id(),
                it.data
            ),
            value: it.id.clone(),
        }
    }

    /// The items of the loaded external projects that `keep` accepts.
    fn external_items(&self, keep: impl Fn(ItemRef) -> bool) -> Vec<ItemRef> {
        let snap = self.ws.snapshot();
        let w = snap.world();
        let mut out = Vec::new();
        for k in 1..w.members.len() {
            let Some(m) = w.member(k) else { continue };
            for item in 0..m.project.items.len() {
                let r = ItemRef { project: k, item };
                if keep(r) {
                    out.push(r);
                }
            }
        }
        out
    }

    /// The items whose key item `f`'s text mentions once, as `tyr ref` finds mentions: those
    /// it can turn into references.
    pub fn mentioned(&self, f: ItemRef) -> Vec<ItemRef> {
        let it = self.ws.item_ref(f);
        let text = tyr_core::refs::without_refs(&it.data);
        let model = &self.ws.project().model;
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
        let snap = self.ws.snapshot();
        let w = snap.world();
        let mut out = Vec::new();
        for k in 0..w.members.len() {
            let Some(m) = w.member(k) else { continue };
            for (i, x) in m.project.items.iter().enumerate() {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                if r == f {
                    continue;
                }
                let Some(key) = item_key(m.project, x) else {
                    continue;
                };
                let found = text.match_indices(key.as_str()).any(|(at, _)| {
                    !word(text[..at].chars().next_back())
                        && !word(text[at + key.len()..].chars().next())
                });
                // A quick look first, then as `tyr ref` would find it.
                let once = || {
                    tyr_core::edit::mention_count(
                        model,
                        &it.path,
                        tyr_core::edit::RefHost::Item(&it.id),
                        &key,
                    )
                    .is_ok_and(|n| n == 1)
                };
                if found && f.is_local() && once() {
                    out.push(r);
                }
            }
        }
        out
    }

    /// Picker over items, optionally limited to some, followed by `external` items of
    /// other projects.
    pub fn item_picker(&self, title: &str, only: Option<&[usize]>, external: &[ItemRef]) -> Picker {
        let p = &self.ws.project();
        let all: Vec<usize> = (0..p.items.len()).collect();
        let shown = |r: &ItemRef| {
            let it = self.ws.item_ref(*r);
            !it.id.is_empty() && (self.tree.show_obsolete || !it.obsolete)
        };
        let options = only
            .unwrap_or(&all)
            .iter()
            .map(|&i| ItemRef::local(i))
            .chain(external.iter().copied())
            .filter(shown)
            .map(|r| self.item_opt(r))
            .collect();
        Picker::new(title, options)
    }

    /// `P`: the projects in the tree (Browse, the tree shown), the focused item's project
    /// selected, and a line about them in the status.
    fn show_projects(&mut self) {
        // Without external projects there is nothing to show in the tree: the line only.
        if self.ws.snapshot().externals.is_empty() {
            self.status = self.projects_status();
            return;
        }
        self.perspective = Perspective::Browse;
        self.tree.visible = true;
        self.pane = Pane::Tree;
        self.tree.rebuild(&self.ws);
        let k = self.focus.map(|f| f.project).unwrap_or(0);
        self.tree.select_project(k);
        self.status = self.projects_status();
    }

    /// One line about this project and its external ones, for the status line; with
    /// `--mcp`, where its MCP endpoint is.
    fn projects_status(&self) -> String {
        let line = self.projects_line();
        // The MCP endpoint first: the projects are in the tree.
        match &self.mcp {
            Some(m) => format!("{m}; {line}"),
            None => line,
        }
    }

    /// Ctrl+F: find in the item's text (Browse) or the document (Document), the last
    /// text looked for offered again.
    fn open_find(&mut self) -> Action {
        let can = match self.perspective {
            Perspective::Browse => self.focus.is_some(),
            Perspective::Document => self.doc.is_some(),
            _ => false,
        };
        if !can {
            self.status = match self.perspective {
                Perspective::Browse | Perspective::Document => "nothing to find in: no item is open".into(),
                _ => "find (ctrl+f) works in an item's text (1 Browse) and in a document (2 Document)".into(),
            };
            return Action::None;
        }
        let mut f = super::find::Find {
            query: self.find_last.clone(),
            current: 0,
        };
        self.find_go(&mut f, None);
        self.mode = Mode::Find(f);
        Action::None
    }

    fn find_key(&mut self, mut f: super::find::Find, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => {
                self.find_last = f.query;
                return Action::None;
            }
            KeyCode::Enter | KeyCode::Down => self.find_go(&mut f, Some(1)),
            KeyCode::Up | KeyCode::BackTab => self.find_go(&mut f, Some(-1)),
            KeyCode::Char('n') if ctrl => self.find_go(&mut f, Some(1)),
            KeyCode::Char('p') if ctrl => self.find_go(&mut f, Some(-1)),
            // The reading pane still scrolls.
            KeyCode::PageDown => {
                self.scroll_reading(1, true);
            }
            KeyCode::PageUp => {
                self.scroll_reading(-1, true);
            }
            _ => {
                let before = f.query.clone();
                input_key(&mut f.query, key);
                if f.query != before {
                    self.find_go(&mut f, None);
                }
            }
        }
        self.find_last = f.query.clone();
        self.mode = Mode::Find(f);
        Action::None
    }

    /// The matches of `query` in what the view shows, with the row each is drawn at, and
    /// the row shown at the top.
    pub fn find_hits(&self, query: &str) -> (Vec<super::find::Hit>, Vec<usize>, usize) {
        use super::find;
        match self.perspective {
            Perspective::Document => {
                let Some(d) = &self.doc else {
                    return Default::default();
                };
                let laid = self.doc_laid(d.size.get().0 as usize).unwrap_or_default();
                let h = find::hits(&laid.lines, query);
                let rows = h.iter().map(|h| h.line).collect();
                (h, rows, d.scroll)
            }
            _ => {
                let width = self
                    .hits
                    .borrow()
                    .text
                    .map_or(80, |r| r.width.max(1) as usize);
                let lines = super::ui::focused_text_rows(self, width as u16);
                let h = find::hits(&lines, query);
                let rows = h.iter().map(|x| x.line).collect();
                (h, rows, self.scroll as usize)
            }
        }
    }

    /// Go to a match of `f`: the first from where the view is (`None`), or the next or
    /// previous one, and scroll it into view.
    fn find_go(&mut self, f: &mut super::find::Find, step: Option<isize>) {
        let (hits, rows, top) = self.find_hits(&f.query);
        if hits.is_empty() {
            f.current = 0;
            return;
        }
        let n = hits.len() as isize;
        f.current = match step {
            None => super::find::first_from(&rows, top),
            Some(by) => (f.current as isize + by).rem_euclid(n) as usize,
        };
        let row = rows[f.current];
        match self.perspective {
            Perspective::Document => {
                if let Some(d) = &mut self.doc {
                    let h = d.size.get().1.max(1) as usize;
                    if row < d.scroll || row >= d.scroll + h {
                        d.scroll = row.saturating_sub(h / 3);
                    }
                }
            }
            _ => {
                let h = self
                    .hits
                    .borrow()
                    .text
                    .map_or(10, |r| r.height.max(1) as usize);
                let top = self.scroll as usize;
                if row < top || row >= top + h {
                    self.scroll = row.saturating_sub(h / 3) as u16;
                }
            }
        }
    }

    /// A message from the MCP server this UI runs (`tyr tui --mcp`).
    pub fn incoming(&mut self, m: crate::tui::Incoming) {
        match m {
            crate::tui::Incoming::Point(r) => {
                if let Some(k) = self.requests.iter().position(|x| x.request == r.request) {
                    // An answer, a place seen or marked: no new line in the status. Asked
                    // again (the agent pointed at the same places): said once more.
                    let again = r.asked != self.requests[k].asked && r.answer.waiting();
                    self.requests[k] = r;
                    if !again {
                        return;
                    }
                    let r = &self.requests[k];
                    self.status = format!(
                        "⚑ {} points you again at {}{} — ! to look",
                        r.from,
                        r.what(),
                        r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                    );
                    return;
                }
                if !r.answer.waiting() {
                    return;
                }
                self.status = format!(
                    "⚑ {} points you at {}{} — ! to look",
                    r.from,
                    r.what(),
                    r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                );
                self.requests.push(r);
            }
            crate::tui::Incoming::Changed(c) => {
                if let Some(c) = c {
                    self.activity.expect(&c);
                }
                self.files_changed_by(true);
            }
            // The server watches each project it serves; read again only once.
            crate::tui::Incoming::History => {
                if tyr_core::vcs::watch_state(&self.vcs_paths) != self.vcs_disk {
                    self.history_changed();
                }
            }
        }
    }

    /// The requests still waiting for the user (the ⚑ count).
    pub fn waiting_requests(&self) -> usize {
        self.requests.iter().filter(|r| r.answer.waiting()).count()
    }

    /// `!`: back to the request being gone through, else the requests to choose from
    /// (one waiting: that one).
    fn show_requests(&mut self) {
        if let Some(id) = self.touring.clone()
            && self
                .requests
                .iter()
                .any(|r| r.request == id && r.answer.waiting())
        {
            self.open_request(&id);
            return;
        }
        if self.requests.is_empty() {
            self.status = match &self.mcp {
                // The address only: `P` shows the token.
                Some(m) => format!(
                    "no requests from agents; {}",
                    m.split(", token").next().unwrap_or(m)
                ),
                None => "no requests: agents reach this UI with `tyr tui --mcp`".into(),
            };
            return;
        }
        let waiting: Vec<&PointRequest> = self
            .requests
            .iter()
            .filter(|r| r.answer.waiting())
            .collect();
        if let [one] = waiting.as_slice() {
            let id = one.request.clone();
            self.open_request(&id);
            return;
        }
        let now = tyr_server_now();
        // Newest first among the waiting, then the answered.
        let mut list: Vec<&PointRequest> = self.requests.iter().collect();
        list.sort_by_key(|r| (!r.answer.waiting(), std::cmp::Reverse(r.asked)));
        let options = list
            .into_iter()
            .map(|r| {
                let state = if r.answer.waiting() {
                    String::new()
                } else {
                    format!(" ({})", r.answer.name())
                };
                let label = format!(
                    "{} — {}, {}{state}{}",
                    r.what(),
                    r.from,
                    tyr_core::api::activity::ago(r.asked, now),
                    r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                );
                Opt {
                    search: label.clone(),
                    label,
                    value: r.request.clone(),
                }
            })
            .collect();
        self.mode = Mode::Requests(Picker::new(
            "Pointed out by agents: enter opens one, esc closes",
            options,
        ));
    }

    /// Show request `id`: its message and places, the next place to see selected.
    pub fn open_request(&mut self, id: &str) {
        let Some(r) = self.requests.iter().find(|r| r.request == id) else {
            return;
        };
        let sel = r.next().unwrap_or(0);
        self.mode = Mode::Request(RequestView {
            id: id.to_string(),
            sel,
            scroll: 0,
        });
    }

    fn request_key(&mut self, mut v: RequestView, key: KeyEvent) -> Action {
        let Some(r) = self.requests.iter().find(|r| r.request == v.id).cloned() else {
            return Action::None;
        };
        let n = r.targets.len();
        // Ctrl+D/U page and Ctrl+P/N select, as everywhere: never an answer.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('d') => v.scroll = v.scroll.saturating_add(5),
                KeyCode::Char('u') => v.scroll = v.scroll.saturating_sub(5),
                KeyCode::Char('p') => v.sel = v.sel.saturating_sub(1),
                KeyCode::Char('n') => v.sel = (v.sel + 1).min(n.saturating_sub(1)),
                _ => {}
            }
            self.mode = Mode::Request(v);
            return Action::None;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => v.sel = (v.sel + 1).min(n.saturating_sub(1)),
            KeyCode::PageDown => v.scroll = v.scroll.saturating_add(5),
            KeyCode::PageUp => v.scroll = v.scroll.saturating_sub(5),
            KeyCode::Enter => return self.go_place(&r, v.sel),
            KeyCode::Char('p') => match r.targets.get(v.sel).and_then(|t| t.place.pin_ref()) {
                Some(reference) => self.pin_place(&reference),
                None => self.status = "this place is no item or document to pin".into(),
            },
            KeyCode::Char('n') => match r.next() {
                Some(k) => return self.go_place(&r, k),
                None => self.status = "every place is seen: d marks it done".into(),
            },
            KeyCode::Char('d') => {
                self.answer_point(&r, "done");
                return Action::None;
            }
            KeyCode::Char('l') => {
                self.answer_point(&r, "later");
                return Action::None;
            }
            KeyCode::Delete => {
                self.answer_point(&r, "dismissed");
                return Action::None;
            }
            _ => {}
        }
        self.mode = Mode::Request(v);
        Action::None
    }

    /// Answer a request `later`, `dismissed` or `done`.
    fn answer_point(&mut self, r: &PointRequest, answer: &str) {
        self.answers
            .push(serde_json::json!({"request": r.request, "answer": answer}));
        if let Some(x) = self.requests.iter_mut().find(|x| x.request == r.request) {
            x.answer = match answer {
                "later" => Answer::Later,
                "done" => Answer::Done,
                _ => Answer::Dismissed,
            };
        }
        if answer != "later" {
            self.touring = None;
        }
        self.status = match answer {
            "later" => "kept for later: ! shows it".into(),
            "done" => format!("done: {}", r.what()),
            _ => format!("dismissed: {}", r.what()),
        };
    }

    /// Go to place `k` of request `r`, marking it seen; what could not be shown is said
    /// in the status line, with the place's note.
    fn go_place(&mut self, r: &PointRequest, k: usize) -> Action {
        let Some(t) = r.targets.get(k) else {
            return Action::None;
        };
        self.answers
            .push(serde_json::json!({"request": r.request, "seen": k}));
        if let Some(m) = self
            .requests
            .iter_mut()
            .find(|x| x.request == r.request)
            .and_then(|x| x.marks.get_mut(k))
        {
            m.seen = true;
        }
        self.touring = Some(r.request.clone());
        let home = self.ws.project().model.id.as_deref().unwrap_or("_");
        let elsewhere = r.project != home && r.project != "_";
        let mut notes: Vec<String> = Vec::new();
        let mut action = Action::None;
        let focus =
            |app: &mut App, item: &str, notes: &mut Vec<String>| match app.ws.resolve_any(item) {
                Ok(f) => {
                    app.set_focus_ref(f, true);
                    true
                }
                Err(e) => {
                    notes.push(e.message);
                    false
                }
            };
        match &t.place {
            Place::Item { item, perspective } => {
                if focus(self, item, &mut notes) {
                    let p = if perspective.as_deref() == Some("doc") {
                        Perspective::Document
                    } else {
                        Perspective::Browse
                    };
                    action = self.set_perspective(p);
                }
            }
            Place::Document { file, line } => {
                if elsewhere {
                    notes.push(format!(
                        "{file} is in project {}: open it with `tyr tui` there",
                        r.project
                    ));
                } else {
                    // The item at the line (or the first after it), so that the document
                    // opens there.
                    let at = self
                        .ws
                        .project()
                        .items
                        .iter()
                        .filter(|i| i.file == *file)
                        .filter(|i| line.is_none_or(|l| i.line <= l))
                        .max_by_key(|i| i.line)
                        .or_else(|| {
                            self.ws
                                .project()
                                .items
                                .iter()
                                .filter(|i| i.file == *file)
                                .min_by_key(|i| i.line)
                        })
                        .map(|i| i.id.clone());
                    if let Some(id) = at {
                        self.focus_id(&id, true);
                    }
                    action = self.set_perspective(Perspective::Document);
                    if self.doc.as_ref().is_none_or(|d| d.doc.file != *file)
                        && !self.open_doc(0, file)
                    {
                        notes.push(std::mem::take(&mut self.status));
                    }
                }
            }
            Place::Perspective { perspective } => match perspective_of(perspective) {
                Some(p) => action = self.set_perspective(p),
                None => notes.push(format!("the terminal UI has no {perspective} perspective")),
            },
            Place::Link {
                item,
                link_type,
                target,
            } => {
                if focus(self, item, &mut notes) {
                    if self.reviews_links() {
                        action = self.set_perspective(Perspective::Review);
                        let ids = (self.ws.resolve_any(item), self.ws.resolve_any(target));
                        if let (Ok(a), Ok(b)) = ids {
                            let (a, b) = (
                                self.ws.item_ref(a).id.clone(),
                                self.ws.item_ref(b).id.clone(),
                            );
                            if let Some(rv) = &mut self.rev
                                && rv.loading
                            {
                                rv.want_link = Some((a, link_type.clone(), b));
                            } else if let Some(rv) = &mut self.rev
                                && !rv.select_link(&a, link_type, &b)
                            {
                                notes.push(format!(
                                    "{} no longer waits for review",
                                    t.place.label()
                                ));
                            }
                        }
                    } else {
                        notes.push(format!(
                            "{}: this project reviews no links (no link type has `review: true`)",
                            t.place.label()
                        ));
                    }
                }
            }
            Place::Change { item, base } => {
                if focus(self, item, &mut notes) {
                    if self.has_vcs() {
                        self.open_impact(base.clone());
                    } else {
                        notes.push(NO_VCS.into());
                    }
                }
            }
            Place::Problems { item, file } => {
                if let Some(i) = item {
                    focus(self, i, &mut notes);
                }
                action = self.set_perspective(Perspective::Check);
                if item.is_none()
                    && let Some(f) = file
                {
                    let rows = self.check.rows();
                    let at = rows.iter().position(|row| {
                        matches!(row, super::check::Row::Problem(p) if self.check.problems[*p].diagnostic.file == *f)
                    });
                    match at {
                        Some(k) => self.check_sel = k,
                        None => notes.push(format!("no problems in {f} now")),
                    }
                }
            }
            Place::Unknown => notes.push("a place this version of tyr cannot show".into()),
        }
        let n = r.targets.len();
        let lead = if n > 1 {
            format!("⚑ {}/{n} ", k + 1)
        } else {
            "⚑ ".into()
        };
        let mut line = format!("{lead}{}", t.place.label());
        if let Some(note) = &t.note {
            line.push_str(&format!(": {note}"));
        }
        if let Some(since) = r.marks.get(k).and_then(|m| m.since.as_ref()) {
            line.push_str(&format!(" ({since})"));
        }
        if !notes.is_empty() {
            line.push_str(&format!(" — {}", notes.join("; ")));
        }
        line.push_str(if n > 1 {
            " — ! back to the request"
        } else {
            " — ! to answer"
        });
        self.status = line;
        action
    }

    /// One line about this project and its external ones.
    fn projects_line(&self) -> String {
        let snap = self.ws.snapshot();
        if snap.externals.is_empty() {
            return match &snap.project.model.id {
                Some(id) => format!("project {id}; no external projects"),
                None => "no external projects".into(),
            };
        }
        let parts: Vec<String> = snap
            .externals
            .iter()
            .map(|e| match e.loaded() {
                Some(l) => {
                    let n = l.project.items.len();
                    format!("{} ({n} item{})", e.id, crate::render::plural(n))
                }
                None => format!("{} (not available)", e.id),
            })
            .collect();
        format!("external projects: {}", parts.join(", "))
    }

    // -----------------------------------------------------------------------------------------
    // Wizards

    /// The focused item's fields of several lines that have a value, as a reader sees them.
    pub fn long_values(&self, i: tyr_core::graph::ItemRef) -> Vec<LongValue> {
        let it = self.ws.item_ref(i);
        let snap = self.ws.snapshot();
        let world = snap.world();
        let project = world.member(i.project).unwrap_or(world.own()).project;
        let Some(def) = project.model.item_type(&it.item_type) else {
            return Vec::new();
        };
        (def.fields.iter())
            .filter(|f| f.kind.is_long())
            .filter_map(|f| {
                let v = it.fields.get(&f.name)?.as_str()?;
                let markdown = matches!(f.kind, FieldKind::Markdown);
                Some(LongValue {
                    name: f.name.clone(),
                    value: if markdown {
                        tyr_core::refs::display_field(&world, i, &f.name, v)
                    } else {
                        v.to_string()
                    },
                    markdown,
                    links: if markdown {
                        Vec::new()
                    } else {
                        tyr_core::refs::field_autolinks(&world, i, &f.name, v)
                    },
                })
            })
            .collect()
    }

    /// Read the focused item's fields of several lines whole.
    fn open_reader(&mut self) {
        let Some(f) = self.focus else { return };
        let sum = self.ws.summary_ref(f);
        self.mode = Mode::Reader(Reader {
            name: sum.key.clone().unwrap_or(sum.short_id.clone()),
            fields: self.long_values(f),
            scroll: 0,
            max: Default::default(),
        });
    }

    fn reader_key(&mut self, mut r: Reader, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let by: Option<i32> = match key.code {
            KeyCode::Up | KeyCode::Char('k') if !ctrl => Some(-1),
            KeyCode::Down | KeyCode::Char('j') if !ctrl => Some(1),
            KeyCode::PageUp => Some(-10),
            KeyCode::PageDown | KeyCode::Char(' ') => Some(10),
            KeyCode::Char('u') if ctrl => Some(-10),
            KeyCode::Char('d') if ctrl => Some(10),
            KeyCode::Home | KeyCode::Char('g') => Some(-100_000),
            KeyCode::End | KeyCode::Char('G') => Some(100_000),
            _ => None,
        };
        match (by, key.code) {
            (Some(by), _) => {
                let max = i32::from(r.max.get());
                r.scroll = (i32::from(r.scroll) + by).clamp(0, max) as u16;
            }
            (None, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('v')) => {
                return Action::None;
            }
            _ => {}
        }
        self.mode = Mode::Reader(r);
        Action::None
    }

    /// When the set-field wizard has chosen a field of several lines of an item: the edit
    /// in your editor, instead of a prompt.
    fn long_field_edit(&self, w: &Wizard) -> Option<FieldEdit> {
        if w.kind != WizardKind::SetField || w.answers.len() != 1 {
            return None;
        }
        let o = self.origin(w)?;
        let it = &self.ws.project().items[o];
        let f = (self.ws.project().model.item_type(&it.item_type))?
            .field(&w.answers[0])
            .filter(|f| f.kind.is_long() && f.derive.is_none())?;
        let value = (it.raw_fields.iter())
            .find(|r| r.name == f.name)
            .map(|r| tyr_core::model::long_value(&r.value))
            .unwrap_or_default();
        Some(FieldEdit {
            item: it.id.clone(),
            name: item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string()),
            hash: it.hash(),
            field: f.name.clone(),
            markdown: matches!(f.kind, FieldKind::Markdown),
            value,
        })
    }

    /// Write a field edited in your editor; the status says what changed. `kept`: the
    /// file the edited text is in, named when the write is refused (it is kept then).
    pub fn write_field(&mut self, e: &FieldEdit, value: &str, kept: Option<&Path>) -> String {
        let done = self.locked(|app| {
            let r = set::run(
                &mut app.ws,
                &set::SetArgs {
                    item: e.item.clone(),
                    fields: vec![format!("{}={value}", e.field)],
                    expected: Some(e.hash.clone()),
                    ..Default::default()
                },
            )?;
            Ok(r)
        });
        let msg = match done {
            Ok(r) => match r.changed.first() {
                None => format!("{} {} unchanged", e.name, e.field),
                Some(c) => with_findings(
                    format!(
                        "{} {}: {} → {}",
                        e.name,
                        c.name,
                        c.old
                            .as_deref()
                            .map_or("(not set)".into(), crate::render::first_line_of),
                        c.new
                            .as_deref()
                            .map_or("(removed)".into(), crate::render::first_line_of),
                    ),
                    &r.findings,
                ),
            },
            Err(err) => match kept {
                Some(path) => format!("error: {err:#}; your text is kept in {}", path.display()),
                None => format!("error: {err:#}"),
            },
        };
        self.after_write(msg)
    }

    fn start(&mut self, kind: WizardKind) {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return;
        }
        // A document's fields are set from its file row.
        let doc = self.tree_doc().filter(|_| kind == WizardKind::SetField);
        let origin = match doc {
            Some((0, path)) => path,
            Some((k, _)) => {
                self.status = self.change_elsewhere(&self.project_id(k).unwrap_or_default());
                return;
            }
            // An item of another project is not changed from here.
            // (Its document's list is changed: that is the document's project.)
            None if self.focus.is_some_and(|r| !r.is_local()) && kind != WizardKind::RemoveList => {
                self.own_focus();
                return;
            }
            None => self.focused_id().unwrap_or_default(),
        };
        if origin.is_empty() && !matches!(kind, WizardKind::Child) {
            self.status = "no item in focus".into();
            return;
        }
        let w = Wizard {
            kind,
            origin,
            answers: Vec::new(),
            prompt: Prompt::Input(Input {
                title: String::new(),
                hint: String::new(),
                value: String::new(),
            }),
        };
        self.advance(w);
    }

    /// The document of the tree's selected file row (its project and path), while the
    /// tree has the keys: the item pane then shows it, and the actions are its.
    pub fn tree_doc(&self) -> Option<(usize, String)> {
        // Only in Browse: elsewhere the left pane is not the tree of files.
        if self.perspective != Perspective::Browse || self.pane != Pane::Tree || !self.tree.visible
        {
            return None;
        }
        let (k, path) = self.tree.selected()?.document()?;
        Some((k, path.to_string()))
    }

    fn origin(&self, w: &Wizard) -> Option<usize> {
        self.ws.graph().by_id.get(&w.origin).copied()
    }

    /// Ask the next question, or run the wizard when all answers are in.
    fn advance(&mut self, mut w: Wizard) {
        match self.next_prompt(&w) {
            Ok(Some(p)) => {
                w.prompt = p;
                self.mode = Mode::Wizard(w);
            }
            Ok(None) => {
                let msg = match self.locked(|app| app.finish(&w)) {
                    Ok(msg) => msg,
                    Err(e) => format!("error: {e:#}"),
                };
                self.status = self.after_write(msg);
            }
            Err(e) => self.status = format!("error: {e:#}"),
        }
    }

    fn next_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let model = &self.ws.project().model;
        let items = &self.ws.project().items;
        let a = &w.answers;
        match w.kind {
            WizardKind::Link => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                let ft = &items[from].item_type;
                match a.len() {
                    0 => {
                        let targets: Vec<usize> = (0..items.len())
                            .filter(|&t| {
                                t != from
                                    && !model.links_between(ft, &items[t].item_type).is_empty()
                            })
                            .collect();
                        // Items of external projects the rules allow as targets.
                        let external = self.external_items(|r| {
                            let snap = self.ws.snapshot();
                            let ty = snap.world().type_name(r, 0);
                            !model.links_between(ft, &ty).is_empty()
                        });
                        if targets.is_empty() && external.is_empty() {
                            anyhow::bail!("the model allows no links from {ft}");
                        }
                        Ok(Some(Prompt::Pick(self.item_picker(
                            "Link to",
                            Some(&targets),
                            &external,
                        ))))
                    }
                    1 => {
                        let to = self.ws.resolve_any(&a[0])?;
                        let to_type = self.ws.snapshot().world().type_name(to, 0);
                        let allowed = model.links_between(ft, &to_type);
                        if allowed.len() == 1 {
                            return Ok(None);
                        }
                        let default = model.default_link(ft, &to_type).ok();
                        let mut names: Vec<&str> = allowed.clone();
                        names.sort_by_key(|n| Some(n.to_string()) != default);
                        Ok(Some(Prompt::Pick(Picker::new(
                            "Link type",
                            names
                                .iter()
                                .map(|n| Opt {
                                    label: n.to_string(),
                                    search: n.to_string(),
                                    value: n.to_string(),
                                })
                                .collect(),
                        ))))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::RefMention | WizardKind::RefList if a.is_empty() => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                let all = self.external_items(|_| true);
                if w.kind == WizardKind::RefMention {
                    let found = self.mentioned(ItemRef::local(from));
                    let local: Vec<usize> = found
                        .iter()
                        .filter(|r| r.is_local())
                        .map(|r| r.item)
                        .collect();
                    let external: Vec<ItemRef> =
                        found.into_iter().filter(|r| !r.is_local()).collect();
                    Ok(Some(Prompt::Pick(self.item_picker(
                        "Refer to the item it mentions",
                        Some(&local),
                        &external,
                    ))))
                } else {
                    let local: Vec<usize> = (0..items.len()).filter(|&i| i != from).collect();
                    Ok(Some(Prompt::Pick(self.item_picker(
                        "List the item",
                        Some(&local),
                        &all,
                    ))))
                }
            }
            WizardKind::RefMention | WizardKind::RefList => Ok(None),
            WizardKind::Move => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                match a.len() {
                    0 => {
                        // Only next to items in files the item's type may be in.
                        let others: Vec<usize> = (0..items.len())
                            .filter(|&i| i != from)
                            .filter(|&i| {
                                tyr_core::api::moving::allowed_in(
                                    model,
                                    std::iter::once(self.ws.item(from)),
                                    &self.ws.item(i).path,
                                )
                                .is_ok()
                            })
                            .collect();
                        if others.is_empty() {
                            anyhow::bail!("there is no other item to move it next to");
                        }
                        Ok(Some(Prompt::Pick(self.item_picker(
                            "Move it next to",
                            Some(&others),
                            &[],
                        ))))
                    }
                    1 => {
                        let to = self.ws.resolve_own(&a[0], "move next to")?;
                        let markdown = (model.file_type_for(&self.ws.item(to).path))
                            .is_some_and(|ft| ft.layout().markdown);
                        // Before an item only in Markdown; in a source file, after it.
                        let name = {
                            let s = self.ws.summary(to);
                            s.key.unwrap_or(s.short_id)
                        };
                        let mut places = vec!["after"];
                        if markdown {
                            places.insert(0, "before");
                        }
                        Ok(Some(Prompt::Pick(Picker::new(
                            "Put it",
                            places
                                .iter()
                                .map(|p| Opt {
                                    label: format!("{p} {name}"),
                                    search: p.to_string(),
                                    value: p.to_string(),
                                })
                                .collect(),
                        ))))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                // The example names a type the model has.
                let first = self.ws.project().model.items.first();
                let example = first.map_or("sw_req", |t| t.name.as_str());
                let query = Prompt::Input(Input {
                    title: "Items where".into(),
                    hint: format!("a CEL query, as `tyr list -q` takes it: type == \"{example}\""),
                    value: String::new(),
                });
                Ok(match (&w.kind, a.len()) {
                    (WizardKind::RefQuery, 0) => Some(query),
                    (WizardKind::RefTable, 0) => Some(Prompt::Input(Input {
                        title: "Table columns".into(),
                        hint: format!(
                            "separated by commas: fields, or {}",
                            tyr_core::api::list::TABLE_COLUMNS.join(", ")
                        ),
                        value: "key, title".into(),
                    })),
                    (WizardKind::RefTable, 1) => Some(query),
                    _ => None,
                })
            }
            WizardKind::SetField => {
                // An item's fields, or a document's (the origin is then its path).
                let (name, def, raw) = match self.origin(w) {
                    Some(o) => {
                        let it = &items[o];
                        let def = model
                            .item_type(&it.item_type)
                            .ok_or_else(|| anyhow::anyhow!("unknown type {}", it.item_type))?;
                        let name =
                            item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string());
                        (name, def, &it.raw_fields)
                    }
                    None => {
                        let d = self
                            .ws
                            .project()
                            .doc(&w.origin)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        (d.key.clone(), &model.documents, &d.raw_fields)
                    }
                };
                let current = |f: &str| {
                    raw.iter()
                        .find(|r| r.name == f)
                        .map(|r| r.value.trim().to_string())
                };
                let opt = |label: String, value: &str| Opt {
                    search: label.clone(),
                    label,
                    value: value.to_string(),
                };
                match a.len() {
                    0 => Ok(Some(Prompt::Pick(Picker::new(
                        format!("Set a field of {name}"),
                        def.fields
                            .iter()
                            .map(|f| {
                                if f.derive.is_some() {
                                    // Computed: choosing it says what to set instead.
                                    return opt(format!("{:<14} (derived)", f.name), &f.name);
                                }
                                let now = current(&f.name).map_or_else(
                                    || "(not set)".into(),
                                    |v| crate::render::first_line_of(&v),
                                );
                                let req = if f.required { "  required" } else { "" };
                                let long = if f.kind.is_long() {
                                    "  (in your editor)"
                                } else {
                                    ""
                                };
                                opt(format!("{:<14} {now}{req}{long}", f.name), &f.name)
                            })
                            .collect(),
                    )))),
                    1 => {
                        let f = def
                            .field(&a[0])
                            .ok_or_else(|| anyhow::anyhow!("no field {}", a[0]))?;
                        tyr_core::derive::refuse_write(f)?;
                        let now = current(&f.name);
                        let title = format!(
                            "{} of {name}: {} → ?",
                            f.name,
                            now.clone().unwrap_or_else(|| "(not set)".into())
                        );
                        let remove = (!f.required && now.is_some())
                            .then(|| opt("(remove the field)".into(), ""));
                        if f.multiple {
                            let values = f.values(now.as_deref().unwrap_or("")).unwrap_or_default();
                            return Ok(Some(match &f.kind {
                                FieldKind::Enum(all) => Prompt::Pick(Picker::checklist(
                                    format!(
                                        "{} of {name}: {}  (space ticks, enter sets)",
                                        f.name,
                                        now.as_deref().unwrap_or("(not set)")
                                    ),
                                    all.iter().map(|v| opt(v.clone(), v)).collect(),
                                    &values,
                                )),
                                kind => Prompt::Input(Input {
                                    title,
                                    hint: format!(
                                        "{}, several separated by commas{}",
                                        kind.describe(),
                                        if f.required {
                                            ""
                                        } else {
                                            "; empty removes the field"
                                        }
                                    ),
                                    value: values.join(", "),
                                }),
                            }));
                        }
                        Ok(Some(match &f.kind {
                            FieldKind::Enum(values) => Prompt::Pick(Picker::new(
                                title,
                                values
                                    .iter()
                                    .map(|v| {
                                        let mark = if now.as_deref() == Some(v) {
                                            "  (now)"
                                        } else {
                                            ""
                                        };
                                        opt(format!("{v}{mark}"), v)
                                    })
                                    .chain(remove)
                                    .collect(),
                            )),
                            FieldKind::Bool => Prompt::Pick(Picker::new(
                                title,
                                ["true", "false"]
                                    .iter()
                                    .map(|v| opt(v.to_string(), v))
                                    .chain(remove)
                                    .collect(),
                            )),
                            kind => Prompt::Input(Input {
                                title,
                                hint: if f.required {
                                    kind.describe()
                                } else {
                                    format!("{}; empty removes the field", kind.describe())
                                },
                                value: now.unwrap_or_default(),
                            }),
                        }))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::Unlink => {
                let o = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                if a.is_empty() {
                    let it = &items[o];
                    if it.links.is_empty() {
                        anyhow::bail!(
                            "it has no links of its own; a link written in another item is removed there"
                        );
                    }
                    let options = it
                        .links
                        .iter()
                        .map(|l| {
                            let reference = match &l.project {
                                Some(p) => format!("{p}:{}", l.target),
                                None => l.target.clone(),
                            };
                            let target = match self.ws.resolve_any(&reference) {
                                Ok(r) => {
                                    let s = self.ws.summary_ref(r);
                                    format!("{} {}", s.key.unwrap_or(s.short_id), s.title)
                                }
                                Err(_) => format!("{} (not found)", l.target),
                            };
                            let label = format!("{} → {target}", l.link_type);
                            Opt {
                                search: label.clone(),
                                label,
                                value: format!("{}\t{reference}", l.link_type),
                            }
                        })
                        .collect();
                    return Ok(Some(Prompt::Pick(Picker::new(
                        "Remove which link?",
                        options,
                    ))));
                }
                Ok(None)
            }
            WizardKind::ImpactBase => Ok(None),
            WizardKind::Obsolete => {
                let o = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                if a.is_empty() {
                    let it = &items[o];
                    let name = item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string());
                    let (title, label) = if it.obsolete {
                        (
                            format!("Bring {name} back?"),
                            format!("yes, make {name} active again"),
                        )
                    } else {
                        (
                            format!("Mark {name} obsolete?"),
                            format!(
                                "yes, retire {name}: kept, but left out of listings and coverage"
                            ),
                        )
                    };
                    return Ok(Some(Prompt::Pick(Picker::new(
                        title,
                        vec![Opt {
                            search: label.clone(),
                            label,
                            value: "yes".into(),
                        }],
                    ))));
                }
                Ok(None)
            }
            WizardKind::RemoveList => {
                if !a.is_empty() {
                    return Ok(None);
                }
                let shown = (self.focus.and_then(|f| self.shown_in_doc(f)))
                    .ok_or_else(|| anyhow::anyhow!("the document no longer shows it"))?;
                let kind = if shown.table { "table" } else { "list" };
                let label = format!("yes, {}", tyr_core::refs::removal(kind, shown.written));
                Ok(Some(Prompt::Pick(Picker::new(
                    format!(
                        "Remove the {kind} on line {} of {}?",
                        shown.line, shown.file
                    ),
                    vec![Opt {
                        search: label.clone(),
                        label,
                        value: "yes".into(),
                    }],
                ))))
            }
            WizardKind::Child | WizardKind::Sibling => {
                // answers: [choice, file, title, field values...] for Child,
                //          [title, field values...] for Sibling.
                let (item_type, base) = match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        (items[o].item_type.clone(), 0)
                    }
                    _ => {
                        if a.is_empty() {
                            let choices = self.child_choices(w);
                            if choices.is_empty() {
                                anyhow::bail!("the model allows no item type to link to this one");
                            }
                            return Ok(Some(Prompt::Pick(Picker::new(
                                "New item: type and link",
                                choices,
                            ))));
                        }
                        let ty = a[0].split('\t').next().unwrap_or("").to_string();
                        if a.len() == 1 {
                            return Ok(Some(Prompt::Input(Input {
                                title: "File".into(),
                                hint: format!("relative to {}", model.root.display()),
                                value: self.suggest_file(w, &ty),
                            })));
                        }
                        (ty, 2)
                    }
                };
                let def = model
                    .item_type(&item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type {item_type}"))?;
                if a.len() == base {
                    return Ok(Some(Prompt::Input(Input {
                        title: "Title".into(),
                        hint: String::new(),
                        value: String::new(),
                    })));
                }
                let required: Vec<_> = def.fields.iter().filter(|f| f.required).collect();
                let k = a.len() - base - 1;
                if let Some(f) = required.get(k) {
                    return Ok(Some(match &f.kind {
                        FieldKind::Enum(values) if f.multiple => Prompt::Pick(Picker::checklist(
                            format!("{} ({})  (space ticks, enter sets)", f.name, def.name),
                            values
                                .iter()
                                .map(|v| Opt {
                                    label: v.clone(),
                                    search: v.clone(),
                                    value: v.clone(),
                                })
                                .collect(),
                            &[],
                        )),
                        FieldKind::Enum(values) => Prompt::Pick(Picker::new(
                            format!("{} ({})", f.name, def.name),
                            values
                                .iter()
                                .map(|v| Opt {
                                    label: v.clone(),
                                    search: v.clone(),
                                    value: v.clone(),
                                })
                                .collect(),
                        )),
                        FieldKind::Bool => Prompt::Pick(Picker::new(
                            format!("{} ({})", f.name, def.name),
                            ["true", "false"]
                                .iter()
                                .map(|v| Opt {
                                    label: v.to_string(),
                                    search: v.to_string(),
                                    value: v.to_string(),
                                })
                                .collect(),
                        )),
                        kind => Prompt::Input(Input {
                            title: format!("{} ({})", f.name, def.name),
                            hint: kind.describe(),
                            // A unique key: the next free one after the sibling's prefix
                            // (a new child: the last item of the type in the file chosen,
                            // else the focused item's last child of the type), else after
                            // the prefix most items of the type use.
                            value: if f.unique {
                                let like = match w.kind {
                                    WizardKind::Sibling => self.origin(w),
                                    _ => self.child_like(&def.name, &f.name, &a[1]),
                                };
                                create::suggest_key(self.ws.project(), &def.name, &f.name, like)
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            },
                        }),
                    }));
                }
                Ok(None)
            }
        }
    }

    /// Options for a new child: (item type, link, which side writes the link).
    /// Value: "type\tlink\tup" (new item links to the focused one) or "type\tlink\tdown"
    /// (the focused item links to the new one).
    fn child_choices(&self, w: &Wizard) -> Vec<Opt> {
        let model = &self.ws.project().model;
        let mut out = Vec::new();
        let Some(o) = self.origin(w) else {
            // No focus (empty project): any type, no link.
            return model
                .items
                .iter()
                .map(|t| Opt {
                    label: t.name.clone(),
                    search: t.name.clone(),
                    value: format!("{}\t\t", t.name),
                })
                .collect();
        };
        let ot = &self.ws.item(o).item_type;
        // Each choice once, though the model has several rules of one name (one for
        // coverage, say).
        let mut push = |o: Opt| {
            if !out.iter().any(|x: &Opt| x.value == o.value) {
                out.push(o);
            }
        };
        for rule in &model.links {
            match rule.direction {
                Direction::Up if rule.allows_to(ot) => {
                    for t in &model.items {
                        if rule.allows_from(&t.name) && !rule.from.is_empty() {
                            push(Opt {
                                label: format!("{}  —{}→  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tup", t.name, rule.name),
                            });
                        }
                    }
                }
                Direction::Down if rule.allows_from(ot) => {
                    for t in &model.items {
                        if rule.allows_to(&t.name) && !rule.to.is_empty() {
                            push(Opt {
                                label: format!("{}  ←{}—  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tdown", t.name, rule.name),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The item a new child of type `ty` is numbered like (its `field`): the last item of
    /// the type in `file` with that field, else the last child of the type with it.
    fn child_like(&self, ty: &str, field: &str, file: &str) -> Option<usize> {
        let p = self.ws.project();
        let keyed = |i: usize| p.items[i].item_type == ty && p.items[i].fields.contains_key(field);
        (0..p.items.len())
            .filter(|&i| keyed(i) && p.items[i].file == file)
            .max_by_key(|&i| p.items[i].line)
            .or_else(|| {
                self.down
                    .iter()
                    .rev()
                    .filter(|e| e.item.is_local())
                    .map(|e| e.item.item)
                    .find(|&i| keyed(i))
            })
    }

    /// File for a new child: next to the last existing child of that type, else the focused
    /// item's file if that type may live there.
    fn suggest_file(&self, w: &Wizard, ty: &str) -> String {
        let model = &self.ws.project().model;
        if let Some(c) = self
            .down
            .iter()
            .rev()
            .find(|e| e.item.is_local() && self.ws.item_ref(e.item).item_type == ty)
        {
            return self.ws.item_ref(c.item).file.clone();
        }
        if let Some(o) = self.origin(w) {
            let it = self.ws.item(o);
            if model
                .item_type(ty)
                .is_some_and(|d| d.allows_file_type(&it.file_type) && d.allows_path(&it.file))
            {
                return it.file.clone();
            }
        }
        String::new()
    }

    fn finish(&mut self, w: &Wizard) -> Result<String> {
        let a = &w.answers;
        match w.kind {
            WizardKind::SetField => {
                let r = set::run(
                    &mut self.ws,
                    &set::SetArgs {
                        item: w.origin.clone(),
                        fields: vec![format!("{}={}", a[0], a[1])],
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                return Ok(match r.changed.first() {
                    None => format!("{} unchanged", a[0]),
                    Some(c) => with_findings(
                        format!(
                            "{} {}: {} → {}",
                            r.item.key.as_deref().unwrap_or(&r.item.short_id),
                            c.name,
                            c.old.as_deref().unwrap_or("(not set)"),
                            c.new.as_deref().unwrap_or("(removed)")
                        ),
                        &r.findings,
                    ),
                });
            }
            WizardKind::Unlink => {
                let (lt, to) = a[0].split_once('\t').unwrap_or(("", &a[0]));
                let r = link::unlink(
                    &self.ws,
                    &LinkArgs {
                        from: w.origin.clone(),
                        link_type: (!lt.is_empty()).then(|| lt.to_string()),
                        to: to.to_string(),
                        quiet: false,
                        unreviewed: false,
                        expected: None,
                    },
                )?;
                self.reload_written()?;
                return Ok(with_findings(
                    format!(
                        "removed {} {}",
                        r.link_types.join(","),
                        r.to.key.unwrap_or(r.to.short_id)
                    ),
                    &r.findings,
                ));
            }
            WizardKind::Move => {
                let (before, after) = match a.get(1).map(String::as_str) {
                    Some("before") => (Some(a[0].clone()), None),
                    _ => (None, Some(a[0].clone())),
                };
                let r = tyr_core::api::moving::run(
                    &mut self.ws,
                    &tyr_core::api::moving::MoveArgs {
                        items: vec![w.origin.clone()],
                        before,
                        after,
                        to: None,
                        expected: Vec::new(),
                    },
                )?;
                // The move rescanned the workspace: the focus is found again by id.
                self.reload_written()?;
                let m = r
                    .moved
                    .first()
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                self.focus_id(&m.id, false);
                return Ok(with_findings(
                    format!(
                        "moved {} to {}:{}",
                        m.key.clone().unwrap_or(m.short_id.clone()),
                        m.file,
                        m.line
                    ),
                    &r.findings,
                ));
            }
            WizardKind::Obsolete => {
                let undo = self.origin(w).is_some_and(|o| self.ws.item(o).obsolete);
                let r = obsolete::run(
                    &mut self.ws,
                    &obsolete::ObsoleteArgs {
                        item: w.origin.clone(),
                        undo,
                        expected: None,
                    },
                )?;
                self.reload_written()?;
                let name = r.item.key.unwrap_or(r.item.short_id);
                let done = match (r.obsolete, r.linked_from.len()) {
                    (false, _) => format!("{name} is active again"),
                    (true, 0) => format!("{name} is obsolete"),
                    (true, 1) => format!("{name} is obsolete; 1 active item still links to it"),
                    (true, n) => format!("{name} is obsolete; {n} active items still link to it"),
                };
                return Ok(with_findings(done, &r.findings));
            }
            WizardKind::RemoveList => return self.remove_shown(),
            WizardKind::ImpactBase => {
                let base = Some(a[0].trim().to_string()).filter(|b| !b.is_empty());
                return self.set_impact_base(base);
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                let table = w.kind == WizardKind::RefTable;
                let (columns, query) = if table {
                    (vec![a[0].clone()], a[1].trim().to_string())
                } else {
                    (Vec::new(), a[0].trim().to_string())
                };
                let r = tyr_core::api::reference::run(
                    &mut self.ws,
                    &tyr_core::api::reference::RefArgs {
                        from: w.origin.clone(),
                        query: Some(query),
                        columns,
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                let found = r.query.map_or(0, |q| q.found);
                // A table is always new; a list may be one the item already has.
                return Ok(with_findings(
                    format!(
                        "{} the {found} item{} the query finds at {}:{}",
                        if table { "wrote a table of" } else { "listed" },
                        if found == 1 { "" } else { "s" },
                        r.file,
                        r.line
                    ),
                    &r.findings,
                ));
            }
            WizardKind::RefMention | WizardKind::RefList => {
                let list = w.kind == WizardKind::RefList;
                let r = tyr_core::api::reference::run(
                    &mut self.ws,
                    &tyr_core::api::reference::RefArgs {
                        from: w.origin.clone(),
                        to: vec![a[0].clone()],
                        list,
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                let names: Vec<String> =
                    r.to.iter()
                        .map(|t| t.key.clone().unwrap_or(t.short_id.clone()))
                        .collect();
                let done = match (r.changed, list) {
                    (false, _) => format!("already listed: {}", names.join(", ")),
                    (true, true) => format!(
                        "listed {} in a list at {}:{}",
                        names.join(", "),
                        r.file,
                        r.line
                    ),
                    (true, false) => {
                        format!("referred to {} at {}:{}", names.join(", "), r.file, r.line)
                    }
                };
                return Ok(with_findings(done, &r.findings));
            }
            _ => {}
        }
        let model = &self.ws.project().model;
        match w.kind {
            WizardKind::Link => {
                let args = LinkArgs {
                    from: w.origin.clone(),
                    link_type: a.get(1).cloned(),
                    to: a[0].clone(),
                    quiet: false,
                    unreviewed: false,
                    expected: None,
                };
                let r = link::link(&self.ws, &args)?;
                self.reload_written()?;
                Ok(with_findings(
                    format!(
                        "{} {} {}",
                        if r.changed {
                            "linked"
                        } else {
                            "already linked:"
                        },
                        r.link_types.join(","),
                        r.to.key.unwrap_or(r.to.short_id)
                    ),
                    &r.findings,
                ))
            }
            WizardKind::SetField
            | WizardKind::Unlink
            | WizardKind::Obsolete
            | WizardKind::ImpactBase
            | WizardKind::RefMention
            | WizardKind::RefList
            | WizardKind::RefQuery
            | WizardKind::RefTable
            | WizardKind::Move
            | WizardKind::RemoveList => {
                unreachable!("handled above")
            }
            WizardKind::Child | WizardKind::Sibling => {
                let mut args = CreateArgs::default();
                let mut link_down: Option<String> = None;
                let base = match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        let it = self.ws.item(o);
                        args.item_type = it.item_type.clone();
                        args.after = Some(it.id.clone());
                        // The sibling shares the focused item's upstream links.
                        for l in &it.links {
                            if let Some(&t) = self.ws.graph().by_id.get(&l.target)
                                && model.direction(
                                    &l.link_type,
                                    &it.item_type,
                                    &self.ws.item(t).item_type,
                                ) == Direction::Up
                            {
                                args.link.push(format!("{}={}", l.link_type, l.target));
                            }
                        }
                        0
                    }
                    _ => {
                        let mut parts = a[0].split('\t');
                        args.item_type = parts.next().unwrap_or("").to_string();
                        let lt = parts.next().unwrap_or("").to_string();
                        let side = parts.next().unwrap_or("");
                        if !lt.is_empty() {
                            if side == "up" {
                                args.link.push(format!("{lt}={}", w.origin));
                            } else {
                                link_down = Some(lt);
                            }
                        }
                        let file = a[1].trim();
                        if file.is_empty() {
                            anyhow::bail!("no file given");
                        }
                        let path = tyr_core::edit::project_path(
                            model,
                            &model.root,
                            std::path::Path::new(file),
                        )?;
                        // Next to the last child of this type when it is in the same file.
                        let last = self
                            .down
                            .iter()
                            .rev()
                            .map(|e| self.ws.item_ref(e.item))
                            .find(|it| it.item_type == args.item_type && it.path == path);
                        match last {
                            Some(it) => args.after = Some(it.id.clone()),
                            None => args.file = Some(path),
                        }
                        2
                    }
                };
                let def = model
                    .item_type(&args.item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type"))?;
                let title = a.get(base).cloned().unwrap_or_default();
                args.title = (!title.is_empty()).then_some(title);
                for (f, v) in def
                    .fields
                    .iter()
                    .filter(|f| f.required)
                    .zip(a.iter().skip(base + 1))
                {
                    args.fields.push(format!("{}={v}", f.name));
                }
                let r = create::run(&self.ws, &args)?;
                let mut findings = r.findings.clone();
                if let Some(lt) = link_down {
                    self.ws.refresh_written()?;
                    let l = link::link(
                        &self.ws,
                        &LinkArgs {
                            from: w.origin.clone(),
                            link_type: Some(lt),
                            to: r.id.clone(),
                            quiet: false,
                            unreviewed: false,
                            expected: None,
                        },
                    )?;
                    for f in l.findings {
                        if !findings.contains(&f) {
                            findings.push(f);
                        }
                    }
                }
                self.reload_written()?;
                self.focus_id(&r.id, true);
                Ok(with_findings(
                    format!(
                        "created {} in {}:{}",
                        r.key
                            .clone()
                            .unwrap_or_else(|| tyr_core::scan::short_id(&r.id).to_string()),
                        r.file.unwrap_or_default(),
                        r.line.unwrap_or(0)
                    ),
                    &findings,
                ))
            }
        }
    }
}

pub(super) fn picker_key(p: &mut Picker, key: KeyEvent) {
    match key.code {
        KeyCode::Char(' ') if p.checked.is_some() => {
            if let (Some(&i), Some(c)) = (p.filtered.get(p.selected), p.checked.as_mut()) {
                c[i] = !c[i];
            }
        }
        KeyCode::Up => p.selected = p.selected.saturating_sub(1),
        // Ctrl+P Ctrl+N, as in readline and fzf: typed letters filter.
        KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            p.selected = p.selected.saturating_sub(1)
        }
        KeyCode::Char('n') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if p.selected + 1 < p.filtered.len() {
                p.selected += 1;
            }
        }
        KeyCode::Down => {
            if p.selected + 1 < p.filtered.len() {
                p.selected += 1;
            }
        }
        KeyCode::PageUp => p.selected = p.selected.saturating_sub(10),
        KeyCode::PageDown => p.selected = (p.selected + 10).min(p.filtered.len().saturating_sub(1)),
        _ => {
            let before = p.input.clone();
            input_key(&mut p.input, key);
            if p.input != before {
                p.refilter();
            }
        }
    }
}

pub(super) fn input_key(value: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Backspace => {
            value.pop();
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => value.clear(),
        // The word before the cursor, and the spaces after it.
        KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            let kept = value.trim_end().len();
            value.truncate(kept);
            let start = value.rfind(char::is_whitespace).map_or(0, |i| i + 1);
            value.truncate(start);
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => value.push(c),
        _ => {}
    }
}

/// A perspective by the name `tyr point` gives it; Model is not in the terminal UI.
fn perspective_of(name: &str) -> Option<Perspective> {
    match name {
        "browse" => Some(Perspective::Browse),
        "doc" => Some(Perspective::Document),
        "search" => Some(Perspective::Search),
        "check" => Some(Perspective::Check),
        "review" => Some(Perspective::Review),
        "impact" => Some(Perspective::Impact),
        "log" => Some(Perspective::Log),
        _ => None,
    }
}

/// Now, in seconds since 1970, for how long ago a request was made.
pub fn tyr_server_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The request open in its dialog, and the place selected.
#[derive(Debug, Clone)]
pub struct RequestView {
    pub id: String,
    pub sel: usize,
    pub scroll: u16,
}
