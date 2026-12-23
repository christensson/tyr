//! A new item under a heading or at the end of a document (`n` on one; ADR 0051): what the
//! cursor is on, where the item goes ([`Spot`]) and the questions for it.

use std::rc::Rc;

use super::itemize::{Links, first_type};
use super::wizard::{created, moved};
use super::*;
use tyr_core::api::create::prose::types_for;
use tyr_core::api::place::{self, At, Outline, Part, Place, PlaceArgs};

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
                    _ => "at its end",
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
    /// Its headings and items; `None` for a source file, or one not there yet.
    outline: Option<Rc<Outline>>,
    pub at: At,
}

impl Spot {
    /// At the end of `file`.
    pub(super) fn end(ws: &Workspace, file: String) -> Spot {
        Spot {
            outline: place::outline(ws, &file).ok().map(Rc::new),
            file,
            at: At::End,
        }
    }

    /// The place in the core's words.
    pub(super) fn place(&self) -> Place {
        let said = self.outline.as_ref().and_then(|o| o.place(&self.at));
        said.unwrap_or_else(|| Place {
            text: format!("at the end of {}", self.file),
            ..Default::default()
        })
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
        if let (Ok(now), Ok(at)) = (place::outline(ws, &self.file), self.found(ws)) {
            self.outline = Some(Rc::new(now));
            self.at = at;
        }
    }

