//! A chapter moved with its items (`space` `m` on a heading; ADR 0053): the places of its
//! document, of another or a new file, then what the move does, and the move. The places,
//! what the move does and the words for it are the core's.

use std::rc::Rc;

use super::heading::links_lost;
use super::many::{Look, Tone, WRITE, some};
use super::place::{NEW_OPT, NonItem, OTHER_OPT, PLACE_OPT, PlaceRow, Spot, in_root, read_outline};
use super::*;
use tyr_core::api::chapter::{self, LostLink};
use tyr_core::api::document::{EditDocArgs, EditDocResult, run_edit_doc};
use tyr_core::api::place::{ChapterArgs, Outline};

/// The arguments of the operation for those of the core's places.
fn edit_args(ws: &Workspace, a: ChapterArgs) -> EditDocArgs {
    let path = |f: String| in_root(ws, &f).to_string_lossy().into_owned();
    EditDocArgs {
        file: Some(path(a.file)),
        move_section: Some(a.heading),
        before: a.before,
        after: a.after,
        under: a.under,
        to: a.to.map(path),
        expected: a.expected,
        ..Default::default()
    }
}

/// What a move did, for the status line: where the chapter is, what else went or is lost, and
/// where it was, to move it back.
fn said(r: &EditDocResult, new_file: bool) -> String {
    let (Some(m), Some(p)) = (&r.moved, &r.place) else {
        return "nothing written".into();
    };
    let file = r.files.last().unwrap_or(&r.file);
    if !r.changed {
        return format!("{} is already {}; nothing written", m.heading, p.text);
    }
    let at = format!("{file}:{}", r.line.unwrap_or(1));
    let mut out = vec![match new_file {
        true => format!("moved the chapter {} to {file}, a new file", m.heading),
        false => format!("moved the chapter {} {}, {at}", m.heading, p.text),
    }];
    if let Some(f) = r.files_removed.first() {
        out.push(format!("removed {f}, which held nothing else"));
    }
    out.extend(lost_after(&r.links));
    if r.files_removed.is_empty() {
        out.push(format!("it was {}, {}:{}", m.was.text, r.file, m.was_line));
    }
    with_findings(out.join(" · "), &r.findings)
}

/// The links an edit lost, for the status line.
pub(super) fn lost_after(links: &[LostLink]) -> Vec<String> {
    match links {
        [] => Vec::new(),
        [one] => vec![one.line(true)],
        all => {
            let mut at: Vec<String> = (all.iter())
                .map(|l| format!("{}:{}", l.file, l.line))
                .collect();
            at.dedup();
            vec![format!(
                "{} links lead nowhere or to another heading now: {}",
                all.len(),
                some(&at, at.len())
            )]
        }
    }
}

impl App {
    /// The chapter of the heading `row`, or why it is not moved.
    pub(in crate::tui) fn chapter_at(&self, row: &NonItem) -> std::result::Result<Spot, String> {
        let NonItem::Heading { text, line } = row else {
            return Err("choose a heading first".into());
        };
        let file = self.open_doc_changes()?;
        let spot = (self.heading_spot(&file, text, *line))
            .map_err(|e| format!("{e}: it is not moved from here"))?;
        let title = (spot.outline.as_ref().zip(spot.heading_line()))
            .and_then(|(o, line)| o.chapter(line))
            .is_some_and(|c| c.title);
        match title {
            true => Err("it is the document's title, which stays first".into()),
            false => Ok(spot),
        }
    }

    /// `m` on the heading `row`: the questions of its chapter's move.
    pub(super) fn start_chapter(&mut self, row: &NonItem) {
        match self.chapter_at(row) {
            Ok(spot) => {
                let mut w = Wizard::new(WizardKind::MoveChapter, String::new());
                w.chapter = Some(Box::new(spot));
                self.advance(w);
            }
            Err(why) => self.status = why,
        }
    }

