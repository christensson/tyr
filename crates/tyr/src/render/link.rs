use super::*;

impl LinkText for LinkResult {
    /// `removing` selects the wording for `tyr unlink`.
    fn text(&self, s: &Styles, removing: bool) -> String {
        let what = match (removing, self.changed) {
            (false, true) => "linked",
            (false, false) => "already linked",
            (true, _) => "unlinked",
        };
        // The finding `unreviewed-link` below names the `tyr review` that confirms it.
        let reviewed = if self.reviewed {
            format!(" {}", s.dim("(reviewed: records the target as it is now)"))
        } else if self.unreviewed {
            format!(" {}", s.dim("(unreviewed)"))
        } else {
            String::new()
        };
        let hint = (self.hint.as_deref()).map_or(String::new(), |h| format!("  {}\n", s.cmd(h)));
        format!(
            "{what}: {}\n  {} → {}{reviewed}\n{hint}{}",
            self.from.one_line(s),
            s.link(&self.link_types.join(",")),
            self.to.one_line(s),
            findings_text(s, &self.findings)
        )
    }
}

impl LinkText for LinkManyResult {
    fn text(&self, s: &Styles, removing: bool) -> String {
        /// How many sources of a link are named.
        const SHOWN: usize = 3;
        let mut out = match (self.links, removing) {
            (0, _) => "nothing to change\n".to_string(),
            (n, _) => format!(
                "{} {} in {}, {}\n",
                if removing { "removed" } else { "added" },
                count_of(n, "link"),
                count_of(self.items, "item"),
                count_of(self.files, "file")
            ),
        };
        for c in &self.changed {
            let shown: Vec<&str> = c.from.iter().take(SHOWN).map(String::as_str).collect();
            let more = match c.count.saturating_sub(shown.len()) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            out.push_str(&format!(
                "  {} → {}  {}: {}{more}\n",
                s.link(&c.link_type),
                s.id(&c.to),
                c.count,
                shown.join(", ")
            ));
        }
        if self.more > 0 {
            out.push_str(&format!("  and {} more\n", self.more));
        }
        let mut left = Vec::new();
        if self.unchanged > 0 {
            left.push(match removing {
                true => format!("{} without such a link", count_of(self.unchanged, "pair")),
                false => format!("{} there already", count_of(self.unchanged, "link")),
            });
        }
        if self.obsolete > 0 {
            left.push(format!(
                "{} left out",
                count_of(self.obsolete, "obsolete item")
            ));
        }
        if !left.is_empty() {
            out.push_str(&format!("  {}\n", left.join("; ")));
        }
        if self.reviewed > 0 {
            let what = count_of(self.reviewed, "link");
            out.push_str(&s.dim(&format!("  {what} reviewed: the target as it is now\n")));
        }
        if self.unreviewed > 0 {
            out.push_str(&format!(
                "  {} to review\n",
                count_of(self.unreviewed, "link")
            ));
        }
        if let Some(note) = &self.note {
            out.push_str(&format!("{note}\n"));
        }
        out.push_str(&counts_text(s, &self.findings));
        out
    }
}

impl LinkText for LinkOutput {
    fn text(&self, s: &Styles, removing: bool) -> String {
        match self {
            LinkOutput::One(r) => r.text(s, removing),
            LinkOutput::Many(r) => r.text(s, removing),
        }
    }
}
