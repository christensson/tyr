//! A new item under a heading or at the end of a document (`n` on one; ADR 0051): what the
//! cursor is on, where the item goes ([`Spot`]) and the questions for it. And where an item
//! moves to: the places of its document ([`App::move_picker`]).

use std::collections::HashMap;
use std::rc::Rc;

use super::itemize::{Links, first_type};
use super::wizard::{Stop, created, moved};
use super::*;
use tyr_core::api::create::prose::types_for;
use tyr_core::api::moving::type_allowed_in;
use tyr_core::api::place::{self, At, ChapterAt, Outline, Part, Place, PlaceArgs};
use tyr_core::api::wire::ForNew;

/// The document `file` (its path in the project) for an argument: as an argument's relative
/// path it would be looked up in the folder tyr was started in.
pub(super) fn in_root(ws: &Workspace, file: &str) -> PathBuf {
    ws.project().model.root.join(file)
}

/// The places of the document `file` (its path in the project) as it is on disk.
pub(super) fn read_outline(ws: &Workspace, file: &str) -> tyr_core::Result<Outline> {
    place::outline(ws, &in_root(ws, file).to_string_lossy())
}

/// [`read_outline`] to find a place chosen before, also where the file is not written any more.
fn outline_now(ws: &Workspace, file: &str) -> tyr_core::Result<Outline> {
    place::outline_now(ws, &in_root(ws, file).to_string_lossy())
}

/// A row selected that is no item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum NonItem {
    /// A heading of the open document, by its line in the file.
    Heading { text: String, line: usize },
    /// A document: its project and path.
    Document(usize, String),
    /// `a folder`, `a project` …
    Other(&'static str),
}

/// What is selected on a project's row.
pub(super) const A_PROJECT: &str = "a project";

impl NonItem {
    fn what(&self) -> &'static str {
        match self {
            NonItem::Heading { .. } => "a heading",
            NonItem::Document(..) => "a document",
            NonItem::Other(what) => what,
        }
    }

    /// Why `kind`, which acts on an item, does not start here.
    pub(super) fn refusal(&self, kind: &WizardKind) -> String {
        let what = self.what();
        match (kind, self) {
            (WizardKind::Sibling, _) => {
                format!("{what} is selected: choose a document, a heading or an item first")
            }
            (WizardKind::Child, NonItem::Other(_)) => {
                format!("{what} is selected: choose an item first")
            }
            (WizardKind::Child, _) => {
                let place = match self {
                    NonItem::Heading { .. } => "under it",
                    _ => "in it",
                };
                format!("{what} is selected: n makes an item {place}; c needs an item")
            }
            (WizardKind::Link, _) => {
                format!("{what} is selected: choose an item to add a link")
            }
            _ => format!("{what} is selected: choose an item first"),
        }
    }
}

/// Where a new item goes: a place of a document, as read when it was chosen.
#[derive(Debug, Clone)]
pub struct Spot {
    /// The document's path in the project.
    pub file: String,
    /// Its headings, or its code, and items; `None` for a file not there yet.
    pub(super) outline: Option<Rc<Outline>>,
    pub at: At,
    /// Of a place for a chapter, which `at` finds by its heading: the side of it.
    pub(super) chapter: Option<ChapterAt>,
}

impl Spot {
    /// At the end of `file`.
    pub(super) fn end(ws: &Workspace, file: String) -> Spot {
        Spot {
            outline: read_outline(ws, &file).ok().map(Rc::new),
            file,
            at: At::End,
            chapter: None,
        }
    }

    /// The heading on `line` of `outline`.
    pub(super) fn heading(outline: Outline, line: usize) -> Spot {
        Spot {
            file: outline.file.clone(),
            outline: Some(Rc::new(outline)),
            at: At::Under { line, first: false },
            chapter: None,
        }
    }

    /// The place `at` for a chapter in the document `outline`.
    pub(super) fn of_chapter(outline: Rc<Outline>, at: ChapterAt) -> Spot {
        Spot {
            file: outline.file.clone(),
            outline: Some(outline),
            at: match at {
                ChapterAt::Before { line }
                | ChapterAt::After { line }
                | ChapterAt::Under { line } => At::Under { line, first: false },
                ChapterAt::End => At::End,
            },
            chapter: Some(at),
        }
    }

    /// The place of a chapter in the document as it is on disk now.
    pub(super) fn chapter_at(&self, ws: &Workspace) -> Result<ChapterAt> {
        let line = match self.found(ws)? {
            At::Under { line, .. } => line,
            _ => return Ok(ChapterAt::End),
        };
        Ok(match self.chapter {
            Some(ChapterAt::Before { .. }) => ChapterAt::Before { line },
            Some(ChapterAt::After { .. }) => ChapterAt::After { line },
            Some(ChapterAt::Under { .. }) => ChapterAt::Under { line },
            Some(ChapterAt::End) | None => ChapterAt::End,
        })
    }

    /// The same with `at` of the document as it is now.
    pub(super) fn at_now(&self, at: At) -> Spot {
        Spot { at, ..self.clone() }
    }

    /// The line of its heading, if it has one.
    pub(super) fn heading_line(&self) -> Option<usize> {
        match self.at {
            At::Under { line, .. } => Some(line),
            _ => None,
        }
    }

    /// Its heading in words, told apart from an equal one; empty: none.
    pub(super) fn heading_text(&self) -> String {
        let o = self.outline.as_ref().zip(self.heading_line());
        o.and_then(|(o, line)| Some(o.headings().find(|h| h.line == line)?.label()))
            .unwrap_or_default()
    }

    /// The place in the core's words.
    pub(super) fn place(&self) -> Place {
        let said = self.outline.as_ref().and_then(|o| o.place(&self.at));
        said.unwrap_or_else(|| Place {
            text: format!("at the end of {}", self.file),
            ..Default::default()
        })
    }

    /// Whether it is the last place under a heading.
    pub(super) fn last_under(&self) -> bool {
        matches!(self.at, At::Under { first: false, .. })
    }

    /// The other place under the same heading, where there is one: right below it, or last
    /// in its text. Under a heading with nothing below it the two are one.
    pub(in crate::tui) fn other(&self) -> Option<At> {
        let At::Under { line, first } = self.at else {
            return None;
        };
        let chapter = (self.outline.as_ref()?.chapters.iter())
            .find(|c| c.heading.as_ref().is_some_and(|h| h.line == line))?;
        (!chapter.parts.is_empty()).then_some(At::Under {
            line,
            first: !first,
        })
    }

