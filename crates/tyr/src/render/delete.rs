use super::*;

impl Text for DeleteResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for d in &self.deleted {
            out.push_str(&format!("deleted: {}\n", d.one_line(s)));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
