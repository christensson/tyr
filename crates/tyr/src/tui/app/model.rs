//! The keys of the Model perspective.

use super::*;
use crate::tui::model::{Data, Stop};
use std::rc::Rc;

impl App {
    /// What the Model perspective shows, computed once per scan.
    pub fn model_data(&self) -> Rc<Data> {
        self.model.data(&self.ws, &self.scope_paths)
    }

    /// Entering the Model: the keys on the reading pane, the cursor in view.
    pub(super) fn enter_model(&mut self) {
        let m = &mut self.model;
        m.in_outline = false;
        m.follow.set(true);
        self.status.clear();
    }

    /// PgUp PgDn (`page`) or Ctrl+E Ctrl+Y in the Model: its text scrolls, the cursor
    /// stays where it was until a key moves it from what is shown.
    pub(super) fn scroll_model(&mut self, by: isize, page: bool) {
        let m = &mut self.model;
        let n = if page {
            by * m.page.get().saturating_sub(1).max(1) as isize
        } else {
            by
        };
        let cell = if m.source {
            &m.source_scroll
        } else {
            &m.scroll
        };
        cell.set(cell.get().saturating_add_signed(n));
        m.follow.set(false);
    }

    /// Keys of the Model perspective; `None` for those every perspective shares.
    pub(super) fn model_key(&mut self, key: KeyEvent) -> Option<Action> {
        let d = self.model_data();
        let shown = self.model.outline_shown();
        match key.code {
            KeyCode::Char('v') => {
                let m = &mut self.model;
                m.source = !m.source;
                m.place = None;
                self.status = if !m.source {
                    "the summary (v: the model as written)".into()
                } else {
                    let place = d.place(m.outline_sel, m.stop);
                    let line = place.as_ref().and_then(|p| d.line_of(p));
                    if let Some(line) = line {
                        // Two lines above it, for what it stands under.
                        m.source_scroll.set(line.saturating_sub(3));
                        m.place = place;
                    }
                    let at = line.map_or(String::new(), |l| format!(" line {l}"));
                    format!("{}{at} as written, read-only (v: the summary)", d.file)
                };
            }
            KeyCode::Char('t') => {
                let m = &mut self.model;
                m.outline = Some(!shown);
                if shown {
                    m.in_outline = false;
                }
            }
            KeyCode::Tab | KeyCode::BackTab if shown => {
                self.model.in_outline = !self.model.in_outline;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.status = "t shows the outline".into();
            }
            // Ctrl+U Ctrl+D come as PgUp PgDn: a page.
            KeyCode::PageUp => self.scroll_model(-1, true),
            KeyCode::PageDown => self.scroll_model(1, true),
            _ if self.model.in_outline && shown => self.model_outline_key(key, &d),
            _ if self.model.source => {
                let n = match key.code {
                    KeyCode::Up | KeyCode::Char('k') => -1,
                    KeyCode::Down | KeyCode::Char('j') => 1,
                    KeyCode::Home | KeyCode::Char('g') => isize::MIN / 2,
                    KeyCode::End | KeyCode::Char('G') => isize::MAX / 2,
                    KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => 0,
                    KeyCode::Enter => {
                        self.status =
                            "the model is read here: `tyr model --replace` changes it".into();
                        0
                    }
                    _ => return None,
                };
                self.scroll_model(n, false);
            }
            _ => return self.model_text_key(key, &d),
        }
        Some(Action::None)
    }

    /// A key on the summary: the cursor from rule to type, Enter to Search.
    fn model_text_key(&mut self, key: KeyEvent, d: &Data) -> Option<Action> {
        let last = d.stops.len().saturating_sub(1);
        let m = &mut self.model;
        // After a scan that took rules or types away.
        m.stop = m.stop.min(last);
        m.outline_sel = m.outline_sel.min(d.sections.len().saturating_sub(1));
        // Paged away from the cursor: a move starts from what is shown.
        let drawn: Vec<usize> = m.drawn.borrow().iter().flatten().copied().collect();
        let away = !drawn.is_empty() && !drawn.contains(&m.stop);
        let to = match key.code {
            KeyCode::Up | KeyCode::Char('k') if away => *drawn.last().unwrap_or(&0),
            KeyCode::Down | KeyCode::Char('j') if away => drawn[0],
            KeyCode::Up | KeyCode::Char('k') => m.stop.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (m.stop + 1).min(last),
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => last,
            KeyCode::Enter => return Some(self.model_enter(d)),
            // No item is walked here.
            KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => m.stop,
            _ => return None,
        };
        m.stop = to;
        m.follow.set(true);
        if let Some(&s) = d.stop_section.get(to) {
            m.outline_sel = s;
        }
        Some(Action::None)
    }

