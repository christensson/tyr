use super::*;

/// ` (suspect)` or ` (unreviewed)` after a linked item, or nothing.
pub(super) fn review_suffix(s: &Styles, review: Option<&str>) -> String {
    review.map_or(String::new(), |r| format!(" {}", review_mark(s, r)))
}

/// A link's review state as every view marks it: `(suspect)` in the warning colour,
/// `(unreviewed)` dim.
fn review_mark(s: &Styles, state: &str) -> String {
    let mark = format!("({state})");
    // `reviewed since` (impact) needs nothing: dim too.
    if state == "suspect" {
        s.warn(&mark)
    } else {
        s.dim(&mark)
    }
}

impl Text for ReviewResult {
    /// Each item once, with its links below it as `tyr link` shows them, then the links not
    /// reviewed with the reason and what to do about each, then a count.
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        let mut last: Option<&str> = None;
        for l in &self.links {
            if last != Some(l.item.id.as_str()) {
                let head = if self.reviewed { "reviewed: " } else { "" };
                out.push_str(&format!("{head}{}\n", l.item.one_line(s)));
                last = Some(&l.item.id);
            }
            let mut mark = if let Some(was) = &l.was {
                s.dim(&format!("(was {was})"))
            } else {
                review_mark(s, &l.state)
            };
            if let Some(c) = &l.reviewed_version {
                let id = &c.id[..c.id.len().min(8)];
                mark.push_str(&s.dim(&format!(" reviewed against {id}")));
            }
            out.push_str(&format!(
                "  {} → {} {mark}\n",
                s.link(&l.link_type),
                l.target.one_line(s)
            ));
        }
        let mut last: Option<&str> = None;
        for l in &self.skipped {
            if last != Some(l.item.id.as_str()) {
                out.push_str(&format!("not reviewed: {}\n", l.item.one_line(s)));
                last = Some(&l.item.id);
            }
            // Judged by a file with a conflict in it: the link may be right.
            // Another project's items are named with it, as the command needs.
            let (first, target) = match &l.target.project {
                Some(p) => (
                    "is that project's copy up to date (`tyr projects`)? If it is, ",
                    format!("{p}:{}", l.target.name()),
                ),
                None => ("", l.target.name()),
            };
            let unlink = if l.conflict {
                s.cmd("(resolve it, then judge the link)")
            } else {
                s.cmd(&format!(
                    "({first}link the item meant instead, or remove the link, which ends this trace: `tyr unlink {} {} {target}`)",
                    l.item.name(),
                    l.link_type,
                ))
            };
            out.push_str(&format!(
                "  {} → {}: {} {unlink}\n",
                s.link(&l.link_type),
                l.target.one_line(s),
                s.cmd(&l.reason),
            ));
        }
        let n = self.links.len();
        let skipped = match self.skipped.len() {
            0 => String::new(),
            k => format!("; {k} not reviewed"),
        };
        if let Some(note) = &self.note {
            // A model that reviews no link type: nothing can wait for review here.
            out.push_str(&format!("nothing to review ({})\n", s.cmd(note)));
        } else if let Some(t) = &self.to_these {
            // The items named have nothing to review, but what links to them has.
            out.push_str(&format!("{}{skipped}\n", t.words()));
        } else if n == 0 {
            out.push_str(&format!("nothing to review{skipped}\n"));
        } else if self.reviewed {
            out.push_str(&format!("reviewed {n} link{}{skipped}\n", plural(n)));
        } else {
            let suspect = self.links.iter().filter(|l| l.state == "suspect").count();
            let mut parts = Vec::new();
            if suspect > 0 {
                parts.push(format!("{suspect} suspect"));
            }
            if n > suspect {
                parts.push(format!("{} unreviewed", n - suspect));
            }
            out.push_str(&format!(
                "{n} link{} to review ({}){skipped}\n",
                plural(n),
                parts.join(", ")
            ));
        }
        // Another project's links to items here: counted and pointed at, reviewed there.
        for e in &self.elsewhere {
            out.push_str(&format!(
                "{} {}\n",
                e.waiting(&e.project),
                s.cmd(&format!("(`{}`)", e.command))
            ));
        }
        out.push_str(&findings_text(s, &self.findings));
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}
