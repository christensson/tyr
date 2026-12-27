//! A new chapter (`space` `h`), a heading's new name (`space` `T`) and text under a heading
//! (`space` `i`; ADR 0053), on a heading or a document. The places, the headings written and the
//! links a new name loses are the core's.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::chapter::lost_after;
use super::many::{Look, Tone, WRITE, counted};
use super::place::{NonItem, PLACE_OPT, PlaceRow, Spot, in_root, read_outline};
use super::*;
use tyr_core::api::chapter;
use tyr_core::api::document::{EditDocArgs, run_edit_doc};
use tyr_core::api::place::{ChapterAt, ChapterPlace, Heading, Place};
use tyr_core::markdown::{heading_with, new_heading};

/// Text to write under a heading, or at the end of a document, in your editor.
#[derive(Debug, Clone)]
pub struct TextEdit {
    /// The heading, found again by its words when the text is written, or the document's end.
    spot: Spot,
    /// The heading's words, else the document: what the messages name.
    pub name: String,
    /// The file a text refused before is in, to go on with it.
    pub kept: Option<PathBuf>,
}

/// A text that was not written.
pub(super) struct KeptText {
    /// The document and the heading it is for.
    file: String,
    name: String,
    /// The file it is in.
    path: PathBuf,
}

impl PartialEq for TextEdit {
    fn eq(&self, o: &TextEdit) -> bool {
        (&self.spot.file, &self.spot.at, &self.name) == (&o.spot.file, &o.spot.at, &o.name)
    }
}

impl Eq for TextEdit {}

impl App {
    /// The heading or document `row` as a place, or why no heading and no text of it is changed
    /// from here.
    pub(super) fn text_at(&self, row: &NonItem) -> std::result::Result<Spot, String> {
        let spot = match row {
            NonItem::Heading { text, line } => {
                let file = self.open_doc_changes()?;
                (self.heading_spot(&file, text, *line))
                    .map_err(|e| format!("{e}: it is not changed from here"))?
            }
            NonItem::Document(project, path) => {
                self.doc_changes(*project)?;
                Spot::end(&self.ws, path.clone())
            }
            NonItem::Other(_) => return Err("choose a heading or a document first".into()),
        };
        match &spot.outline {
            None => Err(format!("{} cannot be read", spot.file)),
            Some(o) if o.source => Err("it is a source file: e opens it".into()),
            Some(_) => Ok(spot),
        }
    }

    /// The heading `row` is or, of a document, its title.
    fn named_by(&self, row: &NonItem) -> std::result::Result<Spot, String> {
        let spot = self.text_at(row)?;
        if spot.heading_line().is_some() {
            return Ok(spot);
        }
        let o = spot.outline.as_ref();
        let title = o.and_then(|o| {
            let mut all = o.headings();
            all.find(|h| o.chapter(h.line).is_some_and(|c| c.title))
        });
        match (o, title) {
            (Some(o), Some(h)) => Ok(Spot::heading((**o).clone(), h.line)),
            _ => Err("it has no title, a single heading of level 1".into()),
        }
    }

    /// The entries of the menu of a heading or a document for its headings and text.
    pub(super) fn heading_actions(&self, row: &NonItem) -> [MenuItem; 3] {
        let heading = matches!(row, NonItem::Heading { .. });
        let item = |key, on_heading: &str, on_doc: &str, blocked| MenuItem {
            on: None,
            key,
            label: if heading { on_heading } else { on_doc }.into(),
            blocked,
        };
        let text = self.text_at(row).err();
        [
            item(
                'h',
                "new chapter: a place and its heading",
                "new chapter in it: a place and its heading",
                text.clone(),
            ),
            item(
                'T',
                "rename the heading",
                "rename its title",
                self.named_by(row).err(),
            ),
            item('i', "write text under it", "write text at its end", text),
        ]
    }

    /// `h`: the questions for a new chapter, its place and its heading.
    pub(super) fn start_new_chapter(&mut self, row: &NonItem) {
        match self.text_at(row) {
            Ok(spot) => {
                let mut w = Wizard::new(WizardKind::NewChapter, String::new());
                w.chapter = Some(Box::new(spot));
                self.advance(w);
            }
            Err(why) => self.status = why,
        }
    }

    /// `T`: the new name of a heading.
    pub(super) fn start_rename(&mut self, row: &NonItem) {
        match self.named_by(row) {
            Ok(spot) => {
                let mut w = Wizard::new(WizardKind::Rename, String::new());
                w.chapter = Some(Box::new(spot));
                self.advance(w);
            }
            Err(why) => self.status = why,
        }
    }

