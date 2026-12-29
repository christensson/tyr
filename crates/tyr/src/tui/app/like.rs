//! A new item like the focused one (`space` `N`, `tyr create --like`, ADR 0064): its title, its
//! key and what its type requires and it does not take, then what it takes and what not, shown
//! before it is written. `e` there writes its text in your editor, starting from the other
//! item's.

use super::itemize::Links;
use super::many::{Look, Tone, WRITE};
use super::place::title_hint;
use super::*;
use tyr_core::api::create::like::look::{self, LikeLook};
use tyr_core::api::wire::ForNew;

/// The item a new one is like, as it was read, and the text written for the new one.
#[derive(Debug, Clone)]
pub struct LikeAsk {
    pub(super) look: LikeLook,
    /// The text saved in your editor; none: the template's.
    text: Option<String>,
    /// The file it is in, until the item is written.
    kept: Option<PathBuf>,
    /// The editor failed after it saved: what is in the file is not in `text`.
    unread: bool,
}

/// The text of a new item, to be written in your editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikeText {
    /// The item it is like.
    pub name: String,
    pub start: String,
    pub kept: Option<PathBuf>,
}

/// Whether two texts have the same words.
fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

impl App {
    /// What a new item like item `i` takes of it.
    pub(super) fn like_ask(&self, i: usize) -> Result<LikeAsk> {
        Ok(LikeAsk {
            look: look::look(&self.ws, &self.ws.item(i).id)?,
            text: None,
            kept: None,
            unread: false,
        })
    }

    /// The fields asked for: those a new item of the type is, without what is taken.
    fn like_asked(&self, l: &LikeLook) -> Vec<tyr_core::model::FieldDef> {
        let def = self.ws.project().model.item_type(&l.item.item_type);
        (def.into_iter().flat_map(|d| d.asked_fields()))
            .filter(|f| !l.fields.iter().any(|t| t.name == f.name))
            .cloned()
            .collect()
    }

