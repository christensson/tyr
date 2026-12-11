use super::*;

impl App {
    /// Ctrl+F: find in the item's text (Browse) or the document (Document), the last
    /// text looked for offered again.
    pub(super) fn open_find(&mut self) -> Action {
        let can = match self.perspective {
            Perspective::Browse => self.focus.is_some(),
            Perspective::Document => self.doc.is_some(),
            _ => false,
        };
        if !can {
            self.status = match self.perspective {
                Perspective::Browse | Perspective::Document => "nothing to find in: no item is open".into(),
                _ => "find (ctrl+f) works in an item's text (1 Browse) and in a document (2 Document)".into(),
            };
            return Action::None;
        }
        let mut f = super::find::Find {
            query: self.find_last.clone(),
            current: 0,
        };
        self.find_go(&mut f, None);
        self.mode = Mode::Find(f);
        Action::None
    }

    pub(super) fn find_key(&mut self, mut f: super::find::Find, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => {
                self.find_last = f.query;
                return Action::None;
            }
            KeyCode::Enter | KeyCode::Down => self.find_go(&mut f, Some(1)),
            KeyCode::Up | KeyCode::BackTab => self.find_go(&mut f, Some(-1)),
            KeyCode::Char('n') if ctrl => self.find_go(&mut f, Some(1)),
            KeyCode::Char('p') if ctrl => self.find_go(&mut f, Some(-1)),
            // The reading pane still scrolls.
            KeyCode::PageDown => {
                self.scroll_reading(1, true);
            }
            KeyCode::PageUp => {
                self.scroll_reading(-1, true);
            }
            _ => {
                let before = f.query.clone();
                input_key(&mut f.query, key);
                if f.query != before {
                    self.find_go(&mut f, None);
                }
            }
        }
        self.find_last = f.query.clone();
        self.mode = Mode::Find(f);
        Action::None
    }

    /// The matches of `query` in what the view shows, with the row each is drawn at, and
    /// the row shown at the top.
    pub fn find_hits(&self, query: &str) -> (Vec<super::find::Hit>, Vec<usize>, usize) {
        use super::find;
        match self.perspective {
            Perspective::Document => {
                let Some(d) = &self.doc else {
                    return Default::default();
                };
                let laid = self.doc_laid(d.size.get().0 as usize).unwrap_or_default();
                let h = find::hits(&laid.lines, query);
                let rows = h.iter().map(|h| h.line).collect();
                (h, rows, d.scroll)
            }
            _ => {
                let width = self
                    .hits
                    .borrow()
                    .text
                    .map_or(80, |r| r.width.max(1) as usize);
                let lines = super::ui::focused_text_rows(self, width as u16);
                let h = find::hits(&lines, query);
                let rows = h.iter().map(|x| x.line).collect();
                (h, rows, self.scroll as usize)
            }
        }
    }

    /// Go to a match of `f`: the first from where the view is (`None`), or the next or
    /// previous one, and scroll it into view.
    fn find_go(&mut self, f: &mut super::find::Find, step: Option<isize>) {
        let (hits, rows, top) = self.find_hits(&f.query);
        if hits.is_empty() {
            f.current = 0;
            return;
        }
        let n = hits.len() as isize;
        f.current = match step {
            None => super::find::first_from(&rows, top),
            Some(by) => (f.current as isize + by).rem_euclid(n) as usize,
        };
        let row = rows[f.current];
        match self.perspective {
            Perspective::Document => {
                if let Some(d) = &mut self.doc {
                    let h = d.size.get().1.max(1) as usize;
                    if row < d.scroll || row >= d.scroll + h {
                        d.scroll = row.saturating_sub(h / 3);
                    }
                }
            }
            _ => {
                let h = self
                    .hits
                    .borrow()
                    .text
                    .map_or(10, |r| r.height.max(1) as usize);
                let top = self.scroll as usize;
                if row < top || row >= top + h {
                    self.scroll = row.saturating_sub(h / 3) as u16;
                }
            }
        }
    }
}
