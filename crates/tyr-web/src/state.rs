//! The app's state, shared through Leptos' context: the server's hello, the route, the
//! project's items (one `list --full` per revision), the check, and the live feed.

use std::collections::{HashMap, HashSet};

use crate::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use tyr_core::api::delta::Delta;
use tyr_core::api::point::{Answer, Place, PointRequest};
use tyr_core::api::wire::{CheckCounts, Event, Hello, ServedProject, Source};

use crate::api;

mod index;
mod notices;
mod route;
mod whose;

pub use index::*;
pub use notices::{MARKED, Toast};
pub use route::*;
pub use whose::{OwnId, TypeOf};

pub use tyr_core::api::activity::{Activity, By, Feed, KEPT as ACTIVITY_KEPT, ago, made_worse};

/// How far a read the user waits for has come: until it is done, a view says it is
/// reading or that it failed, never that nothing was found.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Wait {
    /// Not read yet, or being read.
    #[default]
    Reading,
    Done,
    Failed(String),
}

/// How many of this window's last writes are known ([`Store::wrote`]).
const OWN_WRITES: usize = 200;

#[derive(Clone, Copy)]
pub struct Store {
    pub hello: RwSignal<Option<Hello>>,
    pub fatal: RwSignal<Option<String>>,
    pub route: RwSignal<Route>,
    /// The current project's revision as last seen.
    pub rev: RwSignal<u64>,
    /// Bumped when the version control's state changes.
    pub vcs_rev: RwSignal<u64>,
    /// How often the server said that the results of a run may be others, 0 until its stream
    /// is open, and why those shown are out of date, as it said last.
    pub results_told: RwSignal<(u64, Option<String>)>,
    /// The files of a run that this tab named.
    pub run_files: crate::views::results::files::Files,
    /// The link of the item pane that is being pointed at another item.
    pub pointing: crate::pointing::Pointing,
    /// How many changes of the project shown the server told of, those not read yet included.
    pub changes_told: RwSignal<u64>,
    /// How often the server told of a change of any project it serves, or of which it serves.
    pub served_told: RwSignal<u64>,
    /// The project whose results Check showed last, unless it shows another view since.
    pub left_results: StoredValue<Option<String>>,
    /// What `show` gave for the focused item, as the item pane read it: Browse takes
    /// the links to other projects from it, without reading it again.
    pub shown: RwSignal<Option<Value>>,
    pub index: RwSignal<Index>,
    pub model: RwSignal<Value>,
    /// The model's autolinks, read from it with it (ADR 0031): what reading views show
    /// as links, never the editors.
    pub autolinks: StoredValue<Option<std::sync::Arc<tyr_core::autolink::ModelLinks>>>,
    /// How the model shows field names and fixed values (ADR 0037), read from it with
    /// it: what reading views show, never the editors.
    pub display: Memo<std::sync::Arc<tyr_core::display::ModelDisplay>>,
    /// The models of other projects whose items are shown ([`Store::with_model`]).
    defs: StoredValue<whose::Kept>,
    /// Raised when one of them comes or is another, and the second when a view was drawn by the
    /// one before: a document is drawn again then.
    pub defs_told: RwSignal<(u64, u64)>,
    /// The names of the other served projects' items, which autolinks leave as written
    /// too ([`Store::read_others`]).
    pub others: StoredValue<Vec<Names>>,
    /// The projects whose names are being read, so that a burst of changes reads each once.
    /// Whether another read was asked for meanwhile.
    pub others_reading: StoredValue<HashMap<String, bool>>,
    /// Bumped when what the items are called changes, here or in another project, and when
    /// they come ([`Store::track_names`]): reading views draw again with them.
    pub names_rev: RwSignal<u64>,
    pub diags: RwSignal<Vec<Diag>>,
    /// What only `tyr check --strict` finds: no problems, so nothing counts or marks them.
    pub only_strict: RwSignal<Vec<Diag>>,
    /// The gaps the project knows, by entry of its list: no problems either, and counted
    /// apart.
    pub known_gaps: RwSignal<Vec<KnownGaps>>,
    /// What the last write to the project left when it was cut off, and what the last merge did
    /// not keep, in words.
    pub beside: RwSignal<Vec<String>>,
    /// The items `diags` names, by id, and whether each has an error ([`problem_map`]):
    /// built once per check or index, read by every row's marks.
    pub problems: Memo<HashMap<String, bool>>,
    /// The queries that fail, each with the id of the item it stands in: texts with
    /// queries are drawn again only when this changes.
    failing: Memo<Vec<(String, crate::md::QueryFails)>>,
    /// What stands above the tables in items' texts, set only when it changes.
    tables: RwSignal<Vec<tyr_core::refs::Written>>,
    /// The other project that a new query is offered first, by the item's id or the file.
    /// With the project the check was of.
    likely_projects: StoredValue<(String, HashMap<String, String>)>,
    pub counts: RwSignal<CheckCounts>,
    pub review_count: RwSignal<usize>,
    pub live: RwSignal<bool>,
    /// The changes since the page opened, and the items changed by others since the
    /// user last looked (marked ●).
    pub activity: RwSignal<Feed>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub theme: RwSignal<String>,
    pub palette: RwSignal<bool>,
    /// The palette offers only the pinned items (`'`, "Go to pinned").
    pub palette_pins: RwSignal<bool>,
    /// The user's pinned items in the project they are of (ADR 0032): read with `pins`
    /// after hello and on a switch of projects, replaced when the server says they
    /// changed.
    pub pins: RwSignal<crate::pins::Pinned>,
    pub help: RwSignal<bool>,
    /// The Report dialog is open, with what it opened with.
    pub report: RwSignal<Option<crate::report::Opening>>,
    pub feed: RwSignal<bool>,
    pub nav_files: RwSignal<bool>,
    pub filter: RwSignal<String>,
    /// A ready-made filter of the tree in place of `filter`: which, and the items it kept
    /// when chosen (a set: no query to run).
    pub tree_set: RwSignal<Option<(crate::tree::Quick, std::collections::HashSet<String>)>>,
    pub show_obsolete: RwSignal<bool>,
    /// Requests from agents to point the user at places, newest first, as the server
    /// last sent them (answered ones too).
    pub requests: RwSignal<Vec<PointRequest>>,
    /// The ⚑ list is open: the requests put off show too.
    pub requests_open: RwSignal<bool>,
    /// The request being gone through: its card is folded to a bar.
    pub touring: RwSignal<Option<String>>,
    /// What the view should choose once it has loaded, for a place gone to.
    pub pick: RwSignal<Option<Pick>>,
    /// The find bar (Ctrl+F in Browse and Document).
    pub find: crate::find::FindState,
    /// What Search searched for, its matches and the items chosen.
    pub search: crate::search::SearchState,
    /// Diffs side by side (`Some(true)`), inline, or by width (`None`): kept.
    pub diff_side: RwSignal<Option<bool>>,
    /// The diff shown last was wide enough to show side by side.
    pub diff_wide: RwSignal<bool>,
    /// A diff's text as rich text (`true`, at first) or as Markdown: kept.
    pub diff_rich: RwSignal<bool>,
    /// A field of several lines edited in the main pane: the item's id and the field's name
    /// (ADR 0027). Browse, Document and Search show the editor where the item is.
    pub field_edit: RwSignal<Option<(String, String)>>,
    /// An item whose text is edited in the main pane, by id. Browse, Document and Search
    /// show the editor where the item is.
    pub text_edit: RwSignal<Option<String>>,
    /// The panes beside the perspective: their widths, and whether they are open.
    pub panes: crate::panes::Panes,
    /// Items' text and fields, by id, as `show` last gave them ([`Store::detail`]).
    pub details: RwSignal<HashMap<String, Detail>>,
    /// The ids whose `show` is on its way.
    asking: StoredValue<HashSet<String>>,
    /// What Review keeps while another perspective is looked at.
    pub in_review: crate::views::InReview,
    /// The links to review, as `review --list` last gave them (None: not read yet).
    pub review: RwSignal<Option<Result<Value, api::ApiError>>>,
    /// The project's revision that list was read at.
    pub review_rev: StoredValue<u64>,
    /// What is to be read again, and whether a read is on its way.
    queue: StoredValue<Queue>,
    /// Which projects were read-only as a model was sent to be saved, until what it changed of
    /// that is said, and whether the save was answered ([`Store::model_saved`]).
    access_was: StoredValue<(Vec<(String, bool)>, bool)>,
    /// The last read of the whole project: the tree, while empty, says so.
    pub reading: RwSignal<Wait>,
    /// The check (`counts`, `diags`) and the project it is of: until it is done the check
    /// chip and Check say it is checking, or that it failed.
    pub checked: RwSignal<(String, Wait)>,
    /// The latest check asked for: an older answer coming later is dropped.
    check_asked: StoredValue<u64>,
    /// The project the index holds.
    index_of: StoredValue<String>,
    /// The keys items had since the page was opened, per project ([`Index::remember_keys`]).
    renamed: StoredValue<HashMap<String, HashMap<String, String>>>,
    /// Documents read lately, newest last ([`Store::doc_cached`]).
    docs: StoredValue<Vec<CachedDoc>, LocalStorage>,
    /// Raised for a document (by [`doc_key`]) when a change concerns it: the Document
    /// view reads it again then, not on every change.
    pub doc_versions: RwSignal<HashMap<String, u64>>,
    /// The revision at which each file's items or document last changed (their title, the
    /// document's fields), "" for a read of the whole project. Set before the index, which
    /// is told of with it: what follows the index reads this too.
    pub file_revs: StoredValue<HashMap<String, u64>>,
    /// The document open last, with its project: Document goes back to it.
    last_doc: StoredValue<Option<(String, Option<String>)>>,
    /// The document of the item the address names is to open once the index is read.
    doc_asked: StoredValue<bool>,
    /// The items whose key this window is changing, which it tells of itself.
    pub renaming: StoredValue<std::collections::HashSet<String>>,
    /// This window's last writes of an item, by the revision each made and the item's id.
    pub wrote: StoredValue<Vec<(u64, String)>>,
    seq: StoredValue<u64>,
    /// The notices' time is being counted.
    counting: StoredValue<bool>,
    model_for: StoredValue<String>,
    /// Raised when the model is to be read again: one read before that is not kept as read.
    model_asked: StoredValue<u64>,
    /// The server no longer knows this window (it was started again): it can't follow it
    /// until the user signs in again, in any tab.
    pub signed_out: RwSignal<bool>,
}

