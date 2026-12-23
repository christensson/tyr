//! A new item under a heading or at the end of a document (`n` on one; ADR 0051): what the
//! cursor is on, where the item goes ([`Spot`]) and the questions for it.

use std::rc::Rc;

use super::itemize::{Links, first_type};
use super::wizard::created;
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
        let same: Vec<_> = now.headings().filter(|x| x.whole == h.whole).collect();
        let line = match (same.as_slice(), same.iter().find(|x| x.apart == h.apart)) {
            ([one], _) => one.line,
            (_, Some(x)) => x.line,
            // Gone, or no longer told apart: refused in the core's words.
            _ => now.heading(&h.whole, None)?.line,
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

    /// The status of a project without items: how to make the first.
    pub(super) fn no_items_yet(&self) -> String {
        let open = tyr_core::scan::markdown_files(&self.ws.project().model);
        match open.iter().any(|(_, types)| !types.is_empty()) {
            true => "no items yet: / opens a document, n makes an item in it".into(),
            false => "no items yet: press c to create one".into(),
        }
    }
}
