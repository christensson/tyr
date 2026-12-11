use super::*;

impl App {
    /// A message from the MCP server this UI runs (`tyr tui --mcp`).
    pub fn incoming(&mut self, m: crate::tui::Incoming) {
        match m {
            crate::tui::Incoming::Point(r) => {
                if let Some(k) = self.requests.iter().position(|x| x.request == r.request) {
                    // An answer, a place seen or marked: no new line in the status. Asked
                    // again (the agent pointed at the same places): said once more.
                    let again = r.asked != self.requests[k].asked && r.answer.waiting();
                    self.requests[k] = r;
                    if !again {
                        return;
                    }
                    let r = &self.requests[k];
                    self.status = format!(
                        "⚑ {} points you again at {}{} — ! to look",
                        r.from,
                        r.what(),
                        r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                    );
                    return;
                }
                if !r.answer.waiting() {
                    return;
                }
                self.status = format!(
                    "⚑ {} points you at {}{} — ! to look",
                    r.from,
                    r.what(),
                    r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                );
                self.requests.push(r);
            }
            crate::tui::Incoming::Changed(c) => {
                if let Some(c) = c {
                    self.activity.expect(&c);
                }
                self.files_changed_by(true);
            }
            // The server watches each project it serves; read again only once.
            crate::tui::Incoming::History => {
                if tyr_core::vcs::watch_state(&self.vcs_paths) != self.vcs_disk {
                    self.history_changed();
                }
            }
        }
    }

    /// The requests still waiting for the user (the ⚑ count).
    pub fn waiting_requests(&self) -> usize {
        self.requests.iter().filter(|r| r.answer.waiting()).count()
    }

    /// `!`: back to the request being gone through, else the requests to choose from
    /// (one waiting: that one).
    pub(super) fn show_requests(&mut self) {
        if let Some(id) = self.touring.clone()
            && self
                .requests
                .iter()
                .any(|r| r.request == id && r.answer.waiting())
        {
            self.open_request(&id);
            return;
        }
        if self.requests.is_empty() {
            self.status = match &self.mcp {
                // The address only: `P` shows the token.
                Some(m) => format!(
                    "no requests from agents; {}",
                    m.split(", token").next().unwrap_or(m)
                ),
                None => "no requests: agents reach this UI with `tyr tui --mcp`".into(),
            };
            return;
        }
        let waiting: Vec<&PointRequest> = self
            .requests
            .iter()
            .filter(|r| r.answer.waiting())
            .collect();
        if let [one] = waiting.as_slice() {
            let id = one.request.clone();
            self.open_request(&id);
            return;
        }
        let now = tyr_server_now();
        // Newest first among the waiting, then the answered.
        let mut list: Vec<&PointRequest> = self.requests.iter().collect();
        list.sort_by_key(|r| (!r.answer.waiting(), std::cmp::Reverse(r.asked)));
        let options = list
            .into_iter()
            .map(|r| {
                let state = if r.answer.waiting() {
                    String::new()
                } else {
                    format!(" ({})", r.answer.name())
                };
                let label = format!(
                    "{} — {}, {}{state}{}",
                    r.what(),
                    r.from,
                    tyr_core::api::activity::ago(r.asked, now),
                    r.headline().map(|m| format!(": {m}")).unwrap_or_default()
                );
                Opt {
                    search: label.clone(),
                    label,
                    value: r.request.clone(),
                }
            })
            .collect();
        self.mode = Mode::Requests(Picker::new(
            "Pointed out by agents: enter opens one, esc closes",
            options,
        ));
    }

    /// Show request `id`: its message and places, the next place to see selected.
    pub fn open_request(&mut self, id: &str) {
        let Some(r) = self.requests.iter().find(|r| r.request == id) else {
            return;
        };
        let sel = r.next().unwrap_or(0);
        self.mode = Mode::Request(RequestView {
            id: id.to_string(),
            sel,
            scroll: 0,
        });
    }

