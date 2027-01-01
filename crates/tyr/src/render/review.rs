//! The text of `tyr review`, and the marks of a link to review in every view.

use super::*;
use tyr_core::api::review::{ONE_BY_ONE, ONLY_SMALL, ReviewGroup};

/// ` (suspect)` or ` (unreviewed)` after a linked item, or nothing.
pub(super) fn review_suffix(s: &Styles, review: Option<&str>) -> String {
    review.map_or(String::new(), |r| format!(" {}", review_mark(s, r)))
}

/// A link's review state as every view marks it: `(suspect)` in the warning colour,
/// `(unreviewed)` dim.
fn review_mark(s: &Styles, state: &str) -> String {
    review_mark_with(s, state, &[])
}

/// [`review_mark`] with the parts of the target that changed: `(suspect: grade, text)`.
fn review_mark_with(s: &Styles, state: &str, changed: &[String]) -> String {
    let mark = match changed {
        [] => format!("({state})"),
        parts => format!("({state}: {})", parts.join(", ")),
    };
    // `reviewed since` (impact) needs nothing: dim too.
    if state == "suspect" {
        s.warn(&mark)
    } else {
        s.dim(&mark)
    }
}

/// The groups of a list: the change of each, every target by name, and the command that marks
/// its links.
fn groups_text(s: &Styles, groups: &[ReviewGroup]) -> String {
    let mut out = format!("{ONLY_SMALL}: read it once, confirm them together\n");
    let width = |g: &ReviewGroup| g.words.chars().count();
    let widest = groups.iter().map(width).max().unwrap_or(0).min(60);
    for g in groups {
        let pad = " ".repeat(widest.saturating_sub(width(g)));
        out.push_str(&format!("  {}{pad}  {}\n", s.warn(&g.words), g.counts()));
        let mut line = String::new();
        for (k, t) in g.targets.iter().enumerate() {
            let mut name = match t.was.as_slice() {
                [] => t.name.clone(),
                was => format!("{} → {}", was.join(" and "), t.name),
            };
            if k + 1 < g.targets.len() {
                name.push(',');
            }
            if !line.is_empty() && line.chars().count() + name.chars().count() > 94 {
                out.push_str(&format!("    {line}\n"));
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&name);
        }
        out.push_str(&format!(
            "    {line}\n    {}\n",
            s.cmd(&tyr_core::hint!("`{}`", g.command))
        ));
    }
    out.push('\n');
    out
}

/// The links whose review is current, each with the commit that recorded it.
fn current_text(s: &Styles, r: &ReviewResult) -> String {
    let mut out = String::new();
    let waiting = !r.links.is_empty() || !r.groups.is_empty();
    if waiting && !r.current.is_empty() {
        out.push_str("\nReviewed\n");
    }
    let mut last: Option<&str> = None;
    for l in &r.current {
        if last != Some(l.item.id.as_str()) {
            out.push_str(&format!("{}\n", l.item.one_line(s)));
            last = Some(&l.item.id);
        }
        let mut mark = "(reviewed)".to_string();
        if let Some(at) = &l.reviewed_in {
            mark.push_str(&format!(" {}", at.words()));
        }
        if let Some(first) = &l.first {
            mark.push_str(&format!("; {first}"));
        }
        out.push_str(&format!(
            "  {} → {} {}\n",
            s.link(&l.link_type),
            l.target.one_line(s),
            s.dim(&mark)
        ));
    }
    if let Some(n) = r.current_count {
        let more = n - r.current.len();
        out.push_str(&s.dim(&format!("… {more} more reviewed, left out by the limit\n")));
    }
    out
}

/// The answer to `--undo`: each link asked about as it stands now, and how many reviews were
/// taken back.
fn undone_text(s: &Styles, r: &ReviewResult) -> String {
    let mut out = String::new();
    let mut last: Option<(&str, bool)> = None;
    for l in &r.links {
        let taken = l.was.is_some();
        if last != Some((l.item.id.as_str(), taken)) {
            let head = match taken {
                true => "taken back",
                false => "waits already",
            };
            out.push_str(&format!("{head}: {}\n", l.item.one_line(s)));
            last = Some((&l.item.id, taken));
        }
        out.push_str(&format!(
            "  {} → {} {}\n",
            s.link(&l.link_type),
            l.target.one_line(s),
            review_mark(s, &l.state)
        ));
    }
    for l in &r.skipped {
        out.push_str(&format!(
            "left as it is: {}\n  {} → {}: {}\n",
            l.item.one_line(s),
            s.link(&l.link_type),
            l.target.one_line(s),
            s.cmd(&l.reason),
        ));
    }
    let n = (r.links.iter()).filter(|l| l.was.is_some()).count();
    match n {
        0 => out.push_str("nothing to take back\n"),
        1 => out.push_str("took back 1 review: the link waits for review again\n"),
        n => out.push_str(&format!(
            "took back {n} reviews: the links wait for review again\n"
        )),
    }
    out.push_str(&findings_text(s, &r.findings));
    out
}