    /// `i`: text under a heading, in your editor.
    pub(super) fn start_text(&mut self, row: &NonItem) -> Action {
        match self.text_at(row) {
            Ok(spot) => {
                let name = match spot.heading_text() {
                    h if h.is_empty() => spot.file.clone(),
                    h => h,
                };
                let kept = self.kept_text(&spot, &name);
                Action::WriteText(Box::new(TextEdit { spot, name, kept }))
            }
            Err(why) => {
                self.status = why;
                Action::None
            }
        }
    }

    /// The file of a text refused before for the heading `name`, or for one the document does
    /// not have any more, such as one renamed while the text was typed.
    fn kept_text(&self, spot: &Spot, name: &str) -> Option<PathBuf> {
        let o = spot.outline.as_ref()?;
        let gone = |n: &str| n != spot.file && !o.headings().any(|h| h.label() == n);
        let mut own = (self.kept_texts.iter()).filter(|k| k.file == spot.file && k.path.exists());
        own.clone()
            .find(|k| k.name == name)
            .or_else(|| own.find(|k| gone(&k.name)))
            .map(|k| k.path.clone())
    }

    /// Remember that the text of `e` is still in `path`; how to go on with it.
    pub fn keep_text(&mut self, e: &TextEdit, path: &Path) -> String {
        self.kept_texts.retain(|k| k.path != path);
        self.kept_texts.push(KeptText {
            file: e.spot.file.clone(),
            name: e.name.clone(),
            path: path.to_path_buf(),
        });
        let at = match e.spot.found(&self.ws) {
            Ok(_) => format!("at {}", e.name),
            Err(_) => format!("at another heading of {}", e.spot.file),
        };
        format!("space i {at} goes on with it, kept in {}", path.display())
    }

