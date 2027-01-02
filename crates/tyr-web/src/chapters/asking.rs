//! What the form of a document's chapters asks: a chapter being moved or renamed, or a new one, or its text, where
//! from and to, and what is chosen and typed, as its draft keeps it.

use super::*;
use tyr_core::shell::Word;
use tyr_core::words;

/// A place in a draft: its word and line (`after 12`), read with less code than its type.
mod at_words {
    use super::ChapterAt;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(at: &Option<ChapterAt>, s: S) -> Result<S::Ok, S::Error> {
        let words = match at {
            None => String::new(),
            Some(ChapterAt::End) => "end 0".into(),
            Some(ChapterAt::Before { line }) => format!("before {line}"),
            Some(ChapterAt::After { line }) => format!("after {line}"),
            Some(ChapterAt::Under { line }) => format!("under {line}"),
        };
        words.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ChapterAt>, D::Error> {
        let words = String::deserialize(d)?;
        let at = words.split_once(' ').and_then(|(w, line)| {
            let line = line.parse().ok()?;
            Some(match w {
                "before" => ChapterAt::Before { line },
                "after" => ChapterAt::After { line },
                "under" => ChapterAt::Under { line },
                _ => ChapterAt::End,
            })
        });
        Ok(at)
    }
}

/// What the form is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Move,
    New,
    Rename,
    /// Text where there is none, or more of it.
    Text,
}

impl Kind {
    /// The button that does it.
    pub(super) fn word(self) -> &'static str {
        match self {
            Kind::Move => "Move",
            Kind::New => "Create",
            Kind::Rename => "Rename",
            Kind::Text => "Write",
        }
    }

    /// What was done, as the notice begins.
    pub(super) fn done(self) -> &'static str {
        match self {
            Kind::Move => "Moved",
            Kind::New => "New chapter",
            Kind::Rename => "Renamed",
            Kind::Text => "Text written",
        }
    }
}

/// What the form asks about: the document and its chapter, and where it goes, as last read,
/// and what is chosen and typed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Asking {
    #[serde(default)]
    pub(super) kind: Kind,
    pub(super) project: String,
    /// The document it is in, and the line of its heading there, or of the one a new chapter
    /// was asked for from; 0 for the document's end.
    pub(super) from: Outline,
    pub(super) line: usize,
    /// The document it goes to, as it is now.
    pub(super) to: Places,
    #[serde(with = "at_words")]
    pub(super) at: Option<ChapterAt>,
    /// What is typed as the path of a new file, while that is chosen.
    pub(super) making: Option<String>,
    /// Where a text goes: beside an item too.
    #[serde(default)]
    pub(super) spot: Option<Spot>,
    /// The heading typed for a new chapter, or a chapter's new one; or the text.
    #[serde(default)]
    pub(super) text: String,
    /// Something was chosen or typed.
    pub(super) touched: bool,
    /// The form asks for the chapter too: opened from Go to.
    pub(super) pick: bool,
    /// Its heading is no longer in the document.
    pub(super) gone: bool,
    /// The chapter as last looked at (`expected`): another one is said to have changed.
    pub(super) seen: Option<String>,
    /// The form before the file chosen, while that is read: it offers nothing yet, and one
    /// that can't be read gives this back.
    #[serde(skip)]
    pub(super) before: Option<Box<Asking>>,
}

impl Asking {
    /// The chapter of the heading on `line` of `from`, where it is now.
    pub(super) fn open(
        project: &str,
        kind: Kind,
        from: Outline,
        line: usize,
        pick: bool,
    ) -> Asking {
        let mut m = Asking {
            kind,
            project: project.to_string(),
            line,
            pick,
            ..Asking::default()
        };
        m.go_into(Places {
            file: from.file.clone(),
            outline: Some(from.clone()),
            ..Places::default()
        });
        m.from = from;
        m.at = m.start();
        m.spot = m.start_spot();
        if let (Kind::Rename, Some(c)) = (kind, m.chapter()) {
            m.text = c.heading.text;
        }
        m
    }

    pub(super) fn chapter(&self) -> Option<ChapterOf> {
        self.from.chapter(self.line).filter(|_| !self.gone)
    }