    /// The document read again: its heading by its words, on whatever line it now stands.
    pub(super) fn read_again(&mut self, ws: &Workspace) {
        if let (Ok(now), Ok(at)) = (outline_now(ws, &self.file), self.found(ws)) {
            self.outline = Some(Rc::new(now));
            self.at = at;
        }
    }

    /// The place in the document as it is on disk now.
    pub(super) fn found(&self, ws: &Workspace) -> Result<At> {
        if let (At::Line(line), Some(was)) = (&self.at, &self.outline) {
            let now = outline_now(ws, &self.file)?;
            let line = now.same_code(was, *line).ok_or_else(|| {
                anyhow::anyhow!(
                    "the place {} is gone from {}: choose another",
                    self.place().text,
                    self.file
                )
            })?;
            return Ok(At::Line(line));
        }
        let (At::Under { line, first }, Some(was)) = (&self.at, &self.outline) else {
            return Ok(self.at.clone());
        };
        let Some(h) = was.headings().find(|h| h.line == *line) else {
            return Ok(self.at.clone());
        };
        let now = outline_now(ws, &self.file)?;
        let line = match &h.apart {
            None => match equals(&now, h).as_slice() {
                [one] => *one,
                [] => now.heading(&h.whole, None)?.line,
                _ => anyhow::bail!(
                    "several headings read {} in {} now: choose the place again",
                    h.label(),
                    self.file
                ),
            },
            // One of several: the one under the same headings, never another that is left.
            Some(_) => {
                let (before, after) = (equals(was, h), equals(&now, h));
                let under = headings_around(was, h.line);
                let mine = |o: &Outline, all: &[usize]| -> Vec<usize> {
                    (all.iter().copied())
                        .filter(|&l| headings_around(o, l) == under)
                        .collect()
                };
                let (before, after) = (mine(was, &before), mine(&now, &after));
                (before.iter().position(|&l| l == h.line))
                    .filter(|_| before.len() == after.len())
                    .map(|n| after[n])
                    .ok_or_else(|| {
                        let (it, file) = (h.label(), &self.file);
                        anyhow::anyhow!("the heading {it} is no longer in {file}: choose another")
                    })?
            }
        };
        Ok(At::Under {
            line,
            first: *first,
        })
    }

    /// How many headings of the document as it is on disk now read as its heading.
    pub(super) fn equals_now(&self, ws: &Workspace) -> usize {
        let h = (self.outline.as_ref().zip(self.heading_line()))
            .and_then(|(o, line)| o.headings().find(|h| h.line == line));
        (h.zip(outline_now(ws, &self.file).ok())).map_or(0, |(h, now)| equals(&now, h).len())
    }

    /// The arguments of `create` and `move` for this place in the document as it is now.
    pub(super) fn args(&self, ws: &Workspace) -> Result<PlaceArgs> {
        // Next to an item: by its id, whatever else changed.
        match &self.at {
            At::Before(id) => {
                return Ok(PlaceArgs {
                    before: Some(id.clone()),
                    ..Default::default()
                });
            }
            At::After(id) => {
                return Ok(PlaceArgs {
                    after: Some(id.clone()),
                    ..Default::default()
                });
            }
            At::Under { .. } | At::Line(_) | At::End => {}
        }
        let at = self.found(ws)?;
        let now = outline_now(ws, &self.file).ok();
        Ok(now.and_then(|o| o.args(&at)).unwrap_or_default())
    }

    /// The items of the document by index, the nearest to the place first: those of its
    /// chapter and above it, upwards, then those below.
    fn near(&self, ws: &Workspace) -> Vec<usize> {
        let items = &ws.project().items;
        let Some(o) = &self.outline else {
            let mut own: Vec<usize> = (0..items.len())
                .filter(|&i| items[i].file == self.file)
                .collect();
            own.reverse();
            return own;
        };
        let own = |c: &place::Chapter| match (&self.at, &c.heading) {
            (At::Under { line, .. }, Some(h)) => h.line == *line,
            (At::Line(line), _) => c.code.as_ref().is_some_and(|c| c.line == *line),
            _ => false,
        };
        let c = (o.chapters.iter().position(own)).unwrap_or(o.chapters.len().saturating_sub(1));
        let ids = |c: &place::Chapter| -> Vec<usize> {
            (c.parts.iter())
                .filter_map(|p| match p {
                    Part::Item { id, .. } => ws.graph().by_id.get(id).copied(),
                    Part::Text => None,
                })
                .collect()
        };
        let above = o.chapters[..=c].iter().flat_map(ids).collect::<Vec<_>>();
        let below = o.chapters[c + 1..].iter().flat_map(ids);
        above.into_iter().rev().chain(below).collect()
    }
}

/// What a new item takes from the one it goes after, for when that one is gone when the
/// answers are written.
#[derive(Debug, Clone)]
pub struct Beside {
    pub item_type: String,
    /// Its upstream links, offered first for the new item: each link type and target.
    pub links: Vec<(String, String)>,
    /// The end of the chapter it is in.
    chapter: Spot,
}

impl Beside {
    /// The file it is in.
    pub(super) fn file(&self) -> &str {
        &self.chapter.file
    }
}

/// What the question for a title says an empty one becomes.
pub(super) fn title_hint() -> String {
    let empty = tyr_core::template::TITLE_PLACEHOLDER;
    format!("empty: written as \"{empty}\"")
}

