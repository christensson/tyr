//! The wizards that ask for an answer after another before a write: a new item, a link, a
//! field, a move.

use super::itemize::Links;
use super::many::counted;
use super::place::{NEW_OPT, PLACE_OPT, Spot, Step, read_outline, title_hint};
use super::seen::{Already, Value, What};
use super::*;
use tyr_core::api::place::{At, Place};
use tyr_core::api::wire::ForNew;
use tyr_core::model::LinkRule;

/// After a change of a key: how many references have the new one, and where the old one
/// stays.
pub(super) fn key_named(n: &set::KeyNames) -> String {
    let mut out = String::new();
    if n.shown > 0 {
        let s = if n.shown == 1 { "" } else { "s" };
        out.push_str(&format!("; {} reference{s} rewritten", n.shown));
    }
    let places = n.places.len() + n.more;
    if places > 0 {
        let at: Vec<String> = (n.places.iter().take(3))
            .map(|p| {
                let what = match p.kind.as_str() {
                    "text" => "",
                    "stale" => " (out of date before)",
                    "target" => " (a link not allowed)",
                    "dropped" => " (a query, whose list lost the item)",
                    "query" => " (a query)",
                    _ => " (the model)",
                };
                format!("{}:{}{what}", p.file, p.line)
            })
            .collect();
        out.push_str(&format!("; the old key stays at {}", at.join(", ")));
        if places > at.len() {
            out.push_str(&format!(" and {} more", places - at.len()));
        }
    }
    for p in &n.projects {
        out.push_str(&tyr_core::hint!(
            "; {} shows it: `{}`",
            p.project,
            p.command
        ));
    }
    out
}

impl App {
    // -----------------------------------------------------------------------------------------
    // Wizards

    pub(super) fn start(&mut self, kind: WizardKind) {
        self.start_with(kind, None);
    }

    /// Start wizard `kind`, its first question answered with `given`, which is never asked:
    /// where that is no answer any more, the wizard ends with the reason.
    pub(super) fn start_with(&mut self, kind: WizardKind, given: Option<String>) {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return;
        }
        if kind == WizardKind::Sibling
            && let Some(row) = self.new_item_at()
        {
            return self.start_under(row);
        }
        if let Some(why) = self.no_item_selected(&kind) {
            self.status = why;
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
        let mut w = Wizard::new(kind, origin);
        if let Some(i) = self.origin(&w) {
            w.name = self.name_of(i);
            let from = w.origin.clone();
            self.note_read(&mut w, &from);
            if w.kind == WizardKind::Point {
                self.of_one(&mut w);
            }
            if w.kind == WizardKind::Sibling {
                w.beside = Some(Box::new(self.beside(i)));
            }
            if w.kind == WizardKind::Like {
                match self.like_ask(i) {
                    Ok(ask) => w.like = Some(Box::new(ask)),
                    Err(e) => {
                        self.status = format!("error: {e:#}");
                        return;
                    }
                }
            }
        }
        if let Some(given) = given {
            w.answers = vec![given];
            w.given = 1;
        }
        self.advance(w);
    }

    /// Why wizard `kind` does not start: the row selected is no item (a heading, a file, a
    /// folder), or the document shown does not hold the item in focus, so that the wizard
    /// would act on an item the user is not looking at.
    fn no_item_selected(&self, kind: &WizardKind) -> Option<String> {
        // Without any item, `c` makes the first.
        let focus = self.focus?;
        let row = (self.selected_row())
            // A document's fields are set from its file row.
            .filter(|_| *kind != WizardKind::SetField || self.tree_doc().is_none());
        if let Some(row) = row {
            return Some(row.refusal(kind));
        }
        if *kind != WizardKind::Sibling || self.perspective != Perspective::Document {
            return None;
        }
        if self.choice().is_some() {
            return Some("text is chosen: c makes items of it, esc lets it go".into());
        }
        let held = self.doc.as_ref()?.items().contains(&focus);
        (!held).then(|| "the item in focus is not in this document: choose one first".into())
    }

    /// Where the new item of wizard `w` goes, as its questions say it, in the core's words:
    /// `under Limits, after SW-PED-1`, `after SW-BRK-1`, `at the end of brakes.md, under
    /// Lamp`. None before that is known, and for the other wizards.
    pub(super) fn wizard_place(&self, w: &Wizard) -> Option<Place> {
        let creates = matches!(
            w.kind,
            WizardKind::Under | WizardKind::Sibling | WizardKind::Like | WizardKind::Child
        );
        if creates && w.asks_place() {
            return None;
        }
        if let Some(spot) = w.placed().filter(|_| creates) {
            let place = spot.place();
            // Of a file only just chosen: with its name, which the end has.
            let named =
                matches!(w.kind, WizardKind::Sibling | WizardKind::Like) || spot.at == At::End;
            let text = match named {
                true => place.text,
                false => format!("{} in {}", place.text, spot.file),
            };
            return Some(Place { text, ..place });
        }
        match w.kind {
            WizardKind::Under => Some(w.spot.as_ref()?.place()),
            WizardKind::Like => self.origin(w).map(|i| self.place_after(i)),
            WizardKind::Sibling => match self.origin(w) {
                Some(i) => Some(self.place_after(i)),
                None => Some(w.spot.as_ref()?.place()),
            },
            WizardKind::Child => {
                let ty = w.answers.first()?.split('\t').next()?;
                let file = child_file(&w.answers).0?;
                Some(match self.child_place(ty, file).ok()? {
                    (_, Some(i)) => self.place_after(i),
                    (path, None) if !path.exists() => {
                        let rel = self.ws.project().model.rel_path(&path);
                        Place {
                            text: format!("in {rel}, a new file"),
                            ..Default::default()
                        }
                    }
                    (path, None) => {
                        let rel = self.ws.project().model.rel_path(&path);
                        Spot::end(&self.ws, rel).place()
                    }
                })
            }
            // Once chosen, until it is asked for again.
            WizardKind::MoveMany | WizardKind::NewChapter => (w.answers.last())
                .filter(|a| *a == PLACE_OPT)
                .and_then(|_| w.place.as_deref().cloned()),
            _ => None,
        }
    }

    /// The place right after item `i`, with its file when the open document only lists it.
    fn place_after(&self, i: usize) -> Place {
        let it = self.ws.item(i);
        let said = (read_outline(&self.ws, &it.file).ok())
            .and_then(|o| o.place(&At::After(it.id.clone())))
            .unwrap_or_default();
        let elsewhere = self.perspective == Perspective::Document
            && self.doc.as_ref().is_some_and(|d| d.doc.file != it.file);
        let text = match said.text.is_empty() {
            // In a source file, which has no such places.
            true => format!("after {}", self.name_of(i)),
            false => said.text.clone(),
        };
        Place {
            text: match elsewhere {
                true => format!("{text} in {}", it.file),
                false => text,
            },
            ..said
        }
    }

