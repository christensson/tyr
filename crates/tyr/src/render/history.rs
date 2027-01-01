//! The text of `tyr log` and `tyr impact`.

use super::*;
use tyr_core::api::became::Became;
use tyr_core::api::from_text::Prose;
use tyr_core::api::history;

impl Text for ImpactResult {
    fn text(&self, s: &Styles) -> String {
        let head = if self.head == "working tree" {
            "the working tree".to_string()
        } else {
            self.head.clone()
        };
        // The default base in the words of the help, not git's.
        let base = if self.base == "HEAD" {
            "the last commit".to_string()
        } else {
            self.base.clone()
        };
        let mut out = String::new();
        if !self.scope.is_empty() {
            out.push_str(&format!("{} {}\n", s.bold("Scope:"), self.scope.join(", ")));
        }
        if self.changed.is_empty() {
            out.push_str(&format!("No item changed from {base} to {head}.\n"));
            for l in self.beside() {
                out.push_str(&format!("{}\n", s.cmd(&l)));
            }
            if let Some(n) = &self.note {
                out.push_str(&format!("{}\n", s.cmd(n)));
            }
            for n in &self.notes {
                out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
            }
            return out;
        }
        out.push_str(&format!(
            "{}\n",
            s.bold(&format!("Changed from {base} to {head}"))
        ));
        for c in &self.changed {
            out.push_str(&changed_line(c, &c.words(), s));
        }
        out.push_str(&format!("{}\n", s.bold("Affected downstream (links away)")));
        let also = (self.also_changed > 0)
            .then(|| history::also_changed_line(self.also_changed, self.affected.is_empty()));
        if self.affected.is_empty() {
            let none = also.as_deref().unwrap_or("(none)");
            out.push_str(&format!("  {}\n", s.dim(none)));
        }
        let row = |a: &history::AffectedItem, lead: &str| {
            let mark = history::review_mark(a.review.as_deref(), a.reviewed);
            format!(
                "  {lead}  {}  {}{}\n",
                a.item.one_line(s),
                s.dim(&format!("{} {}", s.link(&a.link), a.via)),
                review_suffix(s, mark)
            )
        };
        for a in &self.affected {
            out.push_str(&row(a, &a.distance.to_string()));
        }
        if let Some(also) = also.filter(|_| !self.affected.is_empty()) {
            out.push_str(&format!("  {}\n", s.dim(&also)));
        }
        if !self.upstream.is_empty() {
            out.push_str(&format!("{}\n", s.bold("Upstream, linked to a change")));
            for a in &self.upstream {
                out.push_str(&row(a, &a.distance.to_string()));
            }
        }
        if !self.refers.is_empty() {
            out.push_str(&format!("{}\n", s.bold("Refer to a change")));
        }
        for r in &self.refers {
            let what = match &r.item {
                Some(i) => i.one_line(s),
                None => format!("{}:{}", r.file, r.line),
            };
            let to = s.dim(&format!("ref {}", r.to.join(", ")));
            out.push_str(&format!("  {what}  {to}\n"));
        }
        if let Some(reached) = self.reached_words() {
            out.push_str(&format!("{} {reached}\n", s.bold("Reaches")));
        }
        for l in self.beside() {
            out.push_str(&format!("{}\n", s.cmd(&l)));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
        }
        out
    }
}

/// What the log says of a modified item that needs no look downstream: it does not say what
/// changed, but for one made obsolete or put in force again, and a review that was removed.
fn quiet_words(c: &ChangedItem) -> String {
    use tyr_core::api::diff::REVIEW_REMOVED;
    let removed = c.parts.iter().any(|p| p == REVIEW_REMOVED);
    match (c.change, c.became.map(Became::words)) {
        (Change::Modified, Some(b)) if removed => format!("{b}, {REVIEW_REMOVED}"),
        (Change::Modified, Some(b)) => b.to_string(),
        (Change::Modified, _) if removed => REVIEW_REMOVED.to_string(),
        (Change::Modified, _) if !c.affects && !c.is_document() => {
            "affects nothing downstream".to_string()
        }
        _ => String::new(),
    }
}

