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
use super::document::{self, DocView, Laid, OutlineRow, Shown};
use super::find;
use super::impact::{self, Impact};
use super::log::{self, History, Subject};
use super::review::{self, ReviewView};
use super::search;
use super::tree::{self, Tree};
use super::ui;
use tyr_core::api::create::{CreateArgs, KeyAt};
use tyr_core::api::link::LinkOne;
use tyr_core::api::point::{Answer, Place, PointRequest};
use tyr_core::api::scope::Scope;
use tyr_core::api::still_decided::StillDecided;
use tyr_core::api::{Workspace, create, downstream, link, obsolete, set};
use tyr_core::disk::DiskState;
use tyr_core::graph::{ItemRef, item_key};
use tyr_core::model::{Direction, FieldKind};
use tyr_core::query::Query;

mod actions;
mod chapter;
mod fields;
mod groups;
pub(in crate::tui) mod heading;
mod item;
mod itemize;
mod like;
mod links;
pub(in crate::tui) mod many;
mod mouse;
mod opener;
pub(in crate::tui) mod place;
mod requests;
pub(in crate::tui) mod seen;
pub(in crate::tui) mod split;
mod view_menu;
mod wizard;
pub(in crate::tui) use place::NonItem;
use seen::Seen;
// Named `app_*`, not `log`, `tree` …: the parts call the views `super::log` and the like,
// through the imports above, with which a `mod log` here would clash.
#[path = "app/check.rs"]
mod app_check;
#[path = "app/document.rs"]
mod app_document;
#[path = "app/find.rs"]
mod app_find;
#[path = "app/impact.rs"]
mod app_impact;
use app_impact::impact_base_typed;
#[path = "app/log.rs"]
mod app_log;
#[path = "app/model.rs"]
mod app_model;
#[path = "app/project.rs"]
mod app_project;
#[path = "app/results.rs"]
mod app_results;
#[path = "app/review.rs"]
mod app_review;
#[path = "app/tree.rs"]
mod app_tree;

/// What the status line says once a project that was gone is read again.
const BACK: &str = "the project is back";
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
/// The most tags, and branches, it lists while nothing is typed.
const BASE_REFS: usize = 200;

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
/// [`with_findings`], and last that an item is decided as before with another content.
pub fn with_still(said: String, still: Option<&StillDecided>) -> String {
    match still {
        Some(still) => format!("{said} · {}", still.words(false)),
        None => said,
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
    /// The model: the trace of the types, the coverage rules, the types with their fields.
    Model,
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
#[derive(Debug, Clone, Default)]
pub struct Opt {
    pub label: String,
    /// Text searched by the fuzzy filter.
    pub search: String,
    pub value: String,
    /// The name or value as written, drawn faint after the label where the label shows it
    /// otherwise (ADR 0037); empty: none.
    pub aside: String,
    /// What names an item (its key and short id) or a document (its path); empty for an
    /// option that its label, value or `aside` names.
    pub names: Vec<String>,
}

impl Opt {
    /// `label`, found by typing it, answering `value`.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Opt {
        let label = label.into();
        Opt {
            search: label.clone(),
            label,
            value: value.into(),
            ..Opt::default()
        }
    }

    /// Whether `input` is its name, typed whole.
    fn is_called(&self, input: &str) -> bool {
        let one_of = |names: &[&str]| tyr_core::fuzzy::is_one_of(input, names);
        match self.names.as_slice() {
            [] => one_of(&[&self.label, &self.value, &self.aside]),
            names => names.iter().any(|n| one_of(&[n])),
        }
    }

    /// The id of the item it stands for, without its project.
    fn id(&self) -> &str {
        self.value.rsplit(':').next().unwrap_or(&self.value)
    }

    /// Whether this option is the item with the key, id or short id `name` (in lower case).
    fn named(&self, name: &str) -> bool {
        let key = (self.search.to_lowercase())
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(' '));
        !name.is_empty() && (key || name.len() >= 8 && self.id().starts_with(name))
    }

    /// The option whose label shows `written` as `shown`: found by typing either, with
    /// `written` beside the label where the two read apart.
    pub fn written(mut self, shown: &str, written: &str) -> Opt {
        if tyr_core::display::reads_apart(written, shown) {
            self.search = format!("{} {written}", self.search);
            self.aside = written.to_string();
        }
        self
    }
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
    /// For a checklist that answers in the order of ticking: the ticked options, by index,
    /// in that order (a tick appends, an untick removes).
    pub ticks: Option<Vec<usize>>,
    /// Headers shown before options (by index) while nothing is typed: the sections of a
    /// long list. They cannot be chosen.
    pub headers: Vec<(usize, String)>,
    /// Nothing is chosen until ↑ ↓ or typing chooses one: a required choice without a
    /// default (making items of text).
    pub unchosen: bool,
    /// The options that are places of a document, by index, in order: a row too narrow for
    /// one cuts its heading in the middle. They are found by words as typed only, since
    /// Enter on one writes: what this document does not have finds none of them.
    pub places: Vec<place::PlaceRow>,
    /// The last option is no match but a way on: listed last whatever is typed, and not
    /// counted.
    pub keep_last: bool,
    /// What typing an item's key or short id chooses; boxed, for the size of what holds a
    /// picker.
    pub typed: Box<Typed>,
}

/// What typing chooses in a [`Picker`].
#[derive(Debug, Clone, Default)]
pub struct Typed {
    /// Enter on an item writes to it or links it: an input that looks like a key and is no
    /// offered item's chooses nothing.
    pub by_name: bool,
    /// The options are targets of a link of this type: the answer is `TYPE=TARGET`, which
    /// stays its own whatever else is asked by the time it is written. Empty: none.
    pub link: String,
    /// Options are found by words as typed only, never by scattered letters: a path typed
    /// that is none of them is a file not listed.
    pub as_typed: bool,
    /// The items not offered, by key and short id in lower case, and why.
    pub left_out: Vec<([String; 2], String)>,
    /// Why nothing is offered: what is typed names an item left out.
    pub why_none: Option<String>,
    /// The key and title of each item left out only because it is obsolete and not shown.
    pub obsolete: Vec<String>,
    /// How many of those hold what is typed: the last line says so.
    pub hidden: usize,
    /// The options that have a name, in their order: one typed in full comes first, then
    /// those that start with what is typed, then the other matches.
    pub names: Vec<Named>,
    /// What is said below the options, such as why places are left out.
    pub below: Option<String>,
    /// What was chosen before anything was typed, for when it is deleted again.
    untyped: Option<(usize, bool)>,
}

/// The name of an option, such as a tag's in the versions Impact compares with.
#[derive(Debug, Clone)]
pub struct Named {
    /// Its index among the options.
    pub option: usize,
    pub name: String,
    /// What the status line calls it once it is taken: `v1.2 (tag, bfd50c4e)`.
    pub said: String,
    /// Listed only when it is typed: one of too many.
    pub only_typed: bool,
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
            ticks: None,
            headers: Vec::new(),
            unchosen: false,
            places: Vec::new(),
            keep_last: false,
            typed: Box::default(),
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

    /// A checklist whose answer keeps the order of ticking, starting with `ticked`.
    pub fn ordered_checklist(
        title: impl Into<String>,
        options: Vec<Opt>,
        ticked: &[String],
    ) -> Picker {
        let ticks = (ticked.iter())
            .filter_map(|t| options.iter().position(|o| &o.value == t))
            .collect();
        Picker {
            ticks: Some(ticks),
            ..Picker::checklist(title, options, ticked)
        }
    }

    /// Choose what `answer` (as [`Picker::answer`] gave it) chose.
    pub fn choose(&mut self, answer: &str) {
        if self.checked.is_some() {
            // Exactly those, whatever was ticked before.
            let on: Vec<usize> = (answer.split(','))
                .filter_map(|v| self.options.iter().position(|o| o.value == v))
                .collect();
            let all = 0..self.options.len();
            self.checked = Some(all.map(|i| on.contains(&i)).collect());
            if self.ticks.is_some() {
                self.ticks = Some(on);
            }
            return;
        }
        let answer = match self.typed.link.as_str() {
            "" => answer,
            link => (answer.strip_prefix(link))
                .and_then(|a| a.strip_prefix('='))
                .unwrap_or(answer),
        };
        let at = |&i: &usize| self.options[i].value == answer;
        if let Some(k) = self.filtered.iter().position(at) {
            self.selected = k;
            self.unchosen = false;
        }
    }

    /// Tick or untick option `i` of a checklist.
    pub fn toggle(&mut self, i: usize) {
        if let Some(c) = self.checked.as_mut() {
            c[i] = !c[i];
            if let Some(t) = self.ticks.as_mut() {
                t.retain(|&x| x != i);
                if c[i] {
                    t.push(i);
                }
            }
        }
    }