    pub(super) fn name_of(&self, i: usize) -> String {
        self.ws.summary_ref(ItemRef::local(i)).name()
    }

    /// Refuse `file` for a new child of type `ty` at its own question, as `create` would at
    /// the end: outside the project, or where the type may not be.
    fn child_file_allowed(&self, ty: &str, file: &str) -> Result<()> {
        let model = &self.ws.project().model;
        let (path, _) = self.child_place(ty, file)?;
        if let Some(def) = model.item_type(ty) {
            tyr_core::api::moving::type_allowed_in(model, def, &path)?;
        }
        Ok(())
    }

    /// Where a new child of type `ty` goes in `file`: the file's path, and the focused item's
    /// last child of the type there, which it follows.
    fn child_place(&self, ty: &str, file: &str) -> Result<(std::path::PathBuf, Option<usize>)> {
        let model = &self.ws.project().model;
        if file.trim().is_empty() {
            anyhow::bail!("no file given");
        }
        let path =
            tyr_core::edit::project_path(model, &model.root, std::path::Path::new(file.trim()))?;
        tyr_core::edit::writable(model, &path)?;
        let last = (self.down.iter().rev())
            .filter(|e| e.item.is_local())
            .map(|e| e.item.item)
            .find(|&i| {
                let it = self.ws.item(i);
                it.item_type == ty && it.path == path
            });
        Ok((path, last))
    }

    pub(super) fn origin(&self, w: &Wizard) -> Option<usize> {
        self.ws.graph().by_id.get(&w.origin).copied()
    }

    /// Whether the item `w` started from is gone, which no answer mends; a new item after it
    /// has another place ([`App::beside_gone`]).
    pub(super) fn origin_gone(&self, w: &Wizard) -> bool {
        !w.name.is_empty() && w.kind != WizardKind::Sibling && self.origin(w).is_none()
    }

    /// Ask the next question, or run the wizard when all answers are in. It keeps its answers
    /// on an error: the question it is about is open with it, and the answers after that one
    /// are given again once it is answered.
    pub(super) fn advance(&mut self, mut w: Wizard) {
        let mut next = self.next_prompt(&w);
        // The question open is then no longer the one last answered.
        // Nor is a file or a place asked for before the next of them.
        let first = match &next {
            Ok(Some(Prompt::Pick(p))) => !p.places.is_empty(),
            _ => w.answers.last().is_some_and(|a| a == NEW_OPT),
        };
        let given_again = matches!(next, Ok(Some(_))) && !w.later.is_empty() && !first;
        if given_again {
            w.answers.append(&mut w.later);
            next = self.next_prompt(&w);
        }
        let e = match next {
            Ok(Some(p)) => {
                self.ask(&mut w, p);
                w.error = None;
                w.place = self.wizard_place(&w).map(Box::new);
                self.mode = Mode::Wizard(Box::new(w));
                return;
            }
            Ok(None) => {
                // What was written, when reading the project again after it failed: trying
                // again would write it twice.
                let mut wrote = None;
                let done = match &w.seen {
                    Some(seen) => self.locked(seen, |app, read| {
                        let msg = app.finish(&w, read)?;
                        wrote = Some(msg.clone());
                        Ok(msg)
                    }),
                    None => Err(anyhow::anyhow!(
                        "nothing was shown to write: nothing written"
                    )),
                };
                match (done, wrote) {
                    (Ok(msg), _) => {
                        self.status = self.after_write(msg);
                        return;
                    }
                    (Err(e), Some(msg)) => {
                        self.status = self.after_write(format!("{msg} · error: {e:#}"));
                        return;
                    }
                    (Err(e), None) if e.is::<Already>() => {
                        self.status = self.after_write(format!("{e:#}"));
                        return;
                    }
                    (Err(e), None) => e,
                }
            }
            Err(e) => e,
        };
        let e = match self.origin_gone(&w) {
            true => Stop(format!("{} is gone: nothing written", w.name)).into(),
            false => match self.chapter_gone(&w) {
                Some(why) => Stop(why).into(),
                None => match self.beside_lost(&w) {
                    Some(why) => Stop(why).into(),
                    None => self.beside_gone(&mut w).map_or(e, anyhow::Error::msg),
                },
            },
        };
        // Read again: the write may have found the document changed.
        // A new file chosen for a move stays one: what is there by now was not chosen.
        if let Some(s) = &mut w.spot
            && (s.outline.is_some() || !matches!(w.kind, WizardKind::Move | WizardKind::MoveMany))
        {
            s.read_again(&self.ws);
        }
        if let Some(c) = &mut w.chapter {
            c.read_again(&self.ws);
        }
        let asked = match w.kind {
            _ if e.is::<Stop>() => false,
            WizardKind::Like => self.ask_like_again(&mut w, &e),
            // What would change is looked at anew.
            _ if w.kind.shows_first() => self.ask_many_again(&mut w, &e),
            // What goes by now is read first: on No again.
            WizardKind::TurnBack => {
                let asked = self.ask_again(&mut w, &e);
                if let Prompt::Pick(p) = &mut w.prompt {
                    p.selected = 0;
                }
                asked
            }
            // Gone, or its row is an entry of its own now, which `space d` takes out.
            WizardKind::RemoveList if self.list_to_remove(&w).is_none() => false,
            _ => self.ask_again(&mut w, &e),
        };
        if asked {
            w.place = self.wizard_place(&w).map(Box::new);
            self.mode = Mode::Wizard(Box::new(w));
            self.status = self.after_write(String::new());
        } else {
            let kept = self
                .like_left(&w)
                .map_or(String::new(), |k| format!("; {k}"));
            self.status = self.after_write(format!("error: {e:#}{kept}"));
        }
    }

