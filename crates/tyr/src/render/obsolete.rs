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
            out.push_str(&format!(
                "{}\n",
                s.warn("still linked from (retarget or remove these links):")
            ));
            for l in &self.linked_from {
                out.push_str(&format!("  {}\n", l.one_line(s)));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