    pub(super) fn request_key(&mut self, mut v: RequestView, key: KeyEvent) -> Action {
        let Some(r) = self.requests.iter().find(|r| r.request == v.id).cloned() else {
            return Action::None;
        };
        let n = r.targets.len();
        // Ctrl+D/U page and Ctrl+P/N select, as everywhere: never an answer.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('d') => v.scroll = v.scroll.saturating_add(5),
                KeyCode::Char('u') => v.scroll = v.scroll.saturating_sub(5),
                KeyCode::Char('p') => v.sel = v.sel.saturating_sub(1),
                KeyCode::Char('n') => v.sel = (v.sel + 1).min(n.saturating_sub(1)),
                _ => {}
            }
            self.mode = Mode::Request(v);
            return Action::None;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => v.sel = (v.sel + 1).min(n.saturating_sub(1)),
            KeyCode::PageDown => v.scroll = v.scroll.saturating_add(5),
            KeyCode::PageUp => v.scroll = v.scroll.saturating_sub(5),
            KeyCode::Enter => return self.go_place(&r, v.sel),
            KeyCode::Char('p') => match r.targets.get(v.sel).and_then(|t| t.place.pin_ref()) {
                Some(reference) => self.pin_place(&reference),
                None => self.status = "this place is no item or document to pin".into(),
            },
            KeyCode::Char('n') => match r.next() {
                Some(k) => return self.go_place(&r, k),
                None => self.status = "every place is seen: d marks it done".into(),
            },
            KeyCode::Char('d') => {
                self.answer_point(&r, "done");
                return Action::None;
            }
            KeyCode::Char('l') => {
                self.answer_point(&r, "later");
                return Action::None;
            }
            KeyCode::Delete => {
                self.answer_point(&r, "dismissed");
                return Action::None;
            }
            _ => {}
        }
        self.mode = Mode::Request(v);
        Action::None
    }

    /// Answer a request `later`, `dismissed` or `done`.
    fn answer_point(&mut self, r: &PointRequest, answer: &str) {
        self.answers
            .push(serde_json::json!({"request": r.request, "answer": answer}));
        if let Some(x) = self.requests.iter_mut().find(|x| x.request == r.request) {
            x.answer = match answer {
                "later" => Answer::Later,
                "done" => Answer::Done,
                _ => Answer::Dismissed,
            };
        }
        if answer != "later" {
            self.touring = None;
        }
        self.status = match answer {
            "later" => "kept for later: ! shows it".into(),
            "done" => format!("done: {}", r.what()),
            _ => format!("dismissed: {}", r.what()),
        };
    }

    /// Go to place `k` of request `r`, marking it seen; what could not be shown is said
    /// in the status line, with the place's note.
    fn go_place(&mut self, r: &PointRequest, k: usize) -> Action {
        let Some(t) = r.targets.get(k) else {
            return Action::None;
        };
        self.answers
            .push(serde_json::json!({"request": r.request, "seen": k}));
        if let Some(m) = self
            .requests
            .iter_mut()
            .find(|x| x.request == r.request)
            .and_then(|x| x.marks.get_mut(k))
        {
            m.seen = true;
        }
        self.touring = Some(r.request.clone());
        let home = self.ws.project().model.id.as_deref().unwrap_or("_");
        let elsewhere = r.project != home && r.project != "_";
        let mut notes: Vec<String> = Vec::new();
        let mut action = Action::None;
        let focus =
            |app: &mut App, item: &str, notes: &mut Vec<String>| match app.ws.resolve_any(item) {
                Ok(f) => {
                    app.set_focus_ref(f, true);
                    true
                }
                Err(e) => {
                    notes.push(e.message);
                    false
                }
            };
        match &t.place {
            Place::Item { item, perspective } => {
                if focus(self, item, &mut notes) {
                    let p = if perspective.as_deref() == Some("doc") {
                        Perspective::Document
                    } else {
                        Perspective::Browse
                    };
                    action = self.set_perspective(p);
                }
            }
            Place::Document { file, line } => {
                if elsewhere {
                    notes.push(format!(
                        "{file} is in project {}: open it with `tyr tui` there",
                        r.project
                    ));
                } else {
                    // The item at the line (or the first after it), so that the document
                    // opens there.
                    let at = self
                        .ws
                        .project()
                        .items
                        .iter()
                        .filter(|i| i.file == *file)
                        .filter(|i| line.is_none_or(|l| i.line <= l))
                        .max_by_key(|i| i.line)
                        .or_else(|| {
                            self.ws
                                .project()
                                .items
                                .iter()
                                .filter(|i| i.file == *file)
                                .min_by_key(|i| i.line)
                        })
                        .map(|i| i.id.clone());
                    if let Some(id) = at {
                        self.focus_id(&id, true);
                    }
                    action = self.set_perspective(Perspective::Document);
                    if self.doc.as_ref().is_none_or(|d| d.doc.file != *file)
                        && !self.open_doc(0, file)
                    {
                        notes.push(std::mem::take(&mut self.status));
                    }
                }
            }
            Place::Perspective { perspective } => match perspective_of(perspective) {
                Some(p) => action = self.set_perspective(p),
                None => notes.push(format!("the terminal UI has no {perspective} perspective")),
            },
            Place::Link {
                item,
                link_type,
                target,
            } => {
                if focus(self, item, &mut notes) {
                    if self.reviews_links() {
                        action = self.set_perspective(Perspective::Review);
                        let ids = (self.ws.resolve_any(item), self.ws.resolve_any(target));
                        if let (Ok(a), Ok(b)) = ids {
                            let (a, b) = (
                                self.ws.item_ref(a).id.clone(),
                                self.ws.item_ref(b).id.clone(),
                            );
                            if let Some(rv) = &mut self.rev
                                && rv.loading
                            {
                                rv.want_link = Some((a, link_type.clone(), b));
                            } else if let Some(rv) = &mut self.rev
                                && !rv.select_link(&a, link_type, &b)
                            {
                                notes.push(format!(
                                    "{} no longer waits for review",
                                    t.place.label()
                                ));
                            }
                        }
                    } else {
                        notes.push(format!(
                            "{}: this project reviews no links (no link type has `review: true`)",
                            t.place.label()
                        ));
                    }
                }
            }
            Place::Change { item, base } => {
                if focus(self, item, &mut notes) {
                    if self.has_vcs() {
                        self.open_impact(base.clone());
                    } else {
                        notes.push(NO_VCS.into());
                    }
                }
            }
            Place::Problems { item, file } => {
                if let Some(i) = item {
                    focus(self, i, &mut notes);
                }
                action = self.set_perspective(Perspective::Check);
                if item.is_none()
                    && let Some(f) = file
                {
                    let rows = self.check.rows();
                    let at = rows.iter().position(|row| {
                        matches!(row, super::check::Row::Problem(p) if self.check.problems[*p].diagnostic.file == *f)
                    });
                    match at {
                        Some(k) => self.check_sel = k,
                        None => notes.push(format!("no problems in {f} now")),
                    }
                }
            }
            Place::Unknown => notes.push("a place this version of tyr cannot show".into()),
        }
        let n = r.targets.len();
        let lead = if n > 1 {
            format!("⚑ {}/{n} ", k + 1)
        } else {
            "⚑ ".into()
        };
        let mut line = format!("{lead}{}", t.place.label());
        if let Some(note) = &t.note {
            line.push_str(&format!(": {note}"));
        }
        if let Some(since) = r.marks.get(k).and_then(|m| m.since.as_ref()) {
            line.push_str(&format!(" ({since})"));
        }
        if !notes.is_empty() {
            line.push_str(&format!(" — {}", notes.join("; ")));
        }
        line.push_str(if n > 1 {
            " — ! back to the request"
        } else {
            " — ! to answer"
        });
        self.status = line;
        action
    }

    /// One line about this project and its external ones.
    pub(super) fn projects_line(&self) -> String {
        let snap = self.ws.snapshot();
        if snap.externals.is_empty() {
            return match &snap.project.model.id {
                Some(id) => format!("project {id}; no external projects"),
                None => "no external projects".into(),
            };
        }
        let parts: Vec<String> = snap
            .externals
            .iter()
            .map(|e| match e.loaded() {
                Some(l) => {
                    let n = l.project.items.len();
                    format!("{} ({n} item{})", e.id, crate::render::plural(n))
                }
                None => format!("{} (not available)", e.id),
            })
            .collect();
        format!("external projects: {}", parts.join(", "))
    }
}
