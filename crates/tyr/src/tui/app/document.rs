//! The keys of the Document perspective, its selection and its outline.

use super::seen::Value;
use super::*;

impl App {
    // -----------------------------------------------------------------------------------------
    // Document

    /// Whether the document leaves item `r` out: an obsolete one while those are hidden.
    pub fn doc_hidden(&self, r: ItemRef) -> bool {
        !self.tree.show_obsolete && self.ws.item_ref(r).obsolete
    }

    /// Whether an active filter does not match item `r` (dimmed in the document).
    pub fn doc_unmatched(&self, r: ItemRef) -> bool {
        self.tree.filtered() && !self.tree.is_match(r)
    }

    /// The open document laid out at the width it was last drawn with.
    pub fn doc_laid(&self, width: usize) -> Option<Laid> {
        let d = self.doc.as_ref()?;
        let hidden = |r| self.doc_hidden(r);
        let unmatched = |r| self.doc_unmatched(r);
        Some(super::document::lay_out(
            d,
            &Shown {
                ws: &self.ws,
                focus: self.focus,
                rendered: self.rendered,
                hidden: &hidden,
                unmatched: &unmatched,
            },
            width,
        ))
    }

    /// The outline of the open document.
    pub fn outline(&self) -> Vec<OutlineRow> {
        match &self.doc {
            Some(d) => d.outline(&self.ws, &|r| self.doc_hidden(r)),
            None => Vec::new(),
        }
    }

    /// Keep the Document perspective on the focused item: open its file when it is in
    /// another, scroll it into view when the focus moved, and select it in the outline.
    pub fn sync_doc(&mut self) {
        if self.perspective != Perspective::Document {
            return;
        }
        let Some(f) = self.focus else {
            // No item: the first file of the project, if any.
            if self.doc.is_none()
                && let Some(it) = self.ws.project().items.first()
            {
                let file = it.file.clone();
                self.open_doc(0, &file);
            }
            return;
        };
        let file = self.ws.item_ref(f).file.clone();
        // An item the open document shows (also through a list) keeps it open.
        // So does a document without items opened while the focus is elsewhere.
        let same = self.doc.as_ref().is_some_and(|d| {
            (d.project == f.project && d.doc.file == file) || d.items().contains(&f) || d.kept
        });
        if !same {
            self.open_doc(f.project, &file);
        }
        if self.doc.as_ref().is_some_and(|d| d.shown != Some(f)) {
            self.scroll_to_item(f);
            let rows = self.outline();
            if let Some(d) = &mut self.doc {
                d.shown = Some(f);
                // An item shown twice (in a list and a table) keeps the row selected.
                let mut places = super::document::places_of(&rows, f);
                d.nth = places.position(|k| k == d.outline_sel).unwrap_or(0);
                if let Some(p) = d.row_of(&rows, f) {
                    d.outline_sel = p;
                }
            }
        }
    }

    /// Open `file` of project `project` as the document, shown as the one before it was
    /// (items only, the Item pane's place, the size); whether it opened.
    pub fn open_doc(&mut self, project: usize, file: &str) -> bool {
        match DocView::open(&self.ws, project, file) {
            Ok(mut d) => {
                if let Some(old) = &self.doc {
                    d.items_only = old.items_only;
                    d.below = old.below;
                    d.size.set(old.size.get());
                }
                self.doc = Some(d);
                true
            }
            Err(e) => {
                self.status = format!("{e:#}");
                false
            }
        }
    }

    /// Open the document at `path` of project `k` in Document, with its first item
    /// focused; one without items keeps the focus where it is (and stays open).
    pub fn show_document(&mut self, project: usize, path: &str) {
        let snap = self.ws.snapshot();
        let first = snap
            .world()
            .member(project)
            .and_then(|m| m.project.items.iter().position(|it| it.file == path));
        // Opened first: the item may be one the open document lists too.
        if !self.open_doc(project, path) {
            return;
        }
        match first {
            Some(item) => self.focus_only(ItemRef { project, item }, true),
            // A document of references only: the first item it lists.
            None => match self.doc_stops().first().copied() {
                Some(r) => self.focus_only(r, true),
                // Nothing in it: the focus stays, and so does this document.
                None => {
                    let f = self.focus;
                    if let Some(d) = &mut self.doc {
                        d.shown = f;
                        d.kept = true;
                    }
                }
            },
        }
    }