    /// The place in the document as it is on disk now.
    fn found(&self, ws: &Workspace) -> Result<At> {
        let (At::Under { line, first }, Some(was)) = (&self.at, &self.outline) else {
            return Ok(self.at.clone());
        };
        let Some(h) = was.headings().find(|h| h.line == *line) else {
            return Ok(self.at.clone());
        };
        let now = place::outline(ws, &self.file)?;
        let line = match &h.apart {
            // The only one of its words: gone, or no longer the only one, the core refuses.
            None => now.heading(&h.whole, None)?.line,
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

    /// The arguments of `create` and `move` for this place in the document as it is now.
    pub(super) fn args(&self, ws: &Workspace) -> Result<PlaceArgs> {
        let at = self.found(ws)?;
        let now = place::outline(ws, &self.file).ok();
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

/// The answer of a picker's option that is a place ([`PlaceRow`]); others answer an item's id.
pub(super) const PLACE_OPT: &str = "\u{1}place";

/// An option of a picker that is a place of a document.
#[derive(Debug, Clone)]
pub struct PlaceRow {
    /// Its index among the options.
    pub option: usize,
    pub spot: Spot,
    /// The spot in words, as its label.
    pub place: Place,
    /// In another document than the item's: its path without the folders all listed ones
    /// share, which a narrow row keeps.
    pub short: Option<String>,
}

/// The next question of [`WizardKind::Under`], or what its answers make.
pub(super) enum Step {
    Ask(Prompt),
    Make(Box<CreateArgs>),
}

impl App {
    /// The row with the keys, when it is no item: in Document a heading or a file of the
    /// outline, or one heading chosen with `V`; in Browse a file, folder or project of the
    /// tree.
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
                    RowKind::Project { .. } => Some(NonItem::Other("a project")),
                    RowKind::Dir(_) => Some(NonItem::Other("a folder")),
                    RowKind::File { project, path, .. } => {
                        Some(NonItem::Document(*project, path.clone()))
                    }
                    RowKind::More { .. } | RowKind::Note(_) => Some(NonItem::Other("no item")),
                }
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
        let (project, file) = match row {
            NonItem::Document(k, path) => (*k, path.clone()),
            _ => (self.doc.as_ref())
                .map(|d| (d.project, d.doc.file.clone()))
                .ok_or("no document is open")?,
        };
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            return Err(self.read_only());
        }
        if project != 0 {
            let id = self.project_id(project).unwrap_or_default();
            return Err(format!("the document {}", self.change_elsewhere(&id)));
        }
        if types_for(&self.ws.project().model, &file).is_empty() {
            return Err(format!(
                "no item type may be in {file} (the model's files and paths)"
            ));
        }
        let NonItem::Heading { text, line } = row else {
            return Ok(Spot::end(&self.ws, file));
        };
        let outline = place::outline(&self.ws, &file).map_err(|e| format!("{e:#}"))?;
        let of = |h: &&place::Heading| h.text == *text;
        let Some(line) = (outline.headings().filter(of))
            .min_by_key(|h| h.line.abs_diff(*line))
            .map(|h| h.line)
        else {
            return Err(format!(
                "'{text}' is in an HTML comment, or gone: no item goes under it"
            ));
        };
        Ok(Spot {
            file,
            outline: Some(Rc::new(outline)),
            at: At::Under { line, first: false },
        })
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
            _ => "new item at its end",
        })
    }

    /// `n` on `row`: the questions for a new item there.
    pub(super) fn start_under(&mut self, row: NonItem) {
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
        if let Some(s) = &mut w.spot
            && let Some(at) = s.other()
        {
            s.at = at;
            w.place = Some(Box::new(s.place()));
        }
    }

    /// `e`: the item in focus in your editor at its line, or the heading selected.
    pub(super) fn edit_selected(&self) -> Action {
        if let Some(NonItem::Heading { line, .. }) = self.selected_row()
            && let Some(d) = &self.doc
        {
            return Action::Edit(d.stamp.0.clone(), line, 1);
        }
        match self.focus {
            Some(f) => {
                let it = self.ws.item_ref(f);
                Action::Edit(it.path.clone(), it.line, it.col)
            }
            None => Action::None,
        }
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
                    return Ok(Step::Ask(Prompt::Pick(Picker::new(
                        "New item of type",
                        opts,
                    ))));
                }
            },
        };
        let def = (model.item_type(&ty)).ok_or_else(|| anyhow::anyhow!("unknown type {ty}"))?;
        let Some(title) = answers.next() else {
            return Ok(Step::Ask(Prompt::Input(Input {
                title: format!("New {ty}: title"),
                hint: String::new(),
                value: String::new(),
            })));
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
                return Ok(Step::Ask(prompt));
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
            may_wait: true,
        };
        for rule in
            (model.links.iter()).filter(|l| l.require_outgoing.is_some() && l.allows_from(&ty))
        {
            let Some(mut p) = self.link_prompt(rule, &links) else {
                continue;
            };
            p.title = format!("New {ty}: {} link", rule.name);
            match answers.next() {
                Some(to) if to.is_empty() => {}
                Some(to) => args.link.push(format!("{}={to}", rule.name)),
                None => return Ok(Step::Ask(Prompt::Pick(p))),
            }
        }
        Ok(Step::Make(Box::new(args)))
    }

    /// Write the item the answers of `w` describe: `tyr create` with `under`, or with the
    /// file alone at its end.
    pub(super) fn make_under(&mut self, w: &Wizard) -> Result<String> {
        let (Step::Make(args), Some(spot)) = (self.under_step(w)?, &w.spot) else {
            anyhow::bail!("the questions are not all answered");
        };
        let at = spot.args(&self.ws)?;
        let r = create::run(
            &self.ws,
            &CreateArgs {
                file: Some(PathBuf::from(&spot.file)),
                under: at.under,
                first: at.first,
                line: at.line,
                ..*args
            },
        )?;
        self.choice = None;
        // The item is written: an error from here on is said beside it, not asked about.
        let read = self.after_create(w, &r, None);
        Ok(created(&r, read))
    }

    /// Where item `from` can go: the headings of its own document, then the items there,
    /// then the other documents its type may be in likewise, by path; where it stands now
    /// is left out. A heading's row is `under` it, above its text and before its first item
    /// where those differ; an item asks before or after next.
    pub(super) fn move_picker(&self, from: usize) -> Result<Picker> {
        let p = self.ws.project();
        let (model, it) = (&p.model, &p.items[from]);
        let shown = |i: &usize| {
            let x = &p.items[*i];
            *i != from && !x.id.is_empty() && (self.tree.show_obsolete || !x.obsolete)
        };
        let mut files: Vec<String> = tyr_core::scan::markdown_files(model)
            .into_iter()
            .filter(|(_, types)| types.contains(&it.item_type))
            .map(|(f, _)| f)
            .collect();
        let documents = files.clone();
        for x in &p.items {
            let one = std::iter::once(it);
            if !files.contains(&x.file)
                && tyr_core::api::moving::allowed_in(model, one, &x.path).is_ok()
            {
                files.push(x.file.clone());
            }
        }
        // Its own file first; the others by path.
        files.sort_by(|a, b| (*a != it.file, a).cmp(&(*b != it.file, b)));
        let shared = shared_folder(&files);
        let mut options: Vec<Opt> = Vec::new();
        let mut places = Vec::new();
        for file in files {
            if documents.contains(&file)
                && let Ok(outline) = place::outline(&self.ws, &file)
            {
                for (spot, place) in move_places(outline, it, &file) {
                    options.push(place_opt(&spot, &place));
                    places.push(PlaceRow {
                        option: options.len() - 1,
                        spot,
                        place,
                        short: (file != it.file).then(|| file[shared..].to_string()),
                    });
                }
            }
            for i in (0..p.items.len()).filter(|&i| p.items[i].file == file && shown(&i)) {
                options.push(Opt {
                    aside: file.clone(),
                    ..self.item_opt(ItemRef::local(i))
                });
            }
        }
        if options.is_empty() {
            anyhow::bail!("there is no other place for it");
        }
        Ok(Picker {
            places,
            ..Picker::new(format!("Move {} to", self.name_of(from)), options)
        })
    }

    /// Move the item the wizard started from where its answers say: `tyr move`.
    pub(super) fn make_move(&mut self, w: &Wizard) -> Result<String> {
        let (to, at) = match (&w.spot, w.answers.as_slice()) {
            (Some(spot), [_]) => {
                let at = spot.args(&self.ws)?;
                let to = at.before.is_none().then(|| spot.file.clone());
                (to, at)
            }
            (_, [item, side]) => {
                let mut at = PlaceArgs::default();
                match side.as_str() {
                    "before" => at.before = Some(item.clone()),
                    _ => at.after = Some(item.clone()),
                }
                (None, at)
            }
            _ => anyhow::bail!("no place is chosen"),
        };
        let r = tyr_core::api::moving::run(
            &mut self.ws,
            &tyr_core::api::moving::MoveArgs {
                items: vec![w.origin.clone()],
                before: at.before,
                after: at.after,
                under: at.under,
                first: at.first,
                line: at.line,
                to,
                expected: Vec::new(),
            },
        )?;
        // The move rescanned the workspace: the focus is found again by id.
        self.reload_written()?;
        self.focus_id(&w.origin, false);
        let m = (r.moved.first()).ok_or_else(|| anyhow::anyhow!("item not found"))?;
        Ok(with_findings(moved(m, r.unchanged), &r.findings))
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

/// The places of `outline`, the document `file`, item `it` can move to but for where it
/// stands: under each heading, above its text, and before its first item; the end of a
/// document without headings.
fn move_places(outline: Outline, it: &tyr_core::scan::Item, file: &str) -> Vec<(Spot, Place)> {
    let ids = [it.id.clone()];
    let rest = Rc::new(outline.without(&ids));
    let first_items: Vec<&str> = (rest.chapters.iter())
        .filter_map(|c| {
            c.parts.iter().find_map(|p| match p {
                Part::Item { id, .. } => Some(id.as_str()),
                Part::Text => None,
            })
        })
        .collect();
    // Where it stands: its chapter, and its index there, which is also that of the place it
    // leaves (`Outline::stand_at`, worked out once for all places).
    let own = outline.chapters.iter().enumerate().find_map(|(c, ch)| {
        let is = |p: &Part| matches!(p, Part::Item { id, .. } if *id == it.id);
        Some((c, ch.parts.iter().position(is)?))
    });
    let stands = |at: &At| {
        let Some((c, i)) = own else { return false };
        let chapter = &rest.chapters[c];
        match at {
            At::Under { line, first } => {
                chapter.heading.as_ref().is_some_and(|h| h.line == *line)
                    && i == if *first { 0 } else { chapter.parts.len() }
            }
            At::Before(next) => {
                matches!(chapter.parts.get(i), Some(Part::Item { id, .. }) if id == next)
            }
            At::After(_) => false,
            At::End => c + 1 == rest.chapters.len() && i == chapter.parts.len(),
        }
    };
    (rest.places().into_iter())
        .filter(|(at, _)| match at {
            At::Under { .. } | At::End => true,
            At::Before(id) => first_items.contains(&id.as_str()),
            At::After(_) => false,
        })
        .filter(|(at, _)| !stands(at))
        .map(|(at, place)| {
            let spot = Spot {
                file: file.to_string(),
                outline: Some(rest.clone()),
                at,
            };
            (spot, place)
        })
        .collect()
}

/// How many bytes of each of `files` are the folders they all share.
fn shared_folder(files: &[String]) -> usize {
    let Some(first) = files.first() else { return 0 };
    let folders = first.match_indices('/').map(|(i, _)| i + 1);
    folders
        .take_while(|&i| files.iter().all(|f| f.starts_with(&first[..i])))
        .last()
        .unwrap_or(0)
}

/// The picker's option for `place`: its words, found by the heading's (whole words before
/// those of an item), `first` finding the place above its text or before its first item.
fn place_opt(spot: &Spot, place: &Place) -> Opt {
    let label = (spot.outline.as_ref())
        .and_then(|o| o.headings().find(|h| Some(h.line) == place.line))
        .map(|h| h.label())
        .unwrap_or_default();
    let first = match &spot.at {
        At::Under { first: false, .. } | At::End => "",
        _ => "first ",
    };
    Opt {
        // The comma after a key: typed in full, it finds the item itself before this.
        search: format!("{first}under {label} {}, {}", place.text, spot.file),
        label: place.text.clone(),
        value: PLACE_OPT.into(),
        aside: spot.file.clone(),
    }
}