    /// The answer: the selected option's value, or for a checklist the ticked values (in
    /// the order of ticking when it keeps one).
    pub fn answer(&self) -> Option<String> {
        if let Some(t) = &self.ticks {
            let v: Vec<&str> = t.iter().map(|&i| self.options[i].value.as_str()).collect();
            return Some(v.join(","));
        }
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
            None => self.current().map(|o| match self.typed.link.as_str() {
                "" => o.value.clone(),
                link => format!("{link}={}", o.value),
            }),
        }
    }

    pub fn refilter(&mut self) {
        let typed = !self.input.trim().is_empty();
        let n = self.options.len() - usize::from(self.keep_last);
        let input = self.input.trim();
        // How well what is typed is an option's name. Typed whole it comes before all that
        // only holds it; places stay as their document has them.
        let as_name = |i: usize| match self.named(i) {
            Some(o) if typed && o.name == input => 3,
            Some(o) if typed && o.name.eq_ignore_ascii_case(input) => 2,
            Some(o) if typed => {
                i32::from((o.name.to_lowercase()).starts_with(&input.to_lowercase()))
            }
            None if self.places.is_empty() => i32::from(self.options[i].is_called(input)),
            _ => 0,
        };
        // By score, then for places the one last under a heading (what its words are most
        // often typed for), then in option order. Scattered letters match only while no
        // option holds what is typed, but for named ones, which are ordered by their names.
        let mut scored: Vec<(i32, i64, bool, usize, bool)> = (self.options[..n].iter().enumerate())
            .filter(|(i, _)| typed || self.named(*i).is_none_or(|o| !o.only_typed))
            .filter(|(_, o)| {
                (self.places.is_empty() && !self.typed.as_typed)
                    || tyr_core::fuzzy::as_typed(&self.input, &o.search)
            })
            .filter_map(|(i, o)| {
                let last = self.place(i).is_some_and(|r| r.spot.last_under());
                let (score, whole) = tyr_core::fuzzy::matched(&self.input, &o.search)?;
                Some((as_name(i), score, typed && last, i, whole))
            })
            .collect();
        if self.typed.names.is_empty() {
            tyr_core::fuzzy::leave_scattered(&mut scored, |&(.., whole)| whole);
        }
        scored
            .sort_by_key(|&(name, score, last, i, _)| (std::cmp::Reverse((name, score, last)), i));
        self.filtered = scored.into_iter().map(|(.., i, _)| i).collect();
        self.filtered.extend(n..self.options.len());
        self.selected = 0;
        self.typed.why_none = None;
        self.typed.hidden = match typed {
            true => (self.typed.obsolete.iter())
                .filter(|name| tyr_core::fuzzy::as_typed(&self.input, name))
                .count(),
            false => 0,
        };
        if !self.typed.left_out.is_empty() || self.typed.by_name {
            let name = self.input.trim().to_lowercase();
            let offered = self.filtered.iter().any(|&i| self.options[i].named(&name));
            if !offered && let Some(why) = self.why_left_out(&name) {
                self.typed.why_none = Some(why);
                self.filtered.clear();
            }
            if self.typed.by_name {
                let a_key = !name.contains(char::is_whitespace)
                    && name.ends_with(|c: char| c.is_ascii_digit());
                // Also when an item of another project has the key of one left out.
                let left_out = self.why_left_out(&name).is_some();
                self.unchosen = a_key && (!offered || left_out);
            }
        }
        // With nothing typed again, places are as when opened: on where the item stands,
        // else with none chosen.
        if !typed && !self.places.is_empty() {
            match self.places.iter().find(|r| r.here) {
                Some(r) => self.selected = r.option,
                None => self.unchosen = true,
            }
        }
    }

    /// Why the item with this key or short id (in lower case) is not offered.
    fn why_left_out(&self, name: &str) -> Option<String> {
        if name.is_empty() {
            return None;
        }
        (self.typed.left_out.iter())
            .find(|(names, _)| names.iter().any(|n| n == name))
            .map(|(_, why)| why.clone())
    }

    /// The name option `i` has, if it has one.
    pub fn named(&self, i: usize) -> Option<&Named> {
        let names = &self.typed.names;
        let k = names.binary_search_by_key(&i, |o| o.option).ok()?;
        Some(&names[k])
    }

    /// How many options match, and how many there are.
    pub fn counts(&self) -> (usize, usize) {
        let last = usize::from(self.keep_last);
        (self.filtered.len() - last, self.options.len() - last)
    }

    /// The place option `i` stands for, if it is one.
    pub fn place(&self, i: usize) -> Option<&place::PlaceRow> {
        let k = self.places.binary_search_by_key(&i, |r| r.option).ok()?;
        Some(&self.places[k])
    }

    /// The place chosen, when the option selected is one.
    fn chosen_place(&self) -> Option<&place::PlaceRow> {
        self.current()?;
        self.place(*self.filtered.get(self.selected)?)
    }

    pub fn current(&self) -> Option<&Opt> {
        if self.unchosen {
            return None;
        }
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
    /// What would change, before it is written.
    Look(many::Look),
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
    /// New item after the focused one, filled in from it (`tyr create --like`).
    Like,
    /// New item under the heading selected, or at the end of the document selected.
    Under,
    /// Set or remove a field of the focused item.
    SetField,
    /// Remove one of the focused item's own links.
    Unlink,
    /// Point one of the focused item's own links at another item.
    Point,
    /// Mark the focused item obsolete, or bring it back.
    Obsolete,
    /// Change the focused item's title.
    Title,
    /// Delete the focused item, after showing what then dangles.
    Delete,
    /// An item back into text, when more than its key goes ([`App::turn_back`]).
    TurnBack,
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
    /// Move the focused item under a heading, or before or after another item.
    Move,
    /// Move the chapter of the heading selected in Document, with its items.
    MoveChapter,
    /// A new chapter in the document of the heading or document selected.
    NewChapter,
    /// Another name for the heading selected, or the title of the document selected.
    Rename,
    /// Remove the list or table whose query shows the focused item, in Document.
    RemoveList,
    /// Make items of the text chosen in Document (`V`, then `c`).
    FromText,
    /// Set or remove a field of the items chosen in Search.
    SetMany,
    /// Add a link from each of the items chosen in Search.
    LinkMany,
    /// Move the items chosen in Search.
    MoveMany,
    /// Point links of the items chosen in Search at another item.
    PointMany,
    /// Remove links of the items chosen in Search.
    UnlinkMany,
}

impl WizardKind {
    /// Whether it makes new items.
    pub(super) fn creates(&self) -> bool {
        matches!(
            self,
            WizardKind::Child
                | WizardKind::Sibling
                | WizardKind::Like
                | WizardKind::Under
                | WizardKind::FromText
        )
    }

    /// Whether it shows what would change, as its last question, before it is written.
    pub(super) fn shows_first(&self) -> bool {
        self.of_many()
            || matches!(
                self,
                WizardKind::Delete
                    | WizardKind::MoveChapter
                    | WizardKind::Rename
                    | WizardKind::Point
                    | WizardKind::Like
            )
    }

    /// Whether it changes the items chosen in Search together.
    pub(super) fn of_many(&self) -> bool {
        matches!(
            self,
            WizardKind::SetMany
                | WizardKind::LinkMany
                | WizardKind::MoveMany
                | WizardKind::PointMany
                | WizardKind::UnlinkMany
        )
    }
}

/// Where the open document shows an item it does not hold ([`App::shown_in_doc`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) struct DocShown {
    project: usize,
    file: String,
    /// The line of the list or table that shows it.
    line: usize,
    table: bool,
    /// Named by a reference in it (else found by its query): only that entry goes.
    named: bool,
    /// The references written in it, which removing it whole takes along.
    written: usize,
    /// The hash of its text, and which one of those that read the same in the file it is,
    /// of how many: found by them again, on whatever line it then is.
    hash: String,
    same: (usize, usize),
}

impl DocShown {
    fn kind(&self) -> &'static str {
        match self.table {
            true => "table",
            false => "list",
        }
    }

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
    /// The actions are for the items chosen in Search together.
    pub many: bool,
    /// The answers to a link that does not hold any more, or to a group of which not all do
    /// (`x` in Review).
    pub no: Option<Judging>,
}

/// What an answer is about: a link, or a group of links by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judging {
    Link(Judged),
    Group(String),
}

/// The link an answer is about: its item's id, its type and its target's id.
pub type Judged = (String, String, String);

#[derive(Debug, Clone)]
pub struct Wizard {
    pub kind: WizardKind,
    /// Id of the item the wizard started from.
    pub origin: String,
    /// The ids of the items chosen in Search that it changes ([`WizardKind::of_many`]).
    pub many: std::rc::Rc<Vec<String>>,
    pub answers: Vec<String>,
    /// How many of them, the first ones, were given when it started: these are not asked.
    pub given: usize,
    /// The answers after a question asked again: given again once it is answered.
    pub later: Vec<String>,
    pub prompt: Prompt,
    /// Why the last answer, or the write after it, was refused; the prompt stays open.
    pub error: Option<String>,
    /// The heading or document an item goes to ([`WizardKind::Under`], [`WizardKind::Move`]).
    pub spot: Option<place::Spot>,
    /// The chapter that moves or gets another name ([`WizardKind::MoveChapter`],
    /// [`WizardKind::Rename`]), as its heading, or where a new one started from.
    pub chapter: Option<Box<place::Spot>>,
    /// Where the item goes, once it is known: for a new one a line of each question.
    pub place: Option<Box<tyr_core::api::place::Place>>,
    /// What the item it started from is called, for when that is gone; empty: it started
    /// from none of this project.
    pub name: String,
    /// What a new item takes from the one it goes after ([`WizardKind::Sibling`]).
    pub beside: Option<Box<place::Beside>>,
    /// What a new item takes from the one it is like ([`WizardKind::Like`]).
    pub like: Option<Box<like::LikeAsk>>,
    /// What the question open shows of what the answer writes over.
    pub(in crate::tui) seen: Option<Seen>,
    /// The hash of each item answered, and of the one it started from, as they were then: a new
    /// link counts as reviewed only against that text ([`App::note_read`]).
    read: std::collections::BTreeMap<String, String>,
    /// For a file answered, whether it was there then: chosen from a list, or typed and found.
    there: std::collections::BTreeMap<String, bool>,
}