    /// The next question of a new chapter: its place, then its heading. None: write it.
    pub(super) fn new_chapter_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        if w.answers.is_empty() {
            return Ok(Some(Prompt::Pick(self.new_chapter_picker(w)?)));
        }
        let place = self.new_chapter_place(w)?;
        let Some(text) = w.answers.get(1) else {
            return Ok(Some(Prompt::Input(Input {
                title: "Heading of the new chapter".into(),
                hint: format!("without #; it gets level {}", place.level),
                value: String::new(),
            })));
        };
        new_heading(place.level, text)?;
        Ok(None)
    }

    /// The places of a new chapter in the document `w` started in, stepped in by the level it
    /// gets there; opened on the one after the heading it started from, else on the last.
    fn new_chapter_picker(&self, w: &Wizard) -> Result<Picker> {
        let start = (w.chapter.as_ref()).ok_or_else(|| anyhow::anyhow!("no document is chosen"))?;
        let outline = Rc::new(read_outline(&self.ws, &start.file)?);
        let found = outline.new_chapter_places();
        let below = found.left_out_words();
        let line = (start.found(&self.ws).ok()).and_then(|at| start.at_now(at).heading_line());
        let at = |want: ChapterAt| found.places.iter().position(|p| p.at == want);
        let selected = line
            .and_then(|line| {
                at(ChapterAt::After { line }).or_else(|| at(ChapterAt::Under { line }))
            })
            .unwrap_or(found.places.len().saturating_sub(1));
        let rows = PlaceRow::of_chapters(&outline, found.places);
        let options = (rows.iter())
            .map(|r| Opt::new(r.place.text.clone(), PLACE_OPT))
            .collect();
        let mut p = Picker {
            places: rows,
            selected,
            ..Picker::new(format!("New chapter in {}", start.file), options)
        };
        p.typed.below = below;
        Ok(p)
    }

    /// The place chosen for a new chapter as the document is now, with the level there.
    fn new_chapter_place(&self, w: &Wizard) -> Result<ChapterPlace> {
        let spot = (w.spot.as_ref()).ok_or_else(|| anyhow::anyhow!("no place is chosen"))?;
        let at = spot.chapter_at(&self.ws)?;
        let places = read_outline(&self.ws, &spot.file)?.new_chapter_places();
        (places.places.into_iter().find(|p| p.at == at)).ok_or_else(|| {
            let (text, file) = (w.place.as_ref().map_or("chosen", |p| &p.text), &spot.file);
            anyhow::anyhow!("the place {text} is gone from {file}: choose another")
        })
    }

    /// Write the new chapter: its heading, where the answers say.
    pub(super) fn make_new_chapter(&mut self, w: &Wizard) -> Result<String> {
        let (Some(text), Some(spot)) = (w.answers.get(1), &w.spot) else {
            anyhow::bail!("the questions are not all answered");
        };
        let place = self.new_chapter_place(w)?;
        let beside = |line: usize| -> Result<Option<String>> {
            let o = read_outline(&self.ws, &spot.file)?;
            let h = o.headings().find(|h| h.line == line).map(Heading::written);
            Ok(h)
        };
        let mut args = EditDocArgs {
            file: Some(in_root(&self.ws, &spot.file).to_string_lossy().into_owned()),
            add: Some(new_heading(place.level, text)?),
            ..Default::default()
        };
        match place.at {
            ChapterAt::Before { line } => args.before = beside(line)?,
            ChapterAt::After { line } => args.after = beside(line)?,
            ChapterAt::Under { line } => args.under = beside(line)?,
            ChapterAt::End => {}
        }
        let chosen = self.chosen_heading().is_some();
        let r = run_edit_doc(&mut self.ws, &args)?;
        let line = r.line.unwrap_or(1);
        let said = format!(
            "new chapter {} {}, {}:{line}",
            text.trim(),
            place.text,
            r.file
        );
        let said = with_findings(
            [vec![said], lost_after(&r.links)].concat().join(" · "),
            &r.findings,
        );
        if let Err(e) = self.reload_written() {
            return Ok(format!("{said} · error: {e:#}"));
        }
        self.stand_on(&r.file, line, chosen);
        Ok(said)
    }

    /// The heading `w` renames, as it is on disk.
    fn renamed(&self, w: &Wizard) -> Result<Heading> {
        let (outline, line) = self.chapter_now(w)?;
        let h = outline.headings().find(|h| h.line == line).cloned();
        h.ok_or_else(|| anyhow::anyhow!("the heading is gone"))
    }

    /// The arguments that give the heading of `w` the text answered.
    fn rename_args(&self, w: &Wizard) -> Result<EditDocArgs> {
        let h = self.renamed(w)?;
        let file = w
            .chapter
            .as_ref()
            .map(|c| c.file.clone())
            .unwrap_or_default();
        let text = w.answers.first().map_or("", |t| t);
        Ok(EditDocArgs {
            file: Some(in_root(&self.ws, &file).to_string_lossy().into_owned()),
            with: Some(heading_with(&h.whole, text)?),
            replace: Some(h.whole),
            line: Some(h.line),
            ..Default::default()
        })
    }

    /// The next question of a heading's new name: the name, then, where links lose the
    /// heading, which. None: write it.
    pub(super) fn rename_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let h = self.renamed(w)?;
        Ok(match w.answers.len() {
            0 => Some(Prompt::Input(Input {
                title: format!("Rename the heading {}", h.label()),
                hint: format!("without #; it stays at level {}", h.level),
                value: h.text,
            })),
            1 => self.rename_look(w)?.map(Prompt::Look),
            _ => None,
        })
    }

    /// The links the new name loses, before it is written; none: nothing to look at.
    fn rename_look(&self, w: &Wizard) -> Result<Option<Look>> {
        let look = chapter::look(&self.ws, &self.rename_args(w)?)?;
        if look.links.is_empty() {
            return Ok(None);
        }
        let h = self.renamed(w)?;
        let new = w.answers.first().map_or("", |t| t.trim());
        let mut lines = vec![
            (Tone::Main, format!("{} → {new}", h.text)),
            (Tone::Row, format!("in {}", look.file)),
        ];
        lines.extend(links_lost(&look.links));
        let title = format!("Rename the heading {}", h.label());
        Ok(Some(Look::new(title, lines, Some("rename".into()))))
    }

    /// Write the heading's new name.
    pub(super) fn make_rename(&mut self, w: &Wizard) -> Result<String> {
        let args = self.rename_args(w)?;
        let was = self.renamed(w)?.text;
        // Links added since they were shown are shown first.
        let now = self.rename_look(w)?;
        let shown = match &w.prompt {
            Prompt::Look(l) => l.lines.as_slice(),
            _ => &[],
        };
        if w.answers.last().is_some_and(|a| a == WRITE)
            && now.as_ref().is_some_and(|l| l.lines != shown)
        {
            anyhow::bail!("the documents changed meanwhile: this is what the new name does now");
        }
        let chosen = self.chosen_heading().is_some();
        let line = args.line.unwrap_or(1);
        let r = run_edit_doc(&mut self.ws, &args)?;
        if !r.changed {
            return Ok(format!("{was} has that name already; nothing written"));
        }
        let new = w.answers.first().map_or("", |t| t.trim());
        let said = format!("renamed the heading {was} to {new}, {}:{line}", r.file);
        let said = with_findings(
            [vec![said], lost_after(&r.links)].concat().join(" · "),
            &r.findings,
        );
        if let Err(e) = self.reload_written() {
            return Ok(format!("{said} · error: {e:#}"));
        }
        self.stand_on(&r.file, line, chosen);
        Ok(said)
    }

    /// Write what came of `e` in your editor, and remove its file once nothing in it is lost.
    pub fn typed_text(&mut self, e: &TextEdit, t: crate::tui::Typed) -> String {
        let done = |said: String| {
            let _ = std::fs::remove_file(&t.path);
            said
        };
        match (&t.failed, t.text.is_empty()) {
            (Some(why), true) => done(format!("error: {why}")),
            (Some(why), false) => format!("error: {why}; {}", self.keep_text(e, &t.path)),
            (None, true) => done("no text typed: nothing written".into()),
            (None, false) => self.write_text(e, &t.text, &t.path),
        }
    }

    /// Write `text`, typed in your editor into the file `path`, where `e` says. Refused, the
    /// text stays in that file, and `i` there goes on with it.
    fn write_text(&mut self, e: &TextEdit, text: &str, path: &Path) -> String {
        let chosen = self.chosen_heading().is_some();
        let done = self.locked(|app| {
            let now = app.ws.project().model.root.join(&e.spot.file);
            anyhow::ensure!(now.exists(), "{} is gone", e.spot.file);
            let at = e.spot.at_now(e.spot.found(&app.ws)?);
            let o = read_outline(&app.ws, &e.spot.file)?;
            let line = at.heading_line();
            let under = line.and_then(|l| o.headings().find(|h| h.line == l));
            anyhow::ensure!(under.is_some() || line.is_none(), "{} is gone", e.name);
            let ends = |h: &Heading| {
                let all = tyr_core::markdown::headings(text);
                all.into_iter().find(|(_, level, _)| *level <= h.level)
            };
            if let Some((h, (_, level, t))) = under.and_then(|h| Some((h, ends(h)?))) {
                anyhow::bail!(
                    "the heading '{t}' in it is at level {level} and would end the chapter {}: \
                     give it more #, or make a chapter with space h",
                    h.text
                );
            }
            let args = EditDocArgs {
                file: Some(now.to_string_lossy().into_owned()),
                add: Some(tyr_core::edit::structure_tags_as_text(text)),
                under: under.map(Heading::written),
                ..Default::default()
            };
            Ok((run_edit_doc(&mut app.ws, &args)?, line))
        });
        let msg = match done {
            Ok((r, heading)) => {
                self.kept_texts.retain(|k| k.path != path);
                let _ = std::fs::remove_file(path);
                let at = r.line.unwrap_or(1);
                let place = r.place.as_ref().map_or("", |p| &p.text);
                let said = format!("wrote the text {place}, {}:{at}", r.file);
                let said = with_findings(
                    [vec![said], lost_after(&r.links)].concat().join(" · "),
                    &r.findings,
                );
                match self.reload_written() {
                    Err(err) => format!("{said} · error: {err:#}"),
                    Ok(_) => {
                        self.stand_on(&r.file, heading.unwrap_or(at), chosen);
                        self.scroll_to_line(at);
                        self.select_line(heading.unwrap_or(0));
                        said
                    }
                }
            }
            Err(err) => {
                // The document may have been read again: the keys stay where they were.
                let line =
                    (e.spot.found(&self.ws).ok()).and_then(|at| e.spot.at_now(at).heading_line());
                if self.doc.as_ref().is_some_and(|d| d.doc.file == e.spot.file) {
                    self.select_line(line.unwrap_or(0));
                }
                format!("error: {err:#}; {}", self.keep_text(e, path))
            }
        };
        self.after_write(msg)
    }
}

