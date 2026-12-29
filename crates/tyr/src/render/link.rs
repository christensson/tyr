use super::*;
use tyr_core::api::{ItemSummary, command_word};

/// An item as a list of links names it: with its project, when it is another one.
pub(super) fn full_name(it: &ItemSummary) -> String {
    match &it.project {
        Some(p) => format!("{p}:{}", it.name()),
        None => it.name(),
    }
}

/// What else there is to say of links that point at `to` instead of `old`.
fn about_pointed(
    s: &Styles,
    kept: usize,
    to: &str,
    old: &ItemSummary,
    dropped: &[String],
    not_reviewed: &[String],
) -> String {
    let old = full_name(old);
    let mut out = String::new();
    if kept > 0 {
        out.push_str(&format!(
            "  {kept} linked to {to} already: only the link to {old} went\n"
        ));
    }
    if !dropped.is_empty() {
        out.push_str(&format!(
            "  not taken over from what linked to {old}: {}\n",
            dropped.join(", ")
        ));
    }
    if !not_reviewed.is_empty() {
        let types: Vec<String> = not_reviewed.iter().map(|t| format!("'{t}'")).collect();
        out.push_str(&s.warn(&format!(
            "  read both items: links of type {} are not reviewed\n",
            types.join(", ")
        )));
    }
    out
}

impl LinkText for LinkResult {
    /// `removing` selects the wording for `tyr unlink`.
    fn text(&self, s: &Styles, removing: bool) -> String {
        let what = match (removing, self.changed) {
            _ if self.instead_of.is_some() => "pointed",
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
        let was = (self.instead_of.as_ref()).map_or(String::new(), |old| {
            format!(
                "  was {}\n{}",
                old.one_line(s),
                about_pointed(
                    s,
                    self.kept,
                    &full_name(&self.to),
                    old,
                    &self.dropped,
                    &self.not_reviewed
                )
            )
        });
        let hint = (self.hint.as_deref()).map_or(String::new(), |h| format!("  {}\n", s.cmd(h)));
        format!(
            "{what}: {}\n  {} → {}{reviewed}\n{was}{hint}{}",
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
        let was = self.instead_of.as_ref().map(full_name);
        let in_files = format!(
            "in {}, {}",
            count_of(self.items, "item"),
            count_of(self.files, "file")
        );
        let mut out = match (self.links, removing) {
            // Every source linked to the new item already.
            (0, _) if self.kept > 0 => {
                format!("removed {} {in_files}\n", count_of(self.kept, "link"))
            }
            (0, _) => "nothing to change\n".to_string(),
            (n, _) => {
                let what = match (removing, &was) {
                    (true, _) => "removed",
                    (false, Some(_)) => "pointed",
                    (false, None) => "added",
                };
                format!("{what} {} {in_files}\n", count_of(n, "link"))
            }
        };
        for c in &self.changed {
            let shown: Vec<&str> = c.from.iter().take(SHOWN).map(String::as_str).collect();
            let more = match c.count.saturating_sub(shown.len()) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let was = (was.as_ref()).map_or(String::new(), |old| format!(" (was {old})"));
            out.push_str(&format!(
                "  {} → {}{was}  {}: {}{more}\n",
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
            left.push(format!(
                "{} there already",
                count_of(self.unchanged, "link")
            ));
        }
        if self.obsolete > 0 {
            left.push(format!(
                "{} left out",
                count_of(self.obsolete, "obsolete item")
            ));
        }
        if self.without > 0 {
            left.push(format!(
                "{} without such a link",
                count_of(self.without, "item")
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
            let how = match (&was, self.changed.first()) {
                (Some(_), Some(c)) => s.cmd(&format!(
                    ": read both items, then `tyr review --list --to {}`",
                    command_word(&c.to)
                )),
                _ => String::new(),
            };
            out.push_str(&format!(
                "  {} to review{how}\n",
                count_of(self.unreviewed, "link")
            ));
        }
        if let Some(old) = &self.instead_of {
            // With all of them linked already no group names the target.
            let to = self
                .changed
                .first()
                .map_or("the new item", |c| c.to.as_str());
            let (dropped, types) = (&self.dropped, &self.not_reviewed);
            out.push_str(&about_pointed(s, self.kept, to, old, dropped, types));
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
