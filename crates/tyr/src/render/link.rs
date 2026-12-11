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
        format!(
            "{what}: {}\n  {} → {}{reviewed}\n{}",
            self.from.one_line(s),
            s.link(&self.link_types.join(",")),
            self.to.one_line(s),
            findings_text(s, &self.findings)
        )
    }
}
