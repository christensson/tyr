//! The text of `tyr ref`.

use super::*;
use tyr_core::api::reference::AllWritten;

impl Text for RefResult {
    /// `referred: SW-2 …` (or the document), then `ref → SYS-1 …` per item, and where.
    fn text(&self, s: &Styles) -> String {
        let host = match &self.from {
            Some(it) => it.one_line(s),
            None => self.file.clone(),
        };
        if let Some(all) = &self.all {
            return all_text(self, all, &host, s);
        }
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

/// `referred: SW-2 …` (or the file), then how many keys became references and where,
/// and the keys that were left.
fn all_text(r: &RefResult, all: &AllWritten, host: &str, s: &Styles) -> String {
    let mut out = if r.changed {
        let mut places = Vec::new();
        if all.items > 0 && r.from.is_none() {
            places.push(count_of(all.items, "item"));
        }
        if all.document {
            places.push(format!("the text of {}", r.file));
        }
        let places = match places.is_empty() {
            true => String::new(),
            false => format!(" in {}", places.join(" and ")),
        };
        let keys: Vec<&str> = (r.to.iter())
            .map(|t| t.key.as_deref().unwrap_or(&t.short_id))
            .collect();
        let (head, verb) = match r.checked {
            true => ("would refer", "would become"),
            false => ("referred", "became"),
        };
        let what = match all.refs {
            1 => "a reference",
            _ => "references",
        };
        format!(
            "{head}: {host}\n  {} {verb} {what}{places}: {}\n",
            count_of(all.refs, "key"),
            keys.join(", ")
        )
    } else {
        match all.left.is_empty() {
            true => format!("no plain keys: {host}\n"),
            false => format!("no key became a reference: {host}\n"),
        }
    };
    if all.reviewed > 0 {
        let links = count_of(all.reviewed, "reviewed link");
        let verb = if all.reviewed == 1 { "stays" } else { "stay" };
        out.push_str(&format!(
            "  {links} {verb} reviewed: the text means the same\n"
        ));
    }
    for l in &all.left {
        out.push_str(&format!("  left {l}\n"));
    }
    if r.changed {
        let at = format!("at {}:{}", r.file, r.line);
        out.push_str(&format!("  {}\n", s.dim(&at)));
    }
    if r.checked {
        if !r.findings.is_empty() {
            out.push_str("  written, `tyr check` would then also say:\n");
            out.push_str(&findings_text(s, &r.findings));
        }
        out.push_str("  nothing written\n");
        return out;
    }
    out.push_str(&findings_text(s, &r.findings));
    out
}