    /// The next question for a new item like another: the place in a source file, the title,
    /// the fields, the links it must have and does not take, and at last what is written.
    pub(super) fn like_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let gone = || anyhow::anyhow!("item not found");
        let (i, ask) = (self.origin(w).zip(w.like.as_ref())).ok_or_else(gone)?;
        let (a, ty) = (&w.answers, &ask.look.item.item_type);
        if a.last().is_some_and(|a| a == WRITE) {
            return Ok(None);
        }
        let new = ForNew {
            item_type: ty.clone(),
            after: Some(w.origin.clone()),
            ..Default::default()
        };
        if a.is_empty()
            && let Some(p) = self.new_item_places(&self.ws.item(i).file, &new)?
        {
            return Ok(Some(Prompt::Pick(p)));
        }
        if let Some(spot) = w.placed() {
            self.still_offered(spot)?;
        }
        let base = usize::from(w.placed().is_some());
        if a.len() == base {
            return Ok(Some(Prompt::Input(Input {
                title: format!("New item like {}: title", w.name),
                hint: title_hint(),
                value: String::new(),
            })));
        }
        let asked = self.like_asked(&ask.look);
        let k = a.len() - base - 1;
        if let Some(f) = k.checked_sub(1).and_then(|k| asked.get(k)) {
            self.check_answer(ty, f, &a[a.len() - 1])?;
        }
        if let Some(f) = asked.get(k) {
            let at = KeyAt {
                beside: Some(i),
                file: w.placed().map(|s| s.file.clone()),
                ..Default::default()
            };
            return Ok(Some(self.field_prompt(ty, f, &at)));
        }
        let links = Links {
            item_type: ty,
            near: &[],
            after: None,
            may_wait: true,
        };
        let taken = ask.look.links.iter().map(|l| format!("{}=", l.link_type));
        let given: Vec<String> = taken.chain(a[base + 1 + asked.len()..].to_vec()).collect();
        if let Some(p) = self.next_link(&links, &given, |_| false) {
            return Ok(Some(Prompt::Pick(p)));
        }
        self.like_look(w, ask, &asked, base).map(Some)
    }

    /// The last page: what is written, what of the other item is in it and what not.
    fn like_look(
        &self,
        w: &Wizard,
        ask: &LikeAsk,
        asked: &[tyr_core::model::FieldDef],
        base: usize,
    ) -> Result<Prompt> {
        let (l, a) = (&ask.look, &w.answers);
        let key = asked.iter().position(|f| f.unique);
        let new = key.map(|k| a[base + 1 + k].clone());
        let new = new.filter(|k| !k.is_empty());
        let title = match a[base].is_empty() {
            true => tyr_core::template::TITLE_PLACEHOLDER,
            false => &a[base],
        };
        let name = new.as_ref().map_or(String::new(), |n| format!("{n}  "));
        let mut lines = vec![(Tone::Main, format!("{name}{title}"))];
        if let Some(p) = self.wizard_place(w) {
            let file = w.placed().map_or(&l.item.file, |s| &s.file);
            lines.push((Tone::Row, format!("{}, {file}", p.text)));
        }
        let given = (asked.iter().enumerate())
            .filter(|(k, _)| Some(*k) != key)
            .map(|(k, f)| (f, &a[base + 1 + k]))
            .filter(|(_, v)| !v.is_empty())
            .map(|(f, v)| format!("{} {}", self.name_shown(f), self.values_shown(f, v)));
        let links = (a[base + 1 + asked.len()..].iter())
            .filter_map(|x| x.split_once('=').filter(|(_, to)| !to.is_empty()))
            .map(|(ty, to)| {
                let to = self.ws.resolve_any(to).map(|r| self.ws.summary_ref(r));
                format!("{ty} → {}", to.map(|s| s.full_name()).unwrap_or_default())
            });
        let given: Vec<String> = given.chain(links).collect();
        if !given.is_empty() {
            lines.push((Tone::Row, given.join(", ")));
        }
        let fields = l
            .fields
            .iter()
            .map(|f| format!("{} {}", f.shown.0, f.shown.1));
        let links = l.link_words().map(|(w, review)| match review {
            true => format!("{w} (to review)"),
            false => w,
        });
        let taken: Vec<String> = fields.chain(links).collect();
        lines.push((
            Tone::Row,
            match taken.is_empty() {
                true => format!("as {}: nothing but its type", w.name),
                false => format!("as {}: {}", w.name, taken.join(", ")),
            },
        ));
        if !l.left_out.is_empty() {
            lines.push((Tone::Row, format!("not taken: {}", l.left_out.join(", "))));
        }
        lines.push(match &ask.text {
            None if l.text.trim().is_empty() => {
                (Tone::Row, "text: the template's. e: write it now".into())
            }
            None => (
                Tone::Row,
                format!(
                    "text: the template's. e: write it now, starting from that of {}",
                    w.name
                ),
            ),
            Some(t) if same_words(t, &l.text) => (
                Tone::Warn,
                format!("The text is still that of {}. e: change it", w.name),
            ),
            Some(t) => {
                let first = crate::render::first_line_of(t);
                (Tone::Row, format!("text: {first}. e: change it"))
            }
        });
        if let Some(none) = l.not_linked(new.as_deref().unwrap_or("the new one")) {
            lines.push((Tone::Faint, none));
        }
        let title = format!("New item like {}", w.name);
        let look = Look::new(title, lines, Some("create".into())).with_keys("e: text");
        Ok(Prompt::Look(look.of(vec![l.hash.clone()], Vec::new())))
    }

    /// After `e` refused the write or an answer: the item it is like is read again. What it is
    /// asked for by then may be another question than the one answered, which is asked anew.
    pub(super) fn ask_like_again(&self, w: &mut Wizard, e: &anyhow::Error) -> bool {
        let Some(now) = self.origin(w).and_then(|i| self.like_ask(i).ok()) else {
            return false;
        };
        let Some(ask) = &mut w.like else { return false };
        let questions = |l: &LikeLook| {
            let fields = self.like_asked(l).into_iter().map(|f| f.name);
            let links = l.links.iter().map(|l| l.link_type.clone());
            (
                fields.collect::<Vec<_>>(),
                links.collect::<std::collections::BTreeSet<_>>(),
            )
        };
        let same = questions(&ask.look) == questions(&now.look);
        ask.look = now.look;
        if !same {
            let title = 1 + usize::from(w.placed().is_some());
            w.answers.truncate(title + 1);
        }
        let asked = self.ask_again(w, e);
        // What would be written is always shown again first.
        w.later.retain(|a| a != WRITE);
        asked
    }

    /// `e` on the last page: your editor on the text so far, else on the other item's.
    pub(in crate::tui) fn like_edit(&self, w: &Wizard) -> Option<LikeText> {
        let ask = w.like.as_ref()?;
        matches!(w.prompt, Prompt::Look(_)).then(|| LikeText {
            name: w.name.clone(),
            start: format!("{}\n", ask.look.text.trim_end()),
            kept: ask.kept.clone(),
        })
    }

    /// What came of the text in your editor: into the page that is still open. Nothing saved
    /// leaves the text as it was; an empty one is the template's again.
    pub fn like_text(&mut self, e: &LikeText, t: crate::tui::Typed) -> String {
        let Mode::Wizard(mut w) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return format!("your text is kept in {}", t.path.display());
        };
        let mut said = String::new();
        if let Some(ask) = &mut w.like {
            ask.kept = Some(t.path.clone());
            ask.unread = t.failed.is_some() && t.text != e.start.trim();
            if let Some(why) = &t.failed {
                said = match ask.unread {
                    true => format!("error: {why}; your text is kept in {}", t.path.display()),
                    false => format!("error: {why}"),
                };
            } else if ask.text.is_none() && t.text == e.start.trim() {
                said = "nothing changed in it: the text stays the template's".into();
            } else {
                ask.text = Some(t.text).filter(|t| !t.is_empty());
            }
        }
        if let Ok(Some(p)) = self.like_prompt(&w) {
            self.ask(&mut w, p);
        }
        self.mode = Mode::Wizard(w);
        said
    }

    /// The dialog closes without an item: a text written is not thrown away, and named.
    pub(super) fn like_left(&self, w: &Wizard) -> Option<String> {
        let ask = w.like.as_ref()?;
        let kept = ask.kept.as_ref()?;
        if ask.text.is_none() && !ask.unread {
            let _ = std::fs::remove_file(kept);
            return None;
        }
        Some(format!("your text is kept in {}", kept.display()))
    }

    /// `tyr create --like`, refused when that item is not as it was shown.
    pub(super) fn make_like(&mut self, w: &Wizard, read: Vec<String>) -> Result<String> {
        let gone = || anyhow::anyhow!("item not found");
        let (i, ask) = (self.origin(w).zip(w.like.as_ref())).ok_or_else(gone)?;
        if (read.first()).is_none_or(|h| *h != self.ws.item(i).hash()) {
            anyhow::bail!(
                "{} was changed meanwhile, nothing written: this is what the new item takes now",
                w.name
            );
        }
        let base = usize::from(w.placed().is_some());
        let a = &w.answers;
        let mut args = CreateArgs {
            like: Some(w.origin.clone()),
            title: Some(a[base].clone()).filter(|t| !t.is_empty()),
            text: ask.text.clone(),
            ..Default::default()
        };
        let asked = self.like_asked(&ask.look);
        for (f, v) in asked.iter().zip(a.iter().skip(base + 1)) {
            if f.required || !v.is_empty() {
                args.fields.push(format!("{}={v}", f.name));
            }
        }
        let links = a.iter().skip(base + 1 + asked.len());
        let links = links.filter(|l| *l != WRITE && !l.ends_with('='));
        args.link.extend(links.cloned());
        match w.placed() {
            Some(spot) => self.put_at(&mut args, spot)?,
            // In a source file with the one place there is: its comment.
            None => args.after = Some(w.origin.clone()),
        }
        let r = match create::run_any(&mut self.ws, &args)? {
            create::CreateOutput::One(r) => r,
            create::CreateOutput::Many(_) => anyhow::bail!("one item was asked for"),
        };
        let name = (r.key.clone()).unwrap_or_else(|| tyr_core::scan::short_id(&r.id).to_string());
        let mut said = (r.like.as_ref()).map_or(format!("created {name}"), |l| l.said(&name));
        if let Some(note) = r.place.as_ref().and_then(|p| p.note.as_ref()) {
            said.push_str(&format!(" · {note}"));
        }
        if ask.text.is_none() {
            said.push_str(" · e writes its text");
        }
        match &ask.kept {
            Some(kept) if ask.unread => {
                said.push_str(&format!(" · your text is kept in {}", kept.display()));
            }
            Some(kept) => {
                let _ = std::fs::remove_file(kept);
            }
            None => {}
        }
        Ok(match self.after_create(w, &r, None) {
            Ok(findings) => with_findings(said, &findings),
            Err(e) => format!("{said} · error: {e:#}"),
        })
    }
}
