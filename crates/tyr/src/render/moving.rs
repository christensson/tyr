//! The text of `tyr move`.

use super::*;

impl Text for tyr_core::api::moving::MoveResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for m in &self.moved {
            let it = &m.item;
            let name = s.id(&it.name());
            let at = s.dim(&format!("{}:{}", it.file, it.line));
            out.push_str(&match (&m.place, self.unchanged) {
                (Some(p), true) => format!("{name} is already {}; nothing written\n", p.text),
                (Some(p), false) => format!("moved {name} {}, {at}\n{}", p.text, place_note(p)),
                (None, _) => format!("moved {name} to {at}\n"),
            });
        }
        if self.more > 0 {
            out.push_str(&format!("and {} more\n", self.more));
        }
        if self.obsolete > 0 {
            let left = count_of(self.obsolete, "obsolete item");
            out.push_str(&format!("{left} left out\n"));
        }
        if let Some(note) = &self.note {
            out.push_str(&format!("  {}\n", s.cmd(note)));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        for f in &self.files_empty {
            out.push_str(&format!("{f} is empty now; it stays\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