    /// `L` in Document: scroll the selected item back into view (as ↑ ↓ do), leaving the
    /// selection where it is.
    fn show_selected(&mut self) {
        let Some(f) = self.focus else {
            self.status = "no item is selected".into();
            return;
        };
        if !self.doc.as_ref().is_some_and(|d| d.items().contains(&f)) {
            self.status = "the selected item is not in this document".into();
            return;
        }
        self.scroll_to_item(f);
        self.scroll_doc(0);
    }

    /// Where the selected item is while it is out of the document's view, as last drawn:
    /// `Some(true)` above, `Some(false)` below (by its first place); `None` in view or not
    /// in the document.
    pub fn selected_away(&self) -> Option<bool> {
        let f = self.focus?;
        let hits = self.hits.borrow();
        let (area, top) = hits.doc?;
        let bottom = top + area.height as usize;
        // An item shown twice (held and listed) is in view if either place is; else its
        // first place says where.
        let mut places = hits.doc_items.iter().filter(|(r, _, _)| *r == f).peekable();
        let &(_, _, first_end) = *places.peek()?;
        if places.any(|&(_, start, end)| end >= top && start < bottom) {
            None
        } else {
            Some(first_end < top)
        }
    }

    /// Scroll the document so that item `r` is in view, near the top with some context
    /// above it, unless it is in view already.
    fn scroll_to_item(&mut self, r: ItemRef) {
        let Some(d) = &self.doc else { return };
        let (w, h) = d.size.get();
        let Some(laid) = self.doc_laid(w as usize) else {
            return;
        };
        let Some(&(_, start, end)) = laid.items.iter().find(|(x, _, _)| *x == r) else {
            return;
        };
        let h = h.max(1) as usize;
        let d = self.doc.as_mut().expect("open");
        if start < d.scroll || end >= d.scroll + h {
            d.scroll = start.saturating_sub(2);
        }
    }

    /// The links written in the open document's prose, each address once, for `u` in
    /// Document: (label, the address [`App::follow`] takes); one that leads nowhere tyr
    /// opens says why, dimmed. Not those named by an item, as references write them.
    pub(super) fn text_links(&self) -> Vec<Opt> {
        let Some(d) = self.doc.as_ref().filter(|d| d.doc.markdown) else {
            return Vec::new();
        };
        if self.perspective != Perspective::Document {
            return Vec::new();
        }
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for p in &d.doc.parts {
            let tyr_core::api::document::Part::Text { text, .. } = p else {
                continue;
            };
            let (_, links) = crate::tui::markdown::render_links(text, 1000);
            for (label, url) in links {
                // A link named by an item's key is a reference's text, offered as `ref →`.
                let key = label.split(':').next().unwrap_or_default().trim();
                let item =
                    !key.is_empty() && !key.contains(' ') && self.ws.resolve_any(key).is_ok();
                if item || seen.contains(&url) {
                    continue;
                }
                seen.push(url.clone());
                let value = super::document::link_value(&self.ws, d.project, &d.doc.file, &url);
                let row = format!("{}  {url}", label.trim()).trim_end().to_string();
                let mut o = Opt::new(row, value);
                if let Some(why) = o.value.strip_prefix("tyr-none:") {
                    // The address is in the row already.
                    o.aside = why
                        .strip_prefix(url.as_str())
                        .unwrap_or(why)
                        .trim()
                        .to_string();
                }
                out.push(o);
            }
        }
        out
    }

    /// Follow a link of the prose to `file` of the open document's project, at the
    /// heading `anchor` names: the document left is kept for `Esc`.
    pub(in crate::tui) fn follow_doc_link(&mut self, file: &str, anchor: Option<&str>) {
        let Some((project, from, scroll)) =
            (self.doc.as_ref()).map(|d| (d.project, d.doc.file.clone(), d.scroll))
        else {
            return;
        };
        if self.perspective != Perspective::Document {
            self.set_perspective(Perspective::Document);
        }
        if from != file {
            self.show_document(project, file);
            if self.doc.as_ref().is_none_or(|d| d.doc.file != file) {
                return;
            }
        }
        self.doc_back.push((project, from, scroll));
        match anchor {
            Some(a) => {
                let line = self.doc.as_ref().and_then(|d| {
                    d.doc.parts.iter().find_map(|p| match p {
                        tyr_core::api::document::Part::Text { line, text } => {
                            tyr_core::markdown::heading_for_anchor(text, a).map(|k| line + k)
                        }
                        _ => None,
                    })
                });
                match line {
                    Some(line) => self.scroll_to_line(line),
                    None => {
                        if let Some(d) = &mut self.doc {
                            d.scroll = 0;
                        }
                        self.status = format!("no heading #{a} in {file}: opened at its top");
                    }
                }
            }
            None => {
                if let Some(d) = &mut self.doc {
                    d.scroll = 0;
                }
            }
        }
    }

