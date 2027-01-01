//! Fields of several lines (ADR 0027): read whole, and edited in the user's editor.

use super::*;

impl App {
    /// The focused item's fields of several lines that have a value, as a reader sees them.
    pub fn long_values(&self, i: tyr_core::graph::ItemRef) -> Vec<LongValue> {
        let it = self.ws.item_ref(i);
        let snap = self.ws.snapshot();
        let world = snap.world();
        let project = world.member(i.project).unwrap_or(world.own()).project;
        let Some(def) = project.model.item_type(&it.item_type) else {
            return Vec::new();
        };
        (def.fields.iter())
            .filter(|f| f.kind.is_long())
            .filter_map(|f| {
                let v = it.fields.get(&f.name)?.as_str()?;
                let markdown = matches!(f.kind, FieldKind::Markdown);
                Some(LongValue {
                    name: f.name.clone(),
                    value: if markdown {
                        tyr_core::refs::display_field(&world, i, &f.name, v)
                    } else {
                        v.to_string()
                    },
                    markdown,
                    links: if markdown {
                        Vec::new()
                    } else {
                        tyr_core::refs::field_autolinks(&world, i, &f.name, v)
                    },
                })
            })
            .collect()
    }

    /// Read the focused item's fields of several lines whole.
    pub(super) fn open_reader(&mut self) {
        let Some(f) = self.focus else { return };
        let sum = self.ws.summary_ref(f);
        self.mode = Mode::Reader(Reader {
            name: sum.key.clone().unwrap_or(sum.short_id.clone()),
            fields: self.long_values(f),
            scroll: 0,
            max: Default::default(),
        });
    }

    pub(super) fn reader_key(&mut self, mut r: Reader, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let by: Option<i32> = match key.code {
            KeyCode::Up | KeyCode::Char('k') if !ctrl => Some(-1),
            KeyCode::Down | KeyCode::Char('j') if !ctrl => Some(1),
            KeyCode::PageUp => Some(-10),
            KeyCode::PageDown | KeyCode::Char(' ') => Some(10),
            KeyCode::Char('u') if ctrl => Some(-10),
            KeyCode::Char('d') if ctrl => Some(10),
            KeyCode::Home | KeyCode::Char('g') => Some(-100_000),
            KeyCode::End | KeyCode::Char('G') => Some(100_000),
            _ => None,
        };
        match (by, key.code) {
            (Some(by), _) => {
                let max = i32::from(r.max.get());
                r.scroll = (i32::from(r.scroll) + by).clamp(0, max) as u16;
            }
            (None, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('v')) => {
                return Action::None;
            }
            _ => {}
        }
        self.mode = Mode::Reader(r);
        Action::None
    }

    /// When the set-field wizard has chosen a field of several lines of an item: the edit
    /// in your editor, instead of a prompt.
    pub(super) fn long_field_edit(&self, w: &Wizard) -> Option<FieldEdit> {
        if w.kind != WizardKind::SetField || w.answers.len() != 1 {
            return None;
        }
        let o = self.origin(w)?;
        let it = &self.ws.project().items[o];
        let f = (self.ws.project().model.item_type(&it.item_type))?
            .field(&w.answers[0])
            .filter(|f| f.kind.is_long() && f.derive.is_none())?;
        let value = (it.raw_fields.iter())
            .find(|r| r.name == f.name)
            .map(|r| tyr_core::model::long_value(&r.value))
            .unwrap_or_default();
        Some(FieldEdit {
            item: it.id.clone(),
            name: item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string()),
            hash: it.hash(),
            field: f.name.clone(),
            markdown: matches!(f.kind, FieldKind::Markdown),
            value,
        })
    }

    /// Write a field edited in your editor; the status says what changed. `kept`: the
    /// file the edited text is in, named when the write is refused (it is kept then).
    pub fn write_field(&mut self, e: &FieldEdit, value: &str, kept: Option<&Path>) -> String {
        let seen = Seen::Hash(vec![e.hash.clone()]);
        let done = self.locked(&seen, |app, read| {
            let r = set::run_one(
                &mut app.ws,
                &set::SetOne {
                    item: e.item.clone(),
                    fields: vec![format!("{}={value}", e.field)],
                    expected: read.into_iter().next(),
                    ..Default::default()
                },
            )?;
            Ok(r)
        });
        let msg = match done {
            Ok(r) => match r.changed.first() {
                None => format!("{} {} unchanged", e.name, e.field),
                Some(c) => {
                    let said = format!(
                        "{} {}: {} → {}{}",
                        e.name,
                        c.name,
                        c.old
                            .as_deref()
                            .map_or("(not set)".into(), crate::render::first_line_of),
                        c.new
                            .as_deref()
                            .map_or("(removed)".into(), crate::render::first_line_of),
                        (r.names.as_ref()).map_or(String::new(), super::wizard::key_named),
                    );
                    with_still(with_findings(said, &r.findings), r.still.as_ref())
                }
            },
            Err(err) => match kept {
                Some(path) => format!("error: {err:#}; your text is kept in {}", path.display()),
                None => format!("error: {err:#}"),
            },
        };
        self.after_write(msg)
    }
}