impl PlaceRow {
    /// The places of a chapter in `outline`, stepped in by the level it gets there.
    pub(super) fn of_chapters(
        outline: &Rc<tyr_core::api::place::Outline>,
        places: Vec<ChapterPlace>,
    ) -> Vec<PlaceRow> {
        let top = places.iter().map(|p| p.level).min().unwrap_or(1);
        (places.into_iter().enumerate())
            .map(|(option, p)| {
                let spot = Spot::of_chapter(outline.clone(), p.at);
                PlaceRow {
                    option,
                    step: p.level - top,
                    place: Place {
                        text: p.text,
                        under: Some(spot.heading_text()).filter(|h| !h.is_empty()),
                        ..Default::default()
                    },
                    spot,
                    title: String::new(),
                    here: p.here,
                }
            })
            .collect()
    }
}

/// The links that are not rewritten, a line each, for a look.
pub(super) fn links_lost(links: &[chapter::LostLink]) -> Vec<(Tone, String)> {
    if links.is_empty() {
        return Vec::new();
    }
    let n = counted(links.len(), "link");
    let verb = if links.len() == 1 { "is" } else { "are" };
    let mut out = vec![(Tone::Warn, format!("{n} {verb} not rewritten:"))];
    out.extend(links.iter().map(|l| (Tone::Row, l.line(false))));
    out
}
