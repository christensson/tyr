use super::*;

impl Text for SetResult {
    fn text(&self, s: &Styles) -> String {
        if self.changed.is_empty() && !self.text_changed {
            return format!("unchanged: {}\n", self.item.one_line(s));
        }
        let mut out = format!("changed: {}\n", self.item.one_line(s));
        let short = |v: &String| first_line_of(v);
        for c in &self.changed {
            let (old, new) = (c.old.as_ref().map(short), c.new.as_ref().map(short));
            let line = match (&old, &new) {
                (Some(o), Some(n)) => {
                    // A multiple field also names what it gained and lost, as diff does.
                    let delta: Vec<String> = c
                        .added
                        .iter()
                        .map(|v| s.ok(&format!("+{v}")))
                        .chain(c.removed.iter().map(|v| s.err(&format!("-{v}"))))
                        .collect();
                    let delta = if delta.is_empty() {
                        String::new()
                    } else {
                        format!("  ({})", delta.join(" "))
                    };
                    format!("  {}: {} → {}{delta}", c.name, s.dim(o), s.ok(n))
                }
                (None, Some(n)) => format!("  {}: {}", c.name, s.ok(&format!("+ {n}"))),
                (Some(o), None) => format!("  {}: {}", c.name, s.err(&format!("- {o} (removed)"))),
                (None, None) => continue,
            };
            out.push_str(&line);
            out.push('\n');
        }
        if self.text_changed {
            out.push_str("  text changed\n");
            for l in &self.lines {
                let line = if l.starts_with('-') {
                    s.err(l)
                } else {
                    s.ok(l)
                };
                out.push_str(&format!("    {line}\n"));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