thread_local! {
    /// The app's store, for code that runs outside a component (a callback after an
    /// answer, say), where the context is not there.
    static STORE: std::cell::Cell<Option<Store>> = const { std::cell::Cell::new(None) };
}

/// Make `s` the store [`store`] gives outside components.
pub fn set_store(s: Store) {
    STORE.with(|c| c.set(Some(s)));
}

#[track_caller]
pub fn store() -> Store {
    use_context::<Store>()
        .or_else(|| STORE.with(std::cell::Cell::get))
        .expect("the store is set when the app starts")
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Where the choice of inline or side-by-side diffs is kept.
pub const DIFF_SIDE_KEY: &str = "tyr-diff-side";

/// Where the choice of a diff's text as rich text or as Markdown is kept.
pub const DIFF_TEXT_KEY: &str = "tyr-diff-text";

pub fn saved(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn save(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

/// What the store is to read again ([`Store::reload`], [`Store::changed`]).
#[derive(Default)]
struct Queue {
    full: bool,
    /// Each change's project and what it touched.
    changes: Vec<(String, Change)>,
    /// Changes by others, told once the items they added have their names.
    told: Vec<Activity>,
    busy: bool,
}

impl Queue {
    /// What is read in this round: all of it, and the changes told after it.
    fn take(&mut self) -> (bool, Vec<(String, Change)>, Vec<Activity>) {
        let q = std::mem::take(self);
        self.busy = q.busy;
        (q.full, q.changes, q.told)
    }

    /// The changes could not be read: the whole project is, and `told` after that.
    fn failed(&mut self, told: Vec<Activity>) {
        self.full = true;
        self.told.splice(0..0, told);
    }
}

/// A change as its event told it.
#[derive(Clone)]
pub struct Change {
    pub revision: u64,
    /// The items it touched, and the files whose items did.
    pub delta: Delta,
    /// Every file it wrote, prose alone too.
    pub files: Vec<String>,
    /// A project it uses is read otherwise now: any document may show its items.
    pub elsewhere: bool,
}

/// Whether `changes`, sorted, follow `base` one revision after another.
pub fn consecutive(base: u64, changes: &[Change]) -> bool {
    changes
        .iter()
        .enumerate()
        .all(|(k, c)| c.revision == base + 1 + k as u64)
}

/// The items that the write `op` with `args` names with what was seen of them.
fn named<'a>(op: &str, args: &'a Value) -> Vec<&'a str> {
    if args["expected"].is_null() {
        return Vec::new();
    }
    // Elsewhere `from` is a file.
    let from = match op {
        "link" | "unlink" => &args["from"],
        _ => &Value::Null,
    };
    let many = [&args["items"], from].into_iter();
    (many.filter_map(Value::as_array).flatten())
        .chain([&args["item"], from])
        .filter_map(Value::as_str)
        .collect()
}

/// Whether the items of `project` read at revision `rev` are to be shown: `shown` is the
/// project shown now, `ours` the revision of its items held, if any. Revisions count per
/// project; one overtaken by a newer reading changes nothing.
fn take(project: &str, shown: &str, rev: u64, ours: Option<u64>) -> bool {
    project == shown && ours.is_none_or(|ours| rev >= ours)
}

/// Whether `r` goes to the document of an item, which is known only once the items are `read`.
fn waits_for_file(r: &Route, read: bool) -> bool {
    !read && r.persp == Persp::Document && r.file.is_none() && r.item.is_some()
}

/// Where focusing `item` goes from `r` while the items are not read: which file it is in is
/// not known, and it is not the one shown.
fn unread_route(mut r: Route, item: &str) -> Route {
    r.item = Some(item.to_string());
    if r.persp == Persp::Document {
        r.file = None;
    }
    r
}

/// `doc` without a file: every document.
#[derive(Debug, Default, Deserialize)]
pub struct DocList {
    #[serde(default)]
    pub documents: Vec<DocEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DocEntry {
    pub file: String,
}

impl DocList {
    pub fn files(self) -> Vec<String> {
        self.documents.into_iter().map(|d| d.file).collect()
    }
}

/// A document as `doc` gave it, kept to be shown again without reading it again.
struct CachedDoc {
    project: String,
    file: String,
    value: Value,
    revision: u64,
}

/// The id of the project the server was started in.
pub fn home(h: &Hello) -> Option<&str> {
    let home = h.projects.iter().find(|p| p.home)?;
    Some(&home.id)
}

/// The key of a document in [`Store::doc_versions`].
pub fn doc_key(project: &str, file: &str) -> String {
    format!("{project}\u{0}{file}")
}

/// Whether a change touching `files` (any items at all when `items`) concerns a document
/// read as `v` at `file`: a project it may show items of changed (`elsewhere`), its own file
/// did, or it lists or tabulates items (a query may find others now).
pub fn concerns(v: &Value, file: &str, files: &[String], items: bool, elsewhere: bool) -> bool {
    elsewhere
        || files.iter().any(|f| f == file)
        || (items
            && (v["parts"].as_array().into_iter().flatten()).any(|p| {
                p["listed"].as_bool().unwrap_or(false)
                    || p.get("table").is_some_and(|t| !t.is_null())
            }))
}

/// What Check shows (the core's `api::check::shown::Shown`) as the store keeps it.
#[derive(Debug, Deserialize)]
pub struct Checked {
    pub diagnostics: Vec<Diag>,
    only_strict: Vec<Diag>,
    #[serde(default)]
    known_gaps: Vec<KnownGaps>,
    #[serde(default)]
    beside: Vec<String>,
    #[serde(default)]
    tables: Vec<tyr_core::refs::Written>,
    #[serde(default)]
    likely_projects: HashMap<String, String>,
}

/// The lowest notice the mouse or the keyboard is on.
fn held() -> Option<u64> {
    let on = ".toast:hover, .toast:focus-within";
    let at = crate::keyboard::all_drawn(on);
    at.last()?.get_attribute("data-n")?.parse().ok()
}

impl Store {
    pub fn new() -> Store {
        let theme = saved("tyr-theme").unwrap_or_else(|| "auto".into());
        let index = RwSignal::new(Index::default());
        let diags = RwSignal::new(Vec::new());
        let problems =
            crate::effects::memo(move || index.with(|i| diags.with(|d| problem_map(i, d))));
        let failing =
            crate::effects::memo(move || index.with(|i| diags.with(|d| failing_queries(i, d))));
        let model = RwSignal::new(Value::Null);
        let display = crate::effects::memo(move || {
            std::sync::Arc::new(model.with(tyr_core::display::ModelDisplay::from_model_json))
        });
        Store {
            hello: RwSignal::new(None),
            fatal: RwSignal::new(None),
            route: RwSignal::new(Route {
                project: "_".into(),
                persp: Persp::Browse,
                item: None,
                file: None,
                q: None,
                view: None,
                sort: None,
                base: None,
            }),
            rev: RwSignal::new(0),
            vcs_rev: RwSignal::new(0),
            results_told: RwSignal::new((0, None)),
            run_files: Default::default(),
            pointing: crate::pointing::Pointing::new(),
            changes_told: RwSignal::new(0),
            served_told: RwSignal::new(0),
            left_results: StoredValue::new(None),
            shown: RwSignal::new(None),
            index,
            model,
            autolinks: StoredValue::new(None),
            display,
            defs: Default::default(),
            defs_told: RwSignal::new((0, 0)),
            others: StoredValue::new(Vec::new()),
            others_reading: StoredValue::new(HashMap::new()),
            names_rev: RwSignal::new(0),
            diags,
            only_strict: RwSignal::new(Vec::new()),
            known_gaps: RwSignal::new(Vec::new()),
            beside: RwSignal::new(Vec::new()),
            problems,
            failing,
            tables: RwSignal::new(Vec::new()),
            likely_projects: Default::default(),
            counts: RwSignal::new(CheckCounts::default()),
            review_count: RwSignal::new(0),
            live: RwSignal::new(false),
            activity: RwSignal::new(Feed::default()),
            toasts: RwSignal::new(Vec::new()),
            theme: RwSignal::new(theme),
            palette: RwSignal::new(false),
            palette_pins: RwSignal::new(false),
            pins: RwSignal::new(crate::pins::Pinned::default()),
            help: RwSignal::new(false),
            report: RwSignal::new(None),
            feed: RwSignal::new(false),
            nav_files: RwSignal::new(saved("tyr-nav").as_deref() == Some("files")),
            filter: RwSignal::new(String::new()),
            tree_set: RwSignal::new(None),
            show_obsolete: RwSignal::new(false),
            requests: RwSignal::new(Vec::new()),
            requests_open: RwSignal::new(false),
            touring: RwSignal::new(None),
            pick: RwSignal::new(None),
            find: crate::find::FindState::new(),
            search: crate::search::SearchState::new(),
            diff_side: RwSignal::new(match saved(DIFF_SIDE_KEY).as_deref() {
                Some("side") => Some(true),
                Some("inline") => Some(false),
                _ => None,
            }),
            diff_wide: RwSignal::new(false),
            diff_rich: RwSignal::new(saved(DIFF_TEXT_KEY).as_deref() != Some("markdown")),
            field_edit: RwSignal::new(None),
            text_edit: RwSignal::new(None),
            panes: crate::panes::Panes::load(),
            details: RwSignal::new(HashMap::new()),
            asking: StoredValue::new(HashSet::new()),
            in_review: crate::views::InReview::new(),
            review: RwSignal::new(None),
            review_rev: StoredValue::new(0),
            queue: StoredValue::new(Queue::default()),
            access_was: StoredValue::default(),
            reading: RwSignal::new(Wait::Done),
            checked: RwSignal::new((String::new(), Wait::Reading)),
            check_asked: StoredValue::new(0),
            index_of: StoredValue::new(String::new()),
            renamed: StoredValue::new(HashMap::new()),
            docs: StoredValue::new_local(Vec::new()),
            doc_versions: RwSignal::new(HashMap::new()),
            file_revs: StoredValue::new(HashMap::new()),
            last_doc: StoredValue::new(None),
            doc_asked: StoredValue::new(false),
            renaming: StoredValue::new(Default::default()),
            wrote: StoredValue::new(Vec::new()),
            seq: StoredValue::new(0),
            counting: StoredValue::new(false),
            model_for: StoredValue::new(String::new()),
            model_asked: StoredValue::new(0),
            signed_out: RwSignal::new(false),
        }
    }

    fn next(&self) -> u64 {
        self.seq.update_value(|s| *s += 1);
        self.seq.get_value()
    }

    pub fn project(&self) -> String {
        self.route.with_untracked(|r| r.project.clone())
    }

    /// Whether the index holds the project shown (not yet, after a switch).
    pub fn index_here(&self) -> bool {
        self.index_of.with_value(|p| *p == self.project())
    }

    /// How far the check of the project shown has come (tracked: wrap it in a `Memo`,
    /// it reads the route).
    pub fn check_wait(&self) -> Wait {
        let p = self.route.with(|r| r.project.clone());
        self.checked
            .with(|(of, w)| if *of == p { w.clone() } else { Wait::Reading })
    }

    /// The served project the route names.
    pub fn served(&self) -> Option<tyr_core::api::wire::ServedProject> {
        let p = self.route.with(|r| r.project.clone());
        self.hello.with(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|s| s.id == p).cloned())
        })
    }

    /// Why the project shown can't be read any more, when it can't: what the views show is
    /// from before (tracked: wrap it in a memo, it reads the route and `hello`).
    pub fn broken(&self) -> Option<tyr_core::api::wire::Broken> {
        self.served().and_then(|p| p.broken)
    }

    pub fn toast(&self, text: impl Into<String>, error: bool) {
        self.notice(text.into(), error, false, false);
    }

    /// A write done, with what the check now finds about it: a warning, not an error.
    pub fn toast_warn(&self, text: impl Into<String>) {
        self.notice(text.into(), false, true, false);
    }

    /// A write of this server waits for another writer: one notice, until the write has
    /// been written or refused ([`Store::waited`]).
    fn toast_waiting(&self, text: String) {
        self.waited();
        self.notice(text, false, true, true);
    }

    /// No write waits for another writer any more, as far as this window knows.
    pub fn waited(&self) {
        let on = |x: &Toast| crate::keyboard::is_in(&format!(".toast[data-n=\"{}\"]", x.n));
        let waiting = self
            .toasts
            .with_untracked(|t| t.iter().find(|x| x.waiting).map(on));
        let Some(had) = waiting else { return };
        self.toasts.update(|t| t.retain(|x| !x.waiting));
        if had {
            crate::keyboard::after(&[".toast .toast-close"]);
        }
    }

    fn notice(&self, text: String, error: bool, warn: bool, waiting: bool) {
        let new = Toast {
            n: self.next(),
            text,
            error,
            warn,
            waiting,
            left: notices::toast_time(error || warn, waiting),
            later: false,
        };
        self.toasts.update(|t| notices::put(t, new, held()));
        if !self.counting.get_value() {
            self.counting.set_value(true);
            self.count();
        }
    }

    /// Take notice `n` away: the user closed it.
    pub fn close_toast(&self, n: u64) {
        self.toasts.update(|t| t.retain(|x| x.n != n));
    }

    /// Count the notices' time while there are any.
    fn count(self) {
        let next = move || {
            let mut none = true;
            let tick = |t: &mut Vec<Toast>| {
                let changed = notices::tick(t, notices::TICK, held());
                none = t.is_empty();
                changed
            };
            self.toasts.maybe_update(tick);
            match none {
                true => self.counting.set_value(false),
                false => self.count(),
            }
        };
        set_timeout(next, std::time::Duration::from_millis(notices::TICK as u64));
    }

    /// Go somewhere, adding to the browser's history.
    pub fn go(&self, mut r: Route) {
        r.drop_others();
        if self.route.with_untracked(|cur| *cur == r) {
            return;
        }
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&r.url()));
        }
        self.ask_doc(&r);
        self.route.set(r);
    }

    /// Going to an item's document before the items are read, which say which it is:
    /// [`Store::put_index`] opens it then.
    fn ask_doc(&self, r: &Route) {
        let read = self.index_of.with_value(|p| *p == r.project);
        if waits_for_file(r, read) {
            self.doc_asked.set_value(true);
        }
    }

    /// The name of the served project `id`, as the top bar shows it; else its id.
    pub fn name_of(&self, id: &str) -> String {
        self.hello.with_untracked(|h| {
            (h.iter().flat_map(|h| &h.projects))
                .find(|p| p.id == id)
                .map_or_else(|| id.to_string(), |p| p.name.clone())
        })
    }

    /// The ids of the projects served, which a link may go to.
    pub fn served_ids(&self) -> Vec<String> {
        self.hello.with_untracked(|h| {
            h.as_ref()
                .map(|h| h.projects.iter().map(|p| p.id.clone()).collect())
                .unwrap_or_default()
        })
    }

    /// Go somewhere in place of where the browser's history is: choosing rows one after
    /// another leaves one entry, not one per row.
    pub fn go_replace(&self, mut r: Route) {
        r.drop_others();
        if self.route.with_untracked(|cur| *cur == r) {
            return;
        }
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&r.url()));
        }
        self.ask_doc(&r);
        self.route.set(r);
    }

    /// Open document `file` of this project in Document, its first item focused, as the
    /// TUI does (else the focus stays).
    pub fn open_file(&self, file: String) {
        let first = self.index.with_untracked(|i| {
            i.rows
                .iter()
                .filter(|r| r.file == file)
                .min_by_key(|r| r.line)
                .map(Row::name)
        });
        let mut r = self.route.get_untracked();
        r.persp = Persp::Document;
        r.file = Some(file);
        r.item = first.or(r.item);
        self.go(r);
    }

    /// Where focusing `item` goes: this perspective (Document follows the item's file).
    pub fn focus_route(&self, item: &str) -> Route {
        let mut r = self.route.get_untracked();
        if !self.index_here() {
            return unread_route(r, item);
        }
        let (key, file) = self.index.with_untracked(|i| {
            i.find(item)
                .map_or((None, None), |x| (x.key.clone(), Some(x.file.clone())))
        });
        // Named by key where it has one, as people read addresses.
        let before = || self.index.with_untracked(|i| i.renamed_to(item));
        r.item = Some((key.or_else(before)).unwrap_or_else(|| item.to_string()));
        if r.persp == Persp::Document
            && let Some(f) = file
        {
            r.file = Some(f);
        }
        r
    }

    /// Focus an item, staying in the perspective (Document follows the item's file).
    pub fn focus(&self, item: &str) {
        self.seen(item);
        self.go(self.focus_route(item));
    }

    /// Focus no item (the one focused is gone).
    pub fn clear_focus(&self) {
        let mut r = self.route.get_untracked();
        r.item = None;
        self.go_replace(r);
    }

    /// Focus the item of a row chosen in a list (Review, Impact, Check): in place of the
    /// browser's history entry, so that going through rows leaves one entry.
    pub fn focus_row(&self, item: &str) {
        self.seen(item);
        self.go_replace(self.focus_route(item));
    }

    /// Focus the item of a row a list chose on its own: its mark of a change stays, as
    /// the user has not looked at it.
    pub fn follow_row(&self, item: &str) {
        self.go_replace(self.focus_route(item));
    }

    /// Open activity row `n`: it is seen, and its first item, if any, is focused.
    pub fn open_activity(&self, n: u64) {
        let Some((seen, first, project)) = self.activity.with_untracked(|f| {
            (f.rows.iter().find(|a| a.n == n))
                .map(|a| (a.seen, a.items.first().cloned(), a.project.clone()))
        }) else {
            return;
        };
        if !seen
            || first
                .as_ref()
                .is_some_and(|i| self.activity.with_untracked(|f| f.is_fresh(i)))
        {
            self.activity.update(|f| {
                f.open(n);
            });
        }
        let Some(i) = first else { return };
        match project == self.project() {
            true => self.focus(&i),
            false => self.go(Route {
                project,
                item: Some(i),
                ..Default::default()
            }),
        }
    }

    /// Mark every change seen: the items' marks and the activity's rows.
    pub fn mark_all_seen(&self) {
        let any = self
            .activity
            .with_untracked(|f| !f.fresh.is_empty() || f.rows.iter().any(|a| !a.seen));
        if any {
            self.activity.update(Feed::mark_all_seen);
        }
    }

    fn seen(&self, item: &str) {
        if let Some(id) = self
            .index
            .with_untracked(|i| i.find(item).map(|r| r.id.clone()))
            && self.activity.with_untracked(|f| f.is_fresh(&id))
        {
            self.activity.update(|f| {
                f.looked_at(&id);
            });
        }
    }

    /// Check's problems, which the counts in the top bar lead to.
    pub fn problems(&self) {
        self.left_results.set_value(None);
        self.persp(Persp::Check);
        let mut r = self.route.get_untracked();
        r.view = None;
        self.go(r);
    }

    pub fn persp(&self, p: Persp) {
        let mut r = self.route.get_untracked();
        // Model opens on its Summary, Check on the results if it was left on them (as in the
        // terminal UI); each stays on the view shown when chosen again.
        if p != r.persp {
            let back = p == Persp::Check
                && self
                    .left_results
                    .with_value(|l| l.as_ref() == Some(&r.project));
            r.view = back.then(|| RESULTS.to_string());
        }
        r.persp = p;
        if p == Persp::Document && r.file.is_none() {
            let item = r.item.as_ref().filter(|_| self.index_here());
            r.file = item.and_then(|i| {
                self.index
                    .with_untracked(|x| x.find(i).map(|r| r.file.clone()))
            });
            // No item to go by: the document that was open.
            if r.item.is_none() {
                r.file = self.document_left(&r.project);
            }
        }
        if p != Persp::Document {
            r.file = None;
        }
        (r.q, r.sort) = if p == Persp::Search {
            (
                crate::search::current_query(),
                crate::search::current_sort(),
            )
        } else {
            (None, None)
        };
        self.go(r);
    }

    /// Follow what Document shows, however the address changes, to go back to it.
    pub fn follow_documents(&self) {
        let s = *self;
        crate::effects::effect(move || {
            s.route.with(|r| {
                if r.persp == Persp::Document {
                    s.last_doc
                        .set_value(Some((r.project.clone(), r.file.clone())));
                }
            });
        });
    }

    /// The document of `project` open when Document was left, while the project has it.
    fn document_left(&self, project: &str) -> Option<String> {
        let (p, file) = self.last_doc.get_value()?;
        file.filter(|f| p == project && self.index.with_untracked(|i| i.docs.contains(f)))
    }

    /// The text and fields of item `id` (key, id or prefix) as the index has it now, at
    /// its hash; None while they are read (with `show`, once). The focused item's come
    /// with the item pane's answer ([`Store::remember`]), not read twice.
    pub fn detail(&self, id: &str) -> Option<Detail> {
        let (id, hash) = self
            .index
            .with(|i| i.find(id).map(|r| (r.id.clone(), r.hash.clone())))?;
        let have = self
            .details
            .with(|d| d.get(&id).filter(|d| d.hash == hash).cloned());
        if have.is_none() {
            self.ask_detail(id);
        }
        have
    }

    fn ask_detail(&self, id: String) {
        let focused = self.route.with_untracked(|r| r.item.clone()).and_then(|i| {
            self.index
                .with_untracked(|x| x.find(&i).map(|r| r.id.clone()))
        });
        if focused.as_deref() == Some(id.as_str()) || self.asking.with_value(|a| a.contains(&id)) {
            return;
        }
        self.asking.update_value(|a| {
            a.insert(id.clone());
        });
        let (s, project) = (*self, self.project());
        spawn_local(async move {
            if let Ok(v) = api::read(&project, "show", json!({"item": id})).await {
                crate::pictures::Images::of_show(&project, &v)
                    .answered()
                    .await;
                if s.project() == project {
                    s.remember(&v);
                }
            }
            s.asking.update_value(|a| {
                a.remove(&id);
            });
        });
    }

    /// Keep what `show` gave for an item, for [`Store::detail`].
    pub fn remember(&self, v: &Value) {
        if let Some((id, d)) = Detail::of_show(v) {
            self.details.update(|m| {
                // A bound: those shown long ago are read again if shown again.
                if m.len() >= 500 {
                    m.clear();
                }
                m.insert(id, d);
            });
        }
    }

    /// A model is sent to be saved: what may be edited now is compared with after it.
    pub fn model_sent(&self) {
        let access = |h: &Option<Hello>| {
            (h.iter().flat_map(|h| &h.projects))
                .map(|p| (p.id.clone(), p.readonly))
                .collect()
        };
        self.access_was
            .set_value((self.hello.with_untracked(access), false));
    }

    /// The model was saved: what can be edited now, or no longer, for its notice. Nothing yet
    /// when the server's list comes after the answer: the list says it then.
    pub fn model_saved(&self) -> String {
        self.access_was.update_value(|w| w.1 = true);
        let told = self.access_told();
        if told.is_empty() {
            // The list of this save comes at once; a later one is of another change.
            let was = self.access_was;
            set_timeout(
                move || {
                    let _ = was.try_update_value(|w| {
                        if w.1 {
                            *w = Default::default();
                        }
                    });
                },
                std::time::Duration::from_secs(2),
            );
        }
        told
    }

    fn access_told(&self) -> String {
        let (was, answered) = self.access_was.get_value();
        let told = match (answered, self.hello.get_untracked()) {
            (true, Some(h)) => notices::access_told(&was, &h.projects),
            _ => String::new(),
        };
        if !told.is_empty() {
            self.access_was.set_value(Default::default());
        }
        told
    }

    /// The model file was written here: read the model again with the project.
    pub fn model_changed(&self) {
        self.model_for.set_value(String::new());
        self.model_asked.update_value(|n| *n += 1);
        self.reload();
    }

    /// Read again what every view uses: the items, the documents, the model, the check.
    /// Called on start, on switching projects and when a change cannot be followed by
    /// its delta. Requests coalesce: one read at a time, then one for all that came.
    pub fn reload(&self) {
        self.queue.update_value(|q| q.full = true);
        self.pump();
        crate::pins::read();
    }

    /// Read again all the views show, the history too, after changes no event told of: the
    /// stream was away, or the server is another one (started again).
    pub fn read_anew(&self) {
        self.vcs_rev.update(|v| *v += 1);
        self.defs_anew();
        self.model_changed();
    }

    /// A change of the current project at `revision`: the items and files it touched
    /// are read again, else the whole project ([`Store::reload`]).
    pub fn changed(&self, change: Change) {
        let p = self.project();
        self.queue.update_value(|q| q.changes.push((p, change)));
        self.pump();
    }

    /// A write of this window succeeded: its change comes as an event, read by its
    /// delta; without the event stream, read the project again.
    pub fn written(&self) {
        crate::chapters::written();
        self.unheard();
    }

    /// The ids of the items that the write `op` with `args` is about: those it names with what was
    /// seen of them (`expected`), which the server compares, so that the write changes them
    /// from the text shown and no other.
    pub fn writes_to(&self, op: &str, args: &Value) -> Vec<String> {
        self.index.with_untracked(|x| {
            (named(op, args).into_iter())
                .map(|n| x.find(n).map_or_else(|| n.to_string(), |r| r.id.clone()))
                .collect()
        })
    }

    /// This window wrote the items `ids`, which made `revision`.
    pub fn wrote_at(&self, revision: u64, ids: &[String]) {
        self.wrote.update_value(|w| {
            w.extend(ids.iter().map(|id| (revision, id.clone())));
            let old = w.len().saturating_sub(OWN_WRITES);
            w.drain(..old);
        });
    }

    /// No event tells of a write without the stream.
    pub fn unheard(&self) {
        if !self.live.get_untracked() {
            self.reload();
        }
    }

    fn pump(&self) {
        if self.queue.with_value(|q| q.busy) {
            return;
        }
        self.queue.update_value(|q| q.busy = true);
        let s = *self;
        spawn_local(async move {
            loop {
                // What comes while these are read waits for the next round, its notice too.
                let (full, changes, told) =
                    s.queue.try_update_value(Queue::take).unwrap_or_default();
                if !full && changes.is_empty() {
                    break;
                }
                let project = s.project();
                if full {
                    s.reading.set(Wait::Reading);
                    s.read_all(&project).await;
                    // A failure stays said until the next read.
                    s.reading.update(|w| {
                        if *w == Wait::Reading {
                            *w = Wait::Done;
                        }
                    });
                    // What came before the revision read is in it.
                    let rev = s.index.with_untracked(|i| i.revision);
                    s.queue.update_value(|q| {
                        q.changes.extend(
                            (changes.into_iter())
                                .filter(|(p, c)| *p == project && c.revision > rev),
                        )
                    });
                    s.tell_others(&told);
                } else if s
                    .read_changes(
                        &project,
                        (changes.into_iter())
                            .filter(|(p, _)| *p == project)
                            .map(|(_, c)| c)
                            .collect(),
                    )
                    .await
                {
                    s.tell_others(&told);
                } else {
                    s.queue.update_value(|q| q.failed(told));
                }
            }
            s.queue.update_value(|q| q.busy = false);
        });
    }

    /// Tell what others changed in the project shown, its items as read now.
    fn tell_others(&self, rows: &[Activity]) {
        let shown = self.project();
        for a in rows.iter().filter(|a| a.project == shown) {
            let summary =
                (self.index).with_untracked(|i| a.summary(|id| i.find(id).map(Row::name)));
            self.toast(format!("{}: {summary}", a.by.who()), false);
        }
    }

    /// The model, if not read for this project yet, and the link types going down.
    async fn model_for(&self, project: &str) -> HashSet<String> {
        let asked = self.model_asked.get_value();
        if self.model_for.get_value() != project
            && let Ok(m) = api::read(project, "model", json!({})).await
            && self.project() == project
            && self.model_asked.get_value() == asked
        {
            // What the model turns on (Review, Impact, Log and Results), as the hello said it
            // at the start: a model changed since may have turned it on or off.
            let (review, vcs) = flags_of(&m);
            let events = has_events(&m);
            let stale = self.hello.with_untracked(|h| {
                (h.as_ref().into_iter().flat_map(|h| &h.projects)).any(|p| {
                    p.id == project && (p.review, p.vcs, p.events) != (review, vcs, events)
                })
            });
            if stale {
                self.hello.update(|h| {
                    if let Some(p) =
                        (h.iter_mut().flat_map(|h| &mut h.projects)).find(|p| p.id == project)
                    {
                        p.review = review;
                        p.vcs = vcs;
                        p.events = events;
                    }
                });
            }
            self.autolinks.set_value(
                tyr_core::autolink::ModelLinks::from_model_json(&m).map(std::sync::Arc::new),
            );
            // The same model read again draws nothing again: a form open in the item pane
            // stays as it is.
            if self.model.with_untracked(|old| *old != m) {
                self.model.set(m);
            }
            self.model_for.set_value(project.to_string());
        }
        self.model.with_untracked(|m| {
            (m["links"].as_array().into_iter().flatten())
                .filter(|l| l["direction"] == "down")
                .filter_map(|l| l["name"].as_str().map(str::to_string))
                .collect()
        })
    }

    /// Whether `s` names an item of this project or one its model lists ([`names_an_item`]).
    pub fn names_an_item(&self, i: &Index, s: &str) -> bool {
        self.others.with_value(|o| names_an_item(i, o, s))
    }

    /// The queries of the item `id` the check says fail, and why; tracked.
    pub fn query_failures(&self, id: &str) -> Vec<crate::md::QueryFails> {
        self.failing
            .with(|f| (f.iter().filter(|x| x.0 == id).map(|x| x.1.clone())).collect())
    }

    /// What stands above the tables with queries of the item `id`; tracked.
    pub fn tables_of(&self, id: &str) -> Vec<tyr_core::refs::Written> {
        (self.tables).with(|t| t.iter().filter(|t| t.item == id).cloned().collect())
    }

    /// The other project that a new query in `from`, an item's name or a document's file, is
    /// offered first; empty: this one.
    pub fn likely_project(&self, from: &str) -> String {
        let id = (self.index).with_untracked(|i| i.find(from).map(|r| r.id.clone()));
        let place = id.as_deref().unwrap_or(from);
        let p = self.project();
        (self.likely_projects)
            .with_value(|(of, all)| all.get(place).filter(|_| *of == p).cloned())
            .unwrap_or_default()
    }

    /// Track what the items are called and where they are, here and in the other projects:
    /// what is drawn by the index read untracked is drawn again when that changes, first when
    /// the items come, and not with every change of the project.
    pub fn track_names(&self) {
        self.names_rev.track();
    }

    /// Read again the names of the other served projects' items whose revision is not
    /// the one read: one `model` and one `list` each, only where autolinks are shown.
    fn read_others(&self) {
        if self.autolinks.with_value(Option::is_none) {
            return;
        }
        let model = self.model.get_untracked();
        let wanted: Vec<(String, u64)> = self.hello.with_untracked(|h| {
            (h.iter().flat_map(|h| &h.projects))
                .filter(|p| lists(&model, &p.id) && p.unavailable.is_none())
                .map(|p| (p.id.clone(), p.revision))
                .collect()
        });
        self.others.update_value(|o| {
            o.retain(|n| wanted.iter().any(|(p, _)| *p == n.project));
        });
        for (project, revision) in wanted {
            let known = self.others.with_value(|o| {
                o.iter()
                    .any(|n| n.project == project && n.revision >= revision)
            });
            if known {
                continue;
            }
            // One read at a time per project; one asked for during it comes after it.
            let started = (self.others_reading)
                .try_update_value(|r| match r.get_mut(&project) {
                    Some(again) => {
                        *again = true;
                        false
                    }
                    None => {
                        r.insert(project.clone(), false);
                        true
                    }
                })
                .unwrap_or(false);
            if !started {
                continue;
            }
            let s = *self;
            spawn_local(async move {
                let read = async {
                    let m = api::read(&project, "model", json!({})).await.ok()?;
                    let mut select = vec!["id".to_string(), "key".to_string()];
                    select.extend(unique_fields(&m).into_iter().filter(|f| f != "key"));
                    let (rows, rev) = api::op_as::<Selected>(
                        &project,
                        "list",
                        json!({"select": select, "obsolete": true}),
                    )
                    .await
                    .ok()?;
                    Some(Names::of_rows(&project, rev, &rows.into_rows()))
                };
                let names = read.await;
                let again = (s.others_reading)
                    .try_update_value(|r| r.remove(&project))
                    .flatten()
                    .unwrap_or(false);
                if let Some(names) = names {
                    let rev = names.revision;
                    let mut stored = false;
                    s.others.update_value(|o| {
                        if o.iter().all(|n| n.project != project || n.revision < rev) {
                            o.retain(|n| n.project != project);
                            o.push(names);
                            stored = true;
                        }
                    });
                    if stored {
                        s.names_rev.update(|n| *n += 1);
                    }
                }
                if again {
                    s.read_others();
                }
            });
        }
    }

    /// The revision of the items held of `project`, `None` for another's.
    fn held(&self, project: &str) -> Option<u64> {
        let same = self.index_of.with_value(|p| p == project);
        same.then(|| self.index.with_untracked(|i| i.revision))
    }

    /// Read the whole project.
    async fn read_all(&self, project: &str) {
        let s = *self;
        let t0 = api::perf::now();
        // Another project's links to review are not to be matched with this one's address.
        if s.index_of.get_value() != project && s.review.with_untracked(Option::is_some) {
            s.review.set(None);
            s.in_review.clear();
        }
        let down = s.model_for(project).await;
        let select = s.model.with_untracked(index_select);
        let (list, docs) = api::join(
            api::op_as::<Selected>(project, "list", json!({"select": select, "obsolete": true})),
            api::op_as::<DocList>(project, "doc", json!({})),
        )
        .await;
        let (rows, rev) = match list {
            Ok(l) => l,
            Err(e) => {
                // The model may have changed unseen (a field asked for gone): read it again.
                s.model_for.set_value(String::new());
                if s.project() == project {
                    // Nor is the check read: both say why.
                    let why = format!("The items could not be read: {}", e.message);
                    s.reading.set(Wait::Failed(why.clone()));
                    s.checked.set((project.to_string(), Wait::Failed(why)));
                }
                s.toast(e.message, true);
                return;
            }
        };
        let ours = s.held(project);
        if !take(project, &s.project(), rev, ours) {
            return;
        }
        let t1 = api::perf::now();
        s.file_revs.set_value([(String::new(), rev)].into());
        let mut idx = Index::new(rows.into_rows(), down, rev);
        idx.types = s.model.with_untracked(|m| {
            (m["items"].as_array().into_iter().flatten())
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        });
        // Every document, also one without items (the tree by files lists it), read at
        // the same revision; else for now only the items' files (a change is on its way).
        idx.docs = match docs {
            Ok((d, r)) if r == rev => d.files(),
            _ => Vec::new(),
        };
        // Items gone meanwhile (a revision missed) keep no mark, nor do the items of the
        // project shown before (another project's ids are not in this one's index).
        {
            let lost = s.index.with_untracked(|old| gone(old, &idx));
            if !lost.is_empty()
                && s.activity
                    .with_untracked(|f| lost.iter().any(|g| f.is_fresh(g)))
            {
                s.activity.update(|f| {
                    f.forget(&lost);
                });
            }
        }
        // Whose it is, then the index: an effect it wakes finds both in place, whenever
        // it runs.
        s.index_of.set_value(project.to_string());
        s.put_index(project, idx, ours.is_some());
        s.read_others();
        // Documents read before this revision may have changed unseen.
        s.docs_forget(project, |c| c.revision >= rev);
        // Views keyed on it read again only when it moved.
        if s.rev.get_untracked() != rev {
            s.rev.set(rev);
        }
        api::perf::since("index built", t1);
        api::perf::painted("items read and shown", t0);
        s.read_check(project);
    }

    /// Put the index read in the place of the one before it, `same` project's or not. The
    /// item shown is then named as people read addresses: by its key, also when the address
    /// named it by id (a row chosen on entering a list, before the index was in) or by a
    /// key that has changed. The open form of a new item goes with its page.
    fn put_index(&self, project: &str, mut idx: Index, same: bool) {
        match same {
            true => self.index.with_untracked(|old| idx.remember_keys(old)),
            // Shown before, another project meanwhile.
            false => {
                idx.renamed = (self.renamed)
                    .with_value(|r| r.get(project).cloned())
                    .unwrap_or_default();
            }
        }
        if !idx.renamed.is_empty() {
            self.renamed.update_value(|r| {
                r.insert(project.to_string(), idx.renamed.clone());
            });
        }
        let old = (self.index).try_update_untracked(|i| std::mem::replace(i, idx));
        self.index.notify();
        let old = old.filter(|_| same).unwrap_or_default();
        if !same || (self.index).with_untracked(|i| called_otherwise(&old, i)) {
            self.names_rev.update(|n| *n += 1);
        }
        let now = |n: &str| {
            (self.index).with_untracked(|i| i.renamed_from(&old, n).or_else(|| i.renamed_to(n)))
        };
        crate::current::renamed(project, &now);
        crate::itemize::page_renamed(&now);
        // The keys this window changed itself, whichever item it shows by now.
        let own: Vec<String> = self.index.with_untracked(|i| {
            let key = |x: &Index, id: &str| x.find(id).and_then(|r| r.key.clone());
            self.renaming.with_value(|r| {
                (r.iter().filter(|id| key(&old, id) != key(i, id)))
                    .cloned()
                    .collect()
            })
        });
        self.renaming
            .update_value(|r| r.retain(|id| !own.contains(id)));
        let named = self.route.with_untracked(|r| r.item.clone());
        if let Some((n, k)) = named.and_then(|n| Some((now(&n)?, n))).map(|(k, n)| (n, k)) {
            // Said, or the item seems to be another one; not of this window's own change,
            // which says so itself.
            let row = (self.index).with_untracked(|i| i.find(&k).map(|r| (r.id.clone(), r.name())));
            if let Some((id, name)) = row
                && !own.contains(&id)
                // An address by id (a row of Activity from another project) gets the key.
                && !id.starts_with(&n)
            {
                self.toast(format!("{n} is now {name}"), false);
            }
            let mut r = self.route.get_untracked();
            r.item = Some(k);
            self.go_replace(r);
        }
        // A place in another project's document, whose file was not known when going there.
        if self.doc_asked.try_update_value(std::mem::take) == Some(true) {
            let mut r = self.route.get_untracked();
            let row = (r.item.as_ref()).and_then(|i| {
                self.index
                    .with_untracked(|x| x.find(i).map(|r| r.file.clone()))
            });
            if r.persp == Persp::Document && r.file.is_none() && row.is_some() {
                r.file = row;
                self.go_replace(r);
            }
        }
    }

    /// The name now of the item that `name` named in `project` by a key it had before.
    pub fn renamed_item(&self, project: &str, name: &str) -> Option<String> {
        (self.index_of.with_value(|p| p == project))
            .then(|| self.index.with_untracked(|i| i.renamed_to(name)))?
    }

    /// Follow `changes` (each with its revision) by their deltas: false when they cannot
    /// be (a revision missed), and the whole project is to be read.
    async fn read_changes(&self, project: &str, mut changes: Vec<Change>) -> bool {
        let s = *self;
        let t0 = api::perf::now();
        let base = s.index.with_untracked(|i| i.revision);
        crate::sort::by_key(&mut changes, |c| c.revision);
        changes.retain(|c| c.revision > base);
        let Some(last) = changes.last().map(|c| c.revision) else {
            return true;
        };
        if base == 0 || s.index_of.get_value() != project || !consecutive(base, &changes) {
            return false;
        }
        // With the items, not after them: one round trip less before Review shows the
        // list as the server has it. Its rows may name an item the index does not hold
        // yet; what matches a row to an item waits for the index (`Focus::Pending`, a
        // link an agent pointed at). Reading the whole project reads them after its
        // items instead, so that a first list never names items it lacks. Should the
        // items' read fail, the whole project is read, and the check with it again.
        s.read_check(project);
        let mut files: Vec<String> = (changes.iter())
            .flat_map(|c| c.delta.files.clone())
            .collect();
        crate::sort::plain(&mut files);
        files.dedup();
        // Documents also change by their prose alone, which moves no item.
        let mut written: Vec<String> = changes.iter().flat_map(|c| c.files.clone()).collect();
        written.extend(files.iter().cloned());
        crate::sort::plain(&mut written);
        written.dedup();
        let removed: Vec<String> = (changes.iter())
            .flat_map(|c| c.delta.removed.clone())
            .collect();
        if !files.is_empty() || !removed.is_empty() {
            let select = s.model.with_untracked(index_select);
            let query = format!(
                "file in {}",
                serde_json::to_string(&files).unwrap_or_default()
            );
            let (list, docs) = api::join(
                api::op_as::<Selected>(
                    project,
                    "list",
                    json!({"select": select, "obsolete": true, "query": query}),
                ),
                api::op_as::<DocList>(project, "doc", json!({})),
            )
            .await;
            let Ok((rows, _)) = list else { return false };
            if !take(project, &s.project(), last, s.held(project)) {
                return true;
            }
            s.file_revs
                .update_value(|v| v.extend(files.iter().map(|f| (f.clone(), last))));
            let mut idx = s
                .index
                .with_untracked(|i| i.apply(&removed, &files, rows.into_rows(), last));
            if let Ok((d, _)) = docs {
                idx.docs = d.files();
            }
            s.put_index(project, idx, true);
        } else {
            s.index.update(|i| i.revision = last);
        }
        let items = changes.iter().any(|c| {
            let d = &c.delta;
            !(d.added.is_empty() && d.changed.is_empty() && d.removed.is_empty())
        });
        let elsewhere = changes.iter().any(|c| c.elsewhere);
        s.docs_forget(project, |c| {
            c.revision >= last || !concerns(&c.value, &c.file, &written, items, elsewhere)
        });
        // The open document read again also when it is not kept (its read failed, or
        // it was being read when the change came).
        if let Some(f) = s.route.with_untracked(|r| r.file.clone())
            && (elsewhere || written.contains(&f))
        {
            s.doc_versions
                .update(|v| *v.entry(doc_key(project, &f)).or_default() += 1);
        }
        s.rev.set(last);
        api::perf::painted("change read and shown", t0);
        true
    }

    /// A document read before and not changed since.
    pub fn doc_cached(&self, project: &str, file: &str) -> Option<Value> {
        self.docs.with_value(|d| {
            (d.iter())
                .find(|c| c.project == project && c.file == file)
                .map(|c| c.value.clone())
        })
    }

    /// Keep a document read at `revision`, for [`Store::doc_cached`]; the eight read last.
    pub fn doc_keep(&self, project: &str, file: &str, value: Value, revision: u64) {
        self.docs.update_value(|d| {
            d.retain(|c| !(c.project == project && c.file == file));
            d.push(CachedDoc {
                project: project.to_string(),
                file: file.to_string(),
                value,
                revision,
            });
            if d.len() > 8 {
                d.remove(0);
            }
        });
    }

    /// Forget the documents of `project` that `keep` refuses, and raise their versions.
    fn docs_forget(&self, project: &str, keep: impl Fn(&CachedDoc) -> bool) {
        let mut gone = Vec::new();
        self.docs.update_value(|d| {
            d.retain(|c| {
                let k = c.project != project || keep(c);
                if !k {
                    gone.push(doc_key(&c.project, &c.file));
                }
                k
            })
        });
        if !gone.is_empty() {
            self.doc_versions.update(|v| {
                for g in gone {
                    *v.entry(g).or_default() += 1;
                }
            });
        }
    }

    /// Read the check (and the links to review) again, the latest answer kept.
    fn read_check(&self, project: &str) {
        let s = *self;
        let n = s.next();
        s.check_asked.set_value(n);
        let p = project.to_string();
        spawn_local(async move {
            let answer = api::op_as::<Checked>(&p, "shown", json!({})).await;
            if s.project() != p || s.check_asked.get_value() != n {
                return;
            }
            let c = match answer {
                Ok((c, _)) => c,
                Err(e) => {
                    let why = format!("The check could not be read: {}", e.message);
                    s.checked.set((p, Wait::Failed(why)));
                    return;
                }
            };
            s.counts.set(CheckCounts::of(
                (c.diagnostics.iter()).map(|x| (x.code.as_str(), x.severity == "error")),
            ));
            s.diags.set(c.diagnostics);
            s.only_strict.set(c.only_strict);
            s.known_gaps.set(c.known_gaps);
            s.beside.set(c.beside);
            s.likely_projects.set_value((p.clone(), c.likely_projects));
            if s.tables.with_untracked(|t| *t != c.tables) {
                s.tables.set(c.tables);
            }
            s.checked.set((p, Wait::Done));
        });
        if s.served().is_some_and(|p| p.review) {
            let p = project.to_string();
            spawn_local(async move {
                // Without the reviewed versions: Review looks up the chosen link's.
                let r = api::op(
                    &p,
                    "review",
                    json!({"list": true, "reviewed_version": false}),
                )
                .await;
                if s.project() == p && s.check_asked.get_value() == n {
                    if let Ok((v, rev)) = &r {
                        s.review_rev.set_value(*rev);
                        s.review_count
                            .set(v["links"].as_array().map_or(0, Vec::len));
                    }
                    s.review.set(Some(r.map(|(v, _)| v)));
                }
            });
        }
    }

    /// The results shown of a run are asked for again; `why` they are out of date, if they are.
    pub fn results_may_differ(&self, why: Option<String>) {
        self.results_told.update(|t| *t = (t.0 + 1, why));
    }

    pub fn on_event(&self, e: Event) {
        if matches!(
            e,
            Event::Hello(_) | Event::Changed { .. } | Event::Projects { .. }
        ) {
            self.served_told.update(|n| *n += 1);
        }
        match e {
            Event::Hello(h) => {
                let new_instance = self
                    .hello
                    .with_untracked(|o| o.as_ref().is_some_and(|o| o.instance != h.instance));
                let mut requests = h.requests.clone();
                crate::sort::by_key(&mut requests, |r| std::cmp::Reverse(r.asked));
                // A revision missed while the stream was away is read whole. A server
                // started again counts on from the time it started: its revisions are
                // later than any this window knows.
                let p = self.project();
                let missed = self.index_of.get_value() == p
                    && h.projects.iter().any(|x| {
                        x.id == p && x.revision != self.index.with_untracked(|i| i.revision)
                    });
                self.requests.set(requests);
                self.run_files.of_home(home(&h));
                self.defs_follow(&h.projects);
                tyr_core::shell::set_windows(h.windows);
                self.hello.set(Some(h));
                self.results_may_differ(None);
                if new_instance {
                    // Another count of revisions, which a clock set back starts lower:
                    // nothing read before is newer than what this server says.
                    self.index.update_untracked(|i| i.revision = 0);
                    self.others.update_value(Vec::clear);
                    self.docs_forget(&p, |_| false);
                }
                if new_instance || missed {
                    self.read_anew();
                } else {
                    // Another project changed while the stream was away, or the pins did,
                    // which move no revision.
                    self.read_others();
                    crate::pins::read();
                }
            }
            Event::Changed {
                project,
                revision,
                source,
                actor,
                files,
                items,
                externals,
                model,
                check,
            } => {
                let mine = project == self.project();
                self.defs_again(&project, model);
                // Nothing of its own: only a project it uses changed.
                let own = !(items.is_empty() && files.is_empty());
                let row = self.index.with_untracked(|i| {
                    let name = |id: &str| {
                        i.find(id)
                            .map_or_else(|| id[..8.min(id.len())].to_string(), Row::name)
                    };
                    let at = (js_sys::Date::now() / 1000.0) as u64;
                    Activity::from_delta(at, source.into(), &actor, &project, &items, &files, name)
                });
                let shown = self.project();
                // Older rows are settled, this one's items marked (another's change to this
                // project), and removed items lose their mark, whoever removed them.
                if own {
                    self.activity.update(|f| {
                        f.record(row.clone(), &shown);
                        f.forget(&items.removed);
                    });
                }
                if mine {
                    // Before the items are read: results judged by those before are out of date.
                    self.changes_told.update(|n| *n += 1);
                    // What the write waited for was another writer's: a change on disk.
                    if By::from(source) != By::Disk {
                        self.waited();
                    }
                    if !own {
                        // Its row is the other project's; what it did to the check here is said.
                        let known = self
                            .checked
                            .with_untracked(|(p, w)| *p == project && *w == Wait::Done);
                        let names: Vec<String> = (self.model).with_untracked(|m| {
                            let listed = externals.iter().filter(|p| lists(m, p));
                            listed.map(|p| self.name_of(p)).collect()
                        });
                        let was = self.counts.get_untracked();
                        if let Some(text) =
                            known.then(|| made_worse(&names, &was, &check)).flatten()
                        {
                            self.toast_warn(text);
                        }
                    } else if source != Source::Web {
                        // Named once the items are read: an added one has no name before.
                        self.queue.update_value(|q| q.told.push(row.clone()));
                    }
                    self.counts.set(check);
                    if model {
                        // Its types and fields, also those it takes from another project,
                        // decide what the index asks for.
                        self.model_changed();
                    } else {
                        self.changed(Change {
                            revision,
                            delta: items,
                            files: files.clone(),
                            elsewhere: !(own && externals.is_empty()),
                        });
                    }
                }
                self.hello.update(|h| {
                    if let Some(h) = h
                        && let Some(p) = h.projects.iter_mut().find(|p| p.id == project)
                    {
                        p.revision = revision;
                    }
                });
                if !mine {
                    // Its names, for the autolinks shown here.
                    self.read_others();
                }
            }
            // A project can't be read any more, or can again: said in the frame. What
            // changed with it comes as `changed`; a page opened meanwhile lacks the model.
            Event::Projects { projects } => {
                let was = untrack(|| self.broken()).is_some();
                // Another revision than `changed` told of: it is served from another folder.
                let p = self.project();
                let of = |all: &[ServedProject]| all.iter().find(|x| x.id == p).map(|x| x.revision);
                let mut moved = false;
                self.defs_follow(&projects);
                self.hello.update(|h| {
                    if let Some(h) = h {
                        moved = of(&h.projects) != of(&projects);
                        h.projects = projects;
                    }
                });
                if moved || (was && untrack(|| self.broken()).is_none()) {
                    self.read_anew();
                }
                let told = self.access_told();
                if !told.is_empty() {
                    self.toast(told, false);
                }
            }
            // Another project's history may be in this one's log (an external project of
            // this one, in its own repository): any history read again.
            Event::Vcs { project } => {
                self.vcs_rev.update(|v| *v += 1);
                // What the last merge did not keep.
                if project == self.project() {
                    self.read_check(&project);
                }
            }
            // A write was cut off, or what it left is whole again: no file need have changed.
            Event::Check { project } => {
                if project == self.project() {
                    self.read_check(&project);
                }
            }
            Event::Results {
                project,
                stale,
                windows,
            } => {
                let window = (self.hello).with_untracked(|h| h.as_ref().map_or(0, |h| h.window));
                if project == self.project() && self.run_files.are_told(&windows, window) {
                    self.results_may_differ(stale);
                }
            }
            // A write of this server waits for another writer: a notice, in every window of
            // the project, that goes when a change by this server comes or this window's
            // write is answered.
            Event::Waiting { project, message } => {
                if project == self.project() {
                    self.toast_waiting(crate::views::sentence(&message));
                }
            }
            // The pins changed: in another window, the terminal UI or by `tyr pin`.
            Event::Pins { project, list } => {
                if project == self.project() {
                    crate::pins::told(project, list);
                }
            }
            Event::Point(r) => {
                if !r.answer.waiting()
                    && self
                        .touring
                        .with_untracked(|t| t.as_deref() == Some(&r.request))
                {
                    self.touring.set(None);
                }
                self.requests
                    .update(|v| match v.iter_mut().find(|x| x.request == r.request) {
                        Some(x) => *x = r,
                        None => v.insert(0, r),
                    });
            }
        }
    }

    /// Answer request `id`: `later`, `dismissed` or `done`.
    pub fn answer(&self, id: &str, answer: &'static str) {
        self.requests.update(|v| {
            if let Some(x) = v.iter_mut().find(|x| x.request == id) {
                x.answer = match answer {
                    "later" => Answer::Later,
                    "done" => Answer::Done,
                    _ => Answer::Dismissed,
                };
            }
        });
        if self.touring.with_untracked(|t| t.as_deref() == Some(id)) {
            self.touring.set(None);
        }
        let body = serde_json::json!({"request": id, "answer": answer});
        spawn_local(async move { api::answer(body).await });
    }

    /// Go to place `k` of request `r`: there, the view picks what it names; the place is
    /// marked seen, here and in every window.
    pub fn go_place(&self, r: &PointRequest, k: usize) {
        let Some(t) = r.targets.get(k) else {
            return;
        };
        // Shown in the project it names, when another one than the request's.
        let (project, place) = in_its_project(&t.place, &r.project, &self.served_ids());
        let served = self.hello.with_untracked(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|p| p.id == project).cloned())
        });
        let (vcs, review) = served
            .as_ref()
            .map_or((false, false), |p| (p.vcs, p.review));
        // The index is the shown project's, once it is read: until then, and another
        // project's, places are named as given.
        let here = self.project() == project && self.index_here();
        let (route, pick, note) = self.index.with_untracked(|i| {
            if here {
                place_route(&place, &project, i, vcs, review)
            } else {
                place_route(&place, &project, &Index::default(), vcs, review)
            }
        });
        self.requests.update(|v| {
            if let Some(m) = v
                .iter_mut()
                .find(|x| x.request == r.request)
                .and_then(|x| x.marks.get_mut(k))
            {
                m.seen = true;
            }
        });
        self.touring.set(Some(r.request.clone()));
        self.pick.set(pick);
        if let Some(n) = note {
            self.toast(n, false);
        }
        self.go(route);
        crate::shell::scroll_to_focus();
        let body = serde_json::json!({"request": r.request, "seen": k});
        spawn_local(async move { api::answer(body).await });
    }

    pub fn apply_theme(&self) {
        let t = self.theme.get();
        save("tyr-theme", &t);
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = el.set_attribute("data-theme", &t);
        }
    }
}

/// What a model (as the `model` operation gives it) turns on, as the server's hello says
/// it: Review (a link type with `review: true`) and Impact and Log (`vcs:`).
pub fn flags_of(model: &Value) -> (bool, bool) {
    let review = (model["links"].as_array().into_iter().flatten()).any(|l| l["review"] == true);
    let vcs = model["vcs"].as_str().is_some_and(|v| v != "none");
    (review, vcs)
}

/// Whether a model (as the `model` operation gives it) defines event types, so that Check
/// can show Results (SW-WEB-65).
pub fn has_events(model: &Value) -> bool {
    model["events"].as_array().is_some_and(|e| !e.is_empty())
}

#[cfg(test)]
mod tests;
