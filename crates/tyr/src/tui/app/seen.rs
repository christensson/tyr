//! What the user saw when a question was asked, so that its answer is never written over
//! something else: read again under the write lock, and asked about anew when it changed.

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
}

/// A value as it was when its question opened; `None`: not set. The value alone: another
/// field changed meanwhile does not matter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) struct Value {
    what: What,
    was: Option<String>,
}

impl App {
    /// What the question that `w` asks now is about, as the user sees it.
    pub(super) fn seen_by(&self, w: &Wizard) -> Option<Value> {
        let what = match (&w.kind, w.answers.as_slice()) {
            (WizardKind::SetField, [name]) => What::Field {
                of: w.origin.clone(),
                name: name.clone(),
            },
            (WizardKind::Title, []) => What::Title(w.origin.clone()),
            (WizardKind::Obsolete, []) => What::Obsolete(w.origin.clone()),
            _ => return None,
        };
        let was = self.value_now(&what).ok()?;
        Some(Value { what, was })
    }

    /// Refuse what was answered when the value it was asked about is another by now.
    pub(super) fn still_as_seen(&self, seen: &Value) -> Result<()> {
        let now = self.value_now(&seen.what)?;
        if now == seen.was {
            return Ok(());
        }
        let name = match &seen.what {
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
        let (What::Field { of, .. } | What::Title(of) | What::Obsolete(of)) = what;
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
            What::Title(_) => item.map(|it| it.title.clone()),
            What::Obsolete(_) => item.map(|it| it.obsolete.to_string()),
        })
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

/// What was asked for is so already: the dialog closes with it, and it is no error.
#[derive(Debug)]
pub(super) struct Already(pub String);

impl std::fmt::Display for Already {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Already {}
