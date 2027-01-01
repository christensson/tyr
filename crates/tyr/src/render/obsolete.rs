//! The text of `tyr obsolete`.

use super::*;

impl Text for ObsoleteResult {
    fn text(&self, s: &Styles) -> String {
        let what = match (self.obsolete, self.changed) {
            (true, true) => "obsolete",
            (true, false) => "already obsolete",
            (false, true) => "active again",
            (false, false) => "not obsolete",
        };
        let mut out = format!("{what}: {}\n", self.item.one_line(s));
        if !self.linked_from.is_empty() {
            // Only this project's own links are written here.
            let mut own: Vec<String> = (self.linked_from.iter())
                .filter(|l| l.project.is_none())
                .map(|l| l.name())
                .collect();
            // An item with links of two types is listed twice.
            own.dedup();
            let point = match own.len() {
                0 => String::new(),
                1..=10 => own_command(&own, &self.item.name()),
                _ => own_command(&["ITEM…".to_string()], &self.item.name()),
            };
            let line = format!(
                "still linked from (point these at what replaced it{point}; remove the links \
                 only if nothing did):"
            );
            out.push_str(&format!("{}\n", s.warn(&s.cmd(&line))));
            for l in &self.linked_from {
                out.push_str(&format!("  {}\n", l.one_line(s)));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

/// How the links of `from` to `old` are pointed at another item, in brackets.
fn own_command(from: &[String], old: &str) -> String {
    tyr_core::hint!(" (`{}`)", tyr_core::api::point_command(from, None, old))
}
