//! What the user saw before a write ([`Seen`]), so that none is made over something else:
//! compared again under the write lock, and asked about anew when it changed.

use super::wizard::Stop;
use super::*;

/// What a question is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum What {
    /// The field `name` of an item (by id) or of a document (by its path).
    Field { of: String, name: String },
    /// The title of an item, by id.
    Title(String),
    /// Whether an item, by id, is obsolete.
    Obsolete(String),
    /// A list or table of the open document.
    List(Box<DocShown>),
}

/// A value as it was when its question opened; `None`: not set. The value alone: another
/// field changed meanwhile does not matter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) struct Value {
    pub(super) what: What,
    was: Option<String>,
}

impl Value {
    /// The list or table `shown`, as it is written.
    pub(super) fn of_list(shown: DocShown) -> Value {
        Value {
            what: What::List(Box::new(shown)),
            was: None,
        }
    }
}

/// What a write was decided on. [`App::locked`], which every write of the terminal UI runs
/// in, takes one: a write that does not say what the user saw does not compile. A new kind
/// of dialog says it in [`App::seen_by`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum Seen {
    /// Items or texts as they were read, by their hashes: given to the operation, which
    /// compares them with what the files hold (`expected`, ADR 0022).
    Hash(Vec<String>),
    /// Links with the same small change, by the id of their group, a hash of all it holds:
    /// given to `tyr review --group`, which works the groups out again (ADR 0057).
    Group(String),
    /// One value, compared under the lock.
    Value(Value),
    /// The targets of new links, by the hashes the wizard keeps with its answers
    /// ([`App::note_read`]): the operation compares them, and a link to another text waits for a
    /// review; nothing is refused.
    Linked,
    /// Nothing is compared, and why nothing unseen is written over.
    NotAsked(&'static str),
}

/// The item that the answer `a` names, `ITEM` or `LINKTYPE=ITEM`.
fn item_of(a: &str) -> &str {
    a.split_once('=').map_or(a, |(_, item)| item)
}

impl Wizard {
    /// The hash of the item that the answer `a` names, as it was when it was given; empty when
    /// it was not noted: the link then waits for a review.
    pub(super) fn read_of(&self, a: &str) -> String {
        self.read.get(item_of(a)).cloned().unwrap_or_default()
    }

    /// [`Wizard::read_of`] each of `links`, for `create`'s `links_read`.
    pub(super) fn links_read(&self, links: &[String]) -> Vec<String> {
        links.iter().map(|l| self.read_of(l)).collect()
    }
}

impl App {
    /// Keep with `w` which text the item named by `answer` has now: no rescan runs while a
    /// question is open, so it is the one the user chose. A refused write read the project again
    /// and opened the question once more: the same answer there is still about the first text.
    pub(super) fn note_read(&self, w: &mut Wizard, answer: &str) {
        let item = item_of(answer);
        if let Ok(r) = self.ws.resolve_any(item) {
            (w.read.entry(item.into())).or_insert_with(|| self.ws.item_ref(r).hash());
        }
    }

    /// Open question `p` of `w`, and keep what it shows of what the answer writes over.
    pub(super) fn ask(&self, w: &mut Wizard, p: Prompt) {
        w.prompt = p;
        w.seen = self.seen_by(w);
    }

    /// What the question open in `w` shows of what the last answer writes over; None while
    /// that is not shown yet, when nothing can be written.
    pub(super) fn seen_by(&self, w: &Wizard) -> Option<Seen> {
        let value = |what: What| {
            let was = self.value_now(&what).ok()?;
            Some(Seen::Value(Value { what, was }))
        };
        let id = || w.origin.clone();
        // No `_`: a new kind says what its write is decided on.
        match w.kind {
            WizardKind::SetField => match w.answers.as_slice() {
                [name] => value(What::Field {
                    of: id(),
                    name: name.clone(),
                }),
                _ => None,
            },
            WizardKind::Title => value(What::Title(id())),
            WizardKind::Obsolete => value(What::Obsolete(id())),
            WizardKind::RemoveList => {
                (self.list_to_remove(w)).map(|l| Seen::Value(Value::of_list(l)))
            }
            WizardKind::SetMany
            | WizardKind::LinkMany
            | WizardKind::Point
            | WizardKind::PointMany
            | WizardKind::UnlinkMany
            | WizardKind::MoveMany
            | WizardKind::Delete
            | WizardKind::Like
            | WizardKind::MoveChapter => match &w.prompt {
                Prompt::Look(l) => Some(Seen::Hash(l.expected().to_vec())),
                _ => None,
            },
            WizardKind::TurnBack => {
                let i = self.origin(w)?;
                Some(Seen::Hash(vec![self.ws.item(i).hash()]))
            }
            WizardKind::FromText => match (&w.seen, &w.prompt) {
                // The text as it was chosen, until the last question lists its items again.
                (Some(seen), p) if !matches!(p, Prompt::Pick(p) if lists_items(p)) => {
                    Some(seen.clone())
                }
                _ => self.chosen_hash().map(|h| Seen::Hash(vec![h])),
            },
            WizardKind::Link => Some(Seen::Linked),
            WizardKind::Unlink => Some(Seen::NotAsked("it names the one link it takes away")),
            WizardKind::Child | WizardKind::Sibling | WizardKind::Under => {
                // At a place found again.
                Some(Seen::Linked)
            }
            WizardKind::RefMention => Some(Seen::NotAsked("the key it links stays in the text")),
            WizardKind::RefList | WizardKind::RefQuery | WizardKind::RefTable => {
                Some(Seen::NotAsked("it adds to the text and takes nothing away"))
            }
            WizardKind::Move => Some(Seen::NotAsked("the item goes whole, as it is")),
            WizardKind::NewChapter => {
                Some(Seen::NotAsked("it adds a heading, at a place found again"))
            }
            WizardKind::Rename => Some(Seen::NotAsked(
                "the heading is found by its words, and what the name changes is shown again",
            )),
            WizardKind::ImpactBase => Some(Seen::NotAsked("it writes nothing")),
        }
    }