/// `  added     ITEM  file:line`, for `impact` and the project log (`reviewed` for an item
/// whose links' review fingerprints alone changed), with `words` on what changed; a
/// document's row with the new values of its fields.
fn changed_line(c: &ChangedItem, words: &str, s: &Styles) -> String {
    let what = match c.change {
        Change::Added => s.ok("added   "),
        Change::Modified => s.warn("modified"),
        Change::Removed => s.err("removed "),
        Change::Reviewed => s.dim("reviewed"),
    };
    let quiet = match words.is_empty() {
        true => String::new(),
        false => format!("  {}", s.dim(&format!("({words})"))),
    };
    let document = match c.document.words(c.change == Change::Modified) {
        w if w.is_empty() => w,
        w => format!("  {w}"),
    };
    let prose = match &c.prose {
        Some(_) => {
            let added = c.change == Change::Added;
            format!("  {}", s.dim(&Prose::row(added)))
        }
        None => String::new(),
    };
    format!(
        "  {what}  {}  {}{document}{prose}{quiet}{}\n",
        c.item.one_line(s),
        s.dim(&format!("{}:{}", c.item.file, c.item.line)),
        review_suffix(s, c.review.as_deref())
    )
}

/// What a change did to the model, a line each: `  model     links[satisfies].review: …`.
pub fn model_lines(lines: &[String], s: &Styles) -> String {
    lines
        .iter()
        .map(|l| format!("  {}  {l}\n", s.warn("model   ")))
        .collect()
}

/// `abcdef12  2026-12-03  summary  author`.
fn commit_line(c: &Commit, s: &Styles) -> String {
    format!(
        "{}  {}  {}  {}\n",
        s.id(&c.id[..c.id.len().min(8)]),
        s.dim(&c.date[..c.date.len().min(10)]),
        c.summary,
        s.dim(&c.author)
    )
}

impl Text for LogResult {
    fn text(&self, s: &Styles) -> String {
        let start = LogStart {
            vcs: self.vcs.clone(),
            since: self.since.clone(),
            item: self.item.clone(),
            gone: self.gone.clone(),
            uncommitted: self.uncommitted,
            scope: self.scope.clone(),
            working_tree: self.working_tree.clone(),
            working_tree_diffs: self.working_tree_diffs.clone(),
            working_tree_model: self.working_tree_model.clone(),
            notes: self.notes.clone(),
        };
        let for_item = self.item.is_some();
        let nothing = self.commits.is_empty()
            && self.working_tree.is_empty()
            && self.working_tree_diffs.is_empty()
            && self.working_tree_model.is_empty()
            && self.uncommitted != Some(true);
        // With diffs: the layout of `tyr log -p`, unified.
        let diffs =
            !self.working_tree_diffs.is_empty() || self.commits.iter().any(|c| !c.diffs.is_empty());
        let text = crate::difftext::DiffText {
            layout: crate::difftext::Layout::Unified,
            width: 120,
            marks: false,
            styles: s,
        };
        let mut out = if diffs {
            text.log_start(&start, None)
        } else {
            log_start_text(&start, s)
        };
        for c in &self.commits {
            out.push_str(&if diffs {
                text.log_commit(c, None)
            } else {
                commit_log_text(c, for_item, s)
            });
        }
        let end = LogEnd {
            looked_at: self.looked_at,
            read_to: self.read_to.clone(),
            unlisted: self.unlisted,
            asked: self.asked,
            next: self.next.clone(),
        };
        if nothing {
            out.push_str(&log_empty_text(for_item, self.since.is_some(), &end, s));
        }
        out.push_str(&log_end_text(&end, s));
        out
    }
}

/// What a log prints when it has no commit and nothing uncommitted; `partly` when it
/// did not read all of the history.
pub fn log_empty_text(for_item: bool, since: bool, end: &LogEnd, s: &Styles) -> String {
    let partly = end.next.is_some();
    // A depth of 0 read no history: the last line says so.
    if partly && end.looked_at == 0 {
        return String::new();
    }
    match (for_item, partly) {
        (true, false) if since => format!("  {}\n", s.dim("(no commits since)")),
        (true, false) => format!("  {}\n", s.dim("(no commits)")),
        (true, true) => format!("  {}\n", s.dim("(no commits in the history read)")),
        (false, false) if since => "No commit changed an item since.\n".to_string(),
        (false, false) => "No commit changed an item.\n".to_string(),
        (false, true) => "No commit changed an item in the history read.\n".to_string(),
    }
}