/// Whether two spots of a document read twice are one place: beside the same item, or first
/// or last under the same heading, whatever its line; of equal ones, the same in their order.
pub(super) fn same_place(a: &Spot, b: &Spot) -> bool {
    let side = |s: &Spot| s.chapter.as_ref().map(std::mem::discriminant);
    // An item that went to another document is listed there, maybe under an equal heading.
    if a.file != b.file || side(a) != side(b) {
        return false;
    }
    // A new file is no place of a document that was there, nor the other way round.
    if a.outline.is_some() != b.outline.is_some() {
        return false;
    }
    let heading = |s: &Spot, line: usize| {
        let o = s.outline.as_ref()?;
        let h = o.headings().find(|h| h.line == line)?;
        let around = headings_around(o, line);
        let mut all = equals(o, h);
        all.retain(|&l| headings_around(o, l) == around);
        let nth = all.iter().position(|&l| l == line)?;
        Some((h.whole.clone(), around, nth, all.len()))
    };
    match (&a.at, &b.at) {
        (At::Under { line, first }, At::Under { line: l, first: f }) => {
            first == f && heading(a, *line) == heading(b, *l)
        }
        (At::Line(line), At::Line(l)) => match (&a.outline, &b.outline) {
            (Some(was), Some(now)) => now.same_code(was, *line) == Some(*l),
            _ => line == l,
        },
        (a, b) => a == b,
    }
}

/// The lines of the headings of `o` written as `h`.
fn equals(o: &Outline, h: &place::Heading) -> Vec<usize> {
    (o.headings().filter(|x| x.whole == h.whole))
        .map(|x| x.line)
        .collect()
}

/// The headings the one at `line` stands under, the nearest first.
fn headings_around(o: &Outline, line: usize) -> Vec<String> {
    let above: Vec<_> = o.headings().take_while(|h| h.line <= line).collect();
    let mut level = above.last().map_or(0, |h| h.level);
    let mut out = Vec::new();
    for h in above.iter().rev() {
        if h.level < level {
            level = h.level;
            out.push(h.whole.clone());
        }
    }
    out
}

/// The answer of a picker's option that is a place ([`PlaceRow`]).
pub(super) const PLACE_OPT: &str = "\u{1}place";

/// The answer of the last option of Move's places: another document.
pub(super) const OTHER_OPT: &str = "\u{1}other";

/// The answer of the last option of Move's documents: a file that is not there yet.
pub(super) const NEW_OPT: &str = "\u{1}new";

/// An option of a picker that is a place of a document.
#[derive(Debug, Clone)]
pub struct PlaceRow {
    /// Its index among the options.
    pub option: usize,
    pub spot: Spot,
    /// The spot in words, as its label.
    pub place: Place,
    /// How far its row is stepped in: for a chapter, by the level it gets there.
    pub step: usize,
    /// The title of the item its words name; empty: none.
    pub title: String,
    /// Where the item being moved stands now.
    pub here: bool,
}

/// The next question of [`WizardKind::Under`], or what its answers make.
pub(super) enum Step {
    Ask(Box<Prompt>),
    Make(Box<CreateArgs>),
}

impl App {
    /// What a new item after item `i` takes from it.
    pub(super) fn beside(&self, i: usize) -> Beside {
        let it = self.ws.item(i);
        let model = &self.ws.project().model;
        let links = (it.links.iter())
            .filter(|l| {
                let to = self.ws.graph().by_id.get(&l.target);
                to.is_some_and(|&t| {
                    let to = &self.ws.item(t).item_type;
                    model.direction(&l.link_type, &it.item_type, to) == Direction::Up
                })
            })
            .map(|l| (l.link_type.clone(), l.target.clone()))
            .collect();
        let mut chapter = Spot::end(&self.ws, it.file.clone());
        if let Some(o) = &chapter.outline
            && let Some((c, _)) = o.find(&it.id)
            && let Some(h) = &o.chapters[c].heading
        {
            chapter.at = At::Under {
                line: h.line,
                first: false,
            };
        }
        Beside {
            item_type: it.item_type.clone(),
            links,
            chapter,
        }
    }

    /// Why no answer writes the new item of `w`: the one it was to go after is gone with its
    /// whole document.
    pub(super) fn beside_lost(&self, w: &Wizard) -> Option<String> {
        let gone = w.kind == WizardKind::Sibling && self.origin(w).is_none();
        let file = w.beside.as_ref().filter(|_| gone)?.file();
        (!in_root(&self.ws, file).exists()).then(|| format!("{file} is gone: nothing written"))
    }

    /// The item that the new one of `w` was to go after is gone: it goes to the end of that
    /// one's chapter, or of the document when the chapter is gone too. What to say of it,
    /// once.
    pub(super) fn beside_gone(&self, w: &mut Wizard) -> Option<String> {
        let gone = w.kind == WizardKind::Sibling && self.origin(w).is_none();
        if !gone || w.spot.is_some() {
            return None;
        }
        let mut spot = w.beside.as_ref()?.chapter.clone();
        if spot.found(&self.ws).is_err() {
            spot = Spot::end(&self.ws, spot.file);
        }
        spot.read_again(&self.ws);
        let said = format!(
            "{}, after which it was to go, is gone: enter puts it {}",
            w.name,
            spot.place().text
        );
        w.spot = Some(spot);
        Some(said)
    }

    /// The row with the keys, when it is no item: in Document a heading or a file of the
    /// outline, or one heading chosen with `V`; in Browse a file, folder or project of the
    /// tree; in Impact a changed document.
    pub(in crate::tui) fn selected_row(&self) -> Option<NonItem> {
        if self.perspective == Perspective::Document
            && let Some(h) = self.chosen_heading()
        {
            return Some(h);
        }
        if self.pane != Pane::Tree || !self.tree.visible {
            return None;
        }
        match self.perspective {
            Perspective::Document => {
                let rows = self.outline();
                let d = self.doc.as_ref()?;
                match rows.get(d.outline_sel.min(rows.len().checked_sub(1)?))? {
                    OutlineRow::Heading { text, line, .. } => Some(NonItem::Heading {
                        text: text.clone(),
                        line: *line,
                    }),
                    OutlineRow::File { path, .. } => {
                        Some(NonItem::Document(d.project, path.clone()))
                    }
                    OutlineRow::Item(_) | OutlineRow::Listed(_) => None,
                }
            }
            Perspective::Browse => {
                use super::super::tree::RowKind;
                match &self.tree.selected()?.kind {
                    RowKind::Item { .. } => None,
                    // With no item at all, a first one can be made from here.
                    RowKind::Project { .. } if self.focus.is_none() => None,
                    RowKind::Project { .. } => Some(NonItem::Other(A_PROJECT)),
                    RowKind::Dir(_) => Some(NonItem::Other("a folder")),
                    RowKind::File { project, path, .. } => {
                        Some(NonItem::Document(*project, path.clone()))
                    }
                    RowKind::More { .. } | RowKind::Note(_) => Some(NonItem::Other("no item")),
                }
            }
            // A changed document's row; one that is gone takes nothing.
            Perspective::Impact => {
                let (k, path) = self.tree_doc()?;
                let there = (self.ws.snapshot().world().member(k))
                    .is_some_and(|m| m.project.doc(&path).is_some());
                Some(match there {
                    true => NonItem::Document(k, path),
                    false => NonItem::Other("a document that is gone"),
                })
            }
            _ => None,
        }
    }