impl Wizard {
    pub fn new(kind: WizardKind, origin: String) -> Wizard {
        Wizard {
            kind,
            origin,
            many: std::rc::Rc::default(),
            answers: Vec::new(),
            given: 0,
            later: Vec::new(),
            error: None,
            spot: None,
            chapter: None,
            place: None,
            name: String::new(),
            beside: None,
            like: None,
            seen: None,
            read: Default::default(),
            there: Default::default(),
            prompt: Prompt::Input(Input {
                title: String::new(),
                hint: String::new(),
                value: String::new(),
            }),
        }
    }
}

impl Wizard {
    /// Whether Backspace goes back to the question before: where nothing is typed.
    pub(super) fn goes_back(&self) -> bool {
        self.has_before()
            && match &self.prompt {
                Prompt::Pick(p) => p.input.is_empty(),
                Prompt::Input(i) => i.value.is_empty(),
                Prompt::Look(_) => true,
            }
    }

    /// Whether the question open is where a new item goes in a source file.
    pub(super) fn asks_place(&self) -> bool {
        matches!(&self.prompt, Prompt::Pick(p) if !p.places.is_empty())
    }

    /// The place chosen in a source file for a new item, once that was answered.
    pub(super) fn placed(&self) -> Option<&place::Spot> {
        let answered = self.answers.iter().any(|a| a == place::PLACE_OPT);
        self.spot.as_ref().filter(|_| answered)
    }

    /// Whether there is a question before this one to go back to.
    pub(in crate::tui) fn has_before(&self) -> bool {
        self.answers.len() > self.given
    }
}

/// The prompt for the tree filter: a CEL query, as in `tyr list`.
#[derive(Debug, Clone, Default)]
pub struct FilterPrompt {
    pub value: String,
    /// Why the last query was refused; the prompt stays open with it.
    pub error: Option<String>,
    /// Position in the query history while browsing it with ↑↓.
    pub recall: Option<usize>,
    /// The query narrows Review's list, not the tree.
    pub review: bool,
}