/// The end of a log: how many commits it leaves out, and, where it stopped before the beginning
/// of the history, how far it read and how to go on.
pub fn log_end_text(end: &LogEnd, s: &Styles) -> String {
    let unlisted = (end.unlisted_words()).map_or(String::new(), |w| format!("{}\n", s.dim(&w)));
    unlisted + &older_text(end, s)
}

fn older_text(end: &LogEnd, s: &Styles) -> String {
    let Some(next) = &end.next else {
        return String::new();
    };
    let back = end
        .read_to
        .as_deref()
        .map(|d| format!(" back to {}", &d[..d.len().min(10)]))
        .unwrap_or_default();
    let n = end.looked_at;
    if n == 0 {
        return format!(
            "{}\n",
            s.dim(&s.cmd(&format!(
                "No commit looked at (a depth of 0). The history: the same command with `--next {next}` instead of `--depth 0`."
            )))
        );
    }
    format!(
        "{}\n",
        s.dim(&s.cmd(&format!(
            "History read{back} ({n} commit{} looked at). Older: the same command with `--next {next}`, or all of it with `--depth all`.",
            if n == 1 { "" } else { "s" }
        )))
    )
}

/// Of a log with `since`: the commit it became.
pub fn log_since(start: &LogStart, s: &Styles) -> String {
    (start.since.as_ref()).map_or(String::new(), |c| {
        format!("{} {}", s.bold("Since:"), commit_line(c, s))
    })
}

/// The item a log is of, with its place, and how it went when it is not here.
pub fn item_line(item: &tyr_core::api::ItemSummary, start: &LogStart, s: &Styles) -> String {
    let place = format!("{}:{}", item.file, item.line);
    match &start.gone {
        None => format!("{}  {}\n", item.one_line(s), s.dim(&place)),
        Some(gone) => format!(
            "{}\n{}  {}\n",
            s.warn(gone),
            item.one_line(s),
            s.dim(&place)
        ),
    }
}

/// The start of a log: the item with whether it has uncommitted changes, or the scope
/// and the items with uncommitted changes.
pub fn log_start_text(start: &LogStart, s: &Styles) -> String {
    let mut out = log_since(start, s);
    if let Some(item) = &start.item {
        out.push_str(&item_line(item, start, s));
        if start.uncommitted == Some(true) {
            out.push_str(&format!("  {}\n", s.warn("uncommitted changes")));
        }
        return out;
    }
    if !start.scope.is_empty() {
        out.push_str(&format!(
            "{} {}\n",
            s.bold("Scope:"),
            start.scope.join(", ")
        ));
    }
    for n in &start.notes {
        out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
    }
    if !start.working_tree.is_empty() || !start.working_tree_model.is_empty() {
        out.push_str(&format!("{}\n", s.warn("uncommitted changes")));
        out.push_str(&model_lines(&start.working_tree_model, s));
        for c in &start.working_tree {
            out.push_str(&changed_line(c, &quiet_words(c), s));
        }
    }
    out
}

/// What a merge of an item's log did not keep of the item, a line each.
pub fn not_kept_lines(c: &CommitLog, s: &Styles) -> String {
    let lines = c.not_kept.iter().flat_map(|n| &n.lines);
    lines
        .map(|l| format!("      {}\n", s.warn(&s.cmd(l))))
        .collect()
}

/// One commit of a log: indented under its item, or with the items it changed.
pub fn commit_log_text(c: &CommitLog, for_item: bool, s: &Styles) -> String {
    if for_item {
        return format!("  {}{}", commit_line(&c.commit, s), not_kept_lines(c, s));
    }
    let mut out = commit_line(&c.commit, s);
    out.push_str(&model_lines(&c.model, s));
    for ch in &c.changed {
        out.push_str(&changed_line(ch, &quiet_words(ch), s));
    }
    out
}