    /// `Esc` in Document after following a link: back to the document left, where it was
    /// read. False when there is none.
    pub(super) fn doc_go_back(&mut self) -> bool {
        let Some((project, file, scroll)) = self.doc_back.pop() else {
            return false;
        };
        if self
            .doc
            .as_ref()
            .is_none_or(|d| d.doc.file != file || d.project != project)
        {
            self.show_document(project, &file);
        }
        if let Some(d) = &mut self.doc {
            d.scroll = scroll;
        }
        self.scroll_doc(0);
        true
    }

    /// Scroll the document to the text starting at `line` of the file (a heading).
    pub(super) fn scroll_to_line(&mut self, line: usize) {
        let Some(d) = &self.doc else { return };
        let w = d.size.get().0 as usize;
        let row = self.doc_laid(w).and_then(|l| {
            (l.anchors.iter())
                .filter(|(at, _)| *at <= line)
                .map(|(_, r)| *r)
                .next_back()
        });
        if let (Some(row), Some(d)) = (row, &mut self.doc) {
            d.scroll = row;
        }
        self.scroll_doc(0);
    }

    /// The open document read again when its file changed since it was read: a file the
    /// walk does not look at (without items, hidden, ignored) shows a change within a look
    /// too (ADR 0030). Whether it did.
    pub(super) fn reread_open_doc(&mut self) -> bool {
        let Some(d) = &self.doc else { return false };
        let (path, was) = &d.stamp;
        if super::document::file_stamp(path) == *was {
            return false;
        }
        let file = d.doc.file.clone();
        let row = self.heading_row();
        let mut d = self.doc.take().expect("open");
        match d.reopen(&self.ws) {
            Ok(()) => self.status = format!("{file} changed on disk: read again"),
            Err(e) => {
                // Gone or unreadable: say so once, keep what was shown.
                d.stamp.1 = super::document::file_stamp(&d.stamp.0);
                self.status = format!("{e:#}");
            }
        }
        self.doc = Some(d);
        self.scroll_doc(0);
        self.select_again(row);
        true
    }

    /// Scroll the document by `by` rows, within its length.
    pub(super) fn scroll_doc(&mut self, by: isize) {
        let Some(d) = &self.doc else { return };
        let (w, h) = d.size.get();
        let total = self.doc_laid(w as usize).map_or(0, |l| l.lines.len());
        let max = total.saturating_sub(h as usize);
        let d = self.doc.as_mut().expect("open");
        d.scroll = d.scroll.min(max).saturating_add_signed(by).min(max);
    }

    /// The items `↑` `↓` go between: those shown that a filter does not dim.
    /// An item shown twice (held and listed, or listed twice) is one stop, at its first place.
    pub(super) fn doc_stops(&self) -> Vec<ItemRef> {
        let mut stops: Vec<ItemRef> = Vec::new();
        if let Some(d) = &self.doc {
            for r in d.items() {
                if !self.doc_hidden(r) && !self.doc_unmatched(r) && !stops.contains(&r) {
                    stops.push(r);
                }
            }
        }
        stops
    }