    /// What the form is headed with.
    pub(super) fn title(&self) -> String {
        match self.kind {
            Kind::Move => format!("Move the chapter {}", self.name()),
            Kind::New => format!("New chapter in {}", self.from.file),
            Kind::Rename => format!("Rename the heading {}", self.name()),
            Kind::Text => format!("Write text in {}", self.from.file),
        }
    }

    /// Whether what it does is looked at first.
    pub(super) fn looks(&self) -> bool {
        matches!(self.kind, Kind::Move | Kind::Rename)
    }

    /// Whether something is typed that would be lost with it.
    pub(super) fn typed(&self) -> bool {
        match self.kind {
            Kind::New | Kind::Text => !self.text.trim().is_empty(),
            Kind::Rename => !self.here(),
            Kind::Move => false,
        }
    }

    /// Whether `o` asks for the same: the draft of one is gone on with by the other.
    pub(super) fn same(&self, o: &Asking) -> bool {
        (self.kind, &self.from.file, self.name()) == (o.kind, &o.from.file, o.name())
    }

    /// Its heading, with what tells it from its equals.
    pub(super) fn name(&self) -> String {
        (self.from.headings().find(|h| h.line == self.line)).map_or_else(String::new, |h| h.label())
    }

    /// To `to`, at no place yet.
    pub(super) fn go_into(&mut self, to: Places) {
        (self.to, self.at, self.making, self.before) = (to, None, None, None);
    }

    /// The places of the file chosen, in the core's words.
    pub(super) fn places(&self) -> ChapterPlaces {
        match &self.to.outline {
            _ if self.kind == Kind::New => self.from.new_chapter_places(),
            _ if self.kind != Kind::Move => ChapterPlaces::default(),
            Some(to) if !self.gone && self.making.is_none() => {
                self.from.chapter_places(self.line, to)
            }
            _ => ChapterPlaces::default(),
        }
    }

    /// The place a file starts on: the chapter's own, or the only one; of a new chapter after
    /// the one it was asked for from, else the last.
    pub(super) fn start(&self) -> Option<ChapterAt> {
        let places = self.places().places;
        if self.kind == Kind::New {
            let line = self.line;
            let there = |at: &ChapterAt| places.iter().any(|p| p.at == *at);
            let near = [ChapterAt::After { line }, ChapterAt::Under { line }];
            return (near.into_iter().find(there)).or(places.last().map(|p| p.at));
        }
        let own = places.iter().find(|p| p.here);
        let one = places.first().filter(|_| places.len() == 1);
        own.or(one).map(|p| p.at)
    }

    /// The places of a text, down the page, in the core's words.
    pub(super) fn spots(&self) -> Vec<(Spot, String)> {
        if self.kind != Kind::Text {
            return Vec::new();
        }
        let all = self.from.places_down().into_iter();
        let mut all: Vec<_> = (all
            .filter(|(at, _)| !matches!(at, Spot::Under { first: true, .. })))
        .map(|(at, p)| (at, p.text))
        .collect();
        if all.is_empty() {
            all.push((Spot::End, format!("at the end of {}", self.from.file)));
        }
        all
    }

    /// Under the heading a text was asked for from, else at the end.
    fn start_spot(&self) -> Option<Spot> {
        let mut all = self.spots();
        let own = new_item::under_line(self.line, false);
        match all.iter().any(|(at, _)| *at == own) {
            true => Some(own),
            false => all.pop().map(|(at, _)| at),
        }
    }

    /// The text as it is written, its tags of items, fields and links as text; or why it is
    /// refused: a heading in it that would end the chapter it goes under, or take the items
    /// below it from theirs.
    fn prose(&self) -> Result<String, String> {
        let said = |level: usize, t: &str, what: &str, way: &str| {
            let new = "or make a chapter with New chapter…";
            Err(format!(
                "the heading '{t}' in it is at level {level} and would {what}: {way}, {new}"
            ))
        };
        match self.spot {
            Some(Spot::Under { line, .. }) => {
                if let Some(h) = self.from.headings().find(|h| h.line == line)
                    && let Some((level, t)) = tyr_core::markdown::ends_chapter(&self.text, h.level)
                {
                    let what = format!("end the chapter {}", h.text);
                    return said(level, &t, &what, "give it more #");
                }
            }
            Some(Spot::Before(_) | Spot::After(_)) => {
                if let Some((_, level, t)) = tyr_core::markdown::headings(&self.text).first() {
                    let what = "take the items below it from their heading";
                    return said(*level, t, what, "choose a place under a heading");
                }
            }
            _ => {}
        }
        Ok(tyr_core::edit::structure_tags_as_text(&self.text))
    }

