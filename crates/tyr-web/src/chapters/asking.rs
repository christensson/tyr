//! A chapter being moved: where from and to, and what is chosen, as its form asks and its
//! draft keeps it.

use super::*;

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

/// A chapter being moved: where from and to, as last read, and what is chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Moving {
    pub(super) project: String,
    /// The document it is in, and the line of its heading there.
    pub(super) from: Outline,
    pub(super) line: usize,
    /// The document it goes to, as it is now.
    pub(super) to: Places,
    #[serde(with = "at_words")]
    pub(super) at: Option<ChapterAt>,
    /// What is typed as the path of a new file, while that is chosen.
    pub(super) making: Option<String>,
    /// Something was chosen.
    pub(super) touched: bool,
    /// The form asks for the chapter too: opened from Go to.
    pub(super) pick: bool,
    /// Its heading is no longer in the document.
    pub(super) gone: bool,
    /// The chapter as last looked at (`expected`): another one is said to have changed.
    pub(super) seen: Option<String>,
    /// The file chosen is being read: it offers nothing yet.
    #[serde(skip)]
    pub(super) reading: bool,
}

impl Moving {
    /// The chapter of the heading on `line` of `from`, where it is now.
    pub(super) fn open(project: &str, from: Outline, line: usize, pick: bool) -> Moving {
        let mut m = Moving {
            project: project.to_string(),
            line,
            pick,
            ..Moving::default()
        };
        m.go_into(Places {
            file: from.file.clone(),
            outline: Some(from.clone()),
            ..Places::default()
        });
        m.from = from;
        m.at = m.start();
        m
    }

    pub(super) fn chapter(&self) -> Option<ChapterOf> {
        self.from.chapter(self.line).filter(|_| !self.gone)
    }

    /// Its heading, with what tells it from its equals.
    pub(super) fn name(&self) -> String {
        (self.from.headings().find(|h| h.line == self.line)).map_or_else(String::new, |h| h.label())
    }

    /// To `to`, at no place yet.
    pub(super) fn go_into(&mut self, to: Places) {
        (self.to, self.at, self.making, self.reading) = (to, None, None, false);
    }

    /// The places of the file chosen, in the core's words.
    pub(super) fn places(&self) -> ChapterPlaces {
        match &self.to.outline {
            Some(to) if !self.gone && self.making.is_none() => {
                self.from.chapter_places(self.line, to)
            }
            _ => ChapterPlaces::default(),
        }
    }

    /// The place a file starts on: the chapter's own, or the only one.
    pub(super) fn start(&self) -> Option<ChapterAt> {
        let places = self.places().places;
        let own = places.iter().find(|p| p.here);
        let one = places.first().filter(|_| places.len() == 1);
        own.or(one).map(|p| p.at)
    }

    /// Whether the place chosen is the one it has.
    pub(super) fn here(&self) -> bool {
        (self.places().places.iter()).any(|p| p.here && Some(p.at) == self.at)
    }

    /// `edit_doc`'s arguments; `None` while something is to be chosen. `may`: whether its
    /// items may be in a file.
    pub(super) fn args(&self, may: &dyn Fn(&str) -> bool) -> Option<ChapterArgs> {
        let chapter = self.chapter()?;
        if let Some(path) = &self.making {
            let path = path.trim();
            return may(path).then(|| ChapterArgs {
                file: self.from.file.clone(),
                heading: chapter.heading.named(),
                to: Some(path.to_string()),
                ..ChapterArgs::default()
            });
        }
        (self.from).chapter_args(self.line, self.to.outline.as_ref()?, self.at.as_ref()?)
    }

    /// The same in both files as they are `now`: the chapter found by its heading, the place
    /// by the one it names. A file that is missing for now changes nothing.
    pub(super) fn follow(&self, from: Option<Outline>, to: Option<Places>) -> Moving {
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
            let line = find(&self.from, self.line, &now);
            m.gone = line.is_none();
            // As it was is what finds it, and its place, again, should it come back.
            let Some(line) = line else { return m };
            (m.line, m.from) = (line, now);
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
    pub(super) fn of_chapter(&self, line: usize, may: &dyn Fn(&Moving, &str) -> bool) -> Moving {
        let mut m = Moving::open(&self.project, self.from.clone(), line, self.pick);
        let other = self.to.file != self.from.file;
        if let Some(path) = &self.making {
            m.go_into(Places::default());
            m.making = Some(path.clone());
        } else if other && !self.reading && may(&m, &self.to.file) {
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
    pub(super) fn to_keep(&self) -> Moving {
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

/// The command that does what `a` asks for.
pub(super) fn command(a: &ChapterArgs) -> String {
    let mut cmd = format!(
        "tyr doc {} --move {}",
        shell_word(&a.file),
        shell_word(&a.heading)
    );
    let rest = [
        ("before", &a.before),
        ("after", &a.after),
        ("under", &a.under),
        ("to", &a.to),
    ];
    for (flag, v) in rest {
        if let Some(v) = v {
            cmd.push_str(&format!(" --{flag} {}", shell_word(v)));
        }
    }
    cmd
}