    /// Keys of the Document perspective that act whatever pane is active (scrolling and
    /// what is shown), and those of the document pane. Returns false for others.
    pub(super) fn document_key(&mut self, key: KeyEvent) -> bool {
        let page = self
            .doc
            .as_ref()
            .map_or(10, |d| d.size.get().1.saturating_sub(2).max(1) as isize);
        match key.code {
            KeyCode::Char('s') => {
                if let Some(d) = &mut self.doc {
                    let now = d.below.unwrap_or(d.below_by_width.get());
                    d.below = Some(!now);
                    self.status = if now { "item beside" } else { "item below" }.into();
                }
            }
            // From any pane, as the web UI's `L`: the selected item back into view.
            KeyCode::Char('L') => self.show_selected(),
            // Choose text to make items of: ↑ ↓ move, shift+↑ ↓ extend, c makes.
            KeyCode::Char('V') => self.start_choosing(),
            _ if self.pane != Pane::Doc => return false,
            // Ctrl+U Ctrl+D (as PgUp PgDn) in the document pane: a page.
            KeyCode::PageDown => self.scroll_doc(page),
            KeyCode::PageUp => self.scroll_doc(-page),
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Down | KeyCode::Char('j') => {
                let stops = self.doc_stops();
                let down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'));
                let at = self.focus.and_then(|f| stops.iter().position(|&r| r == f));
                let to = match (at, down) {
                    (Some(a), true) => stops.get(a + 1),
                    (Some(a), false) => a.checked_sub(1).and_then(|a| stops.get(a)),
                    (None, _) => stops.first(),
                };
                match to {
                    Some(&r) => self.focus_only(r, false),
                    None => {
                        self.status = if down {
                            "the last item"
                        } else {
                            "the first item"
                        }
                        .into()
                    }
                }
            }
            KeyCode::Home | KeyCode::End | KeyCode::Char('g') | KeyCode::Char('G') => {
                let first = matches!(key.code, KeyCode::Home | KeyCode::Char('g'));
                let stops = self.doc_stops();
                let to = if first { stops.first() } else { stops.last() };
                if let Some(&r) = to {
                    self.focus_only(r, false);
                }
                if let Some(d) = &mut self.doc {
                    d.scroll = if first { 0 } else { usize::MAX };
                }
                self.scroll_doc(0);
                if let Some(d) = &mut self.doc {
                    d.shown = self.focus;
                }
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Right | KeyCode::Char('l') => {
                let side = if matches!(key.code, KeyCode::Left | KeyCode::Char('h')) {
                    Side::Up
                } else {
                    Side::Down
                };
                self.walk(side);
                // Walking scrolls the document to the item; the keys stay here.
                self.pane = Pane::Doc;
            }
            KeyCode::Enter => self.pane = Pane::Lists,
            _ => return false,
        }
        true
    }

    /// Select row `row` of the outline: an item is focused, a heading scrolled to, and a
    /// file opened when `open` (Enter, a click).
    pub(super) fn outline_select(&mut self, row: usize, open: bool) {
        let rows = self.outline();
        let Some(r) = rows.get(row).cloned() else {
            return;
        };
        if let Some(d) = &mut self.doc {
            d.outline_sel = row;
        }
        match r {
            OutlineRow::Item(i) | OutlineRow::Listed(i) => {
                // The place meant, also where the item is focused already.
                let nth = super::document::places_of(&rows, i).position(|k| k == row);
                if let Some(d) = &mut self.doc {
                    d.nth = nth.unwrap_or(0);
                }
                if self.focus != Some(i) {
                    self.focus_only(i, false);
                }
            }
            OutlineRow::Heading { line, .. } => self.scroll_to_line(line),
            OutlineRow::File {
                path, open: false, ..
            } if open => {
                // In the open document's project, its first item focused.
                let project = self.doc.as_ref().map_or(0, |d| d.project);
                self.show_document(project, &path);
            }
            OutlineRow::File { .. } => {}
        }
    }

    /// Keys of the outline (the left pane of the Document perspective).
    pub(super) fn outline_key(&mut self, key: KeyEvent) -> bool {
        let n = self.outline().len();
        let sel = self
            .doc
            .as_ref()
            .map_or(0, |d| d.outline_sel)
            .min(n.saturating_sub(1));
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.outline_select(sel.saturating_sub(1), false),
            KeyCode::Down | KeyCode::Char('j') => {
                self.outline_select((sel + 1).min(n.saturating_sub(1)), false)
            }
            KeyCode::Home | KeyCode::Char('g') => self.outline_select(0, false),
            KeyCode::End | KeyCode::Char('G') => self.outline_select(n.saturating_sub(1), false),
            // Ctrl+U Ctrl+D (as PgUp PgDn): a page.
            KeyCode::PageUp => self.outline_select(sel.saturating_sub(10), false),
            KeyCode::PageDown => self.outline_select((sel + 10).min(n.saturating_sub(1)), false),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => match self.outline().get(sel) {
                Some(OutlineRow::File { .. }) => self.outline_select(sel, true),
                Some(OutlineRow::Item(_) | OutlineRow::Listed(_)) if key.code == KeyCode::Enter => {
                    self.pane = Pane::Lists
                }
                _ => self.pane = Pane::Doc,
            },
            _ => return false,
        }
        true
    }

