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
            Some(TitleSource::Field(name)) => Some(format!("it is the field {name}: s sets it")),
            _ if it.title.is_empty() => Some("it has no title".into()),
            _ => None,
        }
    }

    pub(super) fn title_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        Ok(w.answers.is_empty().then(|| {
            Prompt::Input(Input {
                title: format!("Title of {}", w.name),
                hint: title_now(&self.ws.item(i).title),
                value: self.ws.item(i).title.clone(),
            })
        }))
    }

    pub(super) fn set_title(&mut self, w: &Wizard) -> Result<String> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        // Another program's title is not written over unseen: asked again, with it shown.
        if matches!(&w.prompt, Prompt::Input(p) if p.hint != title_now(&self.ws.item(i).title)) {
            anyhow::bail!("its title was changed meanwhile: nothing written");
        }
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
            Some(c) => with_findings(
                format!(
                    "{} title: {} → {}",
                    r.item.key.as_deref().unwrap_or(&r.item.short_id),
                    c.old.as_deref().unwrap_or_default(),
                    c.new.as_deref().unwrap_or_default()
                ),
                &r.findings,
            ),
        })
    }

    /// Why item `f` cannot be deleted, if it cannot: as `tyr delete` refuses it.
    pub(super) fn delete_blocked(&self, f: ItemRef) -> Option<String> {
        if let Some(why) = self.write_blocked() {
            return Some(why);
        }
        let it = self.ws.item_ref(f);
        let markdown =
            (self.ws.project().model.file_type_for(&it.path)).is_some_and(|t| t.is_markdown());
        if !markdown {
            return Some("it is in a source file: e opens it, delete its comment there".into());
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

    /// Where item `i` is named by references, lists and tables of other items and documents,
    /// and by the queries that find it: `FILE:LINE (KEY)`.
    fn named_at(&self, i: usize) -> (Vec<String>, Vec<String>) {
        let snap = self.ws.snapshot();
        let w = snap.world();
        let at = |file: &str, line: usize, host: Option<usize>| match host {
            Some(h) => format!("{file}:{line} ({})", self.name_of(h)),
            None => format!("{file}:{line}"),
        };
        let other = |host: Option<usize>| host != Some(i);
        let mut named: Vec<String> = Vec::new();
        for r in tyr_core::refs::referrers(&w, ItemRef::local(i)) {
            let p = at(&r.file, r.line, r.item);
            if other(r.item) && !named.contains(&p) {
                named.push(p);
            }
        }
        let listed = (tyr_core::refs::listing_queries(&w, ItemRef::local(i)).iter())
            .filter(|q| other(q.item))
            .map(|q| at(&q.file, q.line, q.item))
            .collect();
        (named, listed)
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
        let (named, listed) = self.named_at(i);
        let mut lines = Vec::new();
        if !it.title.is_empty() && it.title != w.name {
            lines.push((Tone::Main, it.title.clone()));
        }
        lines.push((
            Tone::Faint,
            format!("Its text, fields and links go from {}.", it.file),
        ));
        if !named.is_empty() {
            let then = match named.len() {
                1 => "that reference would",
                _ => "those references would",
            };
            lines.push((
                Tone::Warn,
                format!("Named at {}; {then} then dangle.", named.join(", ")),
            ));
        }
        if !listed.is_empty() {
            let (y, s) = match listed.len() {
                1 => ("y", "s"),
                _ => ("ies", ""),
            };
            lines.push((
                Tone::Faint,
                format!("The quer{y} at {} then leave{s} it out.", listed.join(", ")),
            ));
        }
        let title = format!("Delete {}?", w.name);
        let look = Look::new(title, lines, Some("delete".into()));
        Ok(Some(Prompt::Look(look.of(vec![it.hash()], named))))
    }

    /// `tyr delete`, with `--force` when what dangles then was shown.
    pub(super) fn delete_item(&mut self, w: &Wizard) -> Result<String> {
        let i = self
            .origin(w)
            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
        let Prompt::Look(look) = &w.prompt else {
            anyhow::bail!("nothing was shown to delete");
        };
        // Named somewhere else since it was shown: shown anew.
        let (named, _) = self.named_at(i);
        if let Some(new) = named.iter().find(|p| !look.named().contains(p)) {
            anyhow::bail!("{} is named at {new} by now: nothing deleted", w.name);
        }
        let file = self.ws.item(i).file.clone();
        let r = delete::run(
            &mut self.ws,
            &DeleteArgs {
                items: vec![w.origin.clone()],
                expected: look.expected().to_vec(),
                force: !named.is_empty(),
                keep_text: false,
            },
        )?;
        let read = self.reload_written();
        // Not waited for to come back, as one gone from the disk is.
        self.lost = None;
        let from = match r.files_removed.is_empty() {
            true => format!("from {file}"),
            false => format!("and {file}, which held nothing else"),
        };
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
