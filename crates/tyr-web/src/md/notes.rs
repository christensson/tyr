//! Footnotes of a text that is read: numbered by the core's rule (`tyr_core::markdown::Notes`),
//! a number leading to its note and back, inside the page.

use std::cell::{Cell, RefCell};

use tyr_core::markdown::{Note, Notes};

use super::{Block, Image, Resolve, blocks, escape};

/// The footnotes of a text while it is rendered.
pub struct Noted {
    notes: RefCell<Notes>,
    /// What the ids of its notes start with: other texts stand on the same page.
    id: String,
    /// The numbers up to this one have been written in the text: a note leads back to the first.
    written: RefCell<Vec<bool>>,
    /// Only the numbers are wanted.
    counting: Cell<bool>,
}

impl Noted {
    /// `text` without its footnotes, and these; `None` where it has none.
    pub fn take(text: &str, id: &str) -> Option<(String, Noted)> {
        if !text.contains("[^") {
            return None;
        }
        let (body, notes) = Notes::take(text);
        let noted = Noted {
            notes: RefCell::new(notes),
            id: id.to_string(),
            written: RefCell::default(),
            counting: Cell::new(false),
        };
        let none = noted.notes.borrow().is_empty();
        (!none).then_some((body, noted))
    }

    /// The next note to list: borrowed no longer, since reading it may number others.
    fn next(&self) -> Option<Note> {
        self.notes.borrow_mut().next_listed().map(|n| n.0)
    }

    /// The reference to the note `label`; `None` where there is no such note.
    pub(super) fn reference(&self, label: &str, in_link: bool) -> Option<String> {
        let n = self.notes.borrow_mut().number(label)?;
        if self.counting.get() {
            return Some(String::new());
        }
        let mut written = self.written.borrow_mut();
        if written.len() <= n {
            written.resize(n + 1, false);
        }
        if in_link {
            return Some(format!("<sup class=\"fn\">{n}</sup>"));
        }
        let to = format!("fn-{}-{n}", self.id);
        let id = match std::mem::replace(&mut written[n], true) {
            true => String::new(),
            false => format!(" id=\"{}\"", escape(&format!("ref-{to}"))),
        };
        Some(format!(
            "<sup class=\"fn\"><a{id} href=\"#{0}\" data-note=\"{0}\" aria-label=\"Footnote {n}\">{n}</a></sup>",
            escape(&to)
        ))
    }

    /// The notes at the text's end, `r` rendering each.
    pub(super) fn list(&self, r: &dyn Resolve, out: &mut String) {
        out.push_str("<div class=\"footnotes\" role=\"group\" aria-label=\"Footnotes\"><ol>");
        while let Some(note) = self.next() {
            let lines: Vec<&str> = note.text.lines().collect();
            let mut html = String::new();
            blocks(&lines, r, &mut html);
            out.push_str(&self.entry(note.number, true, true, &html));
        }
        out.push_str("</ol></div>");
    }

    /// A note, or some lines of one: `starts` with its number, `ends` with the way back.
    fn entry(&self, n: usize, starts: bool, ends: bool, html: &str) -> String {
        let id = escape(&format!("fn-{}-{n}", self.id));
        let back = match self.written.borrow().get(n) {
            Some(true) if ends => format!(
                "\u{a0}<a class=\"fn-back\" href=\"#ref-{id}\" data-note=\"ref-{id}\" title=\"Back to the text\" aria-label=\"Back to footnote {n} in the text\">↩</a>"
            ),
            _ => String::new(),
        };
        let html = match html.strip_suffix("</p>") {
            Some(h) => format!("{h}{back}</p>"),
            None => format!("{html}{back}"),
        };
        match starts {
            true => format!("<li id=\"{id}\" value=\"{n}\" tabindex=\"-1\">{html}</li>"),
            false => format!("<li class=\"goes-on\">{html}</li>"),
        }
    }

    /// Numbers all notes as they are when `text`, the text with its notes, is read as a whole.
    pub fn count(&self, body: &str, read: &dyn Fn(&str) -> String) {
        self.counting.set(true);
        read(body);
        while let Some(note) = self.next() {
            read(&note.text);
        }
        self.counting.set(false);
    }

    /// The lines `lines` of the text, from its line `first`, whose notes stay where they are
    /// written; `None` where they hold none. [`Noted::count`] comes first.
    pub fn in_place(
        &self,
        first: usize,
        lines: &[&str],
        read: &dyn Fn(&str) -> String,
    ) -> Option<String> {
        let note_at = |k: usize| self.notes.borrow().at_line(first + k).cloned();
        let notes: Vec<Option<Note>> = (0..lines.len()).map(note_at).collect();
        if notes.iter().all(Option::is_none) {
            return None;
        }
        let (mut out, mut k, mut list) = (String::new(), 0, false);
        while k < lines.len() {
            let same = |j: &usize| {
                notes[*j].as_ref().map(|n| &n.lines) == notes[k].as_ref().map(|n| &n.lines)
            };
            let end = (k..lines.len()).take_while(same).count() + k;
            if list != notes[k].is_some() {
                list = !list;
                out.push_str(match list {
                    true => {
                        "<div class=\"footnotes here\" role=\"group\" aria-label=\"Footnotes\"><ol>"
                    }
                    false => "</ol></div>",
                });
            }
            match &notes[k] {
                None => out.push_str(&read(&lines[k..end].join("\n"))),
                Some(note) => {
                    // Its own text has the marker and the indent taken off.
                    let from = first + k - note.lines.start;
                    let own: Vec<&str> = note.text.lines().skip(from).take(end - k).collect();
                    let ends = first + end == note.lines.end;
                    out.push_str(&self.entry(note.number, from == 0, ends, &read(&own.join("\n"))));
                }
            }
            k = end;
        }
        if list {
            out.push_str("</ol></div>");
        }
        Some(format!("<div>{out}</div>"))
    }
}

/// `r` with the footnotes of its text.
pub struct WithNotes<'a>(pub &'a dyn Resolve, pub &'a Noted);

impl Resolve for WithNotes<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.0.item(target)
    }
    fn read(&self) -> bool {
        self.0.read()
    }
    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        self.0.doc(url)
    }
    fn query_fails(&self, attrs: &str) -> Option<String> {
        self.0.query_fails(attrs)
    }
    fn table(&self, key: &str) -> Option<tyr_core::refs::Caption> {
        self.0.table(key)
    }
    fn image(&self, url: &str) -> Option<Image> {
        self.0.image(url)
    }
    fn reads(&self) -> Option<&str> {
        self.0.reads()
    }
    fn in_link(&self) -> bool {
        self.0.in_link()
    }
    fn notes(&self) -> Option<&Noted> {
        Some(self.1)
    }
}

/// A footnote in a text that shows its source: its label and its text.
pub(super) fn as_labelled(label: &str, html: &str, out: &mut dyn super::Sink) {
    out.block(Block::Footnote(&format!(
        "<sup>{}</sup> {html}",
        escape(label)
    )));
}