    /// Where the open document (in Document) shows `r` without holding it: named in a
    /// list or table, or found by its query; of several such places the one selected. None
    /// where the document holds it in that place, or shows it not at all.
    pub(super) fn shown_in_doc(&self, r: ItemRef) -> Option<DocShown> {
        if self.perspective != Perspective::Document {
            return None;
        }
        let v = self.doc.as_ref()?;
        let snap = self.ws.snapshot();
        let w = snap.world();
        let p = &w.member(v.project)?.project;
        // Whether a reference in list `li` names `r`.
        let names = |li: usize| {
            (p.refs.iter()).any(|rf| {
                rf.list == Some(li)
                    && matches!(
                        tyr_core::refs::target_in(&w, v.project, &rf.target, rf.project.as_deref()),
                        tyr_core::refs::Target::Found { item, .. } if item == r
                    )
            })
        };
        let shown = |li: usize, table: bool, named: bool| {
            let hash = p.lists[li].hash.clone();
            let same = super::seen::lists_reading(p, &v.doc.file, &hash);
            Some(DocShown {
                project: v.project,
                file: v.doc.file.clone(),
                line: p.lists[li].line,
                table,
                named,
                written: tyr_core::refs::written_in(p, li),
                same: (same.iter().position(|&l| l == li)?, same.len()),
                hash,
            })
        };
        use tyr_core::api::document::Part;
        let rows = self.outline();
        let places = super::document::places_of(&rows, r).count();
        // Those before the one selected; a hidden item has no row, and its first place.
        let mut before = match v.shown == Some(r) && v.nth < places {
            true => v.nth,
            false => 0,
        };
        let mut here = |n: usize| {
            let it = before < n;
            before = before.saturating_sub(n);
            it
        };
        for part in &v.doc.parts {
            match part {
                Part::Item { index } if v.project == r.project && *index == r.item && here(1) => {
                    return None;
                }
                Part::Listed { r: x } if v.listed_item(*x) == Some(r) && here(1) => {
                    return shown(p.refs[*x].list?, false, true);
                }
                Part::Found { q, item } if *item == r && here(1) => {
                    let li = p.queries[*q].list;
                    return shown(li, false, names(li));
                }
                Part::Table { li, rows }
                    if here(
                        super::document::table_items(rows)
                            .filter(|&t| t == r)
                            .count(),
                    ) =>
                {
                    return shown(*li, true, names(*li));
                }
                _ => {}
            }
        }
        None
    }

    /// Take the focused item out of the open document's list or table (`space d`), as
    /// `tyr ref FILE ITEM --remove --line N` does; a list or table its query fills is
    /// removed whole, as `tyr ref FILE --remove --line N` does, after asking.
    pub(super) fn remove_from_doc(&mut self) {
        let Some(shown) = self.focus.and_then(|f| self.shown_in_doc(f)) else {
            return;
        };
        if !shown.named {
            return self.start(WizardKind::RemoveList);
        }
        let id = self.focused_id().unwrap_or_default();
        let done = self.locked(&Seen::Value(Value::of_list(shown.clone())), |app, _| {
            app.remove_shown(&id, &shown)
        });
        let msg = done.unwrap_or_else(|e| format!("{e:#}"));
        self.status = self.after_write(msg);
    }

    /// Take item `id` out of the list or table `shown`, or remove that whole where its query
    /// finds the item: what it did. Refused when it is no longer as it was shown.
    pub(super) fn remove_shown(&mut self, id: &str, shown: &DocShown) -> Result<String> {
        let args = tyr_core::api::reference::RefArgs {
            from: shown.file.clone(),
            to: match shown.named {
                true => vec![id.to_string()],
                false => Vec::new(),
            },
            remove: true,
            line: Some(self.line_of_list(shown)?),
            // As the file holds it too.
            expected: Some(shown.hash.clone()),
            ..Default::default()
        };
        let r = tyr_core::api::reference::run(&mut self.ws, &args)?;
        self.reload_written()?;
        let (refs, lists) = r.removed.map_or((0, 0), |x| (x.refs, x.lists));
        let kind = shown.kind();
        let what = match (shown.named, lists) {
            (false, _) => format!("a {kind}"),
            (true, 0) => format!("{refs} reference{}", if refs == 1 { "" } else { "s" }),
            (true, _) => format!("a {kind} it emptied"),
        };
        // The item left the document: the document stays open, as one opened while the
        // focus is elsewhere.
        let open = self.doc.as_ref().is_some_and(|d| d.doc.file == shown.file);
        if (open || self.open_doc(shown.project, &shown.file))
            && let Some(d) = &mut self.doc
        {
            d.shown = self.focus;
            d.kept = true;
        }
        let said = format!("removed {what} from {}", shown.file);
        Ok(with_still(
            with_findings(said, &r.findings),
            r.still.as_ref(),
        ))
    }
}
