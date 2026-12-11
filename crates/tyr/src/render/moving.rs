use super::*;

impl Text for tyr_core::api::moving::MoveResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for m in &self.moved {
            out.push_str(&format!(
                "moved: {}  ({}:{})\n",
                m.one_line(s),
                m.file,
                m.line
            ));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