    /// Open the question that `e` is about again: the first whose answer is refused now (a
    /// key taken since it was suggested), else the last. It is asked of the project as it is
    /// now, with what was answered in it, or for a taken key the next free one. False when
    /// nothing was answered.
    pub(super) fn ask_again(&self, w: &mut Wizard, e: &anyhow::Error) -> bool {
        if w.answers.is_empty() {
            return false;
        }
        let mut early = w.clone();
        let refused = (1..=w.answers.len()).find_map(|n| {
            early.answers = w.answers[..n].to_vec();
            let e = self.next_prompt(&early).err()?;
            Some((n, e))
        });
        let e = match &refused {
            Some((n, early)) => {
                let mut later = w.answers.split_off(*n);
                // A value is the answer for its field only, and what follows a file in a move
                // leads to a place in that file.
                if !matches!(w.kind, WizardKind::SetField | WizardKind::Move) {
                    later.append(&mut w.later);
                    // A place is one of the file answered before it, never of another: it is
                    // asked for again.
                    if later.first().is_some_and(|a| a == PLACE_OPT) {
                        later.remove(0);
                    }
                    w.later = later;
                }
                early
            }
            None => e,
        };
        let answer = w.answers.pop().unwrap_or_default();
        // What was typed to find it, where that question is still the one open.
        let typed = match &w.prompt {
            Prompt::Pick(p) if p.answer().as_ref() == Some(&answer) => p.input.clone(),
            _ => String::new(),
        };
        self.reopen(w, &answer);
        if let Prompt::Pick(p) = &mut w.prompt
            && p.checked.is_none()
        {
            if !typed.is_empty() && p.input.is_empty() {
                p.input = typed;
                p.refilter();
                match answer == PLACE_OPT {
                    true => super::many::choose_place(p, w.spot.as_ref()),
                    false => p.choose(&answer),
                }
            }
            // Not offered any more: nothing else is chosen in its place, but for items of a
            // text, whose rows are listed anew under the reason.
            let listed = answer.starts_with(super::itemize::MAKE) && super::seen::lists_items(p);
            p.unchosen |= !listed && p.answer().as_ref() != Some(&answer);
        }
        if let (Prompt::Input(i), Some(Taken { free, .. })) =
            (&mut w.prompt, e.downcast_ref::<Taken>())
        {
            i.value = free.clone();
        }
        w.error = Some(format!("{e:#}"));
        true
    }

    /// Refuse `answer` for field `f` of a new item of type `ty` as `create` would; a taken
    /// key with the next free one.
    pub(super) fn check_answer(
        &self,
        ty: &str,
        f: &tyr_core::model::FieldDef,
        answer: &str,
    ) -> Result<()> {
        // Left empty where the model allows it: no key.
        if answer.is_empty() && !f.required {
            return Ok(());
        }
        create::check_field(&self.ws, ty, &format!("{}={answer}", f.name)).map_err(|e| {
            let def = self.ws.project().model.item_type(ty);
            let free = (!def.is_some_and(|d| create::key::may_name_code(d, f)))
                .then(|| create::key::free_instead(self.ws.project(), &f.name, answer, &[]))
                .flatten();
            match free {
                Some(free) if e.kind == tyr_core::ErrorKind::Conflict => Taken {
                    message: e.message,
                    free,
                }
                .into(),
                _ => e.into(),
            }
        })
    }

    /// What the question of field `f` says it takes, and that a key may be left out.
    pub(super) fn key_hint(f: &tyr_core::model::FieldDef) -> String {
        match f.required {
            true => f.kind.describe(),
            false => format!("{} · empty: no key", f.kind.describe()),
        }
    }

