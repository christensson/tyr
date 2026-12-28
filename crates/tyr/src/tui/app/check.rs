use super::*;

impl App {
    /// Keys of the Check pane. Returns false for keys it does not use.
    pub(super) fn check_key(&mut self, key: KeyEvent) -> bool {
        if self.results_shown() {
            return self.results_key(key);
        }
        let rows = self.check.rows();
        let last = rows.len().saturating_sub(1);
        // Headings are passed over: the selection is always on a problem.
        let (to, down) = match key.code {
            KeyCode::Up | KeyCode::Char('k') => (self.check_sel.saturating_sub(1), false),
            KeyCode::Down | KeyCode::Char('j') => ((self.check_sel + 1).min(last), true),
            KeyCode::PageUp => (self.check_sel.saturating_sub(10), false),
            KeyCode::PageDown => ((self.check_sel + 10).min(last), true),
            KeyCode::Home | KeyCode::Char('g') => (0, true),
            KeyCode::End | KeyCode::Char('G') => (last, false),
            // To the item's links, to fix what is missing.
            KeyCode::Enter => {
                self.pane = Pane::Lists;
                return true;
            }
            _ => return false,
        };
        self.check_sel = Self::problem_row(&rows, to, down).unwrap_or(self.check_sel);
        self.follow_check();
        true
    }

    /// The problem row at `k`, else the nearest one in the direction moved, else the other.
    pub(super) fn problem_row(rows: &[check::Row], k: usize, down: bool) -> Option<usize> {
        let forward = (k..rows.len()).find(|&r| Check::is_problem(rows, r));
        let back = (0..=k.min(rows.len().saturating_sub(1)))
            .rev()
            .find(|&r| Check::is_problem(rows, r));
        if down {
            forward.or(back)
        } else {
            back.or(forward)
        }
    }
}
