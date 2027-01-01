//! The title of the item in focus changed, and the item deleted (`space` `T` and `D`), as
//! `tyr set --title` and `tyr delete` do.

use super::many::{Look, Tone};
use super::*;
use tyr_core::api::delete::{self, DeleteArgs};
use tyr_core::model::TitleSource;

impl App {
    /// Why item `f`'s title is not changed by itself, if it is not.
    pub(super) fn title_blocked(&self, f: ItemRef) -> Option<String> {
        if let Some(why) = self.write_blocked() {
            return Some(why);
        }
        let it = self.ws.item_ref(f);
        let model = &self.ws.project().model;
        let source = (model
            .item_type(&it.item_type)
            .and_then(|d| d.title.as_ref()))
        .or_else(|| model.file_type_for(&it.path)?.title.as_ref());
        match source {
            Some(TitleSource::Field(name)) => {
                Some(format!("it is the field {name}: space s sets it"))
            }
            _ if it.title.is_empty() => Some("it has no title".into()),
            _ => None,
        }
    }

    pub(super) fn title_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        Ok(w.answers.is_empty().then(|| {
            // As written, with its Markdown: what `set` takes.
            let written = (self.ws.item(i)).title_as_written(&self.ws.project().model);
            Prompt::Input(Input {
                title: format!("Title of {}", w.name),
                hint: title_now(&written),
                value: written,
            })
        }))
    }

    pub(super) fn set_title(&mut self, w: &Wizard) -> Result<String> {
        let r = set::run_one(
            &mut self.ws,
            &set::SetOne {
                item: w.origin.clone(),
                title: Some(w.answers[0].clone()),
                ..Default::default()
            },
        )?;
        self.reload_written()?;
        Ok(match r.changed.first() {
            None => "title unchanged".into(),
            Some(c) => {
                let said = format!(
                    "{} title: {} → {}",
                    r.item.key.as_deref().unwrap_or(&r.item.short_id),
                    c.old.as_deref().unwrap_or_default(),
                    c.new.as_deref().unwrap_or_default()
                );
                with_still(with_findings(said, &r.findings), r.still.as_ref())
            }
        })
    }

    /// Why item `f` cannot be deleted, if it cannot: as `tyr delete` refuses it.
    pub(super) fn delete_blocked(&self, f: ItemRef) -> Option<String> {
        if let Some(why) = self.write_blocked() {
            return Some(why);
        }
        if let Some(e) = delete::kept_by_its_comment(&self.ws, f.item) {
            return Some(e.message);
        }
        self.linked_from(f)
    }

    /// `SW-1 and 2 more link to it`, also items that are obsolete and not shown.
    pub(super) fn linked_from(&self, f: ItemRef) -> Option<String> {
        let mut from: Vec<ItemRef> = Vec::new();
        for dir in [Direction::Up, Direction::Down] {
            for e in neighbours(&self.ws, f, dir) {
                if !e.outgoing && e.item != f && !from.contains(&e.item) {
                    from.push(e.item);
                }
            }
        }
        let first = self.ws.summary_ref(*from.first()?).name();
        Some(match from.len() {
            1 => format!("{first} links to it"),
            n => format!("{first} and {} more link to it", n - 1),
        })
    }

    /// What deleting the item takes along, and what then dangles, in the web UI's words.
    pub(super) fn delete_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        if !w.answers.is_empty() {
            return Ok(None);
        }
        let it = self.ws.item(i);
        let look = delete::look(&self.ws, &w.origin)?;
        let mut lines = Vec::new();
        if !it.title.is_empty() && it.title != w.name {
            lines.push((Tone::Main, it.title.clone()));
        }
        lines.extend(look.says.into_iter().map(|s| match s.warns {
            true => (Tone::Warn, s.text),
            false => (Tone::Faint, s.text),
        }));
        let title = format!("Delete {}?", w.name);
        let shown = Look::new(title, lines, Some("delete".into()));
        let mut needs = look.named;
        needs.extend(look.released);
        Ok(Some(Prompt::Look(shown.of(vec![look.hash], needs))))
    }

    /// `tyr delete`, with `--force` when what dangles then was shown.
    pub(super) fn delete_item(&mut self, w: &Wizard, read: Vec<String>) -> Result<String> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        let Prompt::Look(look) = &w.prompt else {
            anyhow::bail!("nothing was shown to delete");
        };
        // Named somewhere else since it was shown: shown anew.
        let now = delete::look(&self.ws, &w.origin)?;
        let named = &now.named;
        if let Some(new) = named.iter().find(|p| !look.named().contains(p)) {
            anyhow::bail!("{} is named at {new} by now: nothing deleted", w.name);
        }
        let shown = (now.released.clone()).filter(|t| look.named().contains(t));
        let file = self.ws.item(i).file.clone();
        let r = delete::run(
            &mut self.ws,
            &DeleteArgs {
                shown: Some(shown.unwrap_or_default()),
                items: vec![w.origin.clone()],
                expected: read,
                force: now.force,
                keep_text: false,
            },
        )?;
        let read = self.reload_written();
        // Not waited for to come back, as one gone from the disk is.
        self.lost = None;
        let mut from = match r.files_removed.is_empty() {
            true => format!("from {file}"),
            false => format!("and {file}, which held nothing else"),
        };
        for c in &r.code_left {
            from.push_str(&format!(" · {} stays, without a test item", c.name));
        }
        if !r.files_empty.is_empty() {
            from.push_str(&format!(" · empty now: {file}"));
        }
        if let Some(note) = &r.note {
            from.push_str(&format!(" · {note}"));
        }
        let said = with_findings(format!("deleted {} {from}", w.name), &r.findings);
        // It is deleted all the same.
        Ok(match read {
            Ok(()) => said,
            Err(e) => format!("{said} · error: {e:#}"),
        })
    }
}

/// The title as it is, shown under the question for a new one.
fn title_now(title: &str) -> String {
    format!("now: {title}")
}