/// The prompt for the files of a run (`z f` in Check), one line quoted as in a shell.
#[derive(Debug, Clone, Default)]
pub struct FilesPrompt {
    pub value: String,
    /// Why they were refused; the prompt stays open with it.
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Mode {
    Browse,
    Search(Picker),
    Wizard(Box<Wizard>),
    /// The focused item being split in two.
    Split(Box<split::Splitting>),
    Filter(FilterPrompt),
    /// The files of a test run to show.
    ResultFiles(FilesPrompt),
    /// The actions menu for the focused item.
    Actions(ActionsMenu),
    /// The view menu (`z`): what the current perspective shows, and how.
    View(ActionsMenu),
    /// The quick filters of the tree, and the way to a query.
    QuickFilter(Picker),
    /// What Review's list can be narrowed to, and the way to a query.
    Narrow(Picker),
    /// Whether to mark a group of links reviewed.
    MarkGroup(groups::GroupQuestion),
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
    /// What Search's matches are sorted by.
    Sort(Picker),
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

/// What [`App::edited`] compares with.
pub struct BeforeEdit {
    pub(super) ws: Workspace,
    path: PathBuf,
    text: Option<Vec<u8>>,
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
    /// Write a text under a heading in your editor, then add it to the document.
    WriteText(Box<heading::TextEdit>),
    /// Write the text of a new item like another in your editor, then go on with its page.
    LikeText(Box<like::LikeText>),
    /// One of the two texts of a split, written in your editor before the split.
    SplitText(Box<split::SplitText>),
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
    /// The document's blocks of prose.
    pub doc_blocks: Vec<document::LaidBlock>,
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
    /// The numbers of the project's page, by their place among those that open something.
    pub page: Vec<(Rect, usize)>,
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
    /// The hash of each item made of a text here, by id, as it was then: turned back into text
    /// without a question while it is still that.
    made: std::collections::HashMap<String, String>,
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
    /// The result files named (`--events`), and what they say.
    pub results: super::results::ResultsView,
    /// The project's own page in Browse: how far it is.
    pub project: super::project::ProjectView,
    /// The project on disk could not be read when it was last tried: what is shown is of the
    /// one read before.
    pub project_unread: bool,
    /// So it is since the project is not in its folder now ([`tyr_core::Gone`]).
    pub project_gone: bool,
    /// The items of its folder that went, for saying what is not back.
    held: tyr_core::api::kept::Held,
    /// What changed since a base version; only with version control.
    pub impact: Option<Impact>,
    /// A filter of the tree chosen from the quick filters, instead of a query.
    pub quick: Option<Quick>,
    /// The files the project was read from, with when they last changed (see
    /// [`App::files_changed`]).
    disk: DiskState,
    /// The documents left by following a link in the prose (project, file, first row
    /// shown), the last on top: `Esc` in Document goes back to it.
    pub doc_back: Vec<(usize, String, usize)>,
    /// The texts typed for a heading or a document that were not written.
    kept_texts: Vec<heading::KeptText>,
    /// How often the idle look walks the whole tree (`watch.walk_every`, ADR 0030).
    pub walk_every: std::time::Duration,
    /// How long a write waits for the project's write lock ([`WAIT`]; a test shortens it).
    pub lock_wait: std::time::Duration,
    /// The project that opened this one as its external.
    opener: Option<opener::Follow>,
    /// When the tree was last walked.
    walked: std::time::Instant,
    /// The ids of the item in focus and of Search's chosen items and row, taken before a
    /// write ([`App::locked`]) for the rescan after it.
    before_write: Option<(Option<Kept>, search::Ids)>,
    /// The item that was in focus and is gone, and the one focused in its place: it is
    /// focused again when it comes back, unless the focus moved meanwhile.
    lost: Option<Lost>,
    /// Where the files written by the write under way start ([`App::write_lock`]).
    write_from: Option<tyr_core::edit::Mark>,
    /// What the write under way found changed outside when it took the lock, said after
    /// its own message ([`App::after_write`]).
    said: Option<String>,
    /// What the write before it left when that was cut off, said with it.
    left: Option<String>,
    /// What the last write left when it was cut off, as last looked at: Check says it above
    /// its rows for as long as it is so ([`App::look_at_cut_off`]).
    pub cut_off: Option<String>,
    /// What the last merge did not keep, in words: Check says it there too
    /// ([`App::look_at_merge`]).
    pub not_kept: Vec<String>,
    merges: tyr_core::api::merge::Watching,
    /// Drawn on a terminal ([`super::show`]): a write waiting for the lock says so on the
    /// screen at once ([`super::say_now`]).
    pub on_screen: bool,
    /// Something was written on the screen past the last draw: the next one repaints all.
    pub repaint: bool,
    /// Where the histories of this project and of each external one with `vcs:` are.
    pub(super) watched: tyr_core::vcs::Watched,
    /// When each file that a commit, checkout, fetch or tag changes there last changed, from
    /// before what is shown of the history was read (see [`App::files_changed`]).
    vcs_disk: tyr_core::vcs::State,
    /// How far the text pane can scroll, as last drawn.
    pub text_max: std::cell::Cell<u16>,
    /// The layout for the terminal's width has been chosen (see [`App::fit`]).
    fitted: bool,
    /// How far the help is scrolled.
    pub help_scroll: u16,
    /// How far the help can scroll, as last drawn.
    pub help_max: std::cell::Cell<u16>,
    /// What is looked for in the help (`/` there).
    pub help_find: Option<super::find::Find>,
    /// The view the help was opened over.
    under_help: Option<Mode>,
    /// The document the Document perspective shows.
    pub doc: Option<DocView>,
    /// Text of the open document chosen to make items of (`V`).
    pub choice: Option<itemize::Choice>,
    /// The log and diff of the Log perspective; kept when another perspective is shown.
    pub hist: Option<History>,
    /// The links of the Review perspective; kept when another perspective is shown.
    pub rev: Option<ReviewView>,
    /// The reviewed links asked for and to be read: of an item, by its reference, or of the
    /// project.
    when: Option<Option<String>>,
    /// How many links were marked reviewed since the TUI started.
    pub marked: usize,
    /// The marks made here that `U` takes back, the last first.
    pub marks_made: tyr_core::api::review::undo::MadeHere,
    /// How long one [`App::load`] waits for Review's groups, between two keys; a test waits
    /// until they are found, or with zero leaves them unread.
    pub group_wait: std::time::Duration,
    /// The Model perspective's state.
    pub model: super::model::ModelView,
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

/// The item in focus as [`App::reread`] finds it again.
#[derive(Debug, Clone)]
struct Kept {
    id: String,
    name: String,
    /// The file of an item without an id, and which of those without one in it it is.
    without_id: Option<(String, usize)>,
    /// The other items of its file, those after it first, then those before it, the nearest
    /// first: one of them is focused when it is gone.
    near: Vec<String>,
}

/// An item that was in focus and is gone ([`App::lost`]).
#[derive(Debug, Clone)]
struct Lost {
    id: String,
    name: String,
    /// The id of the item focused in its place.
    instead: String,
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
        let mut ws = super::pins::with_opened(ws.watched());
        ws.from_a_form(true);
        let opener = opener::Follow::new(ws.opener());
        let pins_root = tyr_core::api::pins::list_root(&ws);
        let held = tyr_core::api::kept::Held::new(&ws.project().model.root);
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
            made: Default::default(),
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
            results: Default::default(),
            project: Default::default(),
            project_unread: false,
            project_gone: false,
            held,
            model: Default::default(),
            impact: None,
            quick: None,
            disk: DiskState::default(),
            doc_back: Vec::new(),
            kept_texts: Vec::new(),
            walk_every: std::time::Duration::from_secs(crate::config::WALK_EVERY),
            lock_wait: WAIT,
            opener,
            walked: std::time::Instant::now(),
            write_from: None,
            before_write: None,
            lost: None,
            said: None,
            left: None,
            cut_off: None,
            not_kept: Vec::new(),
            merges: Default::default(),
            on_screen: false,
            repaint: false,
            watched: Default::default(),
            vcs_disk: Vec::new(),
            text_max: std::cell::Cell::new(0),
            fitted: false,
            help_scroll: 0,
            help_max: std::cell::Cell::new(u16::MAX),
            help_find: None,
            under_help: None,
            doc: None,
            choice: None,
            hist: None,
            rev: None,
            when: None,
            marked: 0,
            marks_made: Default::default(),
            group_wait: match cfg!(test) {
                true => std::time::Duration::from_secs(120),
                false => std::time::Duration::from_millis(50),
            },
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
        // Before Impact is read: a commit made meanwhile then shows at the next look.
        app.watch_history();
        if app.has_vcs() {
            app.impact = Some(Impact::compute(&app.ws, None, &[]));
        }
        app.disk = app.disk_state();
        app.activity.start(app.ws.snapshot());
        if let Some(f) = focus {
            app.set_focus_ref(f, false);
        }
        if app.focus.is_none() {
            app.status = app.no_items_yet();
        } else if start.is_none() {
            app.status = "press / to search, ? for help".into();
        }
        Ok(app)
    }

    /// The links of item `i` in one direction. Those it writes itself are listed also when
    /// they go to an obsolete item that is not shown: they are in its file, and to be mended.
    fn neighbours(&self, i: ItemRef, dir: Direction) -> Vec<Entry> {
        let mut v = neighbours(&self.ws, i, dir);
        if !self.tree.show_obsolete {
            v.retain(|e| e.outgoing || !self.ws.item_ref(e.item).obsolete);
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
            true => tyr_core::hint!(
                "belongs to project {id}, read-only from this one: change it in its own directory (`{} tui`)",
                words
            ),
            false => tyr_core::hint!("belongs to project {id}: change it there (`{} tui`)", words),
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

    /// Focus an item of this project or of an external one, and show it in the tree (under
    /// its project's row when there are several).
    pub fn set_focus_ref(&mut self, r: ItemRef, record: bool) {
        self.focus_only(r, record);
        if self.tree.visible {
            self.reveal_focus();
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

    /// The item with this id, here or in an external project, which `PROJECT:ID` names.
    pub fn by_id(&self, id: &str) -> Option<ItemRef> {
        if id.contains(':') {
            return self.ws.resolve_any(id).ok();
        }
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
                Perspective::Check if self.results_shown() => self.results.shown.refused.is_some(),
                Perspective::Check => self.check.coverage_error.is_some(),
                Perspective::Browse
                | Perspective::Document
                | Perspective::Search
                | Perspective::Model => false,
            };
        if !failed {
            return None;
        }
        Some(match p {
            Perspective::Check if self.results_shown() => {
                self.results.shown.refused.clone().unwrap_or_default()
            }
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
        self.check.options.results = false;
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

    /// The project and the file at `path` as they are before your editor opens it.
    pub fn before_edit(&self, path: &std::path::Path) -> BeforeEdit {
        BeforeEdit {
            ws: self.ws.clone(),
            path: path.to_path_buf(),
            text: std::fs::read(path).ok(),
        }
    }

    /// Rescan after your editor had the file open: which items changed since `before`, and
    /// what the check says now that it did not, as after every other write. Nothing is
    /// written here: the editor did that.
    pub fn edited(&mut self, before: &BeforeEdit) -> Result<String> {
        // What another wrote while your editor was open is no change of yours.
        let shown = self.review().and_then(|r| r.shown_texts(&self.ws));
        self.reload()?;
        if let (Some(r), Some(shown)) = (&mut self.rev, shown) {
            r.note_reworded(shown, &self.ws, Some(&before.path));
        }
        let e = tyr_core::api::edited::edited(&before.ws, &self.ws)?;
        let done =
            e.changed
                .unwrap_or_else(|| match std::fs::read(&before.path).ok() == before.text {
                    true => "no change".to_string(),
                    false => {
                        let model = &self.ws.project().model;
                        // One of another project by its whole path.
                        let file = match before.path.starts_with(&model.root) {
                            true => model.rel_path(&before.path),
                            false => before.path.display().to_string(),
                        };
                        format!("changed {file}")
                    }
                });
        Ok(with_still(
            with_findings(done, &e.findings),
            e.still.as_ref(),
        ))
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
        self.project_unread = read.is_err();
        self.project_gone = read.as_ref().is_err_and(|e| e.gone.is_some());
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
        let was = self.ws.snapshot().project.clone();
        let r = self.reread_now(outside, now);
        self.project_unread = r.is_err();
        let gone = (r.as_ref().err())
            .and_then(|e| e.downcast_ref::<tyr_core::Error>())
            .and_then(|e| e.gone);
        self.project_gone = gone.is_some();
        let now = (std::time::Instant::now(), tyr_server_now());
        let project = &self.ws.snapshot().project;
        let news = match (gone, &r) {
            (Some(_), _) => self.held.went(&was, gone, now),
            (None, Ok(_)) => {
                self.held.read(&was, project, outside, now) | self.held.back(project, now.0)
            }
            _ => false,
        };
        // Said again as more of it comes back; the last of it needs no word.
        let lacks = self.held.so_far().filter(|_| news).map(|k| k.lacks.clone());
        r.map(|said| match lacks {
            Some(lacks) => Some(format!("{BACK} {lacks}")),
            None => said,
        })
    }

    /// What the status line says of a project that could not be read again. Where it is gone
    /// from its folder the core's words say all of it.
    pub(super) fn unread(&self, e: &anyhow::Error) -> String {
        match self.project_gone {
            true => format!("{e:#}"),
            false => format!("rescan failed: {e:#}"),
        }
    }

    fn reread_now(&mut self, outside: bool, now: Reread) -> Result<Option<String>> {
        let (was, found) = (self.ws.snapshot().clone(), self.check.found());
        // What Review shows, before another's changes are read.
        let shown =
            (outside.then(|| self.review()).flatten()).and_then(|r| r.shown_texts(&self.ws));
        // A write may have read the project again itself: items have other indices then.
        let (keep, chosen) =
            (self.before_write.take()).unwrap_or_else(|| (self.kept_focus(), self.search_ids()));
        // A document's row stays selected (focusing the item again would reveal it).
        let doc_row = (self.perspective == Perspective::Browse && self.tree_doc().is_some())
            .then(|| self.tree.selected().map(|r| r.key.clone()))
            .flatten();
        let kept = self.doc.as_ref().is_some_and(|d| d.kept);
        let page = self.project_page();
        let row = self.heading_row();
        // Found changed by a look or a walk: only the files that changed are read, the
        // others' parses reused (ADR 0030); else everything.
        // Without `now`, the tree is walked before reading, so that a write landing
        // meanwhile shows at the next look or walk.
        let now = match now {
            Reread::Changed(now, changes) => {
                let before = self.ws.snapshot().clone();
                self.ws.refresh_files(&now, &changes)?;
                self.ws.follow(now, &before, None)
            }
            Reread::Read(now) => now,
            Reread::All => {
                // `--unscanned` searches again.
                self.check.options.found = None;
                self.walked = std::time::Instant::now();
                let (before, now) = (self.ws.snapshot().clone(), self.disk_state());
                self.ws.refresh()?;
                self.ws.follow(now, &before, None)
            }
        };
        if let (Some(r), Some(shown)) = (&mut self.rev, shown) {
            r.note_reworded(shown, &self.ws, None);
        }
        let said = (self.activity).record(self.ws.snapshot(), outside, tyr_server_now());
        self.focus = None;
        // Before Impact is read: a commit made meanwhile then shows at the next look.
        self.watch_history();
        self.look_at_merge();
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
        // No file changed here, but a project it uses may have made the check worse.
        let elsewhere = outside && now.same_own(&self.disk);
        let said = said.or_else(|| {
            let more = elsewhere.then(|| self.check.found())?;
            tyr_core::api::activity::made_worse(&self.externals_changed(&was), &found, &more)
        });
        self.to_review = self.count_to_review();
        // The log and the diff are read again; without version control there are none.
        if !self.has_vcs() {
            self.hist = None;
            if self.perspective == Perspective::Log {
                self.perspective = Perspective::Browse;
            }
        } else {
            self.reread_log();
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
        let rows = self.check.rows();
        self.check_sel = Self::problem_row(&rows, self.check_sel, false).unwrap_or(0);
        // A document that cannot be read again stays as it was shown, and the rescan says
        // why rather than that it rescanned.
        let mut said = said;
        if let Some(d) = &mut self.doc
            && let Err(e) = d.reopen(&self.ws)
        {
            d.stamp.1 = super::document::file_stamp(&d.stamp.0);
            said = Some(format!("{e:#}"));
        }
        if let Some(moved) = self.focus_kept(keep) {
            said = Some(match said {
                Some(said) => format!("{moved} · {said}"),
                None => moved,
            });
        }
        if let Some(k) = doc_row {
            self.tree.select_row(&k);
        }
        if let Some(page) = page {
            self.back_to_page(page);
        }
        self.select_again(row);
        // A document kept open without items stays open: the focus did not move.
        if kept && let Some(d) = &mut self.doc {
            d.kept = true;
        }
        self.rerun_search(chosen);
        Ok(said)
    }

    /// The projects the model lists that are read otherwise now than in `was`, by name.
    fn externals_changed(&self, was: &tyr_core::api::Snapshot) -> Vec<String> {
        let now = self.ws.snapshot();
        let name = |id: String| {
            let named =
                |s: &tyr_core::api::Snapshot| s.external(&id)?.loaded()?.project.model.name.clone();
            named(now).or_else(|| named(was)).unwrap_or(id)
        };
        let ids = tyr_core::api::delta::externals_changed(was, now);
        let direct =
            |s: &tyr_core::api::Snapshot, id: &str| s.external(id).is_some_and(|e| e.direct);
        (ids.into_iter())
            .filter(|id| direct(now, id) || direct(was, id))
            .map(name)
            .collect()
    }

    /// The item in focus, to be found again after a rescan.
    fn kept_focus(&self) -> Option<Kept> {
        let f = self.focus?;
        let it = self.ws.item_ref(f);
        let snap = self.ws.snapshot();
        let items = &snap.world().member(f.project)?.project.items;
        let id = |i: usize| {
            (items[i].file == it.file && !items[i].id.is_empty()).then(|| items[i].id.clone())
        };
        let before = |i: &&tyr_core::scan::Item| i.id.is_empty() && i.file == it.file;
        Some(Kept {
            id: it.id.clone(),
            without_id: (it.id.is_empty() && f.is_local()).then(|| {
                (
                    it.file.clone(),
                    items[..f.item].iter().filter(before).count(),
                )
            }),
            name: self.ws.summary_ref(f).name(),
            near: (f.item + 1..items.len())
                .filter_map(id)
                .chain((0..f.item).rev().filter_map(id))
                .collect(),
        })
    }

    /// Focus the item kept over a rescan, else its neighbour in the document until it comes
    /// back (a branch switched for a moment); what to say of that.
    fn focus_kept(&mut self, keep: Option<Kept>) -> Option<String> {
        let back = (self.lost.as_ref())
            .filter(|l| keep.as_ref().is_some_and(|k| k.id == l.instead))
            .and_then(|l| Some((self.by_id(&l.id)?, l.name.clone())));
        if let Some((r, name)) = back {
            self.lost = None;
            self.set_focus_ref(r, false);
            return Some(format!("{name} is back"));
        }
        if let Some(r) = keep.as_ref().and_then(|k| self.by_id(&k.id)) {
            self.set_focus_ref(r, false);
            return None;
        }
        if let Some((file, n)) = keep.as_ref().and_then(|k| k.without_id.as_ref())
            && let Some((i, _)) = (self.ws.project().items.iter().enumerate())
                .filter(|(_, i)| i.id.is_empty() && i.file == *file)
                .nth(*n)
        {
            self.set_focus_ref(ItemRef::local(i), false);
            return None;
        }
        self.up.clear();
        self.down.clear();
        let first = (!self.ws.project().items.is_empty()).then_some(ItemRef::local(0));
        let near: Vec<ItemRef> = (keep.iter().flat_map(|k| &k.near))
            .filter_map(|id| self.by_id(id))
            .collect();
        // One the tree shows before an obsolete one it hides.
        let shown = |r: &&ItemRef| self.tree.show_obsolete || !self.ws.item_ref(**r).obsolete;
        let near = near.iter().find(shown).or(near.first()).copied();
        let instead = near.or(first);
        if let Some(r) = instead {
            self.set_focus_ref(r, false);
        }
        // One without an id cannot be known again, nor named.
        let keep = keep.filter(|k| !k.id.is_empty())?;
        // Gone with the one that stood in its place: still the first is waited for.
        let (id, name) = match self.lost.take() {
            Some(l) if l.instead == keep.id => (l.id, l.name),
            _ => (keep.id, keep.name.clone()),
        };
        let gone = format!("{} is gone", keep.name);
        let Some(r) = instead else {
            return Some(gone);
        };
        self.lost = Some(Lost {
            id,
            name,
            instead: self.ws.item_ref(r).id.clone(),
        });
        // By its title rather than an id nobody knows.
        let s = self.ws.summary_ref(r);
        let title = Some(s.title).filter(|t| !t.is_empty());
        let on = s.key.or(title).unwrap_or(s.short_id);
        Some(format!("{gone}: {on} is in focus"))
    }

    fn list_mut(&mut self) -> (&Vec<Entry>, &mut usize) {
        match self.active {
            Side::Up => (&self.up, &mut self.sel_up),
            Side::Down => (&self.down, &mut self.sel_down),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Action {
        self.glance_at_opener();
        let (before, depth) = (self.perspective, self.back.len());
        let (focused, page) = (self.focused_id(), self.project_page());
        let a = self.handle_key_inner(key);
        self.left_perspective(before, depth, page);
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
            Mode::Help => self.help_key(key),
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
                        self.choose_base(p);
                    }
                    _ => {
                        picker_key(&mut p, key);
                        impact_base_typed(&mut p);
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
                            // Shown in Document also when it is in focus already, while a
                            // heading, other text or another document is.
                            self.choice = None;
                            if let Some(d) = &mut self.doc {
                                (d.shown, d.kept) = (None, false);
                            }
                            self.focus_id(&id, true);
                            // The Log, the Review and the Model show no item of their own: the item
                            // found is shown in Browse, as Enter on a row there does.
                            if matches!(
                                self.perspective,
                                Perspective::Log | Perspective::Review | Perspective::Model
                            ) {
                                return self.set_perspective(Perspective::Browse);
                            }
                        } else if let Some(why) = p.typed.why_none {
                            self.status = why;
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::Search(p);
                    }
                }
                Action::None
            }
            Mode::ResultFiles(p) => {
                self.result_files_key(p, key);
                Action::None
            }
            Mode::Filter(fp) => {
                let review = fp.review;
                self.filter_key(fp, key);
                match review {
                    true => Action::Load,
                    false => Action::None,
                }
            }
            Mode::Narrow(p) => self.narrow_key(p, key),
            Mode::MarkGroup(q) => self.mark_group_key(q, key),
            Mode::Split(s) => self.split_key(s, key),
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
            Mode::Sort(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(name) = p.current().map(|o| o.value.clone()) {
                            self.sort_search(&name);
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::Sort(p);
                    }
                }
                Action::None
            }
            Mode::Wizard(mut w) => {
                match key.code {
                    KeyCode::Esc => {
                        let kept = self.like_left(&w);
                        self.status = match w.kind.creates() || w.kind.shows_first() {
                            true => match kept {
                                Some(kept) => format!("cancelled: nothing written; {kept}"),
                                None => "cancelled: nothing written".into(),
                            },
                            false => "cancelled".into(),
                        }
                    }
                    KeyCode::Enter => {
                        let answer = match &w.prompt {
                            Prompt::Pick(p) => p.answer(),
                            Prompt::Input(i) => Some(i.value.trim().to_string()),
                            Prompt::Look(l) => l.answer(),
                        };
                        match answer {
                            Some(a) => {
                                if let Prompt::Pick(p) = &w.prompt
                                    && let Some(row) = p.chosen_place()
                                {
                                    w.spot = Some(row.spot.clone());
                                    w.place = Some(Box::new(row.place.clone()));
                                }
                                // A path typed to find a file that is not listed.
                                let typed = match &w.prompt {
                                    Prompt::Pick(p) if a == place::NEW_OPT => {
                                        Some(p.input.trim().to_string())
                                            .filter(|t| t.contains(['/', '.']))
                                    }
                                    _ => None,
                                };
                                if matches!(w.prompt, Prompt::Pick(_)) {
                                    self.note_read(&mut w, &a);
                                }
                                let there = matches!(w.prompt, Prompt::Pick(_))
                                    || place::in_root(&self.ws, &a).exists();
                                w.there.insert(a.clone(), there);
                                w.answers.push(a);
                                // A field of several lines is written in your editor.
                                if let Some(e) = self.long_field_edit(&w) {
                                    return Action::EditField(e);
                                }
                                self.advance(*w);
                                if let Some(typed) = typed
                                    && let Mode::Wizard(w) = &mut self.mode
                                    && let Prompt::Input(i) = &mut w.prompt
                                    && i.value.is_empty()
                                {
                                    i.value = typed;
                                }
                            }
                            None => {
                                if let Prompt::Pick(p) = &w.prompt {
                                    if let Some(why) = &p.typed.why_none {
                                        self.status = why.clone();
                                    } else if p.unchosen {
                                        self.status = "choose one first: ↑ ↓ or type".into();
                                    }
                                }
                                if let Prompt::Look(_) = &w.prompt {
                                    self.status = "nothing to write: backspace goes back".into();
                                }
                                self.mode = Mode::Wizard(w);
                            }
                        }
                    }
                    KeyCode::Char('e') if self.like_edit(&w).is_some() => {
                        let e = self.like_edit(&w).map(Box::new);
                        self.mode = Mode::Wizard(w);
                        return e.map_or(Action::None, Action::LikeText);
                    }
                    KeyCode::Char('t') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        self.other_place(&mut w);
                        self.mode = Mode::Wizard(w);
                    }
                    KeyCode::Backspace if w.goes_back() => {
                        self.step_back(&mut w);
                        self.mode = Mode::Wizard(w);
                    }
                    _ => {
                        // What was refused stays said while its preview is read.
                        if !matches!(w.prompt, Prompt::Look(_)) {
                            w.error = None;
                        }
                        match &mut w.prompt {
                            Prompt::Pick(p) => picker_key(p, key),
                            Prompt::Input(i) => input_key(&mut i.value, key),
                            Prompt::Look(l) => l.key(key),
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
        if let Some(action) = self.project_key(key) {
            return action;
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
        if self.perspective == Perspective::Document && self.choose_key(key) {
            return Action::None;
        }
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
        if self.perspective == Perspective::Model
            && let Some(action) = self.model_key(key)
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
                Perspective::Log | Perspective::Review | Perspective::Model => false,
            };
            if used {
                return Action::None;
            }
        }
        match key.code {
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Esc if self.perspective == Perspective::Document && self.doc_go_back() => {}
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
                let mut p = self.item_picker("Go to", None, &external, &|_| String::new());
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
                // On a file row of the tree, or a document's row of Impact: that document.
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
            KeyCode::Char('8') => {
                if self.perspective != Perspective::Model {
                    return self.set_perspective(Perspective::Model);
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
                    self.results.due = true;
                    self.status = said.unwrap_or_else(|| {
                        let n = self.ws.project().items.len();
                        format!("rescanned: {n} item{}", crate::render::plural(n))
                    })
                }
                Err(e) => self.status = self.unread(&e),
            },
            KeyCode::Char('e') if self.pane == Pane::Tree && self.results_shown() => {
                return self.edit_result();
            }
            KeyCode::Char('e') => {
                if self.perspective == Perspective::Impact
                    && let Some(row @ NonItem::Other(_)) = self.selected_row()
                {
                    self.status = row.refusal(&WizardKind::SetField);
                    return Action::None;
                }
                return self.edit_selected();
            }
            KeyCode::Char('a') => self.start(WizardKind::Link),
            KeyCode::Char('c') => self.start(WizardKind::Child),
            KeyCode::Char('n') => self.start(WizardKind::Sibling),
            _ => {}
        }
        Action::None
    }

    /// After a key or a click: a perspective left other than by going back (`before`,
    /// with `depth` perspectives to go back to then) is the one Esc returns to, and to the
    /// project's `page` when that was shown.
    fn left_perspective(
        &mut self,
        before: Perspective,
        depth: usize,
        page: Option<super::project::Page>,
    ) {
        if self.perspective == before {
            return;
        }
        // Also when going back: what is said of the page is how it was left last.
        match before {
            Perspective::Browse => self.project.left = page,
            Perspective::Check => self.check_as_started(),
            _ => {}
        }
        if self.back.len() < depth {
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
        let a = self.set_perspective(p);
        if p == Perspective::Browse
            && let Some(page) = self.project.left.take()
        {
            self.back_to_page(page);
        }
        a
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
                        r.target_scroll =
                            r.target_scroll.min(max).saturating_add_signed(n).min(max);
                    }
                }
            }
            Perspective::Model => self.scroll_model(by, page),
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
            || self.when.is_some()
    }

    /// Read the links to review, the selected one's reviewed version, and what changed in
    /// its target since; then the groups of links with the same small change, a while at a
    /// time. A list that cannot be read closes the perspective with the reason.
    fn load_review(&mut self) {
        let Some(r) = &mut self.rev else {
            return;
        };
        if r.loading {
            let mut read = r.load(&mut self.ws, &self.scope_paths);
            // A query that the model of now refuses.
            if let Err(e) = &read
                && let Some(n) = r.narrow.take()
            {
                self.status = format!("all links are shown again, not those {}: {e}", n.words);
                read = r.load(&mut self.ws, &self.scope_paths);
            }
            if let Err(e) = read {
                self.status = e.message;
                self.rev = None;
                let p = self.back.pop().unwrap_or(Perspective::Browse);
                self.set_perspective(p);
                return;
            }
            if self.status == "reading links to review…" {
                self.status.clear();
            }
            if (self.rev.as_mut()).is_some_and(|r| std::mem::take(&mut r.unseen)) {
                let hidden = tyr_core::api::review::undo::NOT_SHOWN;
                self.status = format!("{}, {hidden}", self.status);
            }
            self.follow_review();
        }
        if let Some(r) = &mut self.rev
            && let Err(e) = r.look(&self.ws, &self.scope_paths)
        {
            self.status = tyr_core::api::review::cannot_look(&e.to_string());
        }
        self.read_chosen();
        if self.take_groups() {
            self.read_chosen();
        }
    }

    /// Take Review's groups when they are found by now; whether they are.
    fn take_groups(&mut self) -> bool {
        if self.group_wait.is_zero() {
            return false;
        }
        let Some(found) = (self.rev.as_mut()).and_then(|r| r.take_groups(self.group_wait)) else {
            return false;
        };
        match found {
            Ok((other, changed)) => {
                if other {
                    self.follow_review();
                }
                // Read by a rescan, not by what this UI wrote.
                if changed && !self.status.contains("look again") {
                    let said = tyr_core::api::review::GROUP_CHANGED;
                    self.status = match self.status.is_empty() {
                        true => said.into(),
                        false => format!("{} · {said}", self.status),
                    };
                }
            }
            Err(e) => self.status = tyr_core::api::review::cannot_look(&e.message),
        }
        true
    }

    /// Read what stands beside Review's list for the link chosen.
    fn read_chosen(&mut self) {
        if let Some(r) = &mut self.rev
            && r.version_pending
        {
            if let Err(e) = r.look_up(&mut self.ws) {
                self.status = e.message;
            }
            self.follow_review();
        }
        if let Some((item, ty, target)) = self.rev.as_mut().and_then(|r| r.missed.take()) {
            self.link_in_browse(&item, &ty, &target);
            let note = self.not_waiting(&item, &ty, &target);
            self.status = match self.status.is_empty() {
                true => note,
                false => format!("{} — {note}", self.status),
            };
            return;
        }
        if let Some(r) = &mut self.rev {
            r.read_target(&self.ws);
            r.read_beside(&self.ws);
        }
        let Some(r) = &mut self.rev else { return };
        if let Some(d) = r.diff.as_mut().filter(|d| d.loading)
            && let Err(e) = d.load(&self.ws)
        {
            // The target as it is now instead, under the reason: `R` marks what is shown.
            r.diff = None;
            r.diff_error = Some(e.message.clone());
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
        let focus = self.focused_id();
        if let Some(r) = &mut self.rev {
            r.beside_group = focus.filter(|_| r.small().is_some());
        }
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
        if let Some(item) = self.when.take() {
            self.read_when(item.as_deref());
        }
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
        let focus = self.focus;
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
                self.reveal_focus();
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
                            && matches!(row, Some(super::impact::Row::Item { at, .. }) if *at == focus)
                    };
                    if !of_focus(r.rows.get(r.selected))
                        && let Some(row) = (0..r.rows.len()).find(|&k| of_focus(r.rows.get(k)))
                    {
                        r.selected = row;
                    }
                }
                self.follow_impact();
            }
            Perspective::Check if self.results_shown() => {
                self.status.clear();
                self.enter_results();
            }
            Perspective::Check => {
                if self.check.options.coverage {
                    self.status = self.check.coverage_summary();
                } else if self.check.problems.is_empty() {
                    self.status = match self.check.beside_no_problems() {
                        None => "no problems: check finds nothing".into(),
                        Some(but) => format!("no problems; {but}"),
                    };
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
            Perspective::Model => self.enter_model(),
            Perspective::Log | Perspective::Review => {}
        }
        Action::None
    }

    /// Whether the model names a version control system.
    pub fn has_vcs(&self) -> bool {
        self.ws.project().model.vcs.is_some()
    }

    /// The walk of what a scan reads, with when each last changed, for this project and
    /// each external one loaded with it ([`DiskState::walk`]): a new, changed or removed
    /// file shows in it, with or without items so far.
    fn disk_state(&self) -> DiskState {
        DiskState::walk(self.ws.snapshot())
    }

    /// The files as they are now, when they changed since the last scan: a look at the
    /// model, the directories, the files with tags and the open document, or a walk
    /// through the whole tree when `walk` says so, `walk_every` passed since the last, or
    /// the look found a directory changed (ADR 0030).
    fn disk_now(&mut self, walk: bool) -> Option<DiskState> {
        let walk = walk || self.walked.elapsed() >= self.walk_every;
        let looked = if walk {
            None
        } else {
            // The open document too: a file without items yet may gain some.
            let open = self.doc.as_ref().map(|d| d.stamp.0.clone());
            let now = self.disk.look(&|p| open.as_deref() == Some(p))?;
            let c = self.disk.changes(&now);
            (!c.walk && !c.model).then_some(now)
        };
        let now = looked.unwrap_or_else(|| {
            self.walked = std::time::Instant::now();
            self.disk_state()
        });
        (!now.same(&self.disk)).then_some(now)
    }

    /// When each file that version control changes with the history of a project loaded last
    /// changed. The model may have gained or lost its version control since the last scan.
    /// `walk`: also ask again where version control could not say so far.
    fn history_now(&mut self, walk: bool) -> tyr_core::vcs::State {
        let world = self.ws.snapshot().world();
        let models = (world.members.iter().flatten()).map(|m| &m.project.model);
        self.watched.look(models, walk)
    }

    /// Note the state of the history, before anything is read of it.
    fn watch_history(&mut self) {
        self.vcs_disk = self.history_now(true);
    }

    /// Whether the history is another than when it was last read.
    pub(super) fn history_moved(&mut self) -> bool {
        self.history_now(false) != self.vcs_disk
    }

    /// The log and its diff are read again; those of an item that is gone stay as they were
    /// read, until it is back.
    fn reread_log(&mut self) {
        let there = match self.hist.as_ref().map(|h| &h.log.subject) {
            Some(Subject::Item(id)) => self.by_id(id).is_some(),
            _ => true,
        };
        if let Some(h) = self.hist.as_mut().filter(|_| there) {
            h.log.loading = true;
            h.diff.loading = true;
        }
    }

    /// The history changed (a commit, checkout or pull) while no item file did: Impact,
    /// the Log, its diff and the links to review are read again. Unless a dialog is open
    /// or nothing has version control; true when it read them.
    pub fn history_changed(&mut self) -> bool {
        if !self.may_rescan() {
            return false;
        }
        let now = self.history_now(false);
        if now.is_empty() && self.vcs_disk.is_empty() {
            return false;
        }
        self.vcs_disk = now;
        self.look_at_merge();
        self.recompute_impact();
        if matches!(self.quick, Some(Quick::Changed)) {
            let _ = self.refilter();
        }
        self.reread_log();
        if let Some(r) = &mut self.rev {
            r.loading = true;
        }
        // The look after the one that found the project back sees the branch it came back with.
        self.status = match self.status.starts_with(BACK) {
            true => format!("{BACK} · history changed: read again"),
            false => "history changed: read again".into(),
        };
        true
    }

    /// Look whether the last write left something when it was cut off, for Check to say, and
    /// say it in the status line when it is news: at the start, and with the files. While a
    /// write is under way what was found stays. Whether something changed.
    pub fn look_at_cut_off(&mut self) -> bool {
        let root = &self.ws.project().model.root;
        let Ok(now) = tyr_core::lock::cut_off::look(root) else {
            return false;
        };
        if now == self.cut_off {
            return false;
        }
        match &now {
            Some(left) => self.status = left.clone(),
            // Whole again: the line does not go on saying it.
            None if self.cut_off.as_ref() == Some(&self.status) => self.status.clear(),
            None => {}
        }
        self.cut_off = now;
        true
    }

    /// Look what the last merge did not keep of the items as they are now, for Check to say:
    /// at the start, and when the files or the history were read again.
    pub fn look_at_merge(&mut self) {
        self.not_kept = self.merges.warnings(&self.ws, &self.vcs_disk);
    }

    /// Take the project's write lock for a write (ADR 0022), and rescan first when another
    /// program changed files since the last scan, so the write sees them: after a walk,
    /// not a look, so that a file without tags rewritten in place to hold a key is read
    /// before a key is allocated (ADR 0030). A file whose stamp was racy at the last scan
    /// is read again, though its stamp is the same.
    ///
    /// The lock is waited for on the UI thread, so for at most `lock_wait` ([`WAIT`]; less
    /// when `TYR_LOCK_WAIT` says so): a writer still waiting after
    /// [`tyr_core::lock::NOTICE`] says whom it waits for in the status line at once, and
    /// one still waiting at the limit fails, naming the holder.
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
        self.left = lock.left().map(str::to_string);
        self.opener_allows()?;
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

    /// Run the write `op`, decided on what was `seen`, under the write lock: refused when a
    /// value is another by now, else `op` gets the hashes that were read, which its operation
    /// compares (none for another [`Seen`]). What it wrote is read back before the lock is
    /// let go, also after a failed one (it may have written before failing): a write of
    /// another landing after it is then read as theirs, not yours.
    fn locked<T>(
        &mut self,
        seen: &Seen,
        op: impl FnOnce(&mut Self, Vec<String>) -> Result<T>,
    ) -> Result<T> {
        let _lock = self.write_lock()?;
        // The edit takes the parse of a file it wrote before, while the file holds it.
        let offered = self.ws.offer_parses();
        self.before_write = Some((self.kept_focus(), self.search_ids()));
        let done = match seen {
            Seen::Hash(read) => op(self, read.clone()),
            Seen::Group(id) => op(self, vec![id.clone()]),
            Seen::Value(v) => (self.still_as_seen(v)).and_then(|()| op(self, Vec::new())),
            Seen::Linked => op(self, Vec::new()),
            Seen::NotAsked(why) => {
                debug_assert!(!why.is_empty(), "say why nothing is compared");
                op(self, Vec::new())
            }
        };
        drop(offered);
        if done.is_ok()
            && let Some(r) = &mut self.rev
        {
            // What the list lacks then went by the user's own doing.
            r.own = true;
        }
        let read = self.reload_unread();
        self.before_write = None;
        done.and_then(|d| read.map(|()| d))
    }

    /// The status line of a write that says `msg`: the changes made outside that its lock
    /// found follow, so that its own message does not hide them. What a write cut off before it
    /// left comes first: the line may end before the last of it, and it is not said again.
    fn after_write(&mut self, msg: String) -> String {
        // Its lock is let go: a write that changed files told it the last time.
        self.look_at_cut_off();
        let msg = match self.said.take() {
            Some(said) => format!("{msg} · {said}"),
            None => msg,
        };
        match self.left.take() {
            Some(left) if msg.is_empty() => left,
            Some(left) => format!("{left} · {msg}"),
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
        let gone = self.project_gone;
        self.held.let_go_later(std::time::Instant::now());
        let folder = tyr_core::api::kept::Held::folder(&self.ws.project().model.root);
        let now = self.disk_now(walk);
        // Back as it was when it was last read: that is no change of a file.
        let now = now.or_else(|| self.project_unread.then(|| self.disk.clone()));
        let Some(now) = now else {
            self.held.stands(folder);
            // What the server reported was read already (a write's rescan, `r`): its
            // items are not to be put down to the agent later.
            self.activity.expected_read();
            // A tag or commit came or moved in a project whose version the model names.
            let (was, found) = (self.ws.snapshot().clone(), self.check.found());
            if self.ws.refresh_versions(None) {
                self.recheck();
                let (names, more) = (self.externals_changed(&was), self.check.found());
                let worse = tyr_core::api::activity::made_worse(&names, &found, &more);
                let rows = self.check.rows();
                self.check_sel = Self::problem_row(&rows, self.check_sel, false).unwrap_or(0);
                self.status = worse.unwrap_or_else(|| {
                    "the version of another project changed: checked again".into()
                });
                return true;
            }
            if self.reread_open_doc() {
                return true;
            }
            return self.history_moved() && self.history_changed();
        };
        let changes = self.disk.changes(&now);
        match self.reread(true, Reread::Changed(now, changes)) {
            Ok(said) => {
                self.status = match (gone, said) {
                    (true, Some(said)) if said.starts_with(BACK) => said,
                    (true, Some(said)) => format!("{BACK} · {said}"),
                    (true, None) => BACK.into(),
                    (false, Some(said)) => said,
                    (false, None) => "files changed on disk: rescanned".into(),
                };
                self.follow_move();
                self.split_changed();
            }
            Err(e) => self.status = self.unread(&e),
        }
        true
    }

    /// Whether a rescan may come now: no dialog is open, or only the list of changes,
    /// which shows them as they come, or the places or files of a move, or the form of a split, which follow them.
    pub fn may_rescan(&self) -> bool {
        matches!(self.mode, Mode::Browse | Mode::Activity(_) | Mode::Split(_)) || self.moving_open()
    }

    /// After a key or a click: the item focused now, if another than `before`, was looked
    /// at, and loses its mark of a change. A rescan keeping the focus is no look.
    fn looked_at(&mut self, before: Option<String>) {
        // Gone on from the item that stood in for one that is gone: that is not waited for.
        if (self.lost.as_ref()).is_some_and(|l| Some(&l.instead) != self.focused_id().as_ref()) {
            self.lost = None;
        }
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
            // By an id that two items have: the first, as links do.
            match self
                .by_id(target)
                .map_or_else(|| self.ws.resolve_any(target), Ok)
            {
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
        // As `tyr:`, in Browse where the perspective has no pane for the item.
        if let Some(target) = url.strip_prefix("tyr-show:") {
            let there = self.follow(Action::Open(format!("tyr:{target}")));
            return match self.perspective {
                Perspective::Browse | Perspective::Document | Perspective::Check => there,
                _ => self.set_perspective(Perspective::Browse),
            };
        }
        if let Some(target) = url.strip_prefix("tyr:") {
            // By an id that two items have: the first, as links do.
            match self
                .by_id(target)
                .map_or_else(|| self.ws.resolve_any(target), Ok)
            {
                Ok(r) => self.set_focus_ref(r, true),
                Err(e) => self.status = e.message,
            }
            return Action::None;
        }
        if let Some(why) = url.strip_prefix("tyr-none:") {
            self.status = why.to_string();
            return Action::None;
        }
        if let Some(to) = url.strip_prefix("tyr-doc:") {
            let (anchor, file) = to.split_once('#').unwrap_or(("", to));
            let (file, anchor) = (file.to_string(), Some(anchor.to_string()));
            let anchor = anchor.filter(|a| !a.is_empty());
            self.follow_doc_link(&file, anchor.as_deref());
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
        let mut options: Vec<Opt> = (links.iter())
            .map(|(name, l)| (format!("{name}: {}  {}", l.title, l.url), l.url.clone()))
            .chain(auto)
            .chain(refs)
            .map(|(label, value)| Opt::new(label, value))
            .collect();
        // In Document, the focused item's only when the open document holds it (not in a
        // file without items); then the links written in the document's prose.
        if self.perspective == Perspective::Document
            && self.doc.is_some()
            && !self.focus.is_some_and(|f| self.doc_stops().contains(&f))
        {
            options.clear();
        }
        let of_item = options.len();
        options.extend(self.text_links());
        match options.as_slice() {
            [] if self.perspective == Perspective::Document => {
                self.status =
                    "this item and the document's text have no web links, autolinks or references"
                        .into();
                Action::None
            }
            [] => {
                self.status = "this item has no web links, autolinks or references".into();
                Action::None
            }
            [one] => Action::Open(one.value.clone()),
            _ => {
                let mut p = Picker::new("Open a link or go to a reference", options);
                if of_item < p.options.len() {
                    p.headers = vec![(of_item, "In the text".into())];
                    if of_item > 0 {
                        p.headers.insert(0, (0, "The item".into()));
                    }
                }
                self.mode = Mode::LinkPicker(p);
                Action::None
            }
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
            // Those with only references or lists too, as the outline has them.
            .chain(self.ws.project().documents())
            .collect();
        files.sort_unstable();
        files.dedup();
        // Every other Markdown file, as the web UI's Go to lists them (`doc` with `all`):
        // opened, it is read, and where an item may be its text makes items (ADR 0039).
        // Walked on each `/`.
        let project = self.ws.project();
        let fresh: Vec<(String, Vec<String>)> = tyr_core::scan::markdown_files(&project.model)
            .into_iter()
            .filter(|(f, _)| project.doc(f).is_none() && files.binary_search(&f.as_str()).is_err())
            .collect();
        let fresh = fresh.iter().map(|(f, types)| {
            let aside = if types.is_empty() {
                "no items"
            } else {
                "no items yet"
            };
            (f.as_str(), aside)
        });
        files
            .into_iter()
            .map(|f| (f, ""))
            .chain(fresh)
            .map(|(f, aside)| Opt {
                aside: aside.to_string(),
                label: format!("doc  {f}"),
                // `_`, `-` and `.` read as spaces too: "long name" finds Long_Name.md.
                search: format!("{f} {} doc", f.replace(['_', '-', '.'], " ")),
                value: format!("{DOC_OPT}{f}"),
                names: vec![f.to_string()],
            })
            .collect()
    }

    /// `file` in the Document perspective, its first item focused; one without items stays
    /// open with the focus where it was.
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
        // Without items: kept open though the focus stays in another file.
        if (self.doc.as_ref()).is_none_or(|d| d.project != 0 || d.doc.file != file) {
            self.show_document(0, file);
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
            aside: String::new(),
            label: format!(
                "{}{}  {}  {}{project}{}",
                if key.is_empty() {
                    String::new()
                } else {
                    format!("{key}  ")
                },
                it.short_id(),
                it.item_type,
                it.title,
                obsolete_mark(it),
            ),
            search: format!(
                "{key} {} {} {} {}{project}",
                it.title,
                it.item_type,
                it.short_id(),
                it.data
            ),
            value: self.qualified(r),
            names: vec![key, it.short_id().to_string()],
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

    /// Picker over items, optionally limited to some (`why` says of an item why it is not
    /// among them), followed by `external` items of other projects.
    pub fn item_picker(
        &self,
        title: &str,
        only: Option<&[usize]>,
        external: &[ItemRef],
        why: &dyn Fn(usize) -> String,
    ) -> Picker {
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
        let mut picker = Picker::new(title, options);
        let within: Option<HashSet<usize>> = only.map(|o| o.iter().copied().collect());
        let refused = |r: &ItemRef| {
            let out = |s: &HashSet<usize>| r.is_local() && !s.contains(&r.item);
            within.as_ref().is_some_and(out).then(|| why(r.item))
        };
        picker.typed.obsolete = (only.unwrap_or(&all).iter().map(|&i| ItemRef::local(i)))
            .chain(external.iter().copied())
            .filter(|r| !shown(r) && !self.ws.item_ref(*r).id.is_empty())
            .map(|r| {
                let s = self.ws.summary_ref(r);
                format!("{} {}", s.key.unwrap_or_default(), s.title)
            })
            .collect();
        picker.typed.left_out = (all.iter().map(|&i| ItemRef::local(i)))
            .chain(external.iter().copied())
            .filter_map(|r| {
                let why = refused(&r).or_else(|| (!shown(&r)).then(|| self.hidden(r)))?;
                Some(self.left_out(r, why))
            })
            .collect();
        picker
    }

    /// Item `r` as one a picker does not offer, and why.
    pub(super) fn left_out(&self, r: ItemRef, why: String) -> ([String; 2], String) {
        let s = self.ws.summary_ref(r);
        let key = s.key.unwrap_or_default().to_lowercase();
        ([key, s.short_id.to_lowercase()], why)
    }

    /// Why item `i` is not offered as the target of a link from an item of type `from`.
    pub(super) fn no_link(&self, i: usize, from: &str) -> String {
        let name = self.name_of(i);
        let ty = &self.ws.project().items[i].item_type;
        tyr_core::api::find::no_link(&name, ty, from)
    }

    /// Why the obsolete item `r` is not offered.
    pub(super) fn hidden(&self, r: ItemRef) -> String {
        let s = self.ws.summary_ref(r);
        let name = s.key.unwrap_or(s.short_id);
        let why = tyr_core::api::find::is_obsolete(&name);
        format!("{why} (z o shows obsolete items)")
    }
}

/// ` (obsolete)` after the title of an obsolete item, as every list says it.
pub(super) fn obsolete_mark(it: &tyr_core::scan::Item) -> &'static str {
    match it.obsolete {
        true => " (obsolete)",
        false => "",
    }
}

pub(super) fn picker_key(p: &mut Picker, key: KeyEvent) {
    // With nothing chosen, the first move chooses the first option.
    let moves = matches!(
        key.code,
        KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home
    ) || (key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('n')));
    if p.unchosen && moves {
        p.unchosen = false;
        return;
    }
    p.unchosen = p.unchosen && key.code != KeyCode::End;
    match key.code {
        KeyCode::Char(' ') if p.checked.is_some() => {
            if let Some(&i) = p.filtered.get(p.selected) {
                p.toggle(i);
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
        KeyCode::Home => p.selected = 0,
        KeyCode::End => p.selected = p.filtered.len().saturating_sub(1),
        KeyCode::PageUp => p.selected = p.selected.saturating_sub(10),
        KeyCode::PageDown => p.selected = (p.selected + 10).min(p.filtered.len().saturating_sub(1)),
        _ => {
            let before = p.input.clone();
            input_key(&mut p.input, key);
            if p.input != before {
                if before.trim().is_empty() {
                    p.typed.untyped = Some((p.selected, p.unchosen));
                }
                p.refilter();
                match p.typed.untyped {
                    // Deleted again: as it was, never the first option in its stead.
                    Some((selected, unchosen)) if p.input.trim().is_empty() => {
                        (p.selected, p.unchosen) = (selected, unchosen);
                    }
                    // An item picker decides it by what is typed (`by_name`).
                    _ => p.unchosen = p.unchosen && p.typed.by_name,
                }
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

/// A perspective by the name `tyr point` gives it.
fn perspective_of(name: &str) -> Option<Perspective> {
    match name {
        "browse" => Some(Perspective::Browse),
        "doc" => Some(Perspective::Document),
        "search" => Some(Perspective::Search),
        "check" => Some(Perspective::Check),
        "review" => Some(Perspective::Review),
        "impact" => Some(Perspective::Impact),
        "log" => Some(Perspective::Log),
        "model" => Some(Perspective::Model),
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