    /// What `n` puts a new item under or at the end of, rather than after the item in focus:
    /// the heading or document selected, or the open document while it shows no items.
    pub(in crate::tui) fn new_item_at(&self) -> Option<NonItem> {
        match self.selected_row() {
            Some(NonItem::Other(_)) => None,
            Some(row) => Some(row),
            None => (self.doc.as_ref())
                .filter(|d| self.perspective == Perspective::Document && d.items().is_empty())
                .filter(|_| self.choice().is_none())
                .map(|d| NonItem::Document(d.project, d.doc.file.clone())),
        }
    }

    /// Where `n` puts a new item on `row`, or why it puts none there.
    pub(super) fn spot_at(&self, row: &NonItem) -> std::result::Result<Spot, String> {
        let file = match row {
            NonItem::Document(k, path) => {
                self.doc_changes(*k)?;
                path.clone()
            }
            _ => self.open_doc_changes()?,
        };
        if types_for(&self.ws.project().model, &file).is_empty() {
            return Err(format!(
                "no item type may be in {file} (the model's files and paths)"
            ));
        }
        let NonItem::Heading { text, line } = row else {
            return Ok(Spot::end(&self.ws, file));
        };
        (self.heading_spot(&file, text, *line)).map_err(|e| format!("{e}: no item goes under it"))
    }

