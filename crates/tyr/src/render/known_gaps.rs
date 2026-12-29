//! The text of `tyr known-gaps`.

use super::*;
use tyr_core::api::known_gaps::{KnownGapsResult, counted};

impl Text for KnownGapsResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for n in &self.notes {
            out.push_str(&format!("note: {n}\n"));
        }
        for g in &self.known_gaps {
            out.push_str(&format!(
                "{} without '{}': {}\n",
                count_of(g.count, "item"),
                g.missing,
                g.reason
            ));
            for i in &g.items {
                out.push_str(&format!(
                    "  {}  {}\n",
                    i.one_line(s),
                    s.dim(&format!("{}:{}", i.file, i.line))
                ));
            }
        }
        if self.added {
            let verb = if self.check { "would add" } else { "added" };
            for g in &self.known_gaps {
                out.push_str(&format!(
                    "{verb}: {} of '{}' to {}\n",
                    counted(g.count),
                    g.missing,
                    self.file
                ));
            }
            if self.known_gaps.is_empty() {
                out.push_str("nothing to add: no gap of these that is not known\n");
            }
            if self.already > 0 {
                out.push_str(&format!("on the list already: {}\n", self.already));
            }
            return out;
        }
        if self.not_open > 0 {
            out.push_str(&format!(
                "{} on the list without an open gap here (`tyr check` says which are closed)\n",
                count_of(self.not_open, "more line")
            ));
        }
        out.push_str(&match self.count {
            0 if self.none() => "no known gaps\n".to_string(),
            0 => String::new(),
            n => format!("{}\n", counted(n)),
        });
        out
    }
}