impl Text for ReviewResult {
    /// The groups of links with the same small change, then each item once, with its links
    /// below it as `tyr link` shows them, then the links not reviewed with the reason and what
    /// to do about each, then a count.
    fn text(&self, s: &Styles) -> String {
        if self.undone {
            return undone_text(s, self);
        }
        let mut out = String::new();
        // A group marked is said in the last line: its links were listed.
        let group = self.groups.first().filter(|_| self.reviewed);
        if !self.reviewed && !self.groups.is_empty() {
            out.push_str(&groups_text(s, &self.groups));
            if self.links.iter().any(|l| l.group.is_none()) {
                out.push_str(&format!("{ONE_BY_ONE}\n"));
            }
        }
        let mut last: Option<&str> = None;
        for l in self.links.iter().filter(|l| l.group.is_none()) {
            if last != Some(l.item.id.as_str()) {
                let head = if self.reviewed { "reviewed: " } else { "" };
                out.push_str(&format!("{head}{}\n", l.item.one_line(s)));
                last = Some(&l.item.id);
            }
            let mut mark = if let Some(was) = &l.was {
                let what = match l.changed.as_slice() {
                    [] => String::new(),
                    parts => format!(": {}", parts.join(", ")),
                };
                let mut mark = s.dim(&format!("(was {was}{what})"));
                if let Some(diff) = &l.diff {
                    mark.push_str(&format!(
                        " what changed: {}",
                        s.cmd(&tyr_core::hint!("`{}`", diff))
                    ));
                }
                mark
            } else {
                review_mark_with(s, &l.state, &l.changed)
            };
            if let Some(c) = &l.reviewed_version {
                let id = &c.id[..c.id.len().min(8)];
                mark.push_str(&s.dim(&format!(" reviewed against {id}")));
            }
            if let Some(first) = &l.first {
                mark.push_str(&format!("; {}", s.cmd(first)));
            }
            if let Some(line) = &l.against {
                mark.push_str(&format!("; {}", s.warn(line)));
            }
            out.push_str(&format!(
                "  {} → {} {mark}\n",
                s.link(&l.link_type),
                l.target.one_line(s)
            ));
        }
        out.push_str(&current_text(s, self));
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
            } else if let Some(first) = &l.first {
                s.cmd(&format!("({first})"))
            } else {
                use tyr_core::api::{point_command, unlink_command};
                s.cmd(&tyr_core::hint!(
                    "({first}point it at the item meant (`{}`), or remove the link, which ends this trace (`{}`))",
                    point_command(&[l.item.name()], Some(&l.link_type), &target),
                    unlink_command(&l.item.name(), &l.link_type, &target),
                ))
            };
            out.push_str(&format!(
                "  {} → {}: {} {unlink}\n",
                s.link(&l.link_type),
                l.target.one_line(s),
                s.cmd(&l.reason),
            ));
        }
        let n = self.total();
        let skipped = match self.skipped.len() {
            0 => String::new(),
            k => format!("; {k} not reviewed"),
        };
        let skipped = match self.current_count.unwrap_or(self.current.len()) {
            0 => skipped,
            k => format!("; {k} reviewed{skipped}"),
        };
        if let Some(note) = &self.note {
            // A model that reviews no link type: nothing can wait for review here.
            out.push_str(&format!("nothing to review ({})\n", s.cmd(note)));
        } else if let Some(t) = &self.to_these {
            // The items named have nothing to review, but what links to them has.
            out.push_str(&format!("{}{skipped}\n", t.words()));
        } else if n == 0 {
            out.push_str(&format!("nothing to review{skipped}\n"));
        } else if let Some(g) = group {
            out.push_str(&format!("{}\n", g.reviewed()));
        } else if self.reviewed {
            out.push_str(&format!("reviewed {n} link{}{skipped}\n", plural(n)));
        } else {
            let suspect = self.suspect;
            let mut parts = Vec::new();
            if suspect > 0 {
                parts.push(format!("{suspect} suspect"));
            }
            if n > suspect {
                parts.push(format!("{} unreviewed", n - suspect));
            }
            let grouped: usize = self.groups.iter().map(|g| g.links).sum();
            let shown = self.links.iter().filter(|l| l.group.is_none()).count();
            if n - grouped > shown {
                let more = n - grouped - shown;
                out.push_str(&s.dim(&format!("… {more} more, left out by the limit\n")));
            }
            let split = match self.groups.len() {
                0 => String::new(),
                k => format!(
                    ": {grouped} in {k} group{}, {} one by one",
                    plural(k),
                    n - grouped
                ),
            };
            out.push_str(&format!(
                "{n} link{} to review ({}){split}{skipped}\n",
                plural(n),
                parts.join(", ")
            ));
        }
        // Another project's links to items here: counted and pointed at, reviewed there.
        for e in &self.elsewhere {
            out.push_str(&format!(
                "{} {}\n",
                e.waiting(&e.project),
                s.cmd(&tyr_core::hint!("(`{}`)", e.command))
            ));
        }
        out.push_str(&findings_text(s, &self.findings));
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}