    /// Why no document of project `project` is changed from here, if none is.
    pub(super) fn doc_changes(&self, project: usize) -> std::result::Result<(), String> {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            return Err(self.read_only());
        }
        if project != 0 {
            let id = self.project_id(project).unwrap_or_default();
            return Err(format!("the document {}", self.change_elsewhere(&id)));
        }
        Ok(())
    }

    /// The open document, or why it is not changed from here.
    pub(super) fn open_doc_changes(&self) -> std::result::Result<String, String> {
        let d = self.doc.as_ref().ok_or("no document is open")?;
        self.doc_changes(d.project)?;
        Ok(d.doc.file.clone())
    }

    /// The heading `text` of `file` nearest to `line`.
    pub(super) fn heading_spot(
        &self,
        file: &str,
        text: &str,
        line: usize,
    ) -> std::result::Result<Spot, String> {
        let outline = read_outline(&self.ws, file).map_err(|e| format!("{e:#}"))?;
        let near = (outline.headings().filter(|h| h.text == text))
            .min_by_key(|h| h.line.abs_diff(line))
            .map(|h| h.line);
        match near {
            Some(line) => Ok(Spot::heading(outline, line)),
            None => Err(format!("'{text}' is in an HTML comment, or gone")),
        }
    }

    /// Whether `n` makes an item on the row selected: `under it` or `at its end`, for the
    /// footer. None on an item, and where it would be refused.
    pub(in crate::tui) fn new_item_hint(&self) -> Option<&'static str> {
        let row = self.new_item_at()?;
        let (project, file) = match &row {
            NonItem::Document(k, path) => (*k, path.as_str()),
            _ => (self.doc.as_ref()).map(|d| (d.project, d.doc.file.as_str()))?,
        };
        let open = project == 0
            && self.ws.access() != tyr_core::api::Access::ReadOnly
            && !types_for(&self.ws.project().model, file).is_empty();
        open.then_some(match row {
            NonItem::Heading { .. } => "new item under it",
            _ if self.is_source(file) => "new item in it",
            _ => "new item at its end",
        })
    }

    /// `n` on `row`: the questions for a new item there.
    pub(in crate::tui) fn start_under(&mut self, row: NonItem) {
        match self.spot_at(&row) {
            Ok(spot) => {
                let mut w = Wizard::new(WizardKind::Under, String::new());
                w.spot = Some(spot);
                self.advance(w);
            }
            Err(why) => self.status = why,
        }
    }

    /// Ctrl+T in a question for a new item: the other place under its heading.
    pub(super) fn other_place(&self, w: &mut Wizard) {
        if w.kind == WizardKind::Under
            && let Some(s) = &mut w.spot
            && let Some(at) = s.other()
        {
            s.at = at;
            w.place = Some(Box::new(s.place()));
        }
    }

    /// `e`: the item in focus in your editor at its line, or the heading or document selected.
    pub(super) fn edit_selected(&mut self) -> Action {
        if let Some(NonItem::Heading { line, .. }) = self.selected_row()
            && let Some(d) = &self.doc
        {
            let (project, path) = (d.project, d.stamp.0.clone());
            return self.edit_at(project, path, line, 1);
        }
        if let Some(NonItem::Document(k, path)) = self.selected_row() {
            let root = (self.ws.snapshot().world().member(k)).map(|m| m.project.model.root.clone());
            if let Some(root) = root {
                return self.edit_at(k, root.join(path), 1, 1);
            }
        }
        let Some(f) = self.focus else {
            return Action::None;
        };
        let it = self.ws.item_ref(f);
        let (path, line, col) = (it.path.clone(), it.line, it.col);
        self.edit_at(f.project, path, line, col)
    }

    /// A file of `project` in your editor, which writes it: the only way there, refused where
    /// tyr itself would write nothing.
    pub(super) fn edit_at(
        &mut self,
        project: usize,
        path: PathBuf,
        line: usize,
        col: usize,
    ) -> Action {
        match self.edit_blocked(project) {
            Some(why) => {
                self.status = why;
                Action::None
            }
            None => Action::Edit(path, line, col),
        }
    }

    /// Why no file of `project` is opened in your editor: a read-only session, or an external
    /// project this one's model marks `readonly: true`.
    pub(super) fn edit_blocked(&self, project: usize) -> Option<String> {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            return Some(self.read_only());
        }
        let id = self.project_id(project).filter(|_| project != 0)?;
        (self.ws.project().model.readonly_external(&id)).then(|| self.change_elsewhere(&id))
    }

    /// The next question for a new item at the wizard's spot, or the item to create: its
    /// type when several may be there, a title, the key and the required fields (a choice
    /// has nothing chosen until the user chooses), the required links.
    pub(super) fn under_step(&self, w: &Wizard) -> Result<Step> {
        let spot = (w.spot.as_ref()).ok_or_else(|| anyhow::anyhow!("no place is chosen"))?;
        let model = &self.ws.project().model;
        let items = &self.ws.project().items;
        let near = spot.near(&self.ws);
        let mut answers = w.answers.iter();
        let nearest = near.first().map(|&i| items[i].item_type.clone());
        let types = first_type(types_for(model, &spot.file), nearest);
        let ty = match types.as_slice() {
            [] => anyhow::bail!("no item type may be in {}", spot.file),
            [one] => one.clone(),
            several => match answers.next() {
                Some(t) => t.clone(),
                None => {
                    let opts = several.iter().map(|t| Opt::new(t, t)).collect();
                    let p = Picker::new("New item of type", opts);
                    return Ok(Step::Ask(Box::new(Prompt::Pick(p))));
                }
            },
        };
        let def = (model.item_type(&ty)).ok_or_else(|| anyhow::anyhow!("unknown type {ty}"))?;
        if answers.len() == 0 {
            let new = ForNew {
                item_type: ty.clone(),
                ..Default::default()
            };
            if let Some(p) = self.new_item_places(&spot.file, &new)? {
                return Ok(Step::Ask(Box::new(Prompt::Pick(p))));
            }
        }
        if answers.as_slice().first().is_some_and(|a| a == PLACE_OPT) {
            answers.next();
            self.still_offered(spot)?;
        }
        let Some(title) = answers.next() else {
            return Ok(Step::Ask(Box::new(Prompt::Input(Input {
                title: format!("New {ty}: title"),
                hint: title_hint(),
                value: String::new(),
            }))));
        };
        let mut args = CreateArgs {
            item_type: ty.clone(),
            title: (!title.is_empty()).then(|| title.clone()),
            ..Default::default()
        };
        let like = (near.iter().copied()).find(|&i| items[i].item_type == ty);
        for f in def.asked_fields() {
            let Some(v) = answers.next() else {
                let at = KeyAt {
                    beside: like,
                    file: Some(spot.file.clone()),
                    ..Default::default()
                };
                let mut prompt = self.field_prompt(&ty, f, &at);
                if let Prompt::Pick(p) = &mut prompt {
                    p.unchosen = p.checked.is_none();
                }
                return Ok(Step::Ask(Box::new(prompt)));
            };
            // The one answered last: refused at its own question, a taken key above all.
            if answers.len() == 0 {
                self.check_answer(&ty, f, v)?;
            }
            if f.required || !v.is_empty() {
                args.fields.push(format!("{}={v}", f.name));
            }
        }
        let links = Links {
            item_type: &ty,
            near: &near,
            after: None,
            may_wait: true,
        };
        let given = answers.as_slice();
        if let Some(p) = self.next_link(&links, given, |_| false) {
            return Ok(Step::Ask(Box::new(Prompt::Pick(p))));
        }
        (args.link).extend(given.iter().filter(|l| !l.ends_with('=')).cloned());
        Ok(Step::Make(Box::new(args)))
    }

    /// Write the item the answers of `w` describe: `tyr create` with `under`, or with the
    /// file alone at its end.
    pub(super) fn make_under(&mut self, w: &Wizard) -> Result<String> {
        let (Step::Make(args), Some(spot)) = (self.under_step(w)?, &w.spot) else {
            anyhow::bail!("the questions are not all answered");
        };
        let mut args = *args;
        self.put_at(&mut args, spot)?;
        args.links_read = w.links_read(&args.link);
        let r = create::run(&self.ws, &args)?;
        self.choice = None;
        // The item is written: an error from here on is said beside it, not asked about.
        let read = self.after_create(w, &r, None);
        Ok(created(&r, read))
    }

    /// Whether the file `file` (its path in the project) is a source file.
    pub(super) fn is_source(&self, file: &str) -> bool {
        let ft = (self.ws.project().model).file_type_for(std::path::Path::new(file));
        ft.is_some_and(|ft| !ft.layout().markdown)
    }

    /// Where the item `new` can go in the source file `file`: every place in the order it has
    /// there, opened on the one it starts at in both UIs ([`place::start`]). None in a Markdown
    /// document, a file not there yet and one with a single place.
    pub(super) fn new_item_places(&self, file: &str, new: &ForNew) -> Result<Option<Picker>> {
        if !self.is_source(file) || !in_root(&self.ws, file).exists() {
            return Ok(None);
        }
        let outline = read_outline(&self.ws, file)?;
        let start = place::start(&self.ws, &outline, new);
        let (rows, _) = self.places_down(outline, &[]);
        if rows.len() < 2 {
            return Ok(None);
        }
        let options = rows.iter().map(place_opt).collect();
        let at = rows.iter().position(|r| Some(&r.spot.at) == start.as_ref());
        let name = file.rsplit('/').next().unwrap_or(file);
        Ok(Some(Picker {
            places: rows,
            unchosen: at.is_none(),
            selected: at.unwrap_or(0),
            ..Picker::new(format!("New {}: place in {name}", new.item_type), options)
        }))
    }

    /// Refuse the place `spot` chosen for a new item in a source file once the file does not
    /// offer it any more: its code or its item is gone, or that code has an item by now.
    pub(super) fn still_offered(&self, spot: &Spot) -> Result<()> {
        let file = &spot.file;
        if !in_root(&self.ws, file).exists() {
            return Err(Stop(format!("{file} is gone: nothing written")).into());
        }
        let at = spot.found(&self.ws)?;
        let now = outline_now(&self.ws, file)?;
        if now.places().iter().any(|(x, _)| *x == at) {
            return Ok(());
        }
        let place = spot.place().text;
        match at {
            At::Line(_) => anyhow::bail!("an item stands {place} by now: choose another place"),
            _ => anyhow::bail!("the place {place} is gone from {file}: choose another"),
        }
    }

    /// The place `spot`, as the document is now, in the arguments of `create`.
    pub(super) fn put_at(&self, args: &mut CreateArgs, spot: &Spot) -> Result<()> {
        self.not_gone(spot, "written")?;
        let at = spot.args(&self.ws)?;
        args.file = Some(in_root(&self.ws, &spot.file));
        (args.before, args.after) = (at.before, at.after);
        (args.under, args.first) = (at.under, at.first);
        // Other code there by the time it is written is refused.
        (args.line, args.expected) = (at.line, at.code);
        Ok(())
    }

    /// Where the items `from` can go in `file`: every place in the order they have there,
    /// under the document's headings, for one item in its own document opened on the one it
    /// has now. Else nothing is chosen, so that the Enter that chose the file moves
    /// nothing. The last row leads to the other files. Of a file not there yet the one place
    /// is chosen.
    pub(super) fn move_picker(&self, from: &[usize], file: &str) -> Result<Picker> {
        let p = self.ws.project();
        let items: Vec<&tyr_core::scan::Item> = from.iter().map(|&i| &p.items[i]).collect();
        let path =
            tyr_core::edit::project_path(&p.model, &p.model.root, std::path::Path::new(file))?;
        tyr_core::edit::writable(&p.model, &path)?;
        let own = matches!(items[..], [one] if one.file == file);
        if !own {
            tyr_core::api::moving::allowed_in(&p.model, items.iter().copied(), &path)?;
        }
        let rel = p.model.rel_path(&path);
        let file = rel.as_str();
        if !path.exists() {
            let place = Place {
                text: format!("into {file}, a new file"),
                ..Default::default()
            };
            let row = PlaceRow {
                option: 0,
                spot: Spot {
                    file: rel.clone(),
                    outline: None,
                    at: At::End,
                    chapter: None,
                },
                place,
                step: 0,
                title: String::new(),
                here: false,
            };
            let options = vec![place_opt(&row), Opt::new("another document…", OTHER_OPT)];
            return Ok(Picker {
                places: vec![row],
                keep_last: true,
                ..Picker::new(format!("Move {} to: {file}", self.moving(from)), options)
            });
        }
        let is_markdown = |path: &std::path::Path| {
            (p.model.file_type_for(path)).is_some_and(|ft| ft.layout().markdown)
        };
        let (rows, headers) = self.places_down(read_outline(&self.ws, file)?, &items);
        // `tyr move` takes the comment that holds the item, not what it stands above.
        let headers = match items.iter().all(|it| is_markdown(&it.path)) {
            true => headers,
            false => vec![(0, "the comment moves, the code below it stays".to_string())],
        };
        let mut options: Vec<Opt> = rows.iter().map(place_opt).collect();
        options.push(Opt::new("another document…", OTHER_OPT));
        let here = rows.iter().position(|r| r.here);
        Ok(Picker {
            places: rows,
            headers,
            keep_last: true,
            unchosen: !own || here.is_none(),
            selected: here.unwrap_or(0),
            ..Picker::new(format!("Move {} to: {file}", self.moving(from)), options)
        })
    }

    /// The places of the document `outline` for `items`, and its headings before their
    /// first place, stepped in by level. An obsolete item not shown gives none.
    fn places_down(
        &self,
        outline: Outline,
        items: &[&tyr_core::scan::Item],
    ) -> (Vec<PlaceRow>, Vec<(usize, String)>) {
        // The place one item has now; several have none together.
        let one = match items {
            [it] => Some(it.id.as_str()),
            _ => None,
        };
        let own = one.and_then(|id| outline.find(id));
        let ids: Vec<String> = items.iter().map(|it| it.id.clone()).collect();
        let rest = Rc::new(outline.without(&ids));
        let mut places: Vec<((usize, usize), At, Place)> = (rest.places_down().into_iter())
            .filter_map(|(at, place)| Some((rest.index(&at)?, at, place)))
            .collect();
        // Between two texts, which no other item could be told to go to.
        if let (Some(own), Some(id)) = (own, one)
            && !outline.source
            && !places.iter().any(|(index, ..)| *index == own)
            && let Some(place) = outline.landed(
                id,
                &At::Under {
                    line: 0,
                    first: false,
                },
            )
        {
            let k = places.partition_point(|(index, ..)| *index < own);
            places.insert(k, (own, At::After(id.to_string()), place));
        }
        let top = rest.headings().map(|h| h.level).min().unwrap_or(1);
        let mut rows: Vec<PlaceRow> = Vec::new();
        let mut headers = Vec::new();
        let mut chapter = None;
        for (index, mut at, mut place) in places {
            let here = own == Some(index);
            let named = match &at {
                At::Before(id) | At::After(id) => Some(id.as_str()),
                At::Under { first: true, .. } => None,
                At::Line(_) | At::End => None,
                // The item it comes after.
                At::Under { .. } => match rest.chapters[index.0].parts.last() {
                    Some(Part::Item { id, .. }) => Some(id.as_str()),
                    _ => None,
                },
            };
            let mut beside = (named.filter(|id| Some(*id) != one))
                .and_then(|id| self.ws.graph().by_id.get(id))
                .map(|&i| self.ws.item(i));
            let beside_only = matches!(at, At::Before(_) | At::After(_));
            if beside_only
                && !here
                && !self.tree.show_obsolete
                && beside.is_some_and(|x| x.obsolete)
            {
                // Above the first item shown there is no other name for the place.
                match self
                    .before_shown(&rest, index)
                    .filter(|_| matches!(at, At::After(_)) && !rest.source)
                {
                    Some(next) => {
                        let Some(p) = rest.place(&At::Before(next.id.clone())) else {
                            continue;
                        };
                        (at, place) = (At::Before(next.id.clone()), p);
                        beside = Some(next);
                    }
                    None => continue,
                }
            }
            if chapter != Some(index.0) {
                chapter = Some(index.0);
                if let Some(h) = &rest.chapters[index.0].heading {
                    let step = "  ".repeat(h.level - top);
                    headers.push((rows.len(), format!("{step}{}", h.label())));
                }
            }
            rows.push(PlaceRow {
                option: rows.len(),
                spot: Spot {
                    file: rest.file.clone(),
                    outline: Some(rest.clone()),
                    at,
                    chapter: None,
                },
                place,
                step: 0,
                title: beside.map(|x| x.title.clone()).unwrap_or_default(),
                here,
            });
        }
        (rows, headers)
    }

    /// The item shown at `index` of `outline` when only obsolete ones, not shown, stand
    /// between it and the text or heading above.
    fn before_shown(
        &self,
        outline: &Outline,
        (chapter, k): (usize, usize),
    ) -> Option<&tyr_core::scan::Item> {
        let parts = &outline.chapters[chapter].parts;
        let item = |p: &Part| match p {
            Part::Item { id, .. } => Some(self.ws.item(*self.ws.graph().by_id.get(id)?)),
            Part::Text => None,
        };
        let above = (parts[..k].iter().rev())
            .map(item)
            .find(|x| x.is_none_or(|x| !x.obsolete));
        (item(parts.get(k)?)).filter(|x| !x.obsolete && above.flatten().is_none())
    }

    /// The files but `shown` the types of the items `from` may all be in: Markdown documents, also
    /// those without items, then source files, each by path.
    fn other_files(&self, from: &[usize], shown: &str) -> Vec<String> {
        // Each type once.
        let mut types: Vec<&str> = Vec::new();
        for it in from.iter().map(|&i| self.ws.item(i)) {
            if !types.contains(&it.item_type.as_str()) {
                types.push(&it.item_type);
            }
        }
        self.files_for(&types, shown)
    }

    /// The files but `shown` items of all of `types` may be in, as [`App::other_files`].
    pub(super) fn files_for(&self, types: &[&str], shown: &str) -> Vec<String> {
        let p = self.ws.project();
        let model = &p.model;
        let allowed = |path: &std::path::Path| {
            (types.iter()).all(|t| {
                (model.item_type(t)).is_some_and(|d| type_allowed_in(model, d, path).is_ok())
            })
        };
        let mut files: Vec<(bool, String)> = tyr_core::scan::markdown_files(model)
            .into_iter()
            .filter(|(_, may)| types.iter().all(|t| may.iter().any(|m| m == t)))
            .map(|(f, _)| (false, f))
            .collect();
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for x in p.items.iter().filter(|x| seen.insert(&x.file)) {
            if !files.iter().any(|(_, f)| *f == x.file) && allowed(&x.path) {
                let markdown =
                    (model.file_type_for(&x.path)).is_some_and(|ft| ft.layout().markdown);
                files.push((!markdown, x.file.clone()));
            }
        }
        files.retain(|(_, f)| f != shown);
        files.sort();
        files.into_iter().map(|(_, f)| f).collect()
    }

    /// Which file the items `from` go to other than `shown`, the one whose places were
    /// listed, each with its number of items; last a new one.
    pub(super) fn other_file_picker(&self, from: &[usize], shown: &str) -> Picker {
        self.file_picker(&self.moving(from), self.other_files(from, shown))
    }

    /// Which of `files` the thing `moving` goes to; last a new one.
    pub(super) fn file_picker(&self, moving: &str, files: Vec<String>) -> Picker {
        let mut options = self.file_opts(files);
        options.push(Opt::new("a new file…", NEW_OPT));
        let mut p = Picker::new(format!("Move {moving}: which document"), options);
        p.typed.as_typed = true;
        p.keep_last = true;
        p
    }

    /// The file for a new item of type `ty`, downstream of item `parent`: those it may be in,
    /// in the core's order ([`downstream::offered`]), the `likely` ones first and the first of
    /// them chosen, and last one that is not listed. None when there is only that.
    pub(super) fn new_item_file_picker(
        &self,
        ty: &str,
        parent: Option<usize>,
        likely: &[String],
    ) -> Option<Picker> {
        let mut files = downstream::offered(&self.ws, ty, parent, self.tree.show_obsolete);
        let place: HashMap<&String, usize> = likely.iter().zip(0..).collect();
        files.sort_by_key(|f| place.get(&f.file).copied().unwrap_or(usize::MAX));
        if files.is_empty() {
            return None;
        }
        let mut options: Vec<Opt> = (files.into_iter())
            .map(|f| Opt {
                aside: f.holds,
                ..Opt::new(f.file.clone(), f.file)
            })
            .collect();
        options.push(Opt::new("another file…", NEW_OPT));
        let mut p = Picker::new(format!("New {ty}: file"), options);
        p.typed.as_typed = true;
        (p.keep_last, p.unchosen) = (true, true);
        if let Some(first) = likely.first() {
            p.choose(first);
        }
        Some(p)
    }

    /// An option for each of `files`, with its number of items.
    fn file_opts(&self, files: Vec<String>) -> Vec<Opt> {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for x in &self.ws.project().items {
            if self.tree.show_obsolete || !x.obsolete {
                *count.entry(&x.file).or_default() += 1;
            }
        }
        (files.into_iter())
            .map(|f| Opt {
                aside: match count.get(f.as_str()) {
                    None => "no items".into(),
                    Some(1) => "1 item".into(),
                    Some(n) => format!("{n} items"),
                },
                ..Opt::new(f.clone(), f)
            })
            .collect()
    }

    /// Whether the places or the files a move can go to, or the places of a new item in a
    /// source file, are listed.
    pub(super) fn moving_open(&self) -> bool {
        let Mode::Wizard(w) = &self.mode else {
            return false;
        };
        if w.kind.creates() && w.kind != WizardKind::FromText {
            return w.asks_place();
        }
        matches!(
            w.kind,
            WizardKind::Move
                | WizardKind::MoveMany
                | WizardKind::MoveChapter
                | WizardKind::NewChapter
        ) && matches!(w.prompt, Prompt::Pick(_))
    }

    /// After a rescan: the open list of a move or of a new item's places shows the places and files there are now, with
    /// what was typed and the place chosen, found again though its line is another. A chosen
    /// place that is gone leaves nothing chosen, and an item that is gone closes it.
    pub(super) fn follow_move(&mut self) {
        if !self.moving_open() {
            return;
        }
        let Mode::Wizard(mut w) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return;
        };
        if self.origin_gone(&w) {
            let done = if w.kind.creates() { "written" } else { "moved" };
            self.status = format!("{} is gone: nothing {done}", w.name);
            return;
        }
        if let Some(why) = self.chapter_gone(&w) {
            self.status = why;
            return;
        }
        if let Some(c) = &mut w.chapter {
            c.read_again(&self.ws);
        }
        // The document whose places are listed may be gone: back to the files.
        let gone = match (&w.prompt, w.answers.last()) {
            // One not made yet was never there.
            (Prompt::Pick(p), Some(f))
                if (p.places.first())
                    .is_some_and(|r| r.spot.file == *f && r.spot.outline.is_some()) =>
            {
                (!in_root(&self.ws, f).exists()).then(|| f.clone())
            }
            _ => None,
        };
        if gone.is_some() {
            w.answers.pop();
        }
        let now = match self.next_prompt(&w) {
            Ok(now) => now,
            Err(e) => {
                self.status = format!("error: {e:#}");
                return;
            }
        };
        if let Some(file) = gone {
            w.error = Some(format!("{file} is gone: choose another"));
            if let Some(p) = now {
                self.ask(&mut w, p);
            }
        } else if let (Prompt::Pick(old), Some(Prompt::Pick(mut p))) = (&w.prompt, now) {
            if !old.input.is_empty() {
                p.input = old.input.clone();
                p.refilter();
            }
            let row = old.chosen_place();
            let same = |i: usize, o: &Opt| match (row, p.place(i)) {
                (Some(was), Some(now)) if was.here => now.here,
                (Some(was), Some(now)) => same_place(&was.spot, &now.spot),
                (None, None) => old.current().is_some_and(|was| was.value == o.value),
                _ => false,
            };
            let at = (p.filtered.iter()).position(|&i| same(i, &p.options[i]));
            match at {
                Some(k) => (p.selected, p.unchosen) = (k, false),
                None => {
                    if old.current().is_some() {
                        w.error = Some("the place chosen is gone: choose another".into());
                    }
                    p.unchosen = true;
                }
            }
            self.ask(&mut w, Prompt::Pick(p));
        }
        self.mode = Mode::Wizard(w);
    }

    /// The file that a move to `spot` writes. A document that was there is not made anew, nor
    /// is a new file written to that another made meanwhile, whose places nobody saw.
    pub(super) fn goes_to(&self, spot: &Spot) -> Result<PathBuf> {
        self.not_gone(spot, "moved")?;
        let file = in_root(&self.ws, &spot.file);
        if spot.outline.is_none() && file.exists() {
            anyhow::bail!("{} is there by now: choose a place in it", spot.file);
        }
        Ok(file)
    }

    /// Refuse `spot`, chosen in a document that was there, once that is gone: nothing `done`.
    pub(super) fn not_gone(&self, spot: &Spot, done: &str) -> Result<()> {
        if spot.outline.is_some() && !in_root(&self.ws, &spot.file).exists() {
            return Err(Stop(format!("{} is gone: nothing {done}", spot.file)).into());
        }
        Ok(())
    }

    /// Refuse the file answered in `w` that was there then and is gone: it is not made anew.
    pub(super) fn still_there(&self, w: &Wizard, file: &str) -> Result<()> {
        if w.there.get(file) == Some(&true) && !in_root(&self.ws, file).exists() {
            anyhow::bail!("{file} is gone: choose another");
        }
        Ok(())
    }

    /// The same, and a new file typed that another program made meanwhile: nobody chose to
    /// write into that one.
    pub(super) fn as_answered(&self, w: &Wizard, file: &str) -> Result<()> {
        self.still_there(w, file)?;
        if w.there.get(file) == Some(&false) && in_root(&self.ws, file).exists() {
            anyhow::bail!("{file} is there by now: enter writes into it");
        }
        Ok(())
    }

    /// Move the item the wizard started from to the place chosen: `tyr move`.
    pub(super) fn make_move(&mut self, w: &Wizard) -> Result<String> {
        let spot = (w.spot.as_ref()).ok_or_else(|| anyhow::anyhow!("no place is chosen"))?;
        // What the core has no words for.
        if matches!(&spot.at, At::After(id) if *id == w.origin) {
            let name = self.origin(w).map(|i| self.name_of(i)).unwrap_or_default();
            let place = w.place.as_ref().map_or("there", |p| &p.text);
            return Ok(format!("{name} is already {place}; nothing written"));
        }
        let file = self.goes_to(spot)?;
        let at = spot.args(&self.ws)?;
        let r = tyr_core::api::moving::run(
            &mut self.ws,
            &tyr_core::api::moving::MoveArgs {
                items: vec![w.origin.clone()],
                query: None,
                before: at.before,
                after: at.after,
                under: at.under,
                first: at.first,
                line: at.line,
                // Found again just now.
                expected_line: None,
                // Also beside an item: refused when that went to another file meanwhile.
                to: Some(file.to_string_lossy().into_owned()),
                expected: Vec::new(),
            },
        )?;
        // The move rescanned the workspace: the focus is found again by id.
        self.reload_written()?;
        self.focus_id(&w.origin, false);
        let m = (r.moved.first()).ok_or_else(|| anyhow::anyhow!("item not found"))?;
        let mut said = moved(m, r.unchanged);
        if !r.files_empty.is_empty() {
            said.push_str(&format!(" · empty now: {}", r.files_empty.join(", ")));
        }
        if let Some(note) = &r.note {
            said.push_str(&format!(" · {note}"));
        }
        Ok(with_findings(said, &r.findings))
    }

    /// The status of a project without items: how to make the first.
    pub(super) fn no_items_yet(&self) -> String {
        let open = tyr_core::scan::markdown_files(&self.ws.project().model);
        match open.iter().any(|(_, types)| !types.is_empty()) {
            true => "no items yet: / opens a document, n makes an item in it".into(),
            false => "no items yet: press c to create one".into(),
        }
    }
}

/// The picker's option for a place: found by its words, the heading it is under and the
/// title of the item beside it; by `first` also before the first item under a heading.
fn place_opt(row: &PlaceRow) -> Opt {
    let (spot, place) = (&row.spot, &row.place);
    let label = (spot.outline.as_ref())
        .and_then(|o| o.headings().find(|h| Some(h.line) == place.line))
        .map(|h| format!("under {}", h.label()))
        .unwrap_or_default();
    let first = match &spot.at {
        At::Before(_) if place.first => "first",
        _ => "",
    };
    Opt {
        search: format!("{} {} {first} {label}", place.text, row.title),
        ..Opt::new(place.text.clone(), PLACE_OPT)
    }
}
