//! The text of `tyr ref`.

use super::*;

impl Text for RefResult {
    /// `referred: SW-2 …` (or the document), then `ref → SYS-1 …` per item, and where.
    fn text(&self, s: &Styles) -> String {
        let host = match &self.from {
            Some(it) => it.one_line(s),
            None => self.file.clone(),
        };
        if !self.changed {
            return format!(
                "already listed: {}\n  {}\n",
                self.to
                    .iter()
                    .map(|t| t.one_line(s))
                    .collect::<Vec<_>>()
                    .join("\n  "),
                s.dim(&format!("in {host}"))
            );
        }
        if let Some(r) = &self.removed {
            let mut what = Vec::new();
            match (r.lists, &r.block) {
                (0, _) => {}
                (1, Some(b)) => what.push(format!("the {b}")),
                (1, None) => what.push("a list or table".to_string()),
                (n, _) => what.push(format!("{n} lists or tables")),
            }
            if r.refs > 0 || what.is_empty() {
                what.push(count_of(r.refs, "reference"));
            }
            let mut out = format!("removed: {} from {host}\n", what.join(" with "));
            // Entries taken out of one list: which one.
            if let (0, Some(b)) = (r.lists, &r.block) {
                out.push_str(&format!("  {}\n", s.dim(&format!("in the {b}"))));
            }
            for t in &self.to {
                out.push_str(&format!("  {} → {}\n", s.link("ref"), t.one_line(s)));
            }
            out.push_str(&format!(
                "  {}\n",
                s.dim(&format!("at {}:{}", self.file, self.line))
            ));
            out.push_str(&findings_text(s, &self.findings));
            out.push_str(&still_text(s, self.still.as_ref(), false));
            return out;
        }
        let mut out = format!("referred: {host}\n");
        for t in &self.to {
            out.push_str(&format!("  {} → {}\n", s.link("ref"), t.one_line(s)));
        }
        if let Some(q) = &self.query {
            out.push_str(&format!(
                "  {} {}: {}\n",
                s.link("query"),
                q.q,
                count_of(q.found, "item")
            ));
            if let Some(n) = &q.note {
                out.push_str(&format!("    note: {n}\n"));
            }
        }
        out.push_str(&format!(
            "  {}\n",
            s.dim(&format!(
                "{}{}:{}",
                if self.table {
                    "in a table at "
                } else if self.list {
                    "in a list at "
                } else {
                    "at "
                },
                self.file,
                self.line
            ))
        ));
        out.push_str(&findings_text(s, &self.findings));
        out.push_str(&still_text(s, self.still.as_ref(), false));
        out
    }
}