    /// Refuse what was answered when the value it was asked about is another by now.
    pub(super) fn still_as_seen(&self, seen: &Value) -> Result<()> {
        if let What::List(shown) = &seen.what {
            return self.line_of_list(shown).map(drop);
        }
        let now = self.value_now(&seen.what)?;
        if now == seen.was {
            return Ok(());
        }
        let name = match &seen.what {
            What::List(_) => "list".into(),
            What::Field { of, name } => {
                (self.field_def(of, name)).map_or_else(|| name.clone(), |f| self.name_shown(f))
            }
            What::Title(_) => "title".into(),
            // The other way round now, which is what was asked for.
            What::Obsolete(id) => {
                let name = self.ws.resolve(id).map(|i| self.name_of(i));
                let name = name.unwrap_or_else(|_| id.clone());
                let is = match now.as_deref() {
                    Some("true") => "obsolete",
                    _ => "active",
                };
                let said = format!("{name} is already {is}: nothing written");
                return Err(Already(said).into());
            }
        };
        let now = match (&now, &seen.what) {
            (None, _) => anyhow::bail!("its {name} was removed meanwhile: nothing written"),
            (Some(v), What::Field { of, name }) => match self.field_def(of, name) {
                Some(f) => self.values_shown(f, v),
                None => v.clone(),
            },
            (Some(v), _) => v.clone(),
        };
        let now = crate::render::first_line_of(&now);
        anyhow::bail!("its {name} was changed meanwhile, to {now}: nothing written")
    }

    /// The value as the project holds it now; an error when what has it is gone.
    fn value_now(&self, what: &What) -> Result<Option<String>> {
        let of = match what {
            What::Field { of, .. } | What::Title(of) | What::Obsolete(of) => of,
            // Known by its text ([`App::line_of_list`]).
            What::List(_) => return Ok(None),
        };
        let project = self.ws.project();
        let item = (self.ws.graph().by_id.get(of)).map(|&i| self.ws.item(i));
        let raw = match (item, project.doc(of)) {
            (Some(it), _) => &it.raw_fields,
            (None, Some(d)) => &d.raw_fields,
            (None, None) => return Err(Stop(format!("{of} is gone: nothing written")).into()),
        };
        Ok(match what {
            What::Field { name, .. } => (raw.iter())
                .find(|r| r.name == *name)
                .map(|r| r.value.trim().to_string()),
            What::Title(_) => item.map(|it| it.title_as_written(&project.model)),
            What::Obsolete(_) => item.map(|it| it.obsolete.to_string()),
            What::List(_) => None,
        })
    }

    /// The line that the list or table `shown` stands on now; an error when it reads
    /// otherwise by then.
    pub(super) fn line_of_list(&self, shown: &DocShown) -> Result<usize> {
        let snap = self.ws.snapshot();
        let project = snap.world().member(shown.project).map(|m| m.project);
        let (nth, of) = shown.same;
        let now = project.and_then(|p| {
            let same = lists_reading(p, &shown.file, &shown.hash);
            (same.len() == of).then(|| p.lists[same[nth]].line)
        });
        now.ok_or_else(|| {
            let (kind, line, file) = (shown.kind(), shown.line, &shown.file);
            anyhow::anyhow!(
                "the {kind} on line {line} of {file} was changed meanwhile: nothing written"
            )
        })
    }

    /// Whether the list or table that `w` asks to remove can still be asked about.
    pub(super) fn list_to_remove(&self, w: &Wizard) -> Option<DocShown> {
        (self.by_id(&w.origin).and_then(|r| self.shown_in_doc(r))).filter(|s| !s.named)
    }

    /// The definition of field `name` of the item or document `of`.
    fn field_def(&self, of: &str, name: &str) -> Option<&tyr_core::model::FieldDef> {
        let model = &self.ws.project().model;
        match self.ws.graph().by_id.get(of) {
            Some(&i) => model.item_type(&self.ws.item(i).item_type)?.field(name),
            None => model.documents.field(name),
        }
    }
}

/// Whether `p` is the last question of [`WizardKind::FromText`], which lists the items.
pub(super) fn lists_items(p: &Picker) -> bool {
    p.options
        .first()
        .is_some_and(|o| o.value.starts_with(super::itemize::MAKE))
}

/// The lists and tables of `file` whose text has the hash `hash`, in the file's order.
pub(super) fn lists_reading(p: &tyr_core::scan::Project, file: &str, hash: &str) -> Vec<usize> {
    (0..p.lists.len())
        .filter(|&li| p.lists[li].file == file && p.lists[li].hash == hash)
        .collect()
}

/// What was asked for is so already: the dialog closes with it, and it is no error.
#[derive(Debug)]
pub(super) struct Already(pub String);

impl std::fmt::Display for Already {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Already {}
