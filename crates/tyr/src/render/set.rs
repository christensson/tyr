use super::*;

impl Text for SetResult {
    fn text(&self, s: &Styles) -> String {
        if self.changed.is_empty() && !self.text_changed {
            return format!("unchanged: {}\n", self.item.one_line(s));
        }
        let mut out = match self.checked {
            true => format!("would change: {}\n", self.item.one_line(s)),
            false => format!("changed: {}\n", self.item.one_line(s)),
        };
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
        // After a write, the findings name them.
        if self.checked {
            out.push_str(&suspect_text(s, self.suspect, true));
        }
        if let Some(n) = &self.names {
            out.push_str(&n.text(s));
        }
        if self.checked {
            out.push_str("  nothing written\n");
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for SetManyResult {
    fn text(&self, s: &Styles) -> String {
        /// How many items of a change are named.
        const SHOWN: usize = 3;
        let items = count_of(self.items, "item");
        let files = count_of(self.files, "file");
        let mut out = match (self.items, self.checked) {
            (0, _) => "nothing to change\n".to_string(),
            (_, true) => format!("would change {items} in {files}; nothing written\n"),
            (_, false) => format!("changed {items} in {files}\n"),
        };
        for c in &self.changed {
            let change = match (&c.old, &c.new) {
                (Some(o), Some(n)) => format!("{} → {}", s.dim(o), s.ok(n)),
                (None, Some(n)) => s.ok(&format!("+ {n}")),
                (Some(o), None) => s.err(&format!("- {o} (removed)")),
                (None, None) => continue,
            };
            let shown: Vec<&str> = c.items.iter().take(SHOWN).map(String::as_str).collect();
            let more = match c.count - shown.len() {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            out.push_str(&format!(
                "  {}: {change}  {}: {}{more}\n",
                c.name,
                c.count,
                shown.join(", ")
            ));
        }
        if self.more > 0 {
            out.push_str(&format!("  and {} more changes\n", self.more));
        }
        let mut left = Vec::new();
        if self.unchanged > 0 {
            let have = if self.unchanged == 1 { "has" } else { "have" };
            left.push(format!("{} {have} it already", self.unchanged));
        }
        if self.obsolete > 0 {
            let items = count_of(self.obsolete, "obsolete item");
            left.push(format!("{items} left out"));
        }
        if !left.is_empty() {
            out.push_str(&format!("  {}\n", left.join("; ")));
        }
        out.push_str(&suspect_text(s, self.suspect, self.checked));
        if let Some(n) = &self.names {
            out.push_str(&n.text(s));
        }
        out.push_str(&counts_text(s, &self.findings));
        out
    }
}

/// Where the old keys are named, a line each for what tyr writes, what stays and what is
/// another project's; nothing when nothing names them.
impl Text for KeyNames {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if self.shown > 0 {
            let show = if self.shown == 1 { "shows" } else { "show" };
            out.push_str(&s.cmd(&format!(
                "  {} in {} {show} the old key (`tyr check --fix` writes the new one)\n",
                count_of(self.shown, "reference"),
                count_of(self.files.len(), "file")
            )));
        }
        for (kind, stays) in [
            ("text", "stays in plain words"),
            ("query", "stays in queries"),
            ("model", "stays in the model"),
            (
                "target",
                "is the target of links or references written by key, which then lead nowhere",
            ),
        ] {
            let at: Vec<String> = (self.places.iter())
                .filter(|p| p.kind == kind)
                .map(|p| format!("{}:{}", p.file, p.line))
                .collect();
            if !at.is_empty() {
                out.push_str(&format!("  the old key {stays}: {}\n", at.join(", ")));
            }
        }
        if self.more > 0 {
            out.push_str(&format!("  and {}\n", count_of(self.more, "more place")));
        }
        for p in &self.projects {
            out.push_str(&s.cmd(&format!(
                "  project {} shows the old key in {} (`{}` there)\n",
                p.project,
                count_of(p.shown, "reference"),
                p.command
            )));
        }
        out
    }
}

impl Text for SetOutput {
    fn text(&self, s: &Styles) -> String {
        match self {
            SetOutput::One(r) => r.text(s),
            SetOutput::Many(r) => r.text(s),
        }
    }
}