    /// Enter on a stop: Search with the rule's items without the link, or the type's items.
    fn model_enter(&mut self, d: &Data) -> Action {
        let k = self.model.stop.min(d.stops.len().saturating_sub(1));
        match d.stops.get(k) {
            None => {}
            Some(Stop::Rule {
                unchecked: Some(p), ..
            }) => {
                self.status =
                    format!("not checked: {p} is not available (`tyr projects` says why)");
            }
            // It holds of no item, which is not the same as every item having it.
            Some(Stop::Rule { none: Some(n), .. }) => {
                self.status = format!("{n}: nothing to search");
            }
            Some(Stop::Rule { missing: 0, .. }) => {
                self.status = "every item has its link: nothing to search".into();
            }
            Some(Stop::Rule { query: Some(q), .. }) => {
                self.search_query(q.clone());
                let n = self.search.matches.len();
                // The query reads the whole project, the counts the paths given.
                let whole = if self.scope_paths.is_empty() {
                    ""
                } else {
                    " in the whole project"
                };
                self.status = format!(
                    "{n} item{} without the link{whole} (esc: back to the Model)",
                    crate::render::plural(n)
                );
            }
            Some(Stop::Rule { query: None, .. }) => {
                self.status =
                    "its items are another project's: `tyr coverage` lists those without the link"
                        .into();
            }
            Some(Stop::Type(t, 0)) => self.status = format!("no {t} items yet"),
            Some(Stop::Type(t, _)) => {
                self.search_query(format!("type == {}", serde_json::json!(t)));
            }
        }
        Action::None
    }

    /// A key on the outline: move, Enter shows the section.
    fn model_outline_key(&mut self, key: KeyEvent, d: &Data) {
        let last = d.sections.len().saturating_sub(1);
        let m = &mut self.model;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => m.outline_sel = m.outline_sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => m.outline_sel = (m.outline_sel + 1).min(last),
            KeyCode::Home | KeyCode::Char('g') => m.outline_sel = 0,
            KeyCode::End | KeyCode::Char('G') => m.outline_sel = last,
            KeyCode::Enter => {
                let k = m.outline_sel;
                self.model_outline(k);
            }
            _ => {}
        }
    }

    /// Show section `k` at the top, the cursor on its first rule or type, the keys on the
    /// text.
    pub(super) fn model_outline(&mut self, k: usize) {
        let d = self.model_data();
        if k >= d.sections.len() {
            return;
        }
        let m = &mut self.model;
        m.outline_sel = k;
        m.source = false;
        m.jump.set(Some(k));
        m.follow.set(false);
        if let Some(s) = d.stop_section.iter().position(|&s| s >= k) {
            m.stop = s;
        }
        m.in_outline = false;
    }

    /// The mouse in the Model: the wheel scrolls the text or moves in the outline, a click
    /// on a rule or a type puts the cursor there. Whether it was the Model's.
    pub(super) fn model_mouse(&mut self, ev: MouseEvent) -> bool {
        let at = Position::new(ev.column, ev.row);
        let hits = self.hits.borrow().clone();
        let in_text = hits.text.filter(|r| r.contains(at));
        let in_outline = hits.left.is_some_and(|(r, _)| r.contains(at));
        match ev.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let by = if ev.kind == MouseEventKind::ScrollUp {
                    -3
                } else {
                    3
                };
                if in_text.is_some() {
                    self.scroll_model(by, false);
                    return true;
                }
                if in_outline {
                    let k = if by < 0 { KeyCode::Up } else { KeyCode::Down };
                    let d = self.model_data();
                    self.model.in_outline = true;
                    self.model_outline_key(KeyEvent::new(k, KeyModifiers::NONE), &d);
                    return true;
                }
                false
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(r) = in_text else {
                    return false;
                };
                // The source has no rules or types to choose.
                if self.model.source {
                    self.model.in_outline = false;
                    return true;
                }
                self.status.clear();
                self.model.in_outline = false;
                let row = (at.y - r.y) as usize;
                let stop = self.model.drawn.borrow().get(row).copied().flatten();
                if let Some(s) = stop {
                    let d = self.model_data();
                    if s == self.model.stop {
                        self.model_enter(&d);
                    } else {
                        self.model.stop = s;
                        if let Some(&k) = d.stop_section.get(s) {
                            self.model.outline_sel = k;
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }
}
