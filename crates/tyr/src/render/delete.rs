//! The text of `tyr delete`.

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
        // Each in the order of the items: two copies of one item have one name.
        let mut code = self.code_left.iter().peekable();
        let mut links = self.links_gone.iter().peekable();
        for (k, d) in self.deleted.iter().enumerate() {
            let name = d.key.as_ref().unwrap_or(&d.short_id);
            if !kept(&d) {
                out.push_str(&format!("deleted: {}\n", d.one_line(s)));
            }
            let code = code.next_if(|c| c.item == *name);
            if self.from_comments.contains(&k) {
                let (word, at) = match d.line == d.end_line {
                    true => ("line", d.line.to_string()),
                    false => ("lines", format!("{}-{}", d.line, d.end_line)),
                };
                let left = code.map_or_else(String::new, |c| {
                    let (name, line) = (&c.name, c.line);
                    format!("; {name} stays, now on line {line}, without a test item")
                });
                out.push_str(&format!("  its comment is gone, {word} {at}{left}\n"));
            }
            while let Some(l) = links.next_if(|l| l.item == *name) {
                let (ty, to) = (&l.link_type, &l.target);
                out.push_str(&format!("  {ty} → {to} went with it; {}\n", l.others()));
            }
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
        for f in &self.files_empty {
            out.push_str(&format!("{f} is empty now; it stays\n"));
        }
        if let Some(note) = &self.note {
            out.push_str(&s.warn(&format!("  {note}\n")));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
