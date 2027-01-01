//! `tyr diff` as text: unified, side by side, or as one text with changed words marked.
//!
//! All three are drawn from the same `DiffResult`; the comparison is done in tyr-core.

use anstyle::{AnsiColor, Style};
use tyr_core::api::command_word;
use tyr_core::api::diff::narrow::{InQuery, Narrowed};
use tyr_core::api::diff::{
    DiffResult, FieldDiff, ItemChange, ItemDiff, LinkChange, TextDiff, Version,
};
use tyr_core::api::history::{CommitLog, LogStart};
use tyr_core::diff::{Hunk, Line, ONLY_SPACING, Op, Seg, Words, same_words, words};
use tyr_core::shell::Word;
use tyr_core::vcs::Commit;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::render::{OneLine, Styles, Text};

/// How the text of an item is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Removed and added lines under each other, with `-` and `+`.
    Unified,
    /// The old text left, the new text right.
    SideBySide,
    /// One running text with removed and added words marked.
    Words,
}

#[derive(Clone, Copy)]
pub struct DiffText<'a> {
    pub layout: Layout,
    /// The width to fill, for the side-by-side layout.
    pub width: usize,
    /// Mark removed and added words with `[-…-]` and `{+…+}`, for output without colour.
    pub marks: bool,
    pub styles: &'a Styles,
}

/// The last line of a diff by a query that shows all that changed.
pub const NOTHING_ELSE: &str = "Nothing else changed";

/// What a diff by a query ends with, a line each: how many items it finds in the versions,
/// then what changed and is not shown.
pub fn summary(r: &DiffResult, n: &Narrowed) -> Vec<String> {
    let items = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
    let at = |v: &Version| match (&v.commit, v.label.as_str()) {
        (None, l @ "working tree") => format!("in the {l}"),
        (None, l) => l.to_string(),
        (Some(_), l) => format!("at {l}"),
    };
    let (base, head) = (at(&r.base), at(&r.head));
    let mut found = match (n.found.base, n.found.head) {
        // What was not compared may have some.
        (Some(0), Some(0)) if !n.incomplete.is_empty() => {
            "The query finds no item in the versions compared".to_string()
        }
        (Some(0), Some(0)) => "The query finds no item in either version".to_string(),
        (Some(b), Some(h)) => format!("The query finds {} {base}, {h} {head}", items(b)),
        (Some(b), None) => format!(
            "The query finds {} {base}, and is not asked {head}",
            items(b)
        ),
        (None, Some(h)) => format!(
            "The query finds {} {head}, and is not asked {base}",
            items(h)
        ),
        (None, None) => "The query was asked in neither version".to_string(),
    };
    if let Some(c) = &n.found.change {
        let of = |n: usize, what: &str, part: usize, name: &str| {
            (n > 0).then(|| match part {
                0 => format!("{n} {what}"),
                p => format!("{n} {what} ({p} {name})"),
            })
        };
        let parts: Vec<String> = [
            of(c.more, "more", c.new, "new"),
            of(c.fewer, "fewer", c.removed, "removed"),
        ]
        .into_iter()
        .flatten()
        .collect();
        match parts.is_empty() {
            true if n.found.head == Some(0) => {}
            true => found.push_str(": the same ones"),
            false => found.push_str(&format!(": {}", parts.join(", "))),
        }
    }
    let mut out = vec![found];
    let l = &n.left_out;
    let named = |parts: Vec<&str>, and: &str| match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} {and} {last}", rest.join(", ")),
        _ => parts.concat(),
    };
    let parts = || l.parts.keys().map(String::as_str).collect::<Vec<_>>();
    match (l.items, l.also) {
        (0, 0) => {}
        (0, also) => out.push(format!(
            "Not shown: {} of {} above, changed too",
            named(parts(), "or"),
            items(also)
        )),
        (n, also) => out.push(format!(
            "Not shown: {} it finds, changed only in {}{}",
            items(n),
            named(parts(), "or"),
            match also {
                0 => String::new(),
                a => format!("; {} above changed there too", items(a)),
            }
        )),
    }
    if !l.of_new.is_empty() {
        let all: Vec<String> = l.of_new.iter().map(|(p, n)| format!("{p} ({n})")).collect();
        out.push(format!("Not shown of new items: {}", all.join(", ")));
    }
    let types = |m: &std::collections::BTreeMap<String, usize>| {
        let all: Vec<String> = m.iter().map(|(t, n)| format!("{n} {t}")).collect();
        all.join(", ")
    };
    let mut rest = Vec::new();
    if !l.types.is_empty() {
        rest.push(format!("{} it does not find", types(&l.types)));
    }
    if !l.not_asked.is_empty() {
        let what = types(&l.not_asked);
        rest.push(format!(
            "{what} changed, of which it is not known whether it finds them"
        ));
    }
    if l.model > 0 {
        let s = if l.model == 1 { "" } else { "s" };
        rest.push(format!("{} change{s} of the model", l.model));
    }
    if !l.projects.is_empty() {
        rest.push(format!(
            "what changed in {}, whose models have nothing it asks for",
            named(l.projects.iter().map(String::as_str).collect(), "and")
        ));
    }
    match rest.is_empty() {
        false => out.push(format!("Not shown: {}", rest.join("; "))),
        true if out.len() == 1 => out.push(NOTHING_ELSE.into()),
        true => {}
    }
    out
}