    /// The answers for a list or `table` by a query: the project whose items are asked for
    /// (empty: this one; asked only where the model lists others), the table's columns, which
    /// are that project's, and the rest.
    fn query_answers<'a>(
        &self,
        table: bool,
        a: &'a [String],
    ) -> (Option<&'a String>, Option<&'a String>, &'a [String]) {
        let (project, a) = match a.split_first() {
            Some((p, rest)) if !self.ws.project().model.externals.is_empty() => (Some(p), rest),
            _ => (None, a),
        };
        match a.split_first() {
            Some((c, rest)) if table => (project, Some(c), rest),
            _ => (project, None, a),
        }
    }

    pub(super) fn next_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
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
                        let why = |i: usize| {
                            if i == from {
                                return tyr_core::api::find::is_itself(&self.name_of(i));
                            }
                            self.no_link(i, ft)
                        };
                        let title = format!("Link {} to", self.name_of(from));
                        let mut p = self.item_picker(&title, Some(&targets), &external, &why);
                        (p.typed.by_name, p.unchosen) = (true, true);
                        Ok(Some(Prompt::Pick(p)))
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
                                .map(|n| Opt::new(n.to_string(), n.to_string()))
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
                    let why = |i: usize| {
                        let (name, it) = (self.name_of(i), self.name_of(from));
                        format!("the text of {it} does not mention {name} just once")
                    };
                    let title = "Refer to the item it mentions";
                    let mut p = self.item_picker(title, Some(&local), &external, &why);
                    (p.typed.by_name, p.unchosen) = (true, true);
                    Ok(Some(Prompt::Pick(p)))
                } else {
                    let local: Vec<usize> = (0..items.len()).filter(|&i| i != from).collect();
                    let why = |i: usize| tyr_core::api::find::is_itself(&self.name_of(i));
                    let mut p = self.item_picker("List the item", Some(&local), &all, &why);
                    (p.typed.by_name, p.unchosen) = (true, true);
                    Ok(Some(Prompt::Pick(p)))
                }
            }
            WizardKind::RefMention | WizardKind::RefList => Ok(None),
            WizardKind::Move => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                match a.last() {
                    Some(a) if a == PLACE_OPT => Ok(None),
                    _ => self.move_prompt(w, &[from]).map(Some),
                }
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                let table = w.kind == WizardKind::RefTable;
                let (project, columns, a) = self.query_answers(table, a);
                let other = project.filter(|p| !p.is_empty()).map(String::as_str);
                let snap = self.ws.snapshot();
                let world = snap.world();
                let asked = other.and_then(|p| world.member(world.index_of(p)?));
                if let (Some(p), None) = (other, asked) {
                    anyhow::bail!("project {p} is not available (see `tyr projects`)");
                }
                if let Some(c) = columns
                    && let Some(why) =
                        tyr_core::refs::columns_refused(&world, &[other], &columns_of(c))
                {
                    anyhow::bail!("{why}");
                }
                // The example names a type that the model asked has.
                let asked = asked.map_or(model, |m| &m.project.model);
                let first = asked.items.first();
                let example = first.map_or("sw_req", |t| t.name.as_str());
                let query = Prompt::Input(Input {
                    title: match other {
                        Some(p) => format!("Items of {p} where"),
                        None => "Items where".into(),
                    },
                    hint: format!("a CEL query, as `tyr list -q` takes it: type == \"{example}\""),
                    value: String::new(),
                });
                let found = match a.first() {
                    Some(q) => {
                        let host = self.origin(w);
                        tyr_core::api::reference::query_finds(&self.ws, host, other, q.trim())?
                    }
                    None => 0,
                };
                if let Some(l) = a.get(2) {
                    limit_of(l)?;
                }
                Ok(match a.len() {
                    0 if project.is_none() && !model.externals.is_empty() => {
                        let own = model.id.as_deref().unwrap_or_default();
                        let mut all = vec![Opt::new(format!("this project {own}").trim_end(), "")];
                        all.extend(model.externals.iter().map(|x| Opt::new(&x.id, &x.id)));
                        let mut p = Picker::new("Items of", all);
                        // The one that the item's queries ask already.
                        let likely = self.origin(w).and_then(|i| {
                            tyr_core::refs::likely_project(self.ws.project(), Some(i), "")
                        });
                        p.choose(likely.unwrap_or_default());
                        Some(Prompt::Pick(p))
                    }
                    0 if table && columns.is_none() => Some(Prompt::Input(Input {
                        title: match other {
                            Some(p) => format!("Table columns for items of {p}"),
                            None => "Table columns".into(),
                        },
                        hint: format!(
                            "separated by commas: fields{}, or {}",
                            some_fields(asked),
                            tyr_core::api::list::TABLE_COLUMNS.join(", ")
                        ),
                        value: "key, title".into(),
                    })),
                    0 => Some(query),
                    1 => Some(Prompt::Pick(Picker::new(
                        format!("Order of the {} it finds", counted(found, "item")),
                        vec![Opt::new("in file order", "file"), Opt::new("by key", "key")],
                    ))),
                    2 => Some(Prompt::Input(Input {
                        title: format!("Limit of the {} it finds", counted(found, "item")),
                        hint: "a number of items · empty: all".into(),
                        value: String::new(),
                    })),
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
                let opt = |label: String, value: &str| Opt::new(label, value.to_string());
                match a.len() {
                    0 => {
                        // The names in a column as wide as the widest, within 14..24.
                        let names: Vec<String> =
                            def.fields.iter().map(|f| self.name_shown(f)).collect();
                        let w = (names.iter().map(|n| n.chars().count()).max())
                            .unwrap_or(0)
                            .clamp(14, 24);
                        Ok(Some(Prompt::Pick(Picker::new(
                            format!("Set a field of {name}"),
                            def.fields
                                .iter()
                                .zip(&names)
                                .map(|(f, shown)| {
                                    if f.derive.is_some() {
                                        // Computed: choosing it says what to set instead.
                                        return opt(format!("{shown:<w$} (derived)"), &f.name)
                                            .written(shown, &f.name);
                                    }
                                    let now = current(&f.name).map_or_else(
                                        || "(not set)".into(),
                                        |v| crate::render::first_line_of(&self.values_shown(f, &v)),
                                    );
                                    let req = if f.required { "  required" } else { "" };
                                    let long = if f.kind.is_long() {
                                        "  (in your editor)"
                                    } else {
                                        ""
                                    };
                                    opt(format!("{shown:<w$} {now}{req}{long}"), &f.name)
                                        .written(shown, &f.name)
                                })
                                .collect(),
                        ))))
                    }
                    1 => {
                        let f = def
                            .field(&a[0])
                            .ok_or_else(|| anyhow::anyhow!("no field {}", a[0]))?;
                        tyr_core::derive::refuse_write(f)?;
                        let now = current(&f.name);
                        let shown = self.name_shown(f);
                        let now_shown = now.as_deref().map(|v| self.values_shown(f, v));
                        let title = format!(
                            "{shown} of {name}: {} → ?",
                            now_shown.as_deref().unwrap_or("(not set)")
                        );
                        let remove = (!f.required && now.is_some())
                            .then(|| opt("(remove the field)".into(), ""));
                        if f.multiple {
                            let values = f.values(now.as_deref().unwrap_or("")).unwrap_or_default();
                            return Ok(Some(match &f.kind {
                                FieldKind::Enum(all) => Prompt::Pick(Picker::checklist(
                                    format!(
                                        "{shown} of {name}: {}  (space ticks, enter sets)",
                                        now_shown.as_deref().unwrap_or("(not set)")
                                    ),
                                    all.iter().map(|v| self.value_opt(f, v, "")).collect(),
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
                        let mark = |v: &str| {
                            if now.as_deref() == Some(v) {
                                "  (now)"
                            } else {
                                ""
                            }
                        };
                        // On the value it has, so that Enter alone changes nothing.
                        let pick = |values: &[String]| {
                            let opts = (values.iter())
                                .map(|v| self.value_opt(f, v, mark(v)))
                                .chain(remove)
                                .collect();
                            let mut p = unchosen(title.clone(), opts);
                            if let Some(v) = now.as_deref().filter(|v| !v.is_empty()) {
                                p.choose(v);
                            }
                            Prompt::Pick(p)
                        };
                        Ok(Some(match &f.kind {
                            FieldKind::Enum(values) => pick(values),
                            FieldKind::Bool => pick(&["true".to_string(), "false".to_string()]),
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
                    let name = tyr_core::graph::key_or_short(self.ws.project(), it);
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
                                    let gone = obsolete_mark(self.ws.item_ref(r));
                                    format!("{} {}{gone}", s.key.unwrap_or(s.short_id), s.title)
                                }
                                Err(_) => format!("{} (not found)", l.target),
                            };
                            let label = format!("{} → {target}", l.link_type);
                            Opt::new(label, format!("{}\t{reference}", l.link_type))
                        })
                        .collect();
                    return Ok(Some(Prompt::Pick(unchosen(
                        format!("Remove which link of {name}?"),
                        options,
                    ))));
                }
                Ok(None)
            }
            WizardKind::MoveChapter => self.chapter_prompt(w),
            WizardKind::NewChapter => self.new_chapter_prompt(w),
            WizardKind::Rename => self.rename_prompt(w),
            WizardKind::Title => self.title_prompt(w),
            WizardKind::Delete => self.delete_prompt(w),
            WizardKind::TurnBack => self.turn_back_prompt(w),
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
                        vec![Opt::new(label, "yes")],
                    ))));
                }
                Ok(None)
            }
            WizardKind::SetMany
            | WizardKind::LinkMany
            | WizardKind::MoveMany
            | WizardKind::Point
            | WizardKind::PointMany
            | WizardKind::UnlinkMany => self.many_prompt(w),
            WizardKind::FromText => self.text_items_prompt(w),
            WizardKind::Like => self.like_prompt(w),
            WizardKind::Under => Ok(match self.under_step(w)? {
                Step::Ask(p) => Some(*p),
                Step::Make(_) => None,
            }),
            WizardKind::RemoveList => {
                if !a.is_empty() {
                    return Ok(None);
                }
                let shown = (self.list_to_remove(w))
                    .ok_or_else(|| anyhow::anyhow!("the document no longer shows it"))?;
                let kind = shown.kind();
                let label = format!("yes, {}", tyr_core::refs::removal(kind, shown.written));
                Ok(Some(Prompt::Pick(Picker::new(
                    format!(
                        "Remove the {kind} on line {} of {}?",
                        shown.line, shown.file
                    ),
                    vec![Opt::new(label, "yes")],
                ))))
            }
            WizardKind::Child | WizardKind::Sibling => {
                // answers: [choice, file, place, title, field values...] for Child,
                //          [place, title, field values..., links...] for Sibling;
                // the place only in a source file.
                let mut new = ForNew::default();
                let (item_type, base, file) = match w.kind {
                    WizardKind::Sibling => {
                        let b =
                            (w.beside.as_ref()).ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        let file = match self.origin(w) {
                            Some(i) => self.ws.item(i).file.clone(),
                            None => b.file().to_string(),
                        };
                        new.after = Some(w.origin.clone());
                        (b.item_type.clone(), 0, file)
                    }
                    _ => {
                        if a.is_empty() {
                            let choices = self.child_choices(w);
                            if choices.is_empty() {
                                anyhow::bail!("the model allows no item type to link to this one");
                            }
                            return Ok(Some(Prompt::Pick(Picker::new(
                                match self.origin(w) {
                                    Some(o) => {
                                        format!("New item downstream of {}", self.name_of(o))
                                    }
                                    None => "New item".into(),
                                },
                                choices,
                            ))));
                        }
                        let ty = a[0].split('\t').next().unwrap_or("").to_string();
                        if a.len() == 1
                            && let Some(p) = self.new_item_file_picker(
                                &ty,
                                self.origin(w),
                                &self.likely_files(w, &ty),
                            )
                        {
                            return Ok(Some(Prompt::Pick(p)));
                        }
                        let (file, base) = child_file(a);
                        let Some(file) = file else {
                            let paths = model.item_type(&ty).map_or(&[][..], |d| &d.paths);
                            return Ok(Some(Prompt::Input(Input {
                                title: format!("New {ty}: another file"),
                                hint: match paths {
                                    [] => "its path in the project, such as reqs/lamp.md".into(),
                                    some => format!(
                                        "its path in the project (allowed: {})",
                                        some.join(", ")
                                    ),
                                },
                                value: String::new(),
                            })));
                        };
                        if a.len() == base {
                            self.child_file_allowed(&ty, file)?;
                        }
                        if w.placed().is_none() {
                            self.as_answered(w, file)?;
                        }
                        let path = self.child_place(&ty, file)?.0;
                        let file = model.rel_path(&path);
                        new.down = self.origin(w).map(|_| w.origin.clone());
                        (ty, base, file)
                    }
                };
                new.item_type.clone_from(&item_type);
                if a.len() == base
                    && let Some(p) = self.new_item_places(&file, &new)?
                {
                    return Ok(Some(Prompt::Pick(p)));
                }
                if let Some(spot) = w.placed() {
                    self.still_offered(spot)?;
                }
                let base = base + usize::from(w.placed().is_some());
                let def = model
                    .item_type(&item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type {item_type}"))?;
                if a.len() == base {
                    return Ok(Some(Prompt::Input(Input {
                        title: format!("New {}: title", def.name),
                        hint: title_hint(),
                        value: String::new(),
                    })));
                }
                let asked = def.asked_fields();
                let k = a.len() - base - 1;
                // The field answered last: refused at its own question, a taken key above all.
                if let Some(f) = k.checked_sub(1).and_then(|k| asked.get(k)) {
                    self.check_answer(&def.name, f, &a[a.len() - 1])?;
                }
                if let Some(f) = asked.get(k) {
                    let at = match w.kind {
                        WizardKind::Sibling => KeyAt {
                            beside: self.origin(w),
                            file: w.spot.as_ref().map(|s| s.file.clone()),
                            ..Default::default()
                        },
                        _ => {
                            let file = child_file(a).0.unwrap_or_default();
                            KeyAt {
                                upstream: self.origin(w),
                                file: Some(model.rel_path(&self.child_place(&def.name, file)?.0)),
                                ..Default::default()
                            }
                        }
                    };
                    return Ok(Some(self.field_prompt(&def.name, f, &at)));
                }
                if let Some(b) = &w.beside {
                    let links = Links {
                        item_type: &def.name,
                        near: &[],
                        after: Some((&w.name, &b.links)),
                        may_wait: true,
                    };
                    let given = &a[base + 1 + asked.len()..];
                    let has = |name: &String| b.links.iter().any(|(l, _)| l == name);
                    if let Some(p) = self.next_link(&links, given, has) {
                        return Ok(Some(Prompt::Pick(p)));
                    }
                }
                Ok(None)
            }
        }
    }

    /// The question for the first link a new item is asked for that `given` does not answer:
    /// those its type must have, and the others that `also` names. It gets none that was not
    /// answered.
    pub(super) fn next_link(
        &self,
        links: &Links,
        given: &[String],
        also: impl Fn(&String) -> bool,
    ) -> Option<Picker> {
        let model = &self.ws.project().model;
        // Rules of one name are one link type, reaching the types of all.
        let mut rules: Vec<LinkRule> = Vec::new();
        for l in model
            .links
            .iter()
            .filter(|l| l.allows_from(links.item_type))
        {
            let Some(one) = rules.iter_mut().find(|r| r.name == l.name) else {
                rules.push(l.clone());
                continue;
            };
            let any = || model.items.iter().map(|t| t.name.clone()).collect();
            let mut to = l.to.clone();
            match (one.to.is_empty(), to.is_empty()) {
                (true, false) => one.to = any(),
                (false, true) => to = any(),
                _ => {}
            }
            one.to.append(&mut to);
            one.require_outgoing = one.require_outgoing.or(l.require_outgoing);
        }
        let mut open = rules.iter().filter(|l| {
            let answers = |a: &String| a.split_once('=').is_some_and(|(n, _)| n == l.name);
            (l.require_outgoing.is_some() || also(&l.name)) && !given.iter().any(answers)
        });
        open.find_map(|l| {
            let mut p = self.link_prompt(l, links)?;
            p.title = format!("New {}: {} link", links.item_type, l.name);
            p.typed.link = l.name.clone();
            Some(p)
        })
    }

    /// The question for field `f` of a new item of type `ty` that goes `at`: a list of its
    /// values, or what is typed, a unique one filled in with the next free value.
    pub(super) fn field_prompt(
        &self,
        ty: &str,
        f: &tyr_core::model::FieldDef,
        at: &KeyAt,
    ) -> Prompt {
        let title = format!("New {ty}: {}", self.name_shown(f));
        let opts = |values: &[String]| values.iter().map(|v| self.value_opt(f, v, "")).collect();
        match &f.kind {
            FieldKind::Enum(values) if f.multiple => Prompt::Pick(Picker::checklist(
                format!("{title}  (space ticks, enter sets)"),
                opts(values),
                &[],
            )),
            FieldKind::Enum(values) => Prompt::Pick(unchosen(title, opts(values))),
            FieldKind::Bool => Prompt::Pick(unchosen(
                title,
                opts(&["true".to_string(), "false".to_string()]),
            )),
            _ => Prompt::Input(Input {
                title,
                hint: Self::key_hint(f),
                value: match f.unique {
                    true => create::suggest_key(&self.ws, ty, &f.name, at).unwrap_or_default(),
                    false => String::new(),
                },
            }),
        }
    }

    /// Options for a new child, the likeliest first ([`downstream::ways`]): (item type, link,
    /// which side writes the link).
    /// Value: "type\tlink\tup" (new item links to the focused one) or "type\tlink\tdown"
    /// (the focused item links to the new one).
    fn child_choices(&self, w: &Wizard) -> Vec<Opt> {
        let model = &self.ws.project().model;
        let Some(o) = self.origin(w) else {
            // No focus (empty project): any type, no link.
            return model
                .items
                .iter()
                .map(|t| Opt {
                    aside: String::new(),
                    names: Vec::new(),
                    label: t.name.clone(),
                    search: t.name.clone(),
                    value: format!("{}\t\t", t.name),
                })
                .collect();
        };
        (downstream::ways(&self.ws, o).into_iter())
            .map(|w| {
                let (link, side) = match w.down {
                    false => (format!("—{}→", w.link), "up"),
                    true => (format!("←{}—", w.link), "down"),
                };
                Opt {
                    aside: String::new(),
                    names: Vec::new(),
                    label: format!("{}  {link}  this", w.item_type),
                    search: format!("{} {}", w.item_type, w.link),
                    value: format!("{}\t{}\t{side}", w.item_type, w.link),
                }
            })
            .collect()
    }

    /// The files for a new child of type `ty`, the likeliest first ([`downstream::files`]);
    /// where none holds the type yet, the focused item's own if the type may be there.
    fn likely_files(&self, w: &Wizard, ty: &str) -> Vec<String> {
        let o = self.origin(w);
        let files = downstream::files(&self.ws, ty, o);
        let Some(o) = o.filter(|_| files.is_empty()) else {
            return files;
        };
        let it = self.ws.item(o);
        let def = self.ws.project().model.item_type(ty);
        def.filter(|d| d.allows_file_type(&it.file_type) && d.allows_path(&it.file))
            .map(|_| it.file.clone())
            .into_iter()
            .collect()
    }

    /// Make the change `w` asked for, what it showed still being so; `read`: the hashes of
    /// what it showed, where the operation compares them.
    fn finish(&mut self, w: &Wizard, read: Vec<String>) -> Result<String> {
        let a = &w.answers;
        match w.kind {
            WizardKind::SetField => {
                let r = set::run_one(
                    &mut self.ws,
                    &set::SetOne {
                        item: w.origin.clone(),
                        fields: vec![format!("{}={}", a[0], a[1])],
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                return Ok(match r.changed.first() {
                    None => format!("{} unchanged", a[0]),
                    Some(c) => {
                        let said = format!(
                            "{} {}: {} → {}{}",
                            r.item.key.as_deref().unwrap_or(&r.item.short_id),
                            c.name,
                            c.old.as_deref().unwrap_or("(not set)"),
                            c.new.as_deref().unwrap_or("(removed)"),
                            r.names.as_ref().map(key_named).unwrap_or_default()
                        );
                        with_still(with_findings(said, &r.findings), r.still.as_ref())
                    }
                });
            }
            WizardKind::Unlink => {
                let (lt, to) = a[0].split_once('\t').unwrap_or(("", &a[0]));
                let r = link::unlink(
                    &self.ws,
                    &LinkOne {
                        from: w.origin.clone(),
                        link_type: (!lt.is_empty()).then(|| lt.to_string()),
                        to: to.to_string(),
                        quiet: false,
                        unreviewed: false,
                        expected: None,
                        read: None,
                    },
                )?;
                self.reload_written()?;
                let said = format!(
                    "removed {} {}",
                    r.link_types.join(","),
                    r.to.key.unwrap_or(r.to.short_id)
                );
                let said = with_findings(said, &r.findings);
                return Ok(with_still(said, r.still.as_ref()));
            }
            WizardKind::Move => return self.make_move(w),
            WizardKind::SetMany
            | WizardKind::LinkMany
            | WizardKind::MoveMany
            | WizardKind::Point
            | WizardKind::PointMany
            | WizardKind::UnlinkMany => {
                return self.make_many(w, read);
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
            WizardKind::MoveChapter => return self.make_chapter(w, read),
            WizardKind::NewChapter => return self.make_new_chapter(w),
            WizardKind::Rename => return self.make_rename(w),
            WizardKind::Title => return self.set_title(w),
            WizardKind::Delete => return self.delete_item(w, read),
            WizardKind::TurnBack if a[0] == "yes" => return self.turned_back(&w.origin, read),
            WizardKind::TurnBack => return Ok("cancelled: nothing written".into()),
            WizardKind::RemoveList => {
                let Some(Seen::Value(Value {
                    what: What::List(shown),
                    ..
                })) = &w.seen
                else {
                    anyhow::bail!("nothing was shown to remove");
                };
                return self.remove_shown(&w.origin, shown);
            }
            WizardKind::FromText => return self.make_from_text(w, read),
            WizardKind::Under => return self.make_under(w),
            WizardKind::Like => return self.make_like(w, read),
            WizardKind::ImpactBase => {
                let base = Some(a[0].trim().to_string()).filter(|b| !b.is_empty());
                let name = base.clone().unwrap_or_else(|| "the last commit".into());
                return Ok(format!("{} {name}", self.set_impact_base(base)?));
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                let table = w.kind == WizardKind::RefTable;
                let (project, columns, a) = self.query_answers(table, a);
                let project = project.filter(|p| !p.is_empty()).cloned();
                let limit = limit_of(&a[2])?;
                let host = self.origin(w);
                let all = tyr_core::api::reference::query_finds(
                    &self.ws,
                    host,
                    project.as_deref(),
                    a[0].trim(),
                );
                let r = tyr_core::api::reference::run(
                    &mut self.ws,
                    &tyr_core::api::reference::RefArgs {
                        from: w.origin.clone(),
                        query: Some(a[0].trim().to_string()),
                        // The order of the files is a list's own.
                        sort: Some(a[1].clone()).filter(|s| s != "file"),
                        limit,
                        query_project: project,
                        columns: columns.cloned().into_iter().collect(),
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                let found = r.query.map_or(0, |q| q.found);
                let first = if all.is_ok_and(|n| n > found) {
                    "first "
                } else {
                    ""
                };
                // A table is always new; a list may be one the item already has.
                let said = with_findings(
                    format!(
                        "{} the {first}{found} item{} the query finds at {}:{}",
                        if table { "wrote a table of" } else { "listed" },
                        if found == 1 { "" } else { "s" },
                        r.file,
                        r.line
                    ),
                    &r.findings,
                );
                return Ok(with_still(said, r.still.as_ref()));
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
                return Ok(with_still(
                    with_findings(done, &r.findings),
                    r.still.as_ref(),
                ));
            }
            _ => {}
        }
        let model = &self.ws.project().model;
        match w.kind {
            WizardKind::Link => {
                let args = LinkOne {
                    from: w.origin.clone(),
                    link_type: a.get(1).cloned(),
                    to: a[0].clone(),
                    quiet: false,
                    unreviewed: false,
                    expected: None,
                    read: Some(w.read_of(&a[0])),
                };
                let r = link::link(&self.ws, &args)?;
                self.reload_written()?;
                let mut findings = r.findings;
                let waits = said_first(r.to_review.as_deref(), &mut findings);
                Ok(with_findings(
                    format!(
                        "{} {} {}{waits}",
                        if r.changed {
                            "linked"
                        } else {
                            "already linked:"
                        },
                        r.link_types.join(","),
                        r.to.key.unwrap_or(r.to.short_id)
                    ),
                    &findings,
                ))
            }
            WizardKind::SetField
            | WizardKind::SetMany
            | WizardKind::LinkMany
            | WizardKind::MoveMany
            | WizardKind::Point
            | WizardKind::PointMany
            | WizardKind::UnlinkMany
            | WizardKind::Unlink
            | WizardKind::Obsolete
            | WizardKind::Title
            | WizardKind::Delete
            | WizardKind::TurnBack
            | WizardKind::ImpactBase
            | WizardKind::RefMention
            | WizardKind::RefList
            | WizardKind::RefQuery
            | WizardKind::RefTable
            | WizardKind::Move
            | WizardKind::MoveChapter
            | WizardKind::NewChapter
            | WizardKind::Rename
            | WizardKind::RemoveList
            | WizardKind::Under
            | WizardKind::Like
            | WizardKind::FromText => {
                unreachable!("handled above")
            }
            WizardKind::Child | WizardKind::Sibling => {
                let mut args = CreateArgs::default();
                let mut link_down: Option<String> = None;
                let base = match w.kind {
                    WizardKind::Sibling => {
                        let gone = || anyhow::anyhow!("item not found");
                        // As the item is now; gone, as it was, at the place then said.
                        let now = self.origin(w).map(|i| self.beside(i));
                        let b = (now.as_ref()).or(w.beside.as_deref()).ok_or_else(gone)?;
                        args.item_type = b.item_type.clone();
                        match (&now, &w.spot) {
                            _ if w.placed().is_some() => {}
                            (Some(_), _) => args.after = Some(w.origin.clone()),
                            (None, Some(spot)) => {
                                self.not_gone(spot, "written")?;
                                let at = spot.args(&self.ws)?;
                                args.file = Some(PathBuf::from(&spot.file));
                                (args.under, args.first, args.line) = (at.under, at.first, at.line);
                            }
                            (None, None) => return Err(gone()),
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
                        // Next to the last child of this type when it is in the same file.
                        let (file, base) = child_file(a);
                        let file = file.unwrap_or_default();
                        if w.placed().is_none() {
                            self.as_answered(w, file)?;
                        }
                        match self.child_place(&args.item_type, file)? {
                            (_, Some(i)) => args.after = Some(self.ws.item(i).id.clone()),
                            (path, None) => args.file = Some(path),
                        }
                        base
                    }
                };
                let base = base + usize::from(w.placed().is_some());
                let def = model
                    .item_type(&args.item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type"))?;
                let title = a.get(base).cloned().unwrap_or_default();
                args.title = (!title.is_empty()).then_some(title);
                for (f, v) in (def.asked_fields().iter()).zip(a.iter().skip(base + 1)) {
                    if f.required || !v.is_empty() {
                        args.fields.push(format!("{}={v}", f.name));
                    }
                }
                if w.beside.is_some() {
                    let given = a.iter().skip(base + 1 + def.asked_fields().len());
                    args.link
                        .extend(given.filter(|l| !l.ends_with('=')).cloned());
                }
                if let Some(spot) = w.placed() {
                    self.put_at(&mut args, spot)?;
                }
                args.links_read = w.links_read(&args.link);
                let r = create::run(&self.ws, &args)?;
                // The item is written: an error from here on is said beside it, not asked
                // about, since answering again would write it twice.
                let read = self.after_create(w, &r, link_down);
                Ok(created(&r, read))
            }
        }
    }

    /// After the write of a new item: the link `down` from the focused item to it, if that
    /// is the item that writes it, and the project read again with the new item focused.
    /// What `check` finds in them.
    pub(in crate::tui) fn after_create(
        &mut self,
        w: &Wizard,
        r: &create::CreateResult,
        down: Option<String>,
    ) -> Result<Vec<String>> {
        let mut findings = r.findings.clone();
        let mut linked = Ok(());
        if let Some(lt) = down {
            self.ws.refresh_written()?;
            // The item just made of the answers.
            let item = (self.ws.resolve(&r.id).ok()).map(|i| self.ws.item(i));
            let made = item.map(|it| it.hash());
            // Without a text yet there is nothing to have reviewed.
            let bare = item.is_some_and(|it| {
                let model = &self.ws.project().model;
                let md = (model.file_type(&it.file_type)).is_some_and(|f| f.is_markdown());
                let fields = (it.raw_fields.iter())
                    .map(|f| (f.name.clone(), f.value.clone()))
                    .collect();
                model.item_type(&it.item_type).is_some_and(|def| {
                    tyr_core::template::is_placeholder(def, md, &it.title, &fields, &it.data)
                })
            });
            let l = link::link(
                &self.ws,
                &LinkOne {
                    from: w.origin.clone(),
                    link_type: Some(lt),
                    to: r.id.clone(),
                    quiet: false,
                    unreviewed: bare,
                    expected: None,
                    read: made,
                },
            );
            match l {
                Ok(l) => {
                    if bare && let Some(why) = tyr_core::review::Unread::NoText.words() {
                        findings.insert(0, format!("{} to it, {why}", l.link_types.join(",")));
                    }
                    for f in l.findings {
                        if !findings.contains(&f) {
                            findings.push(f);
                        }
                    }
                }
                Err(e) => linked = Err(e),
            }
        }
        self.reload_written()?;
        self.focus_id(&r.id, true);
        linked?;
        Ok(findings)
    }

    /// A field's name as pickers show it: in plain words, or as written with text as
    /// written (`v`; ADR 0037).
    pub(super) fn name_shown(&self, f: &tyr_core::model::FieldDef) -> String {
        match self.rendered {
            true => f.shown_name(&self.ws.project().model.display).into_owned(),
            false => f.name.clone(),
        }
    }

    /// The value `raw` (a multiple field's values separated by commas) of field `f` as
    /// pickers show it.
    pub(super) fn values_shown(&self, f: &tyr_core::model::FieldDef, raw: &str) -> String {
        if !self.rendered || !matches!(f.kind, FieldKind::Enum(_) | FieldKind::Bool) {
            return raw.to_string();
        }
        let d = &self.ws.project().model.display;
        let one = |v: &str| f.shown_value(d, &serde_json::Value::String(v.into()));
        match f.multiple {
            true => (f.values(raw).unwrap_or_default().iter())
                .map(|v| one(v))
                .collect::<Vec<_>>()
                .join(", "),
            false => one(raw),
        }
    }

    /// An option for the value `v` of field `f`: shown in plain words, `mark` after it,
    /// found by either text and answering `v` as written.
    pub(super) fn value_opt(&self, f: &tyr_core::model::FieldDef, v: &str, mark: &str) -> Opt {
        let shown = self.values_shown(f, v);
        let o = Opt::new(shown.clone(), v.to_string()).written(&shown, v);
        // The mark after the written value, else after the label.
        match o.aside.is_empty() {
            true => Opt::new(format!("{shown}{mark}"), v.to_string()),
            false => Opt {
                aside: format!("{}{mark}", o.aside),
                ..o
            },
        }
    }
}

/// The file among the answers for a new child, None before it is given, and how many answers
/// come before the title: a file that was not listed is typed after [`NEW_OPT`].
fn child_file(answers: &[String]) -> (Option<&str>, usize) {
    match answers.get(1).map(String::as_str) {
        Some(NEW_OPT) => (answers.get(2).map(String::as_str), 3),
        file => (file, 2),
    }
}

/// The columns typed for a table.
fn columns_of(typed: &str) -> Vec<String> {
    (typed.split(',').map(str::trim))
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect()
}

/// ` (site, status, grade, …)`: the first fields of `model` that a table may show, as an example;
/// nothing where it has none.
fn some_fields(model: &tyr_core::model::Model) -> String {
    let mut names: Vec<&str> = Vec::new();
    for f in model.items.iter().flat_map(|t| &t.fields) {
        let name = f.name.as_str();
        if !names.contains(&name) && !tyr_core::api::list::TABLE_COLUMNS.contains(&name) {
            names.push(name);
        }
    }
    let more = if names.len() > 3 { ", …" } else { "" };
    names.truncate(3);
    match names.is_empty() {
        true => String::new(),
        false => format!(" ({}{more})", names.join(", ")),
    }
}

/// The limit typed for a list or table; empty: none.
fn limit_of(typed: &str) -> Result<Option<usize>> {
    match typed.trim() {
        "" => Ok(None),
        n => match n.parse() {
            Ok(n) if n > 0 => Ok(Some(n)),
            _ => anyhow::bail!("the limit is a number of items, 1 or more"),
        },
    }
}

/// An error no other answer mends: the wizard closes with it.
#[derive(Debug)]
pub(super) struct Stop(pub String);

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stop {}

/// A key another item has, refused at its question, with the next free one to offer there.
#[derive(Debug)]
pub(super) struct Taken {
    message: String,
    free: String,
}

impl std::fmt::Display for Taken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Taken {}

/// The status line of a new item, in the words of `tyr create`: where it stands, what
/// `check` now says of it (`read`, or why that failed), and how to go on.
pub(super) fn created(r: &create::CreateResult, read: Result<Vec<String>>) -> String {
    let name = (r.key.clone()).unwrap_or_else(|| tyr_core::scan::short_id(&r.id).to_string());
    let at = format!(
        "{}:{}",
        r.file.as_deref().unwrap_or_default(),
        r.line.unwrap_or(0)
    );
    let said = match &r.place {
        Some(p) => format!("created {name} {}", place_at(p, &at)),
        None => format!("created {name} in {at}"),
    };
    let said = match &r.note {
        Some(note) => format!("{said} · {note}"),
        None => said,
    };
    match read {
        Ok(mut findings) => {
            let waits = to_review(r, &mut findings);
            with_findings(format!("{said}{waits} · e writes its text"), &findings)
        }
        Err(e) => format!("{said} · error: {e:#}"),
    }
}

/// `, to be reviewed: …` after the link it is about, where `why` says so; the finding that says
/// the same is then left out of `findings`.
fn said_first(why: Option<&str>, findings: &mut Vec<String>) -> String {
    let Some(why) = why else {
        return String::new();
    };
    let said = format!("[{}]", link::asking::SAID);
    findings.retain(|f| !f.contains(&said));
    format!(", {why}")
}

/// Which links of the new item `r` wait for a review that nobody asked for, and why; before the
/// rest, since a narrow status line ends early.
pub(super) fn to_review(r: &create::CreateResult, findings: &mut Vec<String>) -> String {
    let Some(first) = r.to_review.first() else {
        return String::new();
    };
    let said = format!("[{}]", link::asking::SAID);
    findings.retain(|f| !f.contains(&said));
    let more = match r.to_review.len() - 1 {
        0 => String::new(),
        n => format!(" (and {n} more)"),
    };
    format!(" · {first}{more}")
}

/// A place and the file and line there; what the title's level differs from comes before
/// them, since a narrow status line ends early.
fn place_at(p: &Place, at: &str) -> String {
    match &p.note {
        Some(n) => format!("{} · {n} · {at}", p.text),
        None => format!("{}, {at}", p.text),
    }
}

/// The status line of an item moved, or left where it stood, in the words of `tyr move`.
pub(super) fn moved(m: &tyr_core::api::moving::Moved, unchanged: bool) -> String {
    let name = m.item.name();
    let at = format!("{}:{}", m.item.file, m.item.line);
    match &m.place {
        Some(p) if unchanged => format!("{name} is already {}; nothing written", p.text),
        Some(p) => format!("moved {name} {}", place_at(p, &at)),
        None => format!("moved {name} to {at}"),
    }
}

/// A list with nothing chosen until the user chooses: a value nobody gave is never written, nor
/// a link removed that nobody named.
fn unchosen(title: String, options: Vec<Opt>) -> Picker {
    Picker {
        unchosen: true,
        ..Picker::new(title, options)
    }
}