    /// Why the chapter `w` moves is not there any more, if it is not.
    pub(super) fn chapter_gone(&self, w: &Wizard) -> Option<String> {
        // Where a new chapter started from is no part of it.
        let c = (w.chapter.as_ref()).filter(|_| w.kind != WizardKind::NewChapter)?;
        c.found(&self.ws).err()?;
        let (it, file) = (c.heading_text(), &c.file);
        let (what, done) = match w.kind {
            WizardKind::Rename => ("heading", "written"),
            _ => ("chapter", "moved"),
        };
        Some(match c.equals_now(&self.ws) {
            0 => format!("the {what} {it} is gone from {file}: nothing {done}"),
            _ => format!(
                "{file} changed, and which heading {it} was meant is not clear now: nothing {done}"
            ),
        })
    }

    /// The document of the chapter of `w` as it is on disk, and the line of its heading there.
    pub(super) fn chapter_now(&self, w: &Wizard) -> Result<(Outline, usize)> {
        let c = (w.chapter.as_ref()).ok_or_else(|| anyhow::anyhow!("no chapter is chosen"))?;
        let gone = || anyhow::anyhow!("the chapter {} is gone from {}", c.heading_text(), c.file);
        let mut now = (**c).clone();
        now.at = c.found(&self.ws)?;
        let line = now.heading_line().ok_or_else(gone)?;
        Ok((read_outline(&self.ws, &c.file)?, line))
    }

