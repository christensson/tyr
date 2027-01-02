//! Clicks and the wheel, by where things were drawn last.

use super::*;

impl App {
    /// A mouse click or wheel turn, by where things were drawn last.
    pub fn handle_mouse(&mut self, ev: MouseEvent) -> Action {
        self.glance_at_opener();
        let (before, depth) = (self.perspective, self.back.len());
        let (focused, page) = (self.focused_id(), self.project_page());
        let a = self.handle_mouse_inner(ev);
        self.left_perspective(before, depth, page);
        let a = self.follow(a);
        self.sync_doc();
        self.looked_at(focused);
        self.sync_search();
        a
    }

    fn handle_mouse_inner(&mut self, ev: MouseEvent) -> Action {
        if !self.mouse || !matches!(self.mode, Mode::Browse) {
            return Action::None;
        }
        if self.perspective == Perspective::Search && self.search_mouse(ev) {
            return Action::None;
        }
        if self.perspective == Perspective::Model && self.model_mouse(ev) {
            return Action::None;
        }
        let at = Position::new(ev.column, ev.row);
        let hits = self.hits.borrow().clone();
        let row_in = |r: Option<(Rect, usize)>| {
            r.filter(|(rect, _)| rect.contains(at))
                .map(|(rect, offset)| offset + (at.y - rect.y) as usize)
        };
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.status.clear();
                if let Some((_, p)) = hits.tabs.iter().find(|(r, _)| r.contains(at)) {
                    if *p != self.perspective {
                        return self.set_perspective(*p);
                    }
                } else if let Some((_, url)) = hits.links.iter().find(|(r, _)| r.contains(at)) {
                    return Action::Open(url.clone());
                } else if let Some(row) = row_in(hits.doc) {
                    let shift = ev.modifiers.contains(KeyModifiers::SHIFT);
                    if !self.click_block(row, shift) {
                        self.choice = None;
                        self.click_doc(row, &hits.doc_items);
                    }
                } else if let Some((_, n)) = hits.page.iter().find(|(r, _)| r.contains(at)) {
                    return self.click_page(*n);
                } else if let Some(row) = row_in(hits.commit) {
                    if let Some(h) = &mut self.hist {
                        h.pane = super::log::Pane::Commit;
                        let n = h.diff.result.as_ref().map_or(0, |r| r.items.len());
                        if row < n {
                            h.item_sel = row;
                            h.diff.scroll_to_item(row);
                        }
                    }
                } else if hits.diff.is_some_and(|r| r.contains(at)) {
                    if let Some(h) = &mut self.hist {
                        h.pane = super::log::Pane::Diff;
                    }
                } else if let Some(row) = row_in(hits.left) {
                    self.click_left(row);
                } else if let Some(row) = row_in(hits.up) {
                    self.click_list(Side::Up, row);
                } else if let Some(row) = row_in(hits.down) {
                    self.click_list(Side::Down, row);
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = ev.kind == MouseEventKind::ScrollUp;
                if self.perspective == Perspective::Log
                    && let Some(h) = &mut self.hist
                {
                    use super::log::Pane as LogPane;
                    let over = |r: Option<(Rect, usize)>| r.is_some_and(|(r, _)| r.contains(at));
                    let pane = if hits.diff.is_some_and(|r| r.contains(at)) {
                        LogPane::Diff
                    } else if over(hits.commit) {
                        LogPane::Commit
                    } else if over(hits.left) {
                        LogPane::Log
                    } else {
                        return Action::None;
                    };
                    h.pane = pane;
                    if pane == LogPane::Diff {
                        h.diff.scroll_by(if up { -3 } else { 3 });
                        return Action::None;
                    }
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    return self.browse_key(KeyEvent::new(k, KeyModifiers::NONE));
                }
                if self.perspective == Perspective::Review
                    && let Some(r) = &mut self.rev
                {
                    use super::review::Pane as RevPane;
                    let pane = if hits.diff.is_some_and(|r| r.contains(at)) {
                        RevPane::Diff
                    } else if hits.text.is_some_and(|r| r.contains(at)) {
                        RevPane::Item
                    } else if hits.left.is_some_and(|(r, _)| r.contains(at)) {
                        RevPane::List
                    } else {
                        return Action::None;
                    };
                    r.pane = pane;
                    if let (RevPane::Diff, Some(d)) = (pane, &mut r.diff) {
                        d.scroll_by(if up { -3 } else { 3 });
                        return Action::None;
                    }
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    let key = KeyEvent::new(k, KeyModifiers::NONE);
                    if pane == RevPane::List {
                        return self.browse_key(key);
                    }
                    for _ in 0..3 {
                        self.browse_key(key);
                    }
                    return Action::None;
                }
                if hits.doc.is_some_and(|(r, _)| r.contains(at)) {
                    self.scroll_doc(if up { -3 } else { 3 });
                    return Action::None;
                }
                if hits.text.is_some_and(|r| r.contains(at)) && self.tree_project().is_some() {
                    self.project.scroll(if up { -3 } else { 3 });
                    return Action::None;
                }
                if hits.text.is_some_and(|r| r.contains(at)) {
                    self.scroll = if up {
                        self.scroll.min(self.text_max.get()).saturating_sub(3)
                    } else {
                        self.scroll.saturating_add(3).min(self.text_max.get())
                    };
                    return Action::None;
                }
                let target = if hits.left.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Tree, self.active))
                } else if hits.up.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Lists, Side::Up))
                } else if hits.down.is_some_and(|(r, _)| r.contains(at)) {
                    Some((Pane::Lists, Side::Down))
                } else {
                    None
                };
                if let Some((pane, side)) = target {
                    self.pane = pane;
                    self.active = side;
                    let k = if up { KeyCode::Up } else { KeyCode::Down };
                    return self.browse_key(KeyEvent::new(k, KeyModifiers::NONE));
                }
            }
            _ => {}
        }
        Action::None
    }

    /// A click on row `row` of the document: select the item there; a second click on the
    /// selected one goes to its links.
    fn click_doc(&mut self, row: usize, items: &[(ItemRef, usize, usize)]) {
        let Some(k) = (items.iter()).position(|(_, a, b)| (*a..=*b).contains(&row)) else {
            self.pane = Pane::Doc;
            return;
        };
        let r = items[k].0;
        // Which of its places, where several lists show it.
        let nth = items[..k].iter().filter(|(x, ..)| *x == r).count();
        let same = self.doc.as_ref().is_some_and(|d| d.nth == nth);
        if self.focus == Some(r) && self.pane == Pane::Doc && same {
            self.pane = Pane::Lists;
        } else {
            self.pane = Pane::Doc;
            self.focus_only(r, false);
            // Clicked where it is: no scrolling.
            if let Some(d) = &mut self.doc {
                d.shown = Some(r);
            }
            let rows = self.outline();
            if let Some(d) = &mut self.doc {
                d.nth = nth;
                d.outline_sel = d.row_of(&rows, r).unwrap_or(d.outline_sel);
            }
        }
    }

    /// A click on row `row` of the left pane: select it, as the arrows would.
    fn click_left(&mut self, row: usize) {
        self.pane = Pane::Tree;
        match self.perspective {
            Perspective::Browse | Perspective::Search => {
                if row < self.tree.rows.len() {
                    self.tree.sel = row;
                    self.project.away = false;
                    // A row "N more" shows the rows it stands for.
                    self.tree.show_more(&self.ws);
                    if let Some(i) = self.tree.selected().and_then(|r| r.item())
                        && self.focus != Some(i)
                    {
                        self.focus_only(i, false);
                    } else {
                        self.project_row_status();
                    }
                }
            }
            Perspective::Check if self.results_shown() => self.select_result(row, true),
            Perspective::Check => {
                if Check::is_problem(&self.check.rows(), row) {
                    self.check_sel = row;
                    self.follow_check();
                }
            }
            Perspective::Impact => {
                if let Some(r) = &mut self.impact
                    && matches!(r.rows.get(row), Some(super::impact::Row::Item { .. }))
                {
                    r.selected = row;
                    self.follow_impact();
                }
            }
            Perspective::Document => {
                if row < self.outline().len() {
                    self.outline_select(row, true);
                }
            }
            Perspective::Log => {
                if let Some(h) = &mut self.hist
                    && row < h.log.rows.len()
                {
                    h.pane = super::log::Pane::Log;
                    h.log.selected = row;
                    h.follow();
                }
            }
            Perspective::Model => self.model_outline(row),
            Perspective::Review => {
                if let Some(r) = &mut self.rev {
                    r.pane = super::review::Pane::List;
                    (r.touched, r.moved) = (true, false);
                    use super::review::Row;
                    if row == r.sel
                        && let Some(k) = r.small()
                    {
                        r.set_open(k, !r.is_open(k));
                    } else if row != r.sel
                        && matches!(r.rows.get(row), Some(Row::Link(_) | Row::Small(_)))
                    {
                        r.sel = row;
                        r.follow();
                        self.follow_review();
                    }
                }
            }
        }
    }

    /// A click on row `row` of a link list: select it, or walk to it when it already was.
    fn click_list(&mut self, side: Side, row: usize) {
        let (len, sel) = match side {
            Side::Up => (self.up.len(), self.sel_up),
            Side::Down => (self.down.len(), self.sel_down),
        };
        if row >= len {
            return;
        }
        if self.pane == Pane::Lists && self.active == side && sel == row {
            self.walk(side);
            return;
        }
        self.pane = Pane::Lists;
        self.active = side;
        match side {
            Side::Up => self.sel_up = row,
            Side::Down => self.sel_down = row,
        }
    }
}