    /// Whether the place chosen is the one it has, or the name.
    pub(super) fn here(&self) -> bool {
        match self.kind {
            Kind::New | Kind::Text => false,
            Kind::Rename => (self.chapter()).is_some_and(|c| c.heading.text == self.text.trim()),
            Kind::Move => (self.places().places.iter()).any(|p| p.here && Some(p.at) == self.at),
        }
    }

    /// The heading or text as it will be written, or why it is refused; `None` for one that is none
    /// or without a place yet.
    pub(super) fn heading(&self) -> Option<Result<String, String>> {
        if self.kind == Kind::Move || self.text.trim().is_empty() {
            return None;
        }
        if self.kind == Kind::Text {
            return Some(self.prose());
        }
        let as_said = |e: tyr_core::Error| e.to_string();
        if self.kind == Kind::Rename {
            let whole = self.chapter()?.heading.whole;
            let new = tyr_core::markdown::heading_with(&whole, &self.text);
            return Some(new.map_err(as_said));
        }
        let places = self.places().places;
        let level = places.iter().find(|p| Some(p.at) == self.at)?.level;
        Some(tyr_core::markdown::new_heading(level, &self.text).map_err(as_said))
    }

    /// `edit_doc`'s arguments; `None` while something is to be chosen or typed. `may`:
    /// whether its items may be in a file.
    pub(super) fn args(&self, may: &dyn Fn(&str) -> bool) -> Option<Value> {
        if self.kind == Kind::New {
            let mut a = json!({"file": self.from.file, "add": self.heading()?.ok()?});
            let (how, line) = match self.at? {
                ChapterAt::Before { line } => ("before", line),
                ChapterAt::After { line } => ("after", line),
                ChapterAt::Under { line } => ("under", line),
                ChapterAt::End => return Some(a),
            };
            a[how] = json!(self.from.headings().find(|h| h.line == line)?.written());
            return Some(a);
        }
        if self.kind == Kind::Text {
            let mut a = json!({"file": self.from.file, "add": self.heading()?.ok()?});
            match self.spot.as_ref()? {
                Spot::Before(id) => a["before"] = json!(id),
                Spot::After(id) => a["after"] = json!(id),
                Spot::Under { line, .. } => {
                    let h = self.from.headings().find(|h| h.line == *line)?;
                    a["under"] = json!(h.written());
                }
                _ => {}
            }
            return Some(a);
        }
        let chapter = self.chapter()?;
        if self.kind == Kind::Rename {
            return Some(json!({
                "file": self.from.file,
                "replace": chapter.heading.whole,
                "with": self.heading()?.ok()?,
                "line": self.line,
            }));
        }
        let args = match &self.making {
            Some(path) => {
                let path = path.trim();
                may(path).then(|| ChapterArgs {
                    file: self.from.file.clone(),
                    heading: chapter.heading.named(),
                    to: Some(path.to_string()),
                    ..ChapterArgs::default()
                })?
            }
            None => {
                (self.from).chapter_args(self.line, self.to.outline.as_ref()?, self.at.as_ref()?)?
            }
        };
        serde_json::to_value(args).ok()
    }

    /// Its files as they were read, `to` where it goes to another: a file just chosen is
    /// begun with, else what is chosen follows them.
    pub(super) fn read(&self, from: Option<Outline>, to: Option<Places>) -> Asking {
        if self.before.is_none() {
            return self.follow(from, to);
        }
        let mut m = self.follow(from, None);
        // Its own file: as it is now in both.
        let to = to.unwrap_or_else(|| Places {
            outline: Some(m.from.clone()),
            ..self.to.clone()
        });
        m.go_into(to);
        m.at = m.start();
        m
    }

