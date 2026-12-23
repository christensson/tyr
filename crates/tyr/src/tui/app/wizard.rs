use super::*;

impl App {
    // -----------------------------------------------------------------------------------------
    // Wizards

    pub(super) fn start(&mut self, kind: WizardKind) {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return;
        }
        if let Some(why) = self.no_item_selected(&kind) {
            self.status = why;
            return;
        }
        // A document's fields are set from its file row.
        let doc = self.tree_doc().filter(|_| kind == WizardKind::SetField);
        let origin = match doc {
            Some((0, path)) => path,
            Some((k, _)) => {
                self.status = self.change_elsewhere(&self.project_id(k).unwrap_or_default());
                return;
            }
            // An item of another project is not changed from here.
            // (Its document's list is changed: that is the document's project.)
            None if self.focus.is_some_and(|r| !r.is_local()) && kind != WizardKind::RemoveList => {
                self.own_focus();
                return;
            }
            None => self.focused_id().unwrap_or_default(),
        };
        if origin.is_empty() && !matches!(kind, WizardKind::Child) {
            self.status = "no item in focus".into();
            return;
        }
        let w = Wizard {
            kind,
            origin,
            answers: Vec::new(),
            later: Vec::new(),
            error: None,
            prompt: Prompt::Input(Input {
                title: String::new(),
                hint: String::new(),
                value: String::new(),
            }),
        };
        self.advance(w);
    }

    /// Why wizard `kind` does not start: the row selected is no item (a heading or a file),
    /// or the document shown does not hold the item in focus, so that the wizard would act
    /// on an item the user is not looking at.
    fn no_item_selected(&self, kind: &WizardKind) -> Option<String> {
        // Without any item, `c` makes the first.
        let focus = self.focus?;
        let new = matches!(kind, WizardKind::Child | WizardKind::Sibling);
        let row = (self.selected_non_item())
            // A document's fields are set from its file row.
            .filter(|_| *kind != WizardKind::SetField || self.tree_doc().is_none());
        let doc = (self.doc.as_ref()).filter(|_| self.perspective == Perspective::Document);
        if new
            && doc.is_some_and(|d| d.items().is_empty())
            && (row.is_some() || *kind == WizardKind::Sibling)
        {
            return Some(
                "no items here yet: V makes items of its text; `tyr create TYPE FILE` adds one at its end"
                    .into(),
            );
        }
        if let Some(what) = row {
            return Some(not_an_item(what, new));
        }
        let doc = doc.filter(|_| *kind == WizardKind::Sibling)?;
        if self.choice().is_some() {
            return Some("text is chosen: c makes items of it, esc lets it go".into());
        }
        (!doc.items().contains(&focus))
            .then(|| "the item in focus is not in this document: choose one first".into())
    }

    /// What the selected row of Document's outline or Browse's tree is, while that pane has
    /// the keys and the row is no item: a heading, a document, a folder …
    pub(super) fn selected_non_item(&self) -> Option<&'static str> {
        if self.pane != Pane::Tree || !self.tree.visible {
            return None;
        }
        match self.perspective {
            Perspective::Document => {
                let rows = self.outline();
                let sel = self.doc.as_ref()?.outline_sel;
                match rows.get(sel.min(rows.len().checked_sub(1)?))? {
                    OutlineRow::Heading { .. } => Some("a heading"),
                    OutlineRow::File { .. } => Some("a document"),
                    OutlineRow::Item(_) | OutlineRow::Listed(_) => None,
                }
            }
            Perspective::Browse => match &self.tree.selected()?.kind {
                super::super::tree::RowKind::Item { .. } => None,
                super::super::tree::RowKind::Project { .. } => Some("a project"),
                super::super::tree::RowKind::Dir(_) => Some("a folder"),
                super::super::tree::RowKind::File { .. } => Some("a document"),
                super::super::tree::RowKind::More { .. } | crate::tui::tree::RowKind::Note(_) => {
                    Some("no item")
                }
            },
            _ => None,
        }
    }

    /// Where the new item of wizard `w` goes, as its questions say it: `after SW-BRK-1`, or
    /// `at the end of FILE`. None before that is known, and for the other wizards.
    pub fn wizard_place(&self, w: &Wizard) -> Option<String> {
        let after = |i: usize| {
            let it = self.ws.item(i);
            let name = self.ws.summary_ref(ItemRef::local(i)).name();
            // An item the open document only lists is held in another file.
            let elsewhere = self.perspective == Perspective::Document
                && self.doc.as_ref().is_some_and(|d| d.doc.file != it.file);
            match elsewhere {
                true => format!("after {name} in {}", it.file),
                false => format!("after {name}"),
            }
        };
        match w.kind {
            WizardKind::Sibling => self.origin(w).map(after),
            WizardKind::Child => {
                let ty = w.answers.first()?.split('\t').next()?;
                let file = w.answers.get(1)?;
                Some(match self.child_place(ty, file).ok()? {
                    (_, Some(i)) => after(i),
                    (path, None) => {
                        format!("at the end of {}", self.ws.project().model.rel_path(&path))
                    }
                })
            }
            _ => None,
        }
    }

    fn name_of(&self, i: usize) -> String {
        self.ws.summary_ref(ItemRef::local(i)).name()
    }

    /// Refuse `file` for a new child of type `ty` at its own question, as `create` would at
    /// the end: outside the project, or where the type may not be.
    fn child_file_allowed(&self, ty: &str, file: &str) -> Result<()> {
        let model = &self.ws.project().model;
        let (path, _) = self.child_place(ty, file)?;
        let rel = model.rel_path(&path);
        let allowed = model.item_type(ty).is_none_or(|d| {
            let known = model.file_type_for(&path);
            known.is_some_and(|t| d.allows_file_type(&t.name)) && d.allows_path(&rel)
        });
        if !allowed {
            anyhow::bail!("{ty} items may not be in {rel}");
        }
        Ok(())
    }

    /// Where a new child of type `ty` goes in `file`: the file's path, and the focused item's
    /// last child of the type there, which it follows.
    fn child_place(&self, ty: &str, file: &str) -> Result<(std::path::PathBuf, Option<usize>)> {
        let model = &self.ws.project().model;
        if file.trim().is_empty() {
            anyhow::bail!("no file given");
        }
        let path =
            tyr_core::edit::project_path(model, &model.root, std::path::Path::new(file.trim()))?;
        let last = (self.down.iter().rev())
            .filter(|e| e.item.is_local())
            .map(|e| e.item.item)
            .find(|&i| {
                let it = self.ws.item(i);
                it.item_type == ty && it.path == path
            });
        Ok((path, last))
    }

    pub(super) fn origin(&self, w: &Wizard) -> Option<usize> {
        self.ws.graph().by_id.get(&w.origin).copied()
    }

    /// Ask the next question, or run the wizard when all answers are in. A wizard that makes
    /// items keeps its answers on an error: the question it is about is open with it, and
    /// the answers after that one are given again once it is answered.
    pub(super) fn advance(&mut self, mut w: Wizard) {
        let mut next = self.next_prompt(&w);
        // The question open is then no longer the one last answered.
        let given_again = matches!(next, Ok(Some(_))) && !w.later.is_empty();
        if given_again {
            w.answers.append(&mut w.later);
            next = self.next_prompt(&w);
        }
        let e = match next {
            Ok(Some(p)) => {
                w.prompt = p;
                w.error = None;
                self.mode = Mode::Wizard(w);
                return;
            }
            Ok(None) => {
                // What was written, when reading the project again after it failed: trying
                // again would write it twice.
                let mut wrote = None;
                let done = self.locked(|app| {
                    let msg = app.finish(&w)?;
                    wrote = Some(msg.clone());
                    Ok(msg)
                });
                match (done, wrote) {
                    (Ok(msg), _) => {
                        self.status = self.after_write(msg);
                        return;
                    }
                    (Err(e), Some(msg)) => {
                        self.status = self.after_write(format!("{msg} · error: {e:#}"));
                        return;
                    }
                    (Err(e), None) => e,
                }
            }
            Err(e) => e,
        };
        if w.kind.creates() && !e.is::<Stop>() && self.ask_again(&mut w, &e, given_again) {
            self.mode = Mode::Wizard(w);
            self.status = self.said.take().unwrap_or_default();
        } else {
            self.status = self.after_write(format!("error: {e:#}"));
        }
    }

    /// Open the question that `e` is about again: the first whose answer is refused now (a
    /// key taken since it was suggested), else the last. What was answered stays in it, or
    /// for a taken key the next free one. `moved`: the prompt open is not the last
    /// answer's. False when nothing was answered.
    fn ask_again(&self, w: &mut Wizard, e: &anyhow::Error, moved: bool) -> bool {
        if w.answers.is_empty() {
            return false;
        }
        let mut early = w.clone();
        let refused = (1..=w.answers.len()).find_map(|n| {
            early.answers = w.answers[..n].to_vec();
            let e = self.next_prompt(&early).err()?;
            Some((n, e))
        });
        let mut moved = moved;
        let e = match &refused {
            Some((n, early)) => {
                if *n < w.answers.len() {
                    moved = true;
                    let mut later = w.answers.split_off(*n);
                    later.append(&mut w.later);
                    w.later = later;
                }
                early
            }
            None => e,
        };
        let answer = w.answers.pop().unwrap_or_default();
        if moved && let Ok(Some(p)) = self.next_prompt(w) {
            w.prompt = p;
            match &mut w.prompt {
                Prompt::Input(i) => i.value = answer,
                Prompt::Pick(p) => p.choose(&answer),
            }
        }
        if let (Prompt::Input(i), Some(Taken { free, .. })) =
            (&mut w.prompt, e.downcast_ref::<Taken>())
        {
            i.value = free.clone();
        }
        w.error = Some(format!("{e:#}"));
        true
    }

    /// Refuse `answer` for field `f` of a new item of type `ty` as `create` would; a taken
    /// key with the next free one.
    pub(super) fn check_answer(
        &self,
        ty: &str,
        f: &tyr_core::model::FieldDef,
        answer: &str,
    ) -> Result<()> {
        // Left empty where the model allows it: no key.
        if answer.is_empty() && !f.required {
            return Ok(());
        }
        create::check_field(&self.ws, ty, &format!("{}={answer}", f.name)).map_err(|e| {
            let free = create::key::free_instead(self.ws.project(), &f.name, answer, &[]);
            match free {
                Some(free) if e.kind == tyr_core::ErrorKind::Conflict => Taken {
                    message: e.message,
                    free,
                }
                .into(),
                _ => e.into(),
            }
        })
    }

    /// What the question of field `f` says it takes, and that a key may be left out.
    pub(super) fn key_hint(f: &tyr_core::model::FieldDef) -> String {
        match f.required {
            true => f.kind.describe(),
            false => format!("{} · empty: no key", f.kind.describe()),
        }
    }

    fn next_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let model = &self.ws.project().model;
        let items = &self.ws.project().items;
        let a = &w.answers;
        match w.kind {
            WizardKind::Link => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                let ft = &items[from].item_type;
                match a.len() {
                    0 => {
                        let targets: Vec<usize> = (0..items.len())
                            .filter(|&t| {
                                t != from
                                    && !model.links_between(ft, &items[t].item_type).is_empty()
                            })
                            .collect();
                        // Items of external projects the rules allow as targets.
                        let external = self.external_items(|r| {
                            let snap = self.ws.snapshot();
                            let ty = snap.world().type_name(r, 0);
                            !model.links_between(ft, &ty).is_empty()
                        });
                        if targets.is_empty() && external.is_empty() {
                            anyhow::bail!("the model allows no links from {ft}");
                        }
                        Ok(Some(Prompt::Pick(self.item_picker(
                            &format!("Link {} to", self.name_of(from)),
                            Some(&targets),
                            &external,
                        ))))
                    }
                    1 => {
                        let to = self.ws.resolve_any(&a[0])?;
                        let to_type = self.ws.snapshot().world().type_name(to, 0);
                        let allowed = model.links_between(ft, &to_type);
                        if allowed.len() == 1 {
                            return Ok(None);
                        }
                        let default = model.default_link(ft, &to_type).ok();
                        let mut names: Vec<&str> = allowed.clone();
                        names.sort_by_key(|n| Some(n.to_string()) != default);
                        Ok(Some(Prompt::Pick(Picker::new(
                            "Link type",
                            names
                                .iter()
                                .map(|n| Opt::new(n.to_string(), n.to_string()))
                                .collect(),
                        ))))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::RefMention | WizardKind::RefList if a.is_empty() => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                let all = self.external_items(|_| true);
                if w.kind == WizardKind::RefMention {
                    let found = self.mentioned(ItemRef::local(from));
                    let local: Vec<usize> = found
                        .iter()
                        .filter(|r| r.is_local())
                        .map(|r| r.item)
                        .collect();
                    let external: Vec<ItemRef> =
                        found.into_iter().filter(|r| !r.is_local()).collect();
                    Ok(Some(Prompt::Pick(self.item_picker(
                        "Refer to the item it mentions",
                        Some(&local),
                        &external,
                    ))))
                } else {
                    let local: Vec<usize> = (0..items.len()).filter(|&i| i != from).collect();
                    Ok(Some(Prompt::Pick(self.item_picker(
                        "List the item",
                        Some(&local),
                        &all,
                    ))))
                }
            }
            WizardKind::RefMention | WizardKind::RefList => Ok(None),
            WizardKind::Move => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                match a.len() {
                    0 => {
                        // Only next to items in files the item's type may be in.
                        let others: Vec<usize> = (0..items.len())
                            .filter(|&i| i != from)
                            .filter(|&i| {
                                tyr_core::api::moving::allowed_in(
                                    model,
                                    std::iter::once(self.ws.item(from)),
                                    &self.ws.item(i).path,
                                )
                                .is_ok()
                            })
                            .collect();
                        if others.is_empty() {
                            anyhow::bail!("there is no other item to move it next to");
                        }
                        Ok(Some(Prompt::Pick(self.item_picker(
                            "Move it next to",
                            Some(&others),
                            &[],
                        ))))
                    }
                    1 => {
                        let to = self.ws.resolve_own(&a[0], "move next to")?;
                        let markdown = (model.file_type_for(&self.ws.item(to).path))
                            .is_some_and(|ft| ft.layout().markdown);
                        // Before an item only in Markdown; in a source file, after it.
                        let name = {
                            let s = self.ws.summary(to);
                            s.key.unwrap_or(s.short_id)
                        };
                        let mut places = vec!["after"];
                        if markdown {
                            places.insert(0, "before");
                        }
                        Ok(Some(Prompt::Pick(Picker::new(
                            "Put it",
                            places
                                .iter()
                                .map(|p| Opt {
                                    aside: String::new(),
                                    label: format!("{p} {name}"),
                                    search: p.to_string(),
                                    value: p.to_string(),
                                })
                                .collect(),
                        ))))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                // The example names a type the model has.
                let first = self.ws.project().model.items.first();
                let example = first.map_or("sw_req", |t| t.name.as_str());
                let query = Prompt::Input(Input {
                    title: "Items where".into(),
                    hint: format!("a CEL query, as `tyr list -q` takes it: type == \"{example}\""),
                    value: String::new(),
                });
                Ok(match (&w.kind, a.len()) {
                    (WizardKind::RefQuery, 0) => Some(query),
                    (WizardKind::RefTable, 0) => Some(Prompt::Input(Input {
                        title: "Table columns".into(),
                        hint: format!(
                            "separated by commas: fields, or {}",
                            tyr_core::api::list::TABLE_COLUMNS.join(", ")
                        ),
                        value: "key, title".into(),
                    })),
                    (WizardKind::RefTable, 1) => Some(query),
                    _ => None,
                })
            }
            WizardKind::SetField => {
                // An item's fields, or a document's (the origin is then its path).
                let (name, def, raw) = match self.origin(w) {
                    Some(o) => {
                        let it = &items[o];
                        let def = model
                            .item_type(&it.item_type)
                            .ok_or_else(|| anyhow::anyhow!("unknown type {}", it.item_type))?;
                        let name =
                            item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string());
                        (name, def, &it.raw_fields)
                    }
                    None => {
                        let d = self
                            .ws
                            .project()
                            .doc(&w.origin)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        (d.key.clone(), &model.documents, &d.raw_fields)
                    }
                };
                let current = |f: &str| {
                    raw.iter()
                        .find(|r| r.name == f)
                        .map(|r| r.value.trim().to_string())
                };
                let opt = |label: String, value: &str| Opt::new(label, value.to_string());
                match a.len() {
                    0 => {
                        // The names in a column as wide as the widest, within 14..24.
                        let names: Vec<String> =
                            def.fields.iter().map(|f| self.name_shown(f)).collect();
                        let w = (names.iter().map(|n| n.chars().count()).max())
                            .unwrap_or(0)
                            .clamp(14, 24);
                        Ok(Some(Prompt::Pick(Picker::new(
                            format!("Set a field of {name}"),
                            def.fields
                                .iter()
                                .zip(&names)
                                .map(|(f, shown)| {
                                    if f.derive.is_some() {
                                        // Computed: choosing it says what to set instead.
                                        return opt(format!("{shown:<w$} (derived)"), &f.name)
                                            .written(shown, &f.name);
                                    }
                                    let now = current(&f.name).map_or_else(
                                        || "(not set)".into(),
                                        |v| crate::render::first_line_of(&self.values_shown(f, &v)),
                                    );
                                    let req = if f.required { "  required" } else { "" };
                                    let long = if f.kind.is_long() {
                                        "  (in your editor)"
                                    } else {
                                        ""
                                    };
                                    opt(format!("{shown:<w$} {now}{req}{long}"), &f.name)
                                        .written(shown, &f.name)
                                })
                                .collect(),
                        ))))
                    }
                    1 => {
                        let f = def
                            .field(&a[0])
                            .ok_or_else(|| anyhow::anyhow!("no field {}", a[0]))?;
                        tyr_core::derive::refuse_write(f)?;
                        let now = current(&f.name);
                        let shown = self.name_shown(f);
                        let now_shown = now.as_deref().map(|v| self.values_shown(f, v));
                        let title = format!(
                            "{shown} of {name}: {} → ?",
                            now_shown.as_deref().unwrap_or("(not set)")
                        );
                        let remove = (!f.required && now.is_some())
                            .then(|| opt("(remove the field)".into(), ""));
                        if f.multiple {
                            let values = f.values(now.as_deref().unwrap_or("")).unwrap_or_default();
                            return Ok(Some(match &f.kind {
                                FieldKind::Enum(all) => Prompt::Pick(Picker::checklist(
                                    format!(
                                        "{shown} of {name}: {}  (space ticks, enter sets)",
                                        now_shown.as_deref().unwrap_or("(not set)")
                                    ),
                                    all.iter().map(|v| self.value_opt(f, v, "")).collect(),
                                    &values,
                                )),
                                kind => Prompt::Input(Input {
                                    title,
                                    hint: format!(
                                        "{}, several separated by commas{}",
                                        kind.describe(),
                                        if f.required {
                                            ""
                                        } else {
                                            "; empty removes the field"
                                        }
                                    ),
                                    value: values.join(", "),
                                }),
                            }));
                        }
                        let mark = |v: &str| {
                            if now.as_deref() == Some(v) {
                                "  (now)"
                            } else {
                                ""
                            }
                        };
                        Ok(Some(match &f.kind {
                            FieldKind::Enum(values) => Prompt::Pick(Picker::new(
                                title,
                                values
                                    .iter()
                                    .map(|v| self.value_opt(f, v, mark(v)))
                                    .chain(remove)
                                    .collect(),
                            )),
                            FieldKind::Bool => Prompt::Pick(Picker::new(
                                title,
                                ["true", "false"]
                                    .iter()
                                    .map(|v| self.value_opt(f, v, mark(v)))
                                    .chain(remove)
                                    .collect(),
                            )),
                            kind => Prompt::Input(Input {
                                title,
                                hint: if f.required {
                                    kind.describe()
                                } else {
                                    format!("{}; empty removes the field", kind.describe())
                                },
                                value: now.unwrap_or_default(),
                            }),
                        }))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::Unlink => {
                let o = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                if a.is_empty() {
                    let it = &items[o];
                    if it.links.is_empty() {
                        anyhow::bail!(
                            "it has no links of its own; a link written in another item is removed there"
                        );
                    }
                    let options = it
                        .links
                        .iter()
                        .map(|l| {
                            let reference = match &l.project {
                                Some(p) => format!("{p}:{}", l.target),
                                None => l.target.clone(),
                            };
                            let target = match self.ws.resolve_any(&reference) {
                                Ok(r) => {
                                    let s = self.ws.summary_ref(r);
                                    format!("{} {}", s.key.unwrap_or(s.short_id), s.title)
                                }
                                Err(_) => format!("{} (not found)", l.target),
                            };
                            let label = format!("{} → {target}", l.link_type);
                            Opt::new(label, format!("{}\t{reference}", l.link_type))
                        })
                        .collect();
                    return Ok(Some(Prompt::Pick(Picker::new(
                        "Remove which link?",
                        options,
                    ))));
                }
                Ok(None)
            }
            WizardKind::ImpactBase => Ok(None),
            WizardKind::Obsolete => {
                let o = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                if a.is_empty() {
                    let it = &items[o];
                    let name = item_key(self.ws.project(), it).unwrap_or(it.short_id().to_string());
                    let (title, label) = if it.obsolete {
                        (
                            format!("Bring {name} back?"),
                            format!("yes, make {name} active again"),
                        )
                    } else {
                        (
                            format!("Mark {name} obsolete?"),
                            format!(
                                "yes, retire {name}: kept, but left out of listings and coverage"
                            ),
                        )
                    };
                    return Ok(Some(Prompt::Pick(Picker::new(
                        title,
                        vec![Opt::new(label, "yes")],
                    ))));
                }
                Ok(None)
            }
            WizardKind::FromText => self.text_items_prompt(w),
            WizardKind::RemoveList => {
                if !a.is_empty() {
                    return Ok(None);
                }
                let shown = (self.focus.and_then(|f| self.shown_in_doc(f)))
                    .ok_or_else(|| anyhow::anyhow!("the document no longer shows it"))?;
                let kind = if shown.table { "table" } else { "list" };
                let label = format!("yes, {}", tyr_core::refs::removal(kind, shown.written));
                Ok(Some(Prompt::Pick(Picker::new(
                    format!(
                        "Remove the {kind} on line {} of {}?",
                        shown.line, shown.file
                    ),
                    vec![Opt::new(label, "yes")],
                ))))
            }
            WizardKind::Child | WizardKind::Sibling => {
                // answers: [choice, file, title, field values...] for Child,
                //          [title, field values...] for Sibling.
                let (item_type, base) = match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        (items[o].item_type.clone(), 0)
                    }
                    _ => {
                        if a.is_empty() {
                            let choices = self.child_choices(w);
                            if choices.is_empty() {
                                anyhow::bail!("the model allows no item type to link to this one");
                            }
                            return Ok(Some(Prompt::Pick(Picker::new(
                                match self.origin(w) {
                                    Some(o) => {
                                        format!("New item downstream of {}", self.name_of(o))
                                    }
                                    None => "New item".into(),
                                },
                                choices,
                            ))));
                        }
                        let ty = a[0].split('\t').next().unwrap_or("").to_string();
                        if a.len() == 1 {
                            return Ok(Some(Prompt::Input(Input {
                                title: "File".into(),
                                hint: format!("relative to {}", model.root.display()),
                                value: self.suggest_file(w, &ty),
                            })));
                        }
                        if a.len() == 2 {
                            self.child_file_allowed(&ty, &a[1])?;
                        }
                        (ty, 2)
                    }
                };
                let def = model
                    .item_type(&item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type {item_type}"))?;
                if a.len() == base {
                    return Ok(Some(Prompt::Input(Input {
                        title: format!("New {}: title", def.name),
                        hint: String::new(),
                        value: String::new(),
                    })));
                }
                let asked = def.asked_fields();
                let k = a.len() - base - 1;
                // The field answered last: refused at its own question, a taken key above all.
                if let Some(f) = k.checked_sub(1).and_then(|k| asked.get(k)) {
                    self.check_answer(&def.name, f, &a[a.len() - 1])?;
                }
                if let Some(f) = asked.get(k) {
                    let title = format!("New {}: {}", def.name, self.name_shown(f));
                    return Ok(Some(match &f.kind {
                        FieldKind::Enum(values) if f.multiple => Prompt::Pick(Picker::checklist(
                            format!("{title}  (space ticks, enter sets)"),
                            values.iter().map(|v| self.value_opt(f, v, "")).collect(),
                            &[],
                        )),
                        FieldKind::Enum(values) => Prompt::Pick(Picker::new(
                            title,
                            values.iter().map(|v| self.value_opt(f, v, "")).collect(),
                        )),
                        FieldKind::Bool => Prompt::Pick(Picker::new(
                            title,
                            ["true", "false"]
                                .iter()
                                .map(|v| self.value_opt(f, v, ""))
                                .collect(),
                        )),
                        _ => Prompt::Input(Input {
                            title,
                            hint: Self::key_hint(f),
                            value: if f.unique {
                                let at = match w.kind {
                                    WizardKind::Sibling => KeyAt {
                                        beside: self.origin(w),
                                        ..Default::default()
                                    },
                                    _ => KeyAt {
                                        upstream: self.origin(w),
                                        file: Some(
                                            model.rel_path(&self.child_place(&def.name, &a[1])?.0),
                                        ),
                                        ..Default::default()
                                    },
                                };
                                create::suggest_key(&self.ws, &def.name, &f.name, &at)
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            },
                        }),
                    }));
                }
                Ok(None)
            }
        }
    }

    /// Options for a new child: (item type, link, which side writes the link).
    /// Value: "type\tlink\tup" (new item links to the focused one) or "type\tlink\tdown"
    /// (the focused item links to the new one).
    fn child_choices(&self, w: &Wizard) -> Vec<Opt> {
        let model = &self.ws.project().model;
        let mut out = Vec::new();
        let Some(o) = self.origin(w) else {
            // No focus (empty project): any type, no link.
            return model
                .items
                .iter()
                .map(|t| Opt {
                    aside: String::new(),
                    label: t.name.clone(),
                    search: t.name.clone(),
                    value: format!("{}\t\t", t.name),
                })
                .collect();
        };
        let ot = &self.ws.item(o).item_type;
        // Each choice once, though the model has several rules of one name (one for
        // coverage, say).
        let mut push = |o: Opt| {
            if !out.iter().any(|x: &Opt| x.value == o.value) {
                out.push(o);
            }
        };
        for rule in &model.links {
            match rule.direction {
                Direction::Up if rule.allows_to(ot) => {
                    for t in &model.items {
                        if rule.allows_from(&t.name) && !rule.from.is_empty() {
                            push(Opt {
                                aside: String::new(),
                                label: format!("{}  —{}→  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tup", t.name, rule.name),
                            });
                        }
                    }
                }
                Direction::Down if rule.allows_from(ot) => {
                    for t in &model.items {
                        if rule.allows_to(&t.name) && !rule.to.is_empty() {
                            push(Opt {
                                aside: String::new(),
                                label: format!("{}  ←{}—  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tdown", t.name, rule.name),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// File for a new child: next to the last existing child of that type, else the focused
    /// item's file if that type may live there.
    fn suggest_file(&self, w: &Wizard, ty: &str) -> String {
        let model = &self.ws.project().model;
        if let Some(c) = self
            .down
            .iter()
            .rev()
            .find(|e| e.item.is_local() && self.ws.item_ref(e.item).item_type == ty)
        {
            return self.ws.item_ref(c.item).file.clone();
        }
        if let Some(o) = self.origin(w) {
            let it = self.ws.item(o);
            if model
                .item_type(ty)
                .is_some_and(|d| d.allows_file_type(&it.file_type) && d.allows_path(&it.file))
            {
                return it.file.clone();
            }
        }
        String::new()
    }

    fn finish(&mut self, w: &Wizard) -> Result<String> {
        let a = &w.answers;
        match w.kind {
            WizardKind::SetField => {
                let r = set::run(
                    &mut self.ws,
                    &set::SetArgs {
                        item: w.origin.clone(),
                        fields: vec![format!("{}={}", a[0], a[1])],
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                return Ok(match r.changed.first() {
                    None => format!("{} unchanged", a[0]),
                    Some(c) => with_findings(
                        format!(
                            "{} {}: {} → {}",
                            r.item.key.as_deref().unwrap_or(&r.item.short_id),
                            c.name,
                            c.old.as_deref().unwrap_or("(not set)"),
                            c.new.as_deref().unwrap_or("(removed)")
                        ),
                        &r.findings,
                    ),
                });
            }
            WizardKind::Unlink => {
                let (lt, to) = a[0].split_once('\t').unwrap_or(("", &a[0]));
                let r = link::unlink(
                    &self.ws,
                    &LinkArgs {
                        from: w.origin.clone(),
                        link_type: (!lt.is_empty()).then(|| lt.to_string()),
                        to: to.to_string(),
                        quiet: false,
                        unreviewed: false,
                        expected: None,
                    },
                )?;
                self.reload_written()?;
                return Ok(with_findings(
                    format!(
                        "removed {} {}",
                        r.link_types.join(","),
                        r.to.key.unwrap_or(r.to.short_id)
                    ),
                    &r.findings,
                ));
            }
            WizardKind::Move => {
                let (before, after) = match a.get(1).map(String::as_str) {
                    Some("before") => (Some(a[0].clone()), None),
                    _ => (None, Some(a[0].clone())),
                };
                let r = tyr_core::api::moving::run(
                    &mut self.ws,
                    &tyr_core::api::moving::MoveArgs {
                        items: vec![w.origin.clone()],
                        before,
                        after,
                        under: None,
                        first: false,
                        line: None,
                        to: None,
                        expected: Vec::new(),
                    },
                )?;
                // The move rescanned the workspace: the focus is found again by id.
                self.reload_written()?;
                let m = r
                    .moved
                    .first()
                    .map(|m| &m.item)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                self.focus_id(&m.id, false);
                return Ok(with_findings(
                    format!(
                        "moved {} to {}:{}",
                        m.key.clone().unwrap_or(m.short_id.clone()),
                        m.file,
                        m.line
                    ),
                    &r.findings,
                ));
            }
            WizardKind::Obsolete => {
                let undo = self.origin(w).is_some_and(|o| self.ws.item(o).obsolete);
                let r = obsolete::run(
                    &mut self.ws,
                    &obsolete::ObsoleteArgs {
                        item: w.origin.clone(),
                        undo,
                        expected: None,
                    },
                )?;
                self.reload_written()?;
                let name = r.item.key.unwrap_or(r.item.short_id);
                let done = match (r.obsolete, r.linked_from.len()) {
                    (false, _) => format!("{name} is active again"),
                    (true, 0) => format!("{name} is obsolete"),
                    (true, 1) => format!("{name} is obsolete; 1 active item still links to it"),
                    (true, n) => format!("{name} is obsolete; {n} active items still link to it"),
                };
                return Ok(with_findings(done, &r.findings));
            }
            WizardKind::RemoveList => return self.remove_shown(),
            WizardKind::FromText => return self.make_from_text(w),
            WizardKind::ImpactBase => {
                let base = Some(a[0].trim().to_string()).filter(|b| !b.is_empty());
                return self.set_impact_base(base);
            }
            WizardKind::RefQuery | WizardKind::RefTable => {
                let table = w.kind == WizardKind::RefTable;
                let (columns, query) = if table {
                    (vec![a[0].clone()], a[1].trim().to_string())
                } else {
                    (Vec::new(), a[0].trim().to_string())
                };
                let r = tyr_core::api::reference::run(
                    &mut self.ws,
                    &tyr_core::api::reference::RefArgs {
                        from: w.origin.clone(),
                        query: Some(query),
                        columns,
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                let found = r.query.map_or(0, |q| q.found);
                // A table is always new; a list may be one the item already has.
                return Ok(with_findings(
                    format!(
                        "{} the {found} item{} the query finds at {}:{}",
                        if table { "wrote a table of" } else { "listed" },
                        if found == 1 { "" } else { "s" },
                        r.file,
                        r.line
                    ),
                    &r.findings,
                ));
            }
            WizardKind::RefMention | WizardKind::RefList => {
                let list = w.kind == WizardKind::RefList;
                let r = tyr_core::api::reference::run(
                    &mut self.ws,
                    &tyr_core::api::reference::RefArgs {
                        from: w.origin.clone(),
                        to: vec![a[0].clone()],
                        list,
                        ..Default::default()
                    },
                )?;
                self.reload_written()?;
                let names: Vec<String> =
                    r.to.iter()
                        .map(|t| t.key.clone().unwrap_or(t.short_id.clone()))
                        .collect();
                let done = match (r.changed, list) {
                    (false, _) => format!("already listed: {}", names.join(", ")),
                    (true, true) => format!(
                        "listed {} in a list at {}:{}",
                        names.join(", "),
                        r.file,
                        r.line
                    ),
                    (true, false) => {
                        format!("referred to {} at {}:{}", names.join(", "), r.file, r.line)
                    }
                };
                return Ok(with_findings(done, &r.findings));
            }
            _ => {}
        }
        let model = &self.ws.project().model;
        match w.kind {
            WizardKind::Link => {
                let args = LinkArgs {
                    from: w.origin.clone(),
                    link_type: a.get(1).cloned(),
                    to: a[0].clone(),
                    quiet: false,
                    unreviewed: false,
                    expected: None,
                };
                let r = link::link(&self.ws, &args)?;
                self.reload_written()?;
                Ok(with_findings(
                    format!(
                        "{} {} {}",
                        if r.changed {
                            "linked"
                        } else {
                            "already linked:"
                        },
                        r.link_types.join(","),
                        r.to.key.unwrap_or(r.to.short_id)
                    ),
                    &r.findings,
                ))
            }
            WizardKind::SetField
            | WizardKind::Unlink
            | WizardKind::Obsolete
            | WizardKind::ImpactBase
            | WizardKind::RefMention
            | WizardKind::RefList
            | WizardKind::RefQuery
            | WizardKind::RefTable
            | WizardKind::Move
            | WizardKind::RemoveList
            | WizardKind::FromText => {
                unreachable!("handled above")
            }
            WizardKind::Child | WizardKind::Sibling => {
                let mut args = CreateArgs::default();
                let mut link_down: Option<String> = None;
                let base = match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        let it = self.ws.item(o);
                        args.item_type = it.item_type.clone();
                        args.after = Some(it.id.clone());
                        // The sibling shares the focused item's upstream links.
                        for l in &it.links {
                            if let Some(&t) = self.ws.graph().by_id.get(&l.target)
                                && model.direction(
                                    &l.link_type,
                                    &it.item_type,
                                    &self.ws.item(t).item_type,
                                ) == Direction::Up
                            {
                                args.link.push(format!("{}={}", l.link_type, l.target));
                            }
                        }
                        0
                    }
                    _ => {
                        let mut parts = a[0].split('\t');
                        args.item_type = parts.next().unwrap_or("").to_string();
                        let lt = parts.next().unwrap_or("").to_string();
                        let side = parts.next().unwrap_or("");
                        if !lt.is_empty() {
                            if side == "up" {
                                args.link.push(format!("{lt}={}", w.origin));
                            } else {
                                link_down = Some(lt);
                            }
                        }
                        // Next to the last child of this type when it is in the same file.
                        match self.child_place(&args.item_type, &a[1])? {
                            (_, Some(i)) => args.after = Some(self.ws.item(i).id.clone()),
                            (path, None) => args.file = Some(path),
                        }
                        2
                    }
                };
                let def = model
                    .item_type(&args.item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type"))?;
                let title = a.get(base).cloned().unwrap_or_default();
                args.title = (!title.is_empty()).then_some(title);
                for (f, v) in (def.asked_fields().iter()).zip(a.iter().skip(base + 1)) {
                    if f.required || !v.is_empty() {
                        args.fields.push(format!("{}={v}", f.name));
                    }
                }
                let r = create::run(&self.ws, &args)?;
                let created = format!(
                    "created {} in {}:{}",
                    (r.key.clone()).unwrap_or_else(|| tyr_core::scan::short_id(&r.id).to_string()),
                    r.file.clone().unwrap_or_default(),
                    r.line.unwrap_or(0)
                );
                // The item is written: an error from here on is said beside it, not asked
                // about, since answering again would write it twice.
                Ok(match self.after_create(w, &r, link_down) {
                    Ok(findings) => with_findings(created, &findings),
                    Err(e) => format!("{created} · error: {e:#}"),
                })
            }
        }
    }

    /// After the write of a new item: the link `down` from the focused item to it, if that
    /// is the item that writes it, and the project read again with the new item focused.
    /// What `check` finds in them.
    pub(in crate::tui) fn after_create(
        &mut self,
        w: &Wizard,
        r: &create::CreateResult,
        down: Option<String>,
    ) -> Result<Vec<String>> {
        let mut findings = r.findings.clone();
        let mut linked = Ok(());
        if let Some(lt) = down {
            self.ws.refresh_written()?;
            let l = link::link(
                &self.ws,
                &LinkArgs {
                    from: w.origin.clone(),
                    link_type: Some(lt),
                    to: r.id.clone(),
                    quiet: false,
                    unreviewed: false,
                    expected: None,
                },
            );
            match l {
                Ok(l) => {
                    for f in l.findings {
                        if !findings.contains(&f) {
                            findings.push(f);
                        }
                    }
                }
                Err(e) => linked = Err(e),
            }
        }
        self.reload_written()?;
        self.focus_id(&r.id, true);
        linked?;
        Ok(findings)
    }

    /// A field's name as pickers show it: in plain words, or as written with text as
    /// written (`v`; ADR 0037).
    pub(super) fn name_shown(&self, f: &tyr_core::model::FieldDef) -> String {
        match self.rendered {
            true => f.shown_name(&self.ws.project().model.display).into_owned(),
            false => f.name.clone(),
        }
    }

    /// The value `raw` (a multiple field's values separated by commas) of field `f` as
    /// pickers show it.
    pub(super) fn values_shown(&self, f: &tyr_core::model::FieldDef, raw: &str) -> String {
        if !self.rendered || !matches!(f.kind, FieldKind::Enum(_) | FieldKind::Bool) {
            return raw.to_string();
        }
        let d = &self.ws.project().model.display;
        let one = |v: &str| f.shown_value(d, &serde_json::Value::String(v.into()));
        match f.multiple {
            true => (f.values(raw).unwrap_or_default().iter())
                .map(|v| one(v))
                .collect::<Vec<_>>()
                .join(", "),
            false => one(raw),
        }
    }

    /// An option for the value `v` of field `f`: shown in plain words, `mark` after it,
    /// found by either text and answering `v` as written.
    pub(super) fn value_opt(&self, f: &tyr_core::model::FieldDef, v: &str, mark: &str) -> Opt {
        let shown = self.values_shown(f, v);
        let o = Opt::new(shown.clone(), v.to_string()).written(&shown, v);
        // The mark after the written value, else after the label.
        match o.aside.is_empty() {
            true => Opt::new(format!("{shown}{mark}"), v.to_string()),
            false => Opt {
                aside: format!("{}{mark}", o.aside),
                ..o
            },
        }
    }
}

/// An error no other answer mends: the wizard closes with it.
#[derive(Debug)]
pub(super) struct Stop(pub String);

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stop {}

/// A key another item has, refused at its question, with the next free one to offer there.
#[derive(Debug)]
pub(super) struct Taken {
    message: String,
    free: String,
}

impl std::fmt::Display for Taken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Taken {}

/// Why nothing is made or changed with a row selected that is no item but `what`; `new`: a
/// new item was asked for.
pub(super) fn not_an_item(what: &str, new: bool) -> String {
    match new {
        true => format!(
            "{what} is selected: n adds after an item, `tyr create TYPE FILE` at the file's end"
        ),
        false => format!("{what} is selected: choose an item first"),
    }
}