    /// The next question of the move of a chapter: a place, another file, a new one; then what
    /// the move does. None: write it.
    pub(super) fn chapter_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let (from, line) = self.chapter_now(w)?;
        let name = w.chapter.as_ref().map(|c| c.heading_text());
        let name = name.unwrap_or_default();
        Ok(Some(match w.answers.last().map(String::as_str) {
            Some(WRITE) => return Ok(None),
            Some(PLACE_OPT) => Prompt::Look(self.chapter_look(w)?),
            Some(OTHER_OPT) => {
                // The document chosen before this answer, if one was.
                let shown = w.answers.iter().rev().nth(1).map(String::as_str);
                let types = self.chapter_types(&from, line);
                let types: Vec<&str> = types.iter().map(String::as_str).collect();
                let model = &self.ws.project().model;
                let mut files = self.files_for(&types, shown.unwrap_or(&from.file));
                files.retain(|f| {
                    (model.file_type_for(&model.root.join(f)))
                        .is_some_and(|ft| ft.layout().markdown)
                });
                Prompt::Pick(self.file_picker(&format!("the chapter {name}"), files))
            }
            Some(NEW_OPT) => Prompt::Input(Input {
                title: format!("Move the chapter {name} to a new file"),
                hint:
                    "its path in the project, such as reqs/lamp.md; its heading becomes the title"
                        .into(),
                value: String::new(),
            }),
            Some(file) => {
                let model = &self.ws.project().model;
                if file.is_empty() {
                    anyhow::bail!("no file given");
                }
                let path = tyr_core::edit::project_path(model, &model.root, Path::new(file))?;
                tyr_core::edit::writable(model, &path)?;
                let rel = model.rel_path(&path);
                let all = from.chapter(line).map(|c| c.items).unwrap_or_default();
                let items = (all.iter())
                    .filter_map(|(id, _)| self.ws.graph().by_id.get(id))
                    .map(|&i| self.ws.item(i));
                if rel != from.file {
                    tyr_core::api::moving::allowed_in(model, items, &path)?;
                }
                self.still_listed(&w.answers)?;
                if path.exists() {
                    return Ok(Some(Prompt::Pick(self.chapter_picker(&from, line, &rel)?)));
                }
                match model.file_type_for(&path) {
                    None => anyhow::bail!("{rel} has an extension the model does not know"),
                    Some(ft) if !ft.layout().markdown => {
                        anyhow::bail!("{rel} is a source file: a chapter goes to a document")
                    }
                    Some(_) => Prompt::Look(self.chapter_look(w)?),
                }
            }
            None => Prompt::Pick(self.chapter_picker(&from, line, &from.file)?),
        }))
    }

    /// The types of the items in the chapter on `line`, each once.
    fn chapter_types(&self, from: &Outline, line: usize) -> Vec<String> {
        let mut types: Vec<String> = Vec::new();
        for (id, _) in from.chapter(line).map(|c| c.items).unwrap_or_default() {
            if let Some(&i) = self.ws.graph().by_id.get(&id) {
                let ty = &self.ws.item(i).item_type;
                if !types.contains(ty) {
                    types.push(ty.clone());
                }
            }
        }
        types
    }

    /// Where the chapter on `line` of `from` can go in `file`, stepped in by the level it gets
    /// there; below, how many places are left out and why. Opened on the place it has, in
    /// another document on none.
    fn chapter_picker(&self, from: &Outline, line: usize, file: &str) -> Result<Picker> {
        let other = (from.file != file).then(|| read_outline(&self.ws, file));
        let to = Rc::new(other.transpose()?.unwrap_or_else(|| from.clone()));
        let found = from.chapter_places(line, &to);
        let below = found.left_out_words();
        let rows = PlaceRow::of_chapters(&to, found.places);
        let mut options: Vec<Opt> = (rows.iter())
            .map(|r| Opt::new(r.place.text.clone(), PLACE_OPT))
            .collect();
        options.push(Opt::new("another document…", OTHER_OPT));
        let here = rows.iter().position(|r| r.here);
        let name = (from.headings().find(|h| h.line == line)).map(|h| h.label());
        let title = format!("Move the chapter {} to: {file}", name.unwrap_or_default());
        let mut p = Picker {
            places: rows,
            keep_last: true,
            unchosen: here.is_none(),
            selected: here.unwrap_or(0),
            ..Picker::new(title, options)
        };
        p.typed.below = below;
        Ok(p)
    }

    /// The arguments that move the chapter of `w` where its answers say, both documents as they
    /// are now.
    fn chapter_args(&self, w: &Wizard) -> Result<EditDocArgs> {
        let (from, line) = self.chapter_now(w)?;
        let last = w.answers.iter().rev().find(|a| *a != WRITE);
        let Some(goal) = (w.spot.as_ref()).filter(|_| last.is_some_and(|a| a == PLACE_OPT)) else {
            let heading = from.headings().find(|h| h.line == line);
            return Ok(edit_args(
                &self.ws,
                ChapterArgs {
                    heading: heading.map(|h| h.named()).unwrap_or_default(),
                    to: last.cloned(),
                    file: from.file,
                    ..Default::default()
                },
            ));
        };
        let to = match goal.file == from.file {
            true => from.clone(),
            false => read_outline(&self.ws, &goal.file)?,
        };
        let args = from.chapter_args(line, &to, &goal.chapter_at(&self.ws)?);
        let gone = || anyhow::anyhow!("the place is gone from {}: choose another", goal.file);
        Ok(edit_args(&self.ws, args.ok_or_else(gone)?))
    }

    /// What the move does, before it is made.
    fn chapter_look(&self, w: &Wizard) -> Result<Look> {
        let look = chapter::look(&self.ws, &self.chapter_args(w)?)?;
        let name = look.moved.as_ref().map(|m| m.heading.clone());
        let title = format!("Move the chapter {}", name.unwrap_or_default());
        if look.unchanged {
            let lines = look.lines().into_iter().map(|l| (Tone::Main, l));
            return Ok(Look::new(title, lines.collect(), None));
        }
        let mut lines = Vec::new();
        if let Some(p) = look.place.as_ref().filter(|_| !look.new_file) {
            lines.push((Tone::Main, p.text.clone()));
        }
        lines.push((
            Tone::Row,
            match look.to == look.file {
                true => format!("in {}", look.file),
                false => format!("from {} to {}", look.file, look.to),
            },
        ));
        lines.extend(look.lines().into_iter().map(|l| (Tone::Main, l)));
        lines.extend(links_lost(&look.links));
        let look = Look::new(title, lines, Some("move".into()))
            .of(look.expected.into_iter().collect(), Vec::new());
        Ok(look)
    }

    /// Move the chapter as it was shown, and stand on it in its new place.
    pub(super) fn make_chapter(&mut self, w: &Wizard, read: Vec<String>) -> Result<String> {
        let Prompt::Look(shown) = &w.prompt else {
            anyhow::bail!("the questions are not all answered");
        };
        let args = EditDocArgs {
            expected: read.into_iter().next(),
            ..self.chapter_args(w)?
        };
        // Refused first where the chapter itself changed.
        let new_file = chapter::look(&self.ws, &args)?.new_file;
        if self.chapter_look(w)?.lines != shown.lines {
            anyhow::bail!("the documents changed meanwhile: this is what the move does now");
        }
        let chosen = self.chosen_heading().is_some();
        let r = run_edit_doc(&mut self.ws, &args)?;
        let read = self.reload_written();
        let said = said(&r, new_file);
        if let Err(e) = read {
            return Ok(format!("{said} · error: {e:#}"));
        }
        let file = r.files.last().unwrap_or(&r.file);
        self.stand_on(file, r.line.unwrap_or(1), chosen);
        Ok(said)
    }

    /// Show the document `file` with the keys on the heading at `line`: in the outline, or,
    /// `chosen`, in the text as `V` chose it. The document left is kept for `Esc`.
    pub(super) fn stand_on(&mut self, file: &str, line: usize, chosen: bool) {
        let left = (self.doc.as_ref())
            .filter(|d| {
                d.doc.file != file && self.ws.project().model.root.join(&d.doc.file).exists()
            })
            .map(|d| (d.project, d.doc.file.clone(), d.scroll));
        self.doc_back.extend(left);
        if self.perspective != Perspective::Document {
            self.set_perspective(Perspective::Document);
            // Its outline, where the heading is selected.
            self.pane = Pane::Tree;
        }
        if !self.open_doc(0, file) {
            return;
        }
        // An item of the document, else none: the document stays open all the same.
        let here = |r: ItemRef| r.is_local() && self.ws.item_ref(r).file == file;
        if !self.focus.is_some_and(here) {
            let first = (read_outline(&self.ws, file).ok())
                .and_then(|o| o.chapter(line))
                .and_then(|c| c.items.first().map(|(id, _)| id.clone()))
                .and_then(|id| self.by_id(&id));
            match first {
                Some(r) => self.focus_only(r, false),
                None => {
                    if let Some(d) = &mut self.doc {
                        d.kept = true;
                    }
                }
            }
        }
        // Scrolling takes the outline along.
        self.scroll_to_line(line);
        self.select_line(line);
        self.choice = None;
        if chosen {
            self.choose_heading(line);
        }
    }

    /// Select the heading at `line` of the open document in the outline, else its row.
    pub(super) fn select_line(&mut self, line: usize) {
        let rows = self.outline();
        let heading =
            |r: &OutlineRow| matches!(r, OutlineRow::Heading { line: l, .. } if *l == line);
        let own = |r: &OutlineRow| matches!(r, OutlineRow::File { open: true, .. });
        let row = (rows.iter().position(heading)).or_else(|| rows.iter().position(own));
        if let (Some(row), Some(d)) = (row, &mut self.doc) {
            d.outline_sel = row;
            // Else the next key selects the item in focus.
            d.shown = self.focus;
        }
    }

    /// The heading or document selected in the outline, before the document is read again.
    pub(super) fn heading_row(&self) -> Option<OutlineRow> {
        let d = self.doc.as_ref()?;
        // The item in focus is not selected there yet: it will be.
        if d.shown != self.focus {
            return None;
        }
        let row = self.outline().get(d.outline_sel).cloned();
        row.filter(|r| matches!(r, OutlineRow::Heading { .. } | OutlineRow::File { .. }))
    }

    /// Select `row` in the outline of the document read again: the heading of its words
    /// nearest to where it was, else the document.
    pub(super) fn select_again(&mut self, row: Option<OutlineRow>) {
        let Some(row) = row else { return };
        let rows = self.outline();
        let at = match &row {
            OutlineRow::Heading { text, line, .. } => (rows.iter().enumerate())
                .filter_map(|(n, r)| match r {
                    OutlineRow::Heading {
                        text: t, line: l, ..
                    } if t == text => Some((l.abs_diff(*line), n)),
                    _ => None,
                })
                .min()
                .map(|(_, n)| n),
            OutlineRow::File { path, .. } => rows
                .iter()
                .position(|r| matches!(r, OutlineRow::File { path: p, .. } if p == path)),
            _ => None,
        };
        let open = |r: &OutlineRow| matches!(r, OutlineRow::File { open: true, .. });
        if let (Some(at), Some(d)) = (at.or_else(|| rows.iter().position(open)), &mut self.doc) {
            d.outline_sel = at;
            d.shown = self.focus;
        }
    }
}
