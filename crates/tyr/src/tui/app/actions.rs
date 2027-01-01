//! The actions menu (`space`): what can be done with the chosen items, the focused one, a
//! heading or a document.

use super::place::NonItem;
use super::*;

impl App {
    /// `e` in the menu of something in `project`.
    fn open_in_editor(&self, project: usize) -> MenuItem {
        MenuItem {
            on: None,
            key: 'e',
            label: "open in your editor".into(),
            blocked: self.edit_blocked(project),
        }
    }

    /// The actions menu: for the items chosen in Search when there are several, else for the
    /// focused item.
    pub(super) fn open_actions(&mut self) {
        match self.chosen_together() {
            Some(chosen) => self.open_many_actions(chosen.len()),
            None => self.open_item_actions(),
        }
    }

    /// The actions menu for the focused item.
    fn open_item_actions(&mut self) {
        let row = self.selected_row();
        if let Some(row @ NonItem::Other(_)) = &row {
            self.status = row.refusal(&WizardKind::SetField);
            return;
        }
        if let Some((k, path)) = self.tree_doc() {
            return self.open_doc_actions(k, &path);
        }
        if let Some(row) = row {
            return self.open_row_actions(&row);
        }
        let Some(f) = self.focus else {
            self.status = "no item in focus: press c to create one".into();
            return;
        };
        let it = self.ws.item_ref(f);
        let sum = self.ws.summary_ref(f);
        let name = sum.key.clone().unwrap_or(sum.short_id.clone());
        let blocked = self.write_blocked();
        // The fields its own project gives it, also where that isn't the opened one (ADR 0070).
        let def = (self.ws.snapshot().world().member(f.project))
            .and_then(|m| m.project.model.item_type(&it.item_type));
        let fields: Vec<String> = def
            .map(|d| d.fields.iter().map(|f| f.name.clone()).collect())
            .unwrap_or_default();
        let field_list = match fields.len() {
            0 => String::new(),
            1..=3 => format!(" ({})", fields.join(", ")),
            _ => format!(" ({}, …)", fields[..3].join(", ")),
        };
        let no_links = it
            .links
            .is_empty()
            .then(|| "it has no links of its own".to_string());
        let obsolete = if it.obsolete {
            "bring back (no longer obsolete)"
        } else {
            "mark obsolete"
        };
        let w = |b: Option<String>| blocked.clone().or(b);
        // Only for a type with fields of several lines (ADR 0027).
        let long = def.is_some_and(|d| d.fields.iter().any(|f| f.kind.is_long()));
        let undo = tyr_core::api::split::undo::of(&self.ws, &it.id);
        let mut items = vec![
            MenuItem {
                on: None,
                key: 's',
                label: format!("set a field{field_list}"),
                blocked: w(fields.is_empty().then(|| "its type has no fields".into())),
            },
            MenuItem {
                on: None,
                key: 'T',
                label: "change its title".into(),
                blocked: self.title_blocked(f),
            },
            MenuItem {
                on: None,
                key: 'a',
                label: "add a link".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'x',
                label: "remove a link".into(),
                blocked: w(no_links.clone()),
            },
            MenuItem {
                on: None,
                key: 'i',
                label: "point a link at another item".into(),
                blocked: w(no_links),
            },
            MenuItem {
                on: None,
                key: 'c',
                label: "new item downstream (child)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'n',
                label: "new item after this one (sibling)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'N',
                label: "new item like this one".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'S',
                label: "split it in two".into(),
                blocked: w(self.split_blocked(f)),
            },
            MenuItem {
                on: None,
                key: 'o',
                label: obsolete.into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'D',
                label: "delete it from its file".into(),
                blocked: self.delete_blocked(f),
            },
            MenuItem {
                on: None,
                key: 'b',
                label: "turn back into text (tyr delete --keep-text)".into(),
                blocked: self.turn_back_blocked(f),
            },
            MenuItem {
                on: None,
                key: 'm',
                label: "move it in this document, or to another".into(),
                blocked: w((!f.is_local()).then(|| "it is in another project".to_string())),
            },
            MenuItem {
                on: None,
                key: 'f',
                label: "refer to an item it mentions".into(),
                blocked: w(self
                    .mentioned(f)
                    .is_empty()
                    .then(|| "its text mentions no item by key".to_string())),
            },
            MenuItem {
                on: None,
                key: 'l',
                label: "list an item in its text (<tyr-list>)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 'w',
                label: "list the items a query finds (<tyr-query>)".into(),
                blocked: w(None),
            },
            MenuItem {
                on: None,
                key: 't',
                label: "add a table of the items a query finds (<tyr-table>)".into(),
                blocked: w(None),
            },
        ];
        // Only while something is left of it: nobody looks for it else.
        if let Some(split) = undo {
            let at = items.iter().position(|m| m.key == 'S').map_or(0, |i| i + 1);
            let item = MenuItem {
                on: None,
                key: 'U',
                label: format!("undo the split of {}", split.old),
                blocked: w(split.why),
            };
            items.insert(at, item);
        }
        // In Document, an item the open document lists (not holds): out of its list.
        if let Some(shown) = self.shown_in_doc(f) {
            let blocked = if self.ws.access() == tyr_core::api::Access::ReadOnly {
                Some(self.read_only())
            } else if shown.project != 0 {
                let id = self.project_id(shown.project).unwrap_or_default();
                Some(format!("the document {}", self.change_elsewhere(&id)))
            } else {
                None
            };
            items.push(MenuItem {
                on: None,
                key: 'd',
                label: shown.label(),
                blocked,
            });
        }
        if long {
            items.insert(
                1,
                MenuItem {
                    on: None,
                    key: 'v',
                    label: "read its fields of several lines".into(),
                    blocked: self
                        .long_values(f)
                        .is_empty()
                        .then(|| "it has no field of several lines with a value".to_string()),
                },
            );
        }
        // Only when the model reviews links.
        if self.reviews_links() {
            let (suspect, unreviewed) = self.link_reviews(f);
            let mut counts = Vec::new();
            if suspect > 0 {
                counts.push(format!("{suspect} suspect"));
            }
            if unreviewed > 0 {
                counts.push(format!("{unreviewed} unreviewed"));
            }
            items.push(MenuItem {
                on: None,
                key: 'r',
                label: if counts.is_empty() {
                    "review links".into()
                } else {
                    format!("review links ({})", counts.join(", "))
                },
                // Opens Review, also where nothing may be written: `R` there says why.
                blocked: match f.is_local() {
                    // Those to it wait in the items they are written in.
                    true => counts.is_empty().then(|| {
                        match tyr_core::api::review::to_these(&self.ws, &[f.item], None) {
                            Some(t) => {
                                format!(
                                    "none of its own links asks for a review; {}: 5 Review",
                                    t.waiting()
                                )
                            }
                            None => "none of its links asks for a review".to_string(),
                        }
                    }),
                    false => w(Some(
                        "it is in another project: its links are reviewed there".to_string(),
                    )),
                },
            });
        }
        if self.reviews_links() {
            items.push(MenuItem {
                on: None,
                key: 'W',
                label: "when its links were reviewed".into(),
                blocked: (!tyr_core::api::review::when::any(&self.ws, f))
                    .then(|| "none of its links has a review that stands".to_string()),
            });
        }
        items.extend([
            MenuItem {
                on: None,
                key: 'p',
                label: match self.is_pinned(f) {
                    true => "unpin it".into(),
                    false => "pin it".into(),
                },
                blocked: None,
            },
            MenuItem {
                on: None,
                key: 'u',
                label: "open a web link or go to a reference".into(),
                blocked: (self.links().is_empty()
                    && self.autolinks().is_empty()
                    && self.references().is_empty())
                .then(|| "it has no web links, autolinks or references".to_string()),
            },
            self.open_in_editor(f.project),
            MenuItem {
                on: None,
                key: 'y',
                label: format!("copy {name}"),
                blocked: None,
            },
            MenuItem {
                on: None,
                key: 'Y',
                label: "copy its id".into(),
                blocked: None,
            },
        ]);
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("Actions for {name}"),
            items,
            selected: 0,
            many: false,
            no: None,
        });
    }

    /// `n` in the menu of a heading or a document: a new item there, or why not.
    fn new_item_action(&self, row: &NonItem) -> MenuItem {
        let place = match row {
            NonItem::Heading { .. } => "under it",
            NonItem::Document(_, file) if self.is_source(file) => "in it",
            _ => "at its end",
        };
        MenuItem {
            on: None,
            key: 'n',
            label: format!("new item {place}"),
            blocked: self.spot_at(row).err(),
        }
    }

    /// The actions for a heading, or a document, selected in Document.
    fn open_row_actions(&mut self, row: &NonItem) {
        let mut items = vec![self.new_item_action(row)];
        let title = match row {
            NonItem::Heading { text, .. } => {
                items.push(MenuItem {
                    on: None,
                    key: 'm',
                    label: "move the chapter with its items".into(),
                    blocked: self.chapter_at(row).err(),
                });
                let short: String = text.chars().take(40).collect();
                let cut = if short.len() < text.len() { "…" } else { "" };
                format!("Actions for the heading {short}{cut}")
            }
            NonItem::Document(_, path) => format!("Actions for {path}"),
            NonItem::Other(_) => return,
        };
        items.extend(self.heading_actions(row));
        let project = match row {
            NonItem::Document(k, _) => *k,
            _ => self.doc.as_ref().map_or(0, |d| d.project),
        };
        items.push(self.open_in_editor(project));
        self.mode = Mode::Actions(ActionsMenu {
            title,
            items,
            selected: 0,
            many: false,
            no: None,
        });
    }

    /// The actions for the document of a file row: setting its fields.
    fn open_doc_actions(&mut self, k: usize, path: &str) {
        // The document's own project's model.
        let snap = self.ws.snapshot();
        let fields: Vec<String> = (snap.world().member(k))
            .map(|m| {
                (m.project.model.documents.fields.iter())
                    .map(|f| f.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let field_list = match fields.len() {
            0 => String::new(),
            1..=3 => format!(" ({})", fields.join(", ")),
            _ => format!(" ({}, …)", fields[..3].join(", ")),
        };
        let row = NonItem::Document(k, path.to_string());
        let [chapter, rename, text] = self.heading_actions(&row);
        let blocked = if self.ws.access() == tyr_core::api::Access::ReadOnly {
            Some(self.read_only())
        } else if k != 0 {
            Some(self.change_elsewhere(&self.project_id(k).unwrap_or_default()))
        } else if fields.is_empty() {
            Some("the model gives documents no fields (documents: fields:)".to_string())
        } else {
            None
        };
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("Actions for {path}"),
            items: vec![
                MenuItem {
                    on: None,
                    key: 's',
                    label: format!("set a field{field_list}"),
                    blocked,
                },
                self.new_item_action(&row),
                chapter,
                rename,
                text,
                self.open_in_editor(k),
                MenuItem {
                    on: None,
                    key: 'p',
                    label: match self.doc_pinned(k, path) {
                        true => "unpin the document".into(),
                        false => "pin the document".into(),
                    },
                    blocked: None,
                },
            ],
            selected: 0,
            many: false,
            no: None,
        });
    }

    pub(super) fn actions_key(&mut self, mut m: ActionsMenu, key: KeyEvent) -> Action {
        self.status.clear();
        let pick = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char(' ') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => {
                m.selected = m.selected.saturating_sub(1);
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                m.selected = (m.selected + 1).min(m.items.len().saturating_sub(1));
                None
            }
            KeyCode::Enter => m.items.get(m.selected).map(|i| i.key),
            KeyCode::Char(c) => m.items.iter().find(|i| i.key == c).map(|i| i.key),
            _ => None,
        };
        let Some(c) = pick else {
            self.mode = Mode::Actions(m);
            return Action::None;
        };
        let item = m.items.iter().find(|i| i.key == c).cloned();
        if let Some(why) = item.and_then(|i| i.blocked) {
            self.status = why;
            self.mode = Mode::Actions(m);
            return Action::None;
        }
        match m.no {
            Some(Judging::Link(link)) => return self.answer_no(c, &link),
            Some(Judging::Group(id)) => return self.answer_no_group(c, &id),
            None => {}
        }
        if m.many {
            match c {
                's' => self.start_many(WizardKind::SetMany),
                'a' => self.start_many(WizardKind::LinkMany),
                'p' => self.start_many(WizardKind::PointMany),
                'x' => self.start_many(WizardKind::UnlinkMany),
                'm' => self.start_many(WizardKind::MoveMany),
                _ => self.open_item_actions(),
            }
            return Action::None;
        }
        let row = match self.tree_doc() {
            Some((k, path)) => Some(NonItem::Document(k, path)),
            None => self.selected_row(),
        };
        match (c, &row) {
            ('h', Some(row)) => {
                self.start_new_chapter(row);
                return Action::None;
            }
            ('T', Some(row)) => {
                self.start_rename(row);
                return Action::None;
            }
            ('i', Some(row)) => return self.start_text(row),
            _ => {}
        }
        match c {
            'u' => return self.open_link(),
            'v' => self.open_reader(),
            's' => self.start(WizardKind::SetField),
            'a' => self.start(WizardKind::Link),
            'x' => self.start(WizardKind::Unlink),
            'i' => self.start(WizardKind::Point),
            'c' => self.start(WizardKind::Child),
            'n' => self.start(WizardKind::Sibling),
            'N' => self.start(WizardKind::Like),
            'S' => self.start_split(),
            'U' => self.undo_split(),
            'o' => self.start(WizardKind::Obsolete),
            'T' => self.start(WizardKind::Title),
            'D' => self.start(WizardKind::Delete),
            'f' => self.start(WizardKind::RefMention),
            'l' => self.start(WizardKind::RefList),
            'w' => self.start(WizardKind::RefQuery),
            't' => self.start(WizardKind::RefTable),
            'm' => match row {
                Some(row @ NonItem::Heading { .. }) => self.start_chapter(&row),
                _ => self.start(WizardKind::Move),
            },
            'b' => self.turn_back(),
            'r' => return self.review_links(),
            'W' => return self.ask_when(self.focus),
            'd' => self.remove_from_doc(),
            'e' => return self.edit_selected(),
            'y' => return self.copy_focused(false),
            'Y' => return self.copy_focused(true),
            'p' => self.toggle_pin(),
            _ => {}
        }
        Action::None
    }
}
