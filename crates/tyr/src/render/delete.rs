use super::*;

impl Text for DeleteResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        // With `keep_text`, the items whose text stays; one without text went whole.
        for k in &self.kept {
            let at = if k.line == k.end_line {
                k.line.to_string()
            } else {
                format!("{}-{}", k.line, k.end_line)
            };
            out.push_str(&format!(
                "turned {} back into text: {}:{at}\n",
                k.item, k.file
            ));
            if let Some(h) = &k.heading {
                out.push_str(&format!("  its heading stays: {h}\n"));
            }
        }
        let kept = |d: &&tyr_core::api::ItemSummary| {
            let name = d.key.as_ref().unwrap_or(&d.short_id);
            self.kept.iter().any(|k| &k.item == name)
        };
        for d in self.deleted.iter().filter(|d| !kept(d)) {
            out.push_str(&format!("deleted: {}\n", d.one_line(s)));
        }
        for k in &self.stays {
            out.push_str(&format!(
                "  the one at {} is gone; the other stays, now at {}:{}\n",
                k.deleted, k.file, k.line
            ));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
