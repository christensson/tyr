//! The keys of the tree, its filter and its quick filters.

use super::*;

impl App {
    /// Keys of the tree pane. Returns false for keys the tree does not use, which then
    /// work as everywhere else.
    pub(super) fn tree_key(&mut self, key: KeyEvent) -> bool {
        let ws = &self.ws;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.tree.up(1),
            KeyCode::Down | KeyCode::Char('j') => self.tree.down(1),
            KeyCode::Home | KeyCode::Char('g') => self.tree.first(),
            KeyCode::End | KeyCode::Char('G') => self.tree.last(),
            KeyCode::Right | KeyCode::Char('l') => self.tree.right(ws),
            KeyCode::Left | KeyCode::Char('h') => self.tree.left(ws),
            // To the item's links, as in Check and Impact, or to the numbers of this project; a
            // folder row has neither: it folds.
            KeyCode::Enter => match self
                .tree
                .selected()
                .map(|r| (r.item(), self.tree_project()))
            {
                Some((Some(_), _) | (None, Some(0))) => {
                    self.pane = Pane::Lists;
                    return true;
                }
                _ => self.tree.toggle(ws),
            },
            // Ctrl+U Ctrl+D (as PgUp PgDn): a page.
            KeyCode::PageUp => self.tree.up(10),
            KeyCode::PageDown => self.tree.down(10),
            _ => return false,
        }
        // The rest of the screen follows the tree's selection; a project row that shows
        // nothing says why in the status.
        if let Some(i) = self.tree.selected().and_then(|r| r.item())
            && self.focus != Some(i)
        {
            self.focus_only(i, false);
        } else {
            self.project_row_status();
        }
        true
    }

    /// A selected project row that shows nothing says why in the status.
    pub(super) fn project_row_status(&mut self) {
        if let Some(super::tree::RowKind::Project {
            name,
            note: Some(note),
            ..
        }) = self.tree.selected().map(|r| &r.kind)
        {
            self.status = format!("{name}: {note}");
        }
    }

    /// Keys of the filter prompt.
    pub(super) fn filter_key(&mut self, mut fp: FilterPrompt, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => return,
            // Review's list, not the tree.
            KeyCode::Enter if fp.review => {
                let q = fp.value.trim().to_string();
                if q.is_empty() {
                    self.widen();
                    return;
                }
                let words = tyr_core::api::review::narrow::found_by(&q);
                match self.narrow_to(q, words) {
                    Ok(()) => return,
                    Err(e) => fp.error = Some(query_error(&e)),
                }
            }
            KeyCode::Enter => {
                let q = fp.value.trim().to_string();
                if q.is_empty() {
                    if self.filter.is_some() {
                        self.clear_filter();
                    }
                    return;
                }
                match self.apply_filter(&q) {
                    Ok(()) => return,
                    Err(e) => fp.error = Some(query_error(&e)),
                }
            }
            KeyCode::Up | KeyCode::Down if !self.filter_history.is_empty() => {
                let n = self.filter_history.len();
                let pos = match (fp.recall, key.code) {
                    (None, KeyCode::Up) => Some(n - 1),
                    (None, _) => None,
                    (Some(p), KeyCode::Up) => Some(p.saturating_sub(1)),
                    (Some(p), _) => (p + 1 < n).then_some(p + 1),
                };
                fp.recall = pos;
                fp.value = pos
                    .map(|p| self.filter_history[p].clone())
                    .unwrap_or_default();
                fp.error = None;
            }
            _ => {
                input_key(&mut fp.value, key);
                fp.error = None;
            }
        }
        self.mode = Mode::Filter(fp);
    }

    /// The quick filters: by type, by status, items with a problem, items changed; and
    /// the way to write a query.
    pub(super) fn open_filters(&mut self) {
        if self.tree.mode == super::tree::TreeMode::Current && self.tree.visible {
            self.status = "current shows the whole trace: the filter is the tree's (z m)".into();
            return;
        }
        let p = self.ws.project();
        let opt = |label: String, value: String| Opt::new(label, value);
        let mut options = vec![opt(
            "Write a query…  (CEL, as in tyr list)".into(),
            "query".into(),
        )];
        if self.filter.is_some() || self.quick.is_some() {
            options.push(opt("Remove the filter".into(), "remove".into()));
        }
        let problems = (0..p.items.len())
            .filter(|&i| self.check.mark(i).is_some())
            .count();
        if problems > 0 {
            options.push(opt(
                format!("Items with a problem ({problems})"),
                "problems".into(),
            ));
        }
        if self.reviews_links() {
            let n = (0..p.items.len())
                .filter(|&i| self.link_reviews(ItemRef::local(i)) != (0, 0))
                .count();
            if n > 0 {
                options.push(opt(format!("Links to review ({n})"), "review".into()));
            }
        }
        if let Some(r) = &self.impact
            && !r.changed.is_empty()
        {
            options.push(opt(
                format!(
                    "Changed since {} ({})",
                    r.base.as_deref().unwrap_or("the last commit"),
                    r.changed.len()
                ),
                "changed".into(),
            ));
        }
        let mut types: std::collections::BTreeMap<&str, usize> = Default::default();
        // By field and value: the count and the field of the first item that has it.
        let mut statuses: std::collections::BTreeMap<
            (String, String),
            (usize, &tyr_core::model::FieldDef),
        > = Default::default();
        for it in p.items.iter().filter(|it| !it.obsolete) {
            *types.entry(it.item_type.as_str()).or_default() += 1;
            if let Some(def) = p.model.item_type(&it.item_type)
                && let Some(f) = def
                    .fields
                    .iter()
                    .find(|f| f.name.eq_ignore_ascii_case("status"))
                && let Some(v) = it.fields.get(&f.name)
            {
                let v = tyr_core::graph::value_text(v);
                statuses.entry((f.name.clone(), v)).or_insert((0, f)).0 += 1;
            }
        }
        for (t, n) in types {
            options.push(opt(
                format!("Type: {t} ({n})"),
                format!("cel:type == \"{t}\""),
            ));
        }
        // In plain words, the field and value as written beside them; the filter applied
        // names them as written.
        for ((field, v), (n, f)) in statuses {
            let shown = format!("{}: {}", self.name_shown(f), self.values_shown(f, &v));
            let value = match f.kind.read(&v).filter(|r| r.is_number() || r.is_boolean()) {
                Some(r) => r.to_string(),
                None => format!("\"{v}\""),
            };
            options.push(
                opt(format!("{shown} ({n})"), format!("cel:{field} == {value}"))
                    .written(&shown, &format!("{field}: {v}")),
            );
        }
        self.mode = Mode::QuickFilter(Picker::new("Filter the tree", options));
    }

    /// Apply the quick filter chosen.
    pub(super) fn choose_filter(&mut self, value: &str) {
        match value {
            "query" => {
                self.mode = Mode::Filter(FilterPrompt {
                    value: self.filter.clone().unwrap_or_default(),
                    ..FilterPrompt::default()
                })
            }
            "remove" => self.clear_filter(),
            "problems" | "changed" | "review" => {
                self.filter = None;
                self.quick = Some(match value {
                    "problems" => Quick::Problems,
                    "changed" => Quick::Changed,
                    _ => Quick::ToReview,
                });
                self.after_filter();
            }
            q => {
                let q = q.strip_prefix("cel:").unwrap_or(q);
                if let Err(e) = self.apply_filter(q) {
                    self.status = e;
                }
            }
        }
    }

    /// The tree after a filter changed: shown, active, the first match focused.
    fn after_filter(&mut self) {
        if let Err(e) = self.refilter() {
            self.status = e;
            return;
        }
        self.tree.visible = true;
        self.perspective = Perspective::Browse;
        self.pane = Pane::Tree;
        let n = self.tree.match_count().unwrap_or(0);
        self.status = match n {
            0 => "no items match the filter".into(),
            1 => "1 item matches".into(),
            n => format!("{n} items match"),
        };
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, true);
        }
    }

    /// What the tree is filtered by, in words.
    pub fn filter_label(&self) -> Option<String> {
        match self.quick {
            Some(Quick::Problems) => Some("items with a problem".into()),
            Some(Quick::ToReview) => Some("links to review".into()),
            Some(Quick::Changed) => Some(format!(
                "changed since {}",
                self.impact
                    .as_ref()
                    .and_then(|r| r.base.clone())
                    .unwrap_or_else(|| "the last commit".into())
            )),
            None => self.filter.clone(),
        }
    }

    /// The items the scope and the filter let through, or `None` when neither is set.
    ///
    /// A query runs in every loaded project, as `tyr list --project ID -q` does; one it
    /// cannot run in an external project is noted there. The scope's paths and the quick
    /// filters are this project's: under a scope alone the external projects stay whole, and
    /// a quick filter matches nothing in them.
    fn filter_matches(&self) -> std::result::Result<Option<super::tree::Filter>, String> {
        if self.filter.is_none() && self.quick.is_none() && self.scope.is_all() {
            return Ok(None);
        }
        let p = self.ws.project();
        let mut found: Vec<usize> = (0..p.items.len())
            .filter(|&i| self.scope.contains(&p.items[i].file))
            .collect();
        let snap = self.ws.snapshot();
        let w = snap.world();
        let mut matches: HashSet<ItemRef> = HashSet::new();
        let mut whole: HashSet<usize> = HashSet::new();
        let mut notes: std::collections::BTreeMap<usize, String> = Default::default();
        let query = match &self.filter {
            Some(q) => Some(Query::compile(q).map_err(|e| e.message)?),
            None => None,
        };
        if let Some(q) = &query {
            // What no loaded project can match is refused as `tyr list` does; an external
            // one may have the type or value this project lacks.
            let loaded = (0..w.members.len()).filter(|&k| w.member(k).is_some());
            let refused: Option<Vec<_>> = loaded.map(|k| q.refusal(&w, k, false)).collect();
            if let Some(r) = refused.and_then(|r| r.into_iter().next()) {
                return Err(r.for_list());
            }
            found = q
                .filter(&w, 0, self.ws.graph(), &found)
                .map_err(|e| e.message)?;
        }
        for k in 1..w.members.len() {
            let Some(loaded) = snap.externals[k - 1].loaded() else {
                continue;
            };
            match (&query, self.quick) {
                (Some(q), None) => {
                    let all: Vec<usize> = (0..loaded.project.items.len()).collect();
                    match q.filter(&w, k, &loaded.graph, &all) {
                        Ok(v) => {
                            matches.extend(v.into_iter().map(|item| ItemRef { project: k, item }))
                        }
                        Err(e) => {
                            notes.insert(k, format!("the filter does not apply: {}", e.message));
                        }
                    }
                }
                (None, None) => {
                    whole.insert(k);
                }
                // The quick filters are about this project.
                (_, Some(_)) => {}
            }
        }
        match self.quick {
            Some(Quick::Problems) => found.retain(|&i| self.check.mark(i).is_some()),
            Some(Quick::ToReview) => {
                found.retain(|&i| self.link_reviews(ItemRef::local(i)) != (0, 0))
            }
            Some(Quick::Changed) => {
                let changed = self.impact.as_ref().map(|r| &r.changed);
                found.retain(|&i| changed.is_some_and(|c| c.contains(&p.items[i].id)));
            }
            None => {}
        }
        matches.extend(found.into_iter().map(ItemRef::local));
        let mut f = super::tree::Filter::new(matches, whole, notes);
        f.paths_only = self.filter.is_none() && self.quick.is_none();
        Ok(Some(f))
    }

    /// Limit the tree to `paths` (relative to the workspace's directory).
    pub fn set_scope(&mut self, paths: &[String]) -> Result<()> {
        let was_scoped = !self.scope.is_all();
        self.scope = Scope::resolve(&self.ws, paths)?;
        self.scope_paths = paths.to_vec();
        if let Some(r) = &self.impact {
            self.impact = Some(Impact::compute(&self.ws, r.base.clone(), paths));
        }
        // Check and Review show what the paths hold, as `tyr check PATH` and
        // `tyr review --list PATH` do.
        if was_scoped || !self.scope.is_all() {
            self.recheck();
            self.to_review = self.count_to_review();
        }
        if let Some(r) = &mut self.rev {
            r.loading = true;
        }
        self.refilter().map_err(|e| anyhow::anyhow!(e))?;
        // The item the TUI was started on stays focused: selected in the tree when the
        // paths hold it, else shown beside a tree that does not.
        if let Some(f) = self.focus.filter(|_| self.started_on_item) {
            let it = self.ws.item_ref(f);
            // The scope's paths are this project's: an external item is always in the tree.
            if !f.is_local() || self.scope.contains(&it.file) {
                self.tree.reveal(&self.ws, f);
            } else if !self.scope.is_all() {
                let s = self.ws.summary_ref(f);
                self.status = format!(
                    "{} is outside the paths the tree is limited to",
                    s.key.unwrap_or(s.short_id)
                );
            }
            return Ok(());
        }
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, false);
        }
        Ok(())
    }

    /// Recompute the tree's filter from the app's settings.
    pub(super) fn refilter(&mut self) -> std::result::Result<(), String> {
        let m = self.filter_matches()?;
        self.tree.set_filter(&self.ws, m);
        Ok(())
    }

    /// Filter the tree by the CEL query `q`. On error nothing changes.
    pub fn apply_filter(&mut self, q: &str) -> std::result::Result<(), String> {
        let old = self.filter.replace(q.to_string());
        let old_quick = self.quick.take();
        if let Err(e) = self.refilter() {
            self.filter = old;
            self.quick = old_quick;
            return Err(e);
        }
        self.perspective = Perspective::Browse;
        self.filter_history.retain(|h| h != q);
        self.filter_history.push(q.to_string());
        if !self.tree.visible {
            self.tree.visible = true;
        }
        self.pane = Pane::Tree;
        let n = self.tree.match_count().unwrap_or(0);
        self.status = match n {
            0 => "no items match the filter".into(),
            1 => "1 item matches".into(),
            n => format!("{n} items match"),
        };
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, true);
        }
        Ok(())
    }

    pub(super) fn clear_filter(&mut self) {
        self.filter = None;
        self.quick = None;
        // The scope, if any, stays.
        let _ = self.refilter();
        self.reveal_focus();
        self.status = "filter cleared".into();
    }

    /// Show or hide the tree; showing it moves the keys there.
    pub(super) fn toggle_tree(&mut self) {
        self.tree.visible = !self.tree.visible;
        if self.tree.visible {
            self.pane = Pane::Tree;
            self.tree.rebuild(&self.ws);
            self.reveal_focus();
        } else if self.perspective == Perspective::Document {
            self.pane = Pane::Doc;
        } else {
            self.pane = Pane::Lists;
        }
    }

    /// `P`: the projects in the tree (Browse, the tree shown), the focused item's project
    /// selected, and a line about them in the status.
    pub(super) fn show_projects(&mut self) {
        self.perspective = Perspective::Browse;
        self.tree.visible = true;
        self.pane = Pane::Tree;
        // The layout current has no row for a project.
        if self.tree.mode == super::tree::TreeMode::Current {
            self.tree.mode = super::tree::TreeMode::Trace;
        }
        self.tree.rebuild(&self.ws);
        let k = self.focus.map(|f| f.project).unwrap_or(0);
        self.status = self.projects_status();
        if !self.tree.select_project(k) {
            // Not there: the item stays selected.
            self.reveal_focus();
            if self.filter.is_some() || self.quick.is_some() {
                self.status = "a filter leaves the project's row out: F removes it".into();
            }
        }
    }

    /// Select the focused item in the tree; where the tree does not show it, it is shown all
    /// the same, not the project whose row is selected.
    pub(super) fn reveal_focus(&mut self) {
        let Some(f) = self.focus else { return };
        self.tree.reveal(&self.ws, f);
        self.project.away = self.tree.selected().is_some_and(|r| r.project().is_some());
        if self.project.away && self.perspective == Perspective::Browse {
            self.pane = Pane::Lists;
        }
    }

    /// One line about this project and its external ones, for the status line; with
    /// `--mcp`, where its MCP endpoint is.
    fn projects_status(&self) -> String {
        let line = self.projects_line();
        // The MCP endpoint first: the projects are in the tree.
        match &self.mcp {
            Some(m) => format!("{m}; {line}"),
            None => line,
        }
    }

    /// The document of the tree's selected file row, or of Impact's selected row (its project
    /// and path), while that pane has the keys: the item pane then shows it, and the actions
    /// are its.
    pub fn tree_doc(&self) -> Option<(usize, String)> {
        if self.perspective == Perspective::Impact && self.pane == Pane::Tree && self.tree.visible {
            let d = self.impact.as_ref()?.document()?;
            let project = d.project.as_deref();
            let k = project.map_or(Some(0), |p| self.ws.snapshot().world().index_of(p))?;
            return Some((k, d.file.clone()));
        }
        // Only in Browse: elsewhere the left pane is not the tree of files.
        if self.perspective != Perspective::Browse || self.pane != Pane::Tree || !self.tree.visible
        {
            return None;
        }
        let (k, path) = self.tree.selected()?.document()?;
        Some((k, path.to_string()))
    }

    /// One line about this project and its external ones.
    fn projects_line(&self) -> String {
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

/// What is wrong with a query, for a prompt of one line: the first line of the parser's
/// message, which spans lines (source and caret).
fn query_error(e: &str) -> String {
    let first = e.lines().next().unwrap_or_default();
    first.replace("ERROR: <input>:", "at ").trim().to_string()
}