    /// The same in both files as they are `now`: the chapter found by its heading, the place
    /// by the one it names. A file that is missing for now changes nothing.
    pub(super) fn follow(&self, from: Option<Outline>, to: Option<Places>) -> Asking {
        let mut m = self.clone();
        // A file that is not there for now, as while a branch is switched, says nothing.
        let from = from.filter(|o| !o.chapters.is_empty() || self.from.chapters.is_empty());
        let to = to.filter(|t| t.outline.is_some() || self.to.outline.is_none());
        let find = |was: &Outline, line: usize, now: &Outline| {
            let h = was.headings().find(|h| h.line == line)?;
            new_item::same_heading(was, h, now).map(|h| h.line)
        };
        let same = self.from.file == self.to.file;
        let to = match same {
            true => from.as_ref().map(|o| Places {
                outline: Some(o.clone()),
                ..self.to.clone()
            }),
            false => to,
        };
        if let Some(now) = from {
            // A new chapter or a text needs no heading: the document's end is there still.
            let end = (!self.looks()).then_some(0);
            let line = find(&self.from, self.line, &now).or(end);
            m.gone = line.is_none();
            // As it was is what finds it, and its place, again, should it come back.
            let Some(line) = line else { return m };
            (m.line, m.from) = (line, now);
            m.spot = match &self.spot {
                _ if !self.touched => m.start_spot(),
                Some(Spot::Under { line, .. }) => {
                    find(&self.from, *line, &m.from).map(|l| new_item::under_line(l, false))
                }
                at => at.clone(),
            };
            let all = m.spots();
            m.spot = (m.spot.take()).filter(|at| all.iter().any(|(x, _)| x == at));
        }
        let (Some(now), None) = (to, &self.making) else {
            return m;
        };
        let line = |line: usize| find(self.to.outline.as_ref()?, line, now.outline.as_ref()?);
        let at = self.at.and_then(|at| {
            Some(match at {
                ChapterAt::Before { line: l } => ChapterAt::Before { line: line(l)? },
                ChapterAt::After { line: l } => ChapterAt::After { line: line(l)? },
                ChapterAt::Under { line: l } => ChapterAt::Under { line: line(l)? },
                ChapterAt::End => at,
            })
        });
        if now.outline.is_some() || !same {
            m.to = now;
        }
        let there = |p: ChapterAt| m.places().places.iter().any(|x| x.at == p);
        m.at = match self.touched {
            true => at.filter(|p| there(*p)),
            false => m.start(),
        };
        m
    }

    /// Another chapter of the same document, the one on `line`: the file and the place stay
    /// where they work for it too.
    pub(super) fn of_chapter(&self, line: usize, may: &dyn Fn(&Asking, &str) -> bool) -> Asking {
        let mut m = Asking::open(&self.project, self.kind, self.from.clone(), line, self.pick);
        let other = self.to.file != self.from.file;
        if let Some(path) = &self.making {
            m.go_into(Places::default());
            m.making = Some(path.clone());
        } else if other && self.before.is_none() && may(&m, &self.to.file) {
            m.go_into(self.to.clone());
            m.at = m.start();
        }
        let there = |p: &ChapterAt| m.places().places.iter().any(|x| x.at == *p);
        let kept = self.at.filter(|p| !self.here() && there(p));
        m.touched =
            self.touched && (m.making.is_some() || m.to.file != m.from.file || kept.is_some());
        m.at = kept.or(m.at);
        m
    }

    /// As it is kept in a draft: the headings find the chapter and the place again.
    pub(super) fn to_keep(&self) -> Asking {
        let mut m = self.clone();
        for o in [Some(&mut m.from), m.to.outline.as_mut()]
            .into_iter()
            .flatten()
        {
            o.chapters.iter_mut().for_each(|c| c.parts.clear());
        }
        m
    }
}

/// The command that does what `a`, arguments of `edit_doc`, asks for.
pub(super) fn command(a: &Value) -> Word {
    let file = a["file"].as_str().map(shell_word);
    let mut cmd = words!("tyr doc {}", file.unwrap_or_default());
    for k in [
        "move", "add", "replace", "with", "line", "before", "after", "under", "to",
    ] {
        let flag = format!("--{k}");
        let given = match &a[k] {
            Value::Number(n) => Some(words!("{flag} {n}")),
            v => v.as_str().map(|v| option(&flag, v)),
        };
        if let Some(given) = given {
            cmd = words!("{} {}", cmd, given);
        }
    }
    cmd
}