fn paint(s: &Styles, style: Style, t: &str) -> String {
    if s.color && !t.is_empty() {
        format!("{style}{t}{style:#}")
    } else {
        t.to_string()
    }
}

fn del() -> Style {
    AnsiColor::Red.on_default()
}

fn add() -> Style {
    AnsiColor::Green.on_default()
}

/// `a1b2c3d4 2026-11-02 Summary`, or the version's label.
pub fn version(v: &Version) -> String {
    match &v.commit {
        Some(c) => format!(
            "{} {} {}",
            v.label,
            &c.date[..c.date.len().min(10)],
            c.summary
        ),
        None => v.label.clone(),
    }
}

impl Text for DiffResult {
    fn text(&self, s: &Styles) -> String {
        DiffText {
            layout: Layout::Unified,
            width: 120,
            marks: false,
            styles: s,
        }
        .render(self)
    }
}

/// The line on the files that changed outside of items.
fn outside(r: &DiffResult) -> Option<String> {
    r.outside.as_ref().and_then(|o| o.line())
}

impl DiffText<'_> {
    pub fn render(&self, r: &DiffResult) -> String {
        let s = self.styles;
        let between = format!("{}  →  {}", version(&r.base), version(&r.head));
        if let Some(n) = &r.narrowed {
            return self.narrowed(r, n, &between);
        }
        if !r.differs() {
            return match r.items.first() {
                Some(d) => {
                    let name = d.item.key.as_deref().unwrap_or(&d.item.short_id);
                    match &r.last_change {
                        Some(c) => {
                            let id = &c.id[..c.id.len().min(8)];
                            let command = tyr_core::words!(
                                "tyr diff {} -c {id}",
                                tyr_core::api::name_word(name)
                            );
                            format!(
                                "{name} has no uncommitted changes. It last changed in {id} {} {} ({})\n",
                                &c.date[..c.date.len().min(10)],
                                c.summary,
                                command.text().unwrap_or(tyr_core::shell::NOT_SHOWN)
                            )
                        }
                        None => format!(
                            "{name} did not change from {} to {}.\n",
                            r.base.label, r.head.label
                        ),
                    }
                }
                None => {
                    let mut out = format!(
                        "No item changed from {} to {}.\n",
                        r.base.label, r.head.label
                    );
                    out.extend(outside(r).map(|l| format!("{l}\n")));
                    for n in &r.notes {
                        out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
                    }
                    out
                }
            } + &self.not_kept(r);
        }
        let mut out = format!("{}\n", s.dim(&between));
        if !r.model.is_empty() {
            out.push('\n');
            out.push_str(&crate::render::model_lines(&r.model, s));
        }
        for d in &r.items {
            out.push('\n');
            self.item(&mut out, d, r.head.commit.is_none());
        }
        out.extend(outside(r).map(|l| format!("\n{l}\n")));
        if !r.notes.is_empty() {
            out.push('\n');
        }
        for n in &r.notes {
            out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
        }
        out + &self.not_kept(r)
    }

    /// What a merge did not keep, below the rest; empty when it kept all.
    fn not_kept(&self, r: &DiffResult) -> String {
        let s = self.styles;
        let mut out = String::new();
        for line in r.not_kept.iter().flat_map(|n| &n.lines) {
            let shown = match line.starts_with(' ') {
                true => s.cmd(line),
                false => s.warn(&s.cmd(line)),
            };
            let gap = if out.is_empty() { "\n" } else { "" };
            out.push_str(&format!("{gap}{shown}\n"));
        }
        out
    }

    /// The diff of what a query finds: the query first, and after the items how many it finds
    /// and what is not shown.
    fn narrowed(&self, r: &DiffResult, n: &Narrowed, between: &str) -> String {
        let s = self.styles;
        let mut out = String::new();
        for x in &n.incomplete {
            out.push_str(&format!(
                "{}\n",
                s.warn(&s.cmd(&format!("Incomplete: {x}")))
            ));
        }
        let of = match r.scope.is_empty() {
            true => String::new(),
            false => format!(", in {}", r.scope.join(", ")),
        };
        out.push_str(&format!(
            "{}\nOnly what this query finds in either version{of}: {}\n\n",
            s.dim(between),
            n.query.replace('\n', " ")
        ));
        for d in &r.items {
            self.item(&mut out, d, r.head.commit.is_none());
            out.push('\n');
        }
        if r.items.is_empty() {
            out.push_str("No item to show.\n\n");
        }
        for x in summary(r, n) {
            out.push_str(&format!("{x}\n"));
        }
        for x in &r.notes {
            out.push_str(&format!("{}\n", s.warn(&s.cmd(x))));
        }
        match n.incomplete.as_slice() {
            [] => {}
            [x] => out.push_str(&format!(
                "{}\n",
                s.warn(&s.cmd(&format!("Incomplete: {x}")))
            )),
            all => {
                let last = format!("Incomplete, for the {} reasons at the top", all.len());
                out.push_str(&format!("{}\n", s.warn(&last)));
            }
        }
        out + &self.not_kept(r)
    }

    /// An item's diff as it stands under a commit of the log: its item line indented,
    /// and everything below it behind a gutter, so that every line shows it is part of
    /// that item's change.
    pub fn under_commit(&self, d: &ItemDiff) -> String {
        let inner = DiffText {
            width: self.width.saturating_sub(4),
            ..*self
        };
        let mut body = String::new();
        inner.item(&mut body, d, false);
        let gutter = self.styles.dim("│");
        let mut out = String::new();
        for (i, line) in body.lines().enumerate() {
            let line = if i == 0 {
                format!("  {line}")
            } else {
                format!("  {gutter} {line}")
            };
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    /// The start of a log with diffs: the item or the scope, then the changes not
    /// committed yet under a rule of their own.
    pub fn log_start(&self, start: &LogStart, rule_width: Option<usize>) -> String {
        let s = self.styles;
        let mut out = crate::render::log_since(start, s);
        if let Some(item) = &start.item {
            out.push_str(&crate::render::item_line(item, start, s));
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
        if !start.working_tree_diffs.is_empty() || !start.working_tree_model.is_empty() {
            out.push_str(&format!("\n{}\n", rule(None, rule_width, s)));
            out.push_str(&crate::render::model_lines(&start.working_tree_model, s));
            for d in &start.working_tree_diffs {
                out.push_str(&self.under_commit(d));
            }
        }
        out
    }

    /// One commit of a log with diffs: its rule, then what it changed.
    pub fn log_commit(&self, c: &CommitLog, rule_width: Option<usize>) -> String {
        let s = self.styles;
        let mut out = format!("\n{}\n", rule(Some(&c.commit), rule_width, s));
        out.push_str(&crate::render::model_lines(&c.model, s));
        out.push_str(&crate::render::not_kept_lines(c, s));
        if c.diffs.is_empty() && c.model.is_empty() && c.not_kept.is_none() {
            out.push_str(&format!(
                "  {}\n",
                s.dim("(nothing in the item's fields, links or text changed)")
            ));
        }
        for d in &c.diffs {
            out.push_str(&self.under_commit(d));
        }
        out
    }

    /// `now`: the new version is the working tree, where a command finds what is named.
    fn item(&self, out: &mut String, d: &ItemDiff, now: bool) {
        let s = self.styles;
        let what = match d.change {
            _ if d.in_query == Some(InQuery::Entered) => s.ok("came in "),
            _ if d.in_query == Some(InQuery::Left) => s.err("went out"),
            ItemChange::Added => s.ok("added   "),
            ItemChange::Modified => s.warn("modified"),
            ItemChange::Removed => s.err("removed "),
            ItemChange::Unchanged => s.dim("the same"),
        };
        out.push_str(&format!(
            "{what}  {}{}  {}\n",
            d.item.one_line(s),
            match d.became {
                Some(b) => format!("  {}", s.warn(b.words())),
                None => String::new(),
            },
            s.dim(&format!("{}:{}", d.item.file, d.item.line))
        ));
        if let Some(m) = &d.moved {
            out.push_str(&format!("  moved from {} to {}\n", m.from, m.to));
        }
        if let Some(why) = &d.because {
            let itself = match d.change {
                ItemChange::Unchanged => "not changed itself; ",
                _ => "",
            };
            out.push_str(&format!("  {itself}{why}\n"));
        }
        if d.formatting_only {
            out.push_str("  only the way the item is written changed, not its content\n");
        }
        if let Some(p) = &d.prose {
            let added = d.change == ItemChange::Added;
            out.push_str(&format!("  {}\n", p.describe(added)));
        }
        if let Some(from) = &d.stood_in {
            out.push_str(&format!("  {}\n", from.words(&d.item)));
        }
        if !d.fields.is_empty() {
            out.push_str(&format!("{}\n", s.bold("fields")));
            let one = |v: &str| v.replace('\n', " ⏎ ");
            for f in &d.fields {
                if let Some(t) = f.text(&d.options) {
                    self.long_field(out, f, &t);
                    continue;
                }
                // A multiple field: the values it gained and lost.
                let values = || {
                    f.added
                        .iter()
                        .map(|v| paint(s, add(), &format!("+{v}")))
                        .chain(f.removed.iter().map(|v| paint(s, del(), &format!("-{v}"))))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let line = match (&f.old, &f.new) {
                    _ if (!f.added.is_empty() || !f.removed.is_empty())
                        && (f.old.is_some() == f.new.is_some()) =>
                    {
                        format!("~ {}: {}", f.name, values())
                    }
                    (Some(o), Some(n)) => format!(
                        "~ {}: {} → {}",
                        f.name,
                        paint(s, del(), &one(o)),
                        paint(s, add(), &one(n))
                    ),
                    (None, Some(n)) => paint(s, add(), &format!("+ {}: {}", f.name, one(n))),
                    (Some(o), None) => paint(s, del(), &format!("- {}: {}", f.name, one(o))),
                    // A summary names the field only.
                    (None, None) => format!("~ {}", f.name),
                };
                out.push_str(&format!("{line}\n"));
            }
        }
        if let Some(x) = &d.derived {
            let list = || {
                let of = (d.item.project.as_ref()).map_or(Word::default(), |p| {
                    tyr_core::words!(" --project {}", command_word(p))
                });
                let file = command_word(&d.item.file);
                tyr_core::hint!(": `tyr list {} -t {}{}`", file, x.types.join(","), of)
            };
            let list = if now { list() } else { String::new() };
            out.push_str(&format!("  {}\n", s.cmd(&format!("{}{list}", x.words()))));
        }
        if !d.links.is_empty() {
            out.push_str(&format!("{}\n", s.bold("links")));
            for l in &d.links {
                let (sign, style) = match l.change {
                    LinkChange::Added => ("+", add()),
                    LinkChange::Removed => ("-", del()),
                    LinkChange::Reviewed | LinkChange::Unreviewed => ("~", Style::new()),
                };
                let target = match &l.item {
                    Some(it) => it.one_line(s),
                    None => format!("{} {}", s.id(&l.target), s.dim("(not in the project)")),
                };
                // A found item names its project itself.
                let mut project = match (&l.project, &l.item) {
                    (Some(p), None) => format!("  {}", s.dim(&format!("[{p}]"))),
                    _ => String::new(),
                };
                match l.change {
                    LinkChange::Reviewed => {
                        project.push_str(&format!("  {}", s.dim("(reviewed)")));
                    }
                    LinkChange::Unreviewed => {
                        project.push_str(&format!("  {}", s.warn("(review removed)")));
                    }
                    LinkChange::Added | LinkChange::Removed => {}
                }
                out.push_str(&format!(
                    "{} {target}{project}\n",
                    paint(s, style, &format!("{sign} {} →", l.link_type))
                ));
            }
        }
        if d.text_changed {
            out.push_str(&format!("{}\n", s.bold("text changed")));
        }
        if let Some(t) = &d.text {
            out.push_str(&format!("{}\n", s.bold("text")));
            self.text(out, t);
        }
    }

    /// A long value's change: its name, and below it, indented, its text compared as the
    /// item's text is.
    fn long_field(&self, out: &mut String, f: &FieldDiff, t: &TextDiff) {
        let (sign, style) = match (&f.old, &f.new) {
            (None, _) => ("+", add()),
            (_, None) => ("-", del()),
            _ => ("~", Style::new()),
        };
        let name = format!("{sign} {}:", f.name);
        out.push_str(&format!("{}\n", paint(self.styles, style, &name)));
        let inner = DiffText {
            width: self.width.saturating_sub(2),
            ..*self
        };
        let mut body = String::new();
        inner.text(&mut body, t);
        if self.layout == Layout::Words && same_words(&t.old, &t.new) {
            body = format!("{}\n", self.styles.dim(ONLY_SPACING));
        }
        for line in body.lines() {
            out.push_str(format!("  {line}").trim_end());
            out.push('\n');
        }
    }

    fn text(&self, out: &mut String, t: &TextDiff) {
        match self.layout {
            Layout::Unified => self.unified(out, t),
            Layout::SideBySide => self.side_by_side(out, t),
            Layout::Words => self.words(out, t),
        }
    }

    fn hunk_head(&self, h: &Hunk) -> String {
        self.styles.link(&format!(
            "@@ -{},{} +{},{} @@",
            h.old_start, h.old_len, h.new_start, h.new_len
        ))
    }

    /// A line's text in its colour, the changed words standing out.
    fn line(&self, l: &Line) -> String {
        self.pieces(l.op, &pieces(l))
    }

    fn pieces(&self, op: Op, pieces: &[(bool, String)]) -> String {
        let style = match op {
            Op::Equal => return pieces.iter().map(|p| p.1.as_str()).collect(),
            Op::Delete => del(),
            Op::Insert => add(),
        };
        pieces
            .iter()
            .map(|(changed, t)| {
                let st = if *changed { style.invert() } else { style };
                paint(self.styles, st, t)
            })
            .collect()
    }

    fn unified(&self, out: &mut String, t: &TextDiff) {
        for h in &t.hunks {
            out.push_str(&format!("{}\n", self.hunk_head(h)));
            for l in &h.lines {
                let (sign, style) = match l.op {
                    Op::Equal => (" ", Style::new()),
                    Op::Delete => ("-", del()),
                    Op::Insert => ("+", add()),
                };
                out.push_str(&format!(
                    "{}{}\n",
                    paint(self.styles, style, sign),
                    self.line(l)
                ));
            }
        }
    }

    fn side_by_side(&self, out: &mut String, t: &TextDiff) {
        // Each side: a mark, a blank, and the text.
        let col = (self.width.saturating_sub(3) / 2).max(12);
        let text = col - 2;
        for h in &t.hunks {
            out.push_str(&format!("{}\n", self.hunk_head(h)));
            for (left, right) in rows(&h.lines) {
                let l = left.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
                let r = right.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
                for i in 0..l.len().max(r.len()).max(1) {
                    let cell = |side: Option<&Line>, rows: &[Vec<(bool, String)>], pad: bool| {
                        let Some(line) = side else {
                            return if pad { " ".repeat(col) } else { String::new() };
                        };
                        let row = rows.get(i).map(Vec::as_slice).unwrap_or_default();
                        let used: usize = row.iter().map(|p| columns(&p.1)).sum();
                        let mark = match (line.op, i) {
                            (Op::Delete, 0) => paint(self.styles, del(), "-"),
                            (Op::Insert, 0) => paint(self.styles, add(), "+"),
                            _ => " ".to_string(),
                        };
                        let fill = if pad {
                            " ".repeat(text.saturating_sub(used))
                        } else {
                            String::new()
                        };
                        format!("{mark} {}{fill}", self.pieces(line.op, row))
                    };
                    let line = format!(
                        "{} {} {}",
                        cell(left, &l, true),
                        self.styles.dim("│"),
                        cell(right, &r, false)
                    );
                    out.push_str(line.trim_end());
                    out.push('\n');
                }
            }
        }
    }

    fn words(&self, out: &mut String, t: &TextDiff) {
        let runs = match t.new.trim().is_empty() {
            // All gone: as it was, with its line breaks.
            true => vec![Words {
                op: Op::Delete,
                text: t.old.clone(),
                within: false,
            }],
            false => words(&t.old, &t.new),
        };
        for w in runs {
            let (style, open, close) = match w.op {
                Op::Equal => {
                    out.push_str(&w.text);
                    continue;
                }
                Op::Delete => (del().strikethrough(), "[-", "-]"),
                Op::Insert => (add(), "{+", "+}"),
            };
            // The whitespace after the words stays outside the marks, as what stands before them.
            let text = w.text.trim_start();
            out.push_str(&w.text[..w.text.len() - text.len()]);
            let body = text.trim_end();
            let space = &text[body.len()..];
            if self.marks {
                out.push_str(&format!("{open}{body}{close}{space}"));
            } else if w.op == Op::Delete {
                // Each line in its own colour: a field's lines are indented later.
                for (k, line) in body.split('\n').enumerate() {
                    let words = line.trim_start();
                    out.push_str(if k > 0 { "\n" } else { "" });
                    out.push_str(&line[..line.len() - words.len()]);
                    if !words.is_empty() {
                        out.push_str(&paint(self.styles, style, words));
                    }
                }
                out.push_str(space);
            } else {
                out.push_str(&format!("{}{space}", paint(self.styles, style, body)));
            }
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
}

/// A commit as a rule across the width, the strongest line of a log with diffs:
/// `━━ 7a6c5efe  2026-12-04  Summary  Author ━━━━━`. Without a commit: the changes not
/// committed yet. On a terminal (`width` given) a summary too long for it is cut.
pub fn rule(c: Option<&Commit>, width: Option<usize>, s: &Styles) -> String {
    let Some(c) = c else {
        // Not on a terminal: the rule is at least 80 wide.
        let width = width.unwrap_or(80).max(24);
        let label = "uncommitted changes";
        let fill = width.saturating_sub(label.chars().count() + 4).max(2);
        return format!(
            "{} {} {}",
            s.bold("━━"),
            s.warn(label),
            s.bold(&"━".repeat(fill))
        );
    };
    let id = &c.id[..c.id.len().min(8)];
    let date = &c.date[..c.date.len().min(10)];
    rule_with(
        &[
            (s.id(id), id.chars().count()),
            (s.dim(date), date.chars().count()),
        ],
        &c.summary,
        &[(s.dim(&c.author), c.author.chars().count())],
        width,
        s,
    )
}

/// A rule across the width that heads one part of a longer output (a commit in
/// `log -p`, an item in `show`): `━━ before…  title  after… ━━━━`. The parts before and
/// after keep their length; on a terminal (`width` given) the title is cut to fit, else it
/// is whole and the rule at least 80 wide. Each part is given styled, with its length.
pub fn rule_with(
    before: &[(String, usize)],
    title: &str,
    after: &[(String, usize)],
    width: Option<usize>,
    s: &Styles,
) -> String {
    let (width, cut) = (width.unwrap_or(80).max(24), width.is_some());
    let parts = |p: &[(String, usize)]| p.iter().map(|(_, n)| n + 2).sum::<usize>();
    // "━━ ", the parts with two blanks each, the title, and " ━━" at least.
    let fixed = 3 + parts(before) + parts(after) + 3;
    let title = if cut {
        crate::render::truncate(title, width.saturating_sub(fixed).max(8))
    } else {
        title.to_string()
    };
    let fill = width
        .saturating_sub(fixed - 2 + title.chars().count())
        .max(2);
    let mut out = format!("{} ", s.bold("━━"));
    for (styled, _) in before {
        out.push_str(&format!("{styled}  "));
    }
    out.push_str(&s.bold(&title));
    for (styled, _) in after {
        out.push_str("  ");
        out.push_str(styled);
    }
    out.push_str(&format!(" {}", s.bold(&"━".repeat(fill))));
    out
}

/// The rule that heads an item when `tyr show` shows several: key (or short id), type,
/// title, and the project of an item of another project.
pub fn item_rule(it: &tyr_core::api::ItemSummary, width: Option<usize>, s: &Styles) -> String {
    let name = it.key.clone().unwrap_or_else(|| it.short_id.clone());
    let mut after = Vec::new();
    if let Some(p) = &it.project {
        let t = format!("[{p}]");
        after.push((s.dim(&t), t.chars().count()));
    }
    rule_with(
        &[
            (s.key(&name), name.chars().count()),
            (s.ty(&it.item_type), it.item_type.chars().count()),
        ],
        &it.title,
        &after,
        width,
        s,
    )
}

/// A line as pieces: its marked segments, or the whole line as one unmarked piece.
pub fn pieces(l: &Line) -> Vec<(bool, String)> {
    let tabs = |t: &str| t.replace('\t', "    ");
    if l.segments.is_empty() {
        return vec![(false, tabs(&l.text))];
    }
    l.segments
        .iter()
        .map(|Seg { changed, text }| (*changed, tabs(text)))
        .collect()
}

/// The lines of a hunk in rows of an old and a new line: unchanged lines on both sides,
/// removed lines beside the lines that replaced them.
pub fn rows(lines: &[Line]) -> Vec<(Option<&Line>, Option<&Line>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].op == Op::Equal {
            out.push((Some(&lines[i]), Some(&lines[i])));
            i += 1;
            continue;
        }
        let run = |from: usize, op: Op| {
            lines[from..]
                .iter()
                .take_while(|l| l.op == op)
                .collect::<Vec<_>>()
        };
        let dels = run(i, Op::Delete);
        let adds = run(i + dels.len(), Op::Insert);
        for k in 0..dels.len().max(adds.len()) {
            out.push((dels.get(k).copied(), adds.get(k).copied()));
        }
        i += dels.len() + adds.len();
    }
    out
}

/// The columns `t` takes on a terminal: a wide character two, a combining mark none.
pub fn columns(t: &str) -> usize {
    match t.is_ascii() {
        true => t.len(),
        false => UnicodeWidthStr::width(t),
    }
}

/// How many of `chars` (each with what is said of it) fit in `room` columns, one character
/// at least: a character is never parted from the marks and joined characters after it.
pub fn fitting<T>(chars: &[(T, char)], room: usize) -> usize {
    const JOINER: char = '\u{200d}';
    let mut used = 0;
    let mut at = 0;
    while at < chars.len() {
        let mut end = at + 1;
        while end < chars.len()
            && (chars[end - 1].1 == JOINER
                || !chars[end].1.is_ascii() && chars[end].1.width() == Some(0))
        {
            end += 1;
        }
        used += match end - at {
            1 => chars[at].1.width().unwrap_or(0),
            _ => columns(&chars[at..end].iter().map(|c| c.1).collect::<String>()),
        };
        if used > room && at > 0 {
            return at;
        }
        at = end;
    }
    at
}

/// Pieces wrapped to `width` columns a row, at a blank where there is one.
pub fn wrap(pieces: &[(bool, String)], width: usize) -> Vec<Vec<(bool, String)>> {
    let width = width.max(1);
    let chars: Vec<(bool, char)> = pieces
        .iter()
        .flat_map(|(c, t)| t.chars().map(move |ch| (*c, ch)))
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = start + fitting(&chars[start..], width);
        if end < chars.len() && chars[end].1 != ' ' {
            // Break after the last blank, unless that leaves most of the row empty.
            if let Some(b) = chars[start..end].iter().rposition(|c| c.1 == ' ')
                && fitting(&chars[start..end], width / 2) <= b
            {
                end = start + b + 1;
            }
        }
        let mut row: Vec<(bool, String)> = Vec::new();
        for &(changed, ch) in &chars[start..end] {
            match row.last_mut() {
                Some(p) if p.0 == changed => p.1.push(ch),
                _ => row.push((changed, ch.to_string())),
            }
        }
        out.push(row);
        start = end;
        // The blank a row was broken at is not carried to the next one.
        if start < chars.len() && chars[start].1 == ' ' && end - start == 0 {
            start += 1;
        }
    }
    if out.is_empty() {
        out.push(Vec::new());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::diff::Options;

    /// <tyr-item id="9d5d21d8-6da7-421a-ae50-cd0fccabad00" type="unittest">
    /// Laying a diff out side by side: unchanged lines on both sides, removed lines
    /// beside the lines that replaced them, and long lines wrapped at blanks with their
    /// marked words kept.
    /// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_and_wrapping() {
        let line = |op, text: &str| Line {
            op,
            old_line: None,
            new_line: None,
            text: text.to_string(),
            segments: Vec::new(),
        };
        let lines = [
            line(Op::Equal, "same"),
            line(Op::Delete, "old 1"),
            line(Op::Delete, "old 2"),
            line(Op::Insert, "new 1"),
            line(Op::Equal, "end"),
            line(Op::Insert, "more"),
        ];
        let got: Vec<(Option<&str>, Option<&str>)> = rows(&lines)
            .into_iter()
            .map(|(l, r)| (l.map(|l| l.text.as_str()), r.map(|l| l.text.as_str())))
            .collect();
        assert_eq!(
            got,
            [
                (Some("same"), Some("same")),
                (Some("old 1"), Some("new 1")),
                (Some("old 2"), None),
                (Some("end"), Some("end")),
                (None, Some("more")),
            ]
        );

        let p = [
            (false, "The brake shall ".to_string()),
            (true, "always engage".to_string()),
            (false, " at once".to_string()),
        ];
        let w = wrap(&p, 20);
        let text: Vec<String> = w
            .iter()
            .map(|r| r.iter().map(|p| p.1.as_str()).collect())
            .collect();
        assert_eq!(text, ["The brake shall ", "always engage at ", "once"]);
        assert!(text.iter().all(|t| t.chars().count() <= 20));
        assert_eq!(w[1][0], (true, "always engage".to_string()));
        // A word longer than a row is cut.
        let long = [(false, "x".repeat(25))];
        assert_eq!(wrap(&long, 10).len(), 3);
        assert_eq!(wrap(&[], 10), vec![Vec::new()]);
    }

    /// <tyr-item id="ce740ca7-2d6a-428c-bd5b-67899240d02c" type="unittest">
    /// A log with diffs as text: each commit is a rule across the width with its id,
    /// date, summary and author, its summary cut on a terminal and whole otherwise; the
    /// uncommitted changes have a rule of their own; every line of an item's diff
    /// stands behind a gutter under the item's line. The same kind of rule heads an item
    /// in `show`: key or short id, type, title and project.
    /// <tyr-link type="verifies" target="5dcfb12d-9802-40e9-833c-8d870dc318b7"></tyr-link>
    /// <tyr-link type="verifies" target="344b4723-eb7f-4fd5-9c60-fe31cca90fde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rule_and_gutter() {
        use tyr_core::api::ItemSummary;
        let s = Styles::PLAIN;
        let c = Commit {
            id: "0123456789abcdef".into(),
            author: "Ann".into(),
            date: "2026-12-04T10:00:00+01:00".into(),
            summary: "A summary that goes on for quite a while and then some more".into(),
            committed: String::new(),
        };
        let r = rule(Some(&c), Some(60), &s);
        assert_eq!(r.chars().count(), 60, "{r}");
        assert!(
            r.starts_with("━━ 01234567  2026-12-04  A summary that"),
            "{r}"
        );
        assert!(r.contains("…  Ann ━━"), "{r}");
        let r = rule(Some(&c), Some(120), &s);
        assert_eq!(r.chars().count(), 120);
        assert!(r.contains("and then some more  Ann ━━━"), "{r}");
        // Piped: the whole summary, however long.
        let long = Commit {
            summary: "x".repeat(100),
            ..c.clone()
        };
        let r = rule(Some(&long), None, &s);
        assert!(r.contains(&"x".repeat(100)) && r.ends_with("━━"), "{r}");
        let short = Commit {
            summary: "Short".into(),
            ..c.clone()
        };
        assert_eq!(rule(Some(&short), None, &s).chars().count(), 80);
        // The rule that heads an item in `show`: key, type, title, project.
        let it = tyr_core::api::ItemSummary {
            id: "id".into(),
            short_id: "1a2b3c4d".into(),
            key: Some("REQ-1".into()),
            item_type: "req".into(),
            title: "A title long enough to be cut on a narrow terminal".into(),
            file: "a.md".into(),
            line: 3,
            end_line: 5,
            obsolete: false,
            project: Some("acme/x".into()),
        };
        let r = item_rule(&it, Some(60), &s);
        assert_eq!(r.chars().count(), 60, "{r}");
        assert!(
            r.starts_with("━━ REQ-1  req  A title") && r.contains("…  [acme/x] ━━"),
            "{r}"
        );
        let r = item_rule(&it, None, &s);
        assert!(
            r.contains("narrow terminal  [acme/x] ━━") && r.chars().count() == 80,
            "{r}"
        );
        let no_key = tyr_core::api::ItemSummary {
            key: None,
            project: None,
            ..it
        };
        assert!(item_rule(&no_key, None, &s).starts_with("━━ 1a2b3c4d  req  "));
        let r = rule(None, Some(40), &s);
        assert!(r.starts_with("━━ uncommitted changes ━━"), "{r}");
        assert_eq!(r.chars().count(), 40);

        let d = ItemDiff {
            item: ItemSummary {
                id: "id".into(),
                short_id: "1a2b3c4d".into(),
                key: Some("REQ-1".into()),
                item_type: "req".into(),
                title: "Title".into(),
                file: "a.md".into(),
                line: 3,
                end_line: 5,
                obsolete: false,
                project: None,
            },
            change: ItemChange::Modified,
            became: None,
            moved: None,
            formatting_only: false,
            derived: None,
            in_query: None,
            because: None,
            fields: vec![FieldDiff {
                name: "status".into(),
                old: Some("draft".into()),
                new: Some("approved".into()),
                ..FieldDiff::default()
            }],
            links: Vec::new(),
            text_changed: false,
            prose: None,
            stood_in: None,
            options: Options::default(),
            text: Some(TextDiff {
                old: "one\n".into(),
                new: "two\n".into(),
                hunks: tyr_core::diff::hunks("one\n", "two\n", &Default::default()),
            }),
        };
        let text = DiffText {
            layout: Layout::Unified,
            width: 80,
            marks: true,
            styles: &s,
        };
        let out = text.under_commit(&d);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "  modified  REQ-1 1a2b3c4d req  Title  a.md:3");
        assert_eq!(
            lines[1..],
            [
                "  │ fields",
                "  │ ~ status: draft → approved",
                "  │ text",
                "  │ @@ -1,1 +1,1 @@",
                "  │ -one",
                "  │ +two",
            ]
        );
    }

    /// <tyr-item id="cc1cff4a-7a3f-4a4f-bc81-45ca89d44eb8" type="unittest">
    /// Text is wrapped by the columns a terminal gives it: a wide character takes two, a
    /// combining mark and a joined emoji stay with their character, and a row takes one
    /// character even where it does not fit.
    /// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wrapped_by_columns() {
        let rows = |t: &str, width| -> Vec<String> {
            wrap(&[(false, t.to_string())], width)
                .iter()
                .map(|r| r.iter().map(|p| p.1.as_str()).collect())
                .collect()
        };
        assert_eq!(rows("水泵应停止", 4), ["水泵", "应停", "止"]);
        assert_eq!(rows("水泵", 1), ["水", "泵"]);
        // e and its accent are two characters, one column.
        assert_eq!(
            rows("cafe\u{301}cafe\u{301}", 4),
            ["cafe\u{301}", "cafe\u{301}"]
        );
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(rows(&family.repeat(2), 2), [family, family]);
        assert_eq!(rows("水泵 应停止", 8), ["水泵 ", "应停止"]);
    }

    /// <tyr-item id="347c380f-b240-4ff3-b50f-f82ddbc43b78" type="unittest">
    /// A long field in `tyr diff` stands among the fields, its change below its name,
    /// indented, in the layout asked for; a short one stays on one line. Compared by words,
    /// removed lines stay lines, on a terminal each with its own colour.
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_field_below_its_name() {
        let f = |name: &str, old: Option<&str>, new: &str| FieldDiff {
            name: name.into(),
            old: old.map(str::to_string),
            new: Some(new.into()),
            ..FieldDiff::default()
        };
        let long = "The lamp goes out when the relay opens, within ";
        let d = ItemDiff {
            item: tyr_core::api::ItemSummary {
                id: "id".into(),
                short_id: "1a2b3c4d".into(),
                key: Some("REQ-1".into()),
                item_type: "req".into(),
                title: "Title".into(),
                file: "a.md".into(),
                line: 3,
                end_line: 5,
                obsolete: false,
                project: None,
            },
            change: ItemChange::Modified,
            became: None,
            moved: None,
            formatting_only: false,
            derived: None,
            in_query: None,
            because: None,
            fields: vec![
                f("rule", Some(&format!("{long}2 s")), &format!("{long}3 s")),
                f("why", None, "one\ntwo"),
                f("status", Some("draft"), "approved"),
            ],
            links: Vec::new(),
            text_changed: false,
            prose: None,
            stood_in: None,
            options: Options::default(),
            text: None,
        };
        let s = Styles::PLAIN;
        let show = |layout, width| {
            let mut out = String::new();
            DiffText {
                layout,
                width,
                marks: true,
                styles: &s,
            }
            .item(&mut out, &d, true);
            out.lines().skip(2).map(str::to_string).collect::<Vec<_>>()
        };
        assert_eq!(
            show(Layout::Unified, 80),
            [
                "~ rule:",
                "  @@ -1,1 +1,1 @@",
                &format!("  -{long}2 s"),
                &format!("  +{long}3 s"),
                "+ why:",
                "  @@ -0,0 +1,2 @@",
                "  +one",
                "  +two",
                "~ status: draft → approved",
            ]
        );
        let words = show(Layout::Words, 80);
        let body = |old: &str, new: &str| {
            let mut out = String::new();
            DiffText {
                layout: Layout::Words,
                width: 80,
                marks: true,
                styles: &s,
            }
            .long_field(
                &mut out,
                &f("x", Some(old), new),
                &TextDiff {
                    old: old.into(),
                    new: new.into(),
                    hunks: Vec::new(),
                },
            );
            out
        };
        assert_eq!(body("- a\n- b", ""), "~ x:\n  [-- a\n  - b-]\n");
        assert_eq!(
            body("- a\n- b\n- c", "- c"),
            "~ x:\n  [-- a\n  - b-]\n  - c\n"
        );
        assert_eq!(body("a.\n\nb c.", "a."), "~ x:\n  a.\n\n  [-b c.-]\n");
        assert_eq!(body("a\nb", "a b"), format!("~ x:\n  {ONLY_SPACING}\n"));
        let mut out = String::new();
        let colored = Styles {
            color: true,
            tools: false,
        };
        let t = TextDiff {
            old: "a\n  - b c\n\nd\n".into(),
            new: "a\n".into(),
            hunks: Vec::new(),
        };
        DiffText {
            layout: Layout::Words,
            width: 80,
            marks: false,
            styles: &colored,
        }
        .text(&mut out, &t);
        let gone = |t: &str| paint(&colored, del().strikethrough(), t);
        assert_eq!(out, format!("a\n  {}\n\n{}\n", gone("- b c"), gone("d")));
        assert_eq!(words[1], format!("  {long}[-2-] {{+3+}} s"));
        let side = show(Layout::SideBySide, 120);
        assert!(side.iter().all(|l| columns(l) <= 120), "{side:?}");
        assert!(
            side.iter().any(|l| l.contains("2 s") && l.contains("3 s")),
            "{side:?}"
        );
    }
}
