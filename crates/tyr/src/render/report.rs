//! `tyr report` as Markdown, made to be posted on a code host or archived: the first line
//! is the marker `<!-- tyr-report -->` that a pipeline finds its comment by, each section
//! is folded (`<details>`) with its counts in its summary, and nothing is coloured.

use super::events::qualified;
use super::*;
use std::collections::BTreeMap;
use tyr_core::api::became::Became;
use tyr_core::api::coverage::{may_be_in_line, other_version_line, test_gone_line};
use tyr_core::api::diff::FieldDiff;
use tyr_core::api::events::words::{Doubts, status_counts, without_result_short};
use tyr_core::api::events::{EventRow, Overall, Verdict};
use tyr_core::api::history::Outside;
use tyr_core::api::history::outside::{NAMED, shown_name};
use tyr_core::api::known_gaps;
use tyr_core::api::report::{
    Change, ChangedItem as ReportChanged, CheckVerdict, DecidedChanged, DecidedNow, DiffMarks,
    EventsVerdict, ExternalVersion, Mode, Named, OpenLink, ReportResult, Reviewed, Rows, TraceRow,
    VersionInfo, Words,
};
use tyr_core::api::stamp::ExternalStamp;
use tyr_core::diagnostic::Diagnostic;
use tyr_core::diff::Op;
use tyr_core::vcs::Revision;

/// What an item's status in a run's section stands for, above the tables of the items.
const WHAT_A_PASS_SAYS: &str = "pass: every test linked to it passed. Whether they test all it \
                                says, tyr doesn't know.\n\n";

/// The first line of every report.
pub const MARKER: &str = "<!-- tyr-report -->";

/// Text for a table cell or a line: no line breaks, `|` escaped, no HTML.
pub(super) fn cell(t: &str) -> String {
    let one: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    one.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('|', "\\|")
}

/// The title of an item, plain text, for the same places: read as itself there.
pub(super) fn title(t: &str) -> String {
    tyr_core::formats::title_as_markdown_in_html(t).replace('|', "\\|")
}

/// Text for a line of a list, with code spans: these as they are, the rest without HTML.
fn spans(t: &str) -> String {
    (t.split('`').enumerate())
        .map(|(k, part)| match k % 2 {
            0 => part
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
            _ => format!("`{part}`"),
        })
        .collect()
}

fn code(t: &str) -> String {
    format!("`{}`", t.replace('`', "'"))
}

/// [`code`] in a table's cell, which a `|` would end.
fn code_cell(t: &str) -> String {
    code(t).replace('|', "\\|")
}

/// A folded section: its summary, then its body.
fn section(out: &mut String, summary: &str, body: &str) {
    out.push_str(&format!(
        "<details><summary>{summary}</summary>\n\n{body}\n</details>\n\n"
    ));
}

/// `… and N more`, when a list was cut.
fn more<T>(rows: &Rows<T>) -> String {
    match rows.more() {
        0 => String::new(),
        n => format!("\n… and {n} more: the full report has them all.\n"),
    }
}

fn names(list: &[Named]) -> String {
    list.iter()
        .map(|n| cell(&n.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn named_line(n: &Named) -> String {
    format!("**{}** {}", cell(&n.name), title(&n.title))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", plural(n))
}

fn short(id: &str) -> &str {
    &id[..id.len().min(12)]
}

/// An external project's commit at a version of this one and the version named of it, in
/// Markdown: `` `0427f7fd` (version v2.0) ``. `now` are the projects as they are here, where
/// that is the version: their files may differ from their commit.
fn external_at(e: Option<&ExternalVersion>, now: &[ExternalStamp]) -> String {
    let named = e.and_then(|e| match now.iter().find(|n| n.id == e.id) {
        Some(n) => n.version_words(),
        None => Some(e.version.as_ref()?.words(e.commit.as_deref())),
    });
    let named = named.map(|n| cell(&n));
    match (e.and_then(|e| e.commit.as_deref()), named) {
        (Some(c), Some(n)) => format!("{} ({n})", code(short(c))),
        (Some(c), None) => code(short(c)),
        (None, Some(n)) => format!("(as it is now, {n})"),
        (None, None) => "(as it is now)".to_string(),
    }
}

fn version_line(label: &str, v: &VersionInfo, now: &[ExternalStamp]) -> String {
    let mut parts = vec![cell(&v.rev)];
    if let Some(c) = &v.commit {
        parts.push(format!("commit {}", code(short(c))));
    }
    if let Some(m) = &v.model {
        parts.push(format!(
            "model {} sha256 {}",
            code(&m.file),
            code(short(&m.sha256))
        ));
    }
    for e in &v.externals {
        parts.push(format!("{} at {}", code(&e.id), external_at(Some(e), now)));
    }
    format!("| {label} | {} |\n", parts.join(", "))
}

fn diagnostics(list: &Rows<Diagnostic>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = "| Severity | Code | Item | Place | Message |\n|---|---|---|---|---|\n".to_string();
    for d in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} | {}:{} | {} |\n",
            match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            },
            code(d.code.as_str()),
            d.item.as_deref().map(cell).unwrap_or_default(),
            cell(&d.file),
            d.line,
            cell(&d.message)
        ));
    }
    t + &more(list)
}

fn links(list: &Rows<OpenLink>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = "| Item | Link | Target | State | Why |\n|---|---|---|---|---|\n".to_string();
    for l in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            cell(&l.item),
            cell(&l.link_type),
            cell(&l.target),
            l.state,
            l.reason
        ));
    }
    t + &more(list)
}

/// The head of a table with the columns `heads`.
fn table_head(heads: &[String]) -> String {
    format!(
        "| {} |\n|{}\n",
        heads.join(" | "),
        "---|".repeat(heads.len())
    )
}

/// The cells of the columns that `--field` names, each with its ` |`; empty for a field that the
/// item, or its type, does not have.
fn field_cells(columns: &[String], fields: &BTreeMap<String, String>) -> String {
    (columns.iter())
        .map(|c| {
            let value = fields.get(c).map(|v| cell(v)).unwrap_or_default();
            format!(" {value} |")
        })
        .collect()
}

/// Items with the fields asked for, and how many more there are.
fn field_table(columns: &[String], items: &Rows<Named>) -> String {
    let heads: Vec<String> = (std::iter::once("Item".to_string()))
        .chain(columns.iter().map(|c| cell(c)))
        .collect();
    let mut t = table_head(&heads);
    for n in &items.rows {
        let cells = field_cells(columns, &n.fields);
        t.push_str(&format!("| {} |{cells}\n", named_line(n)));
    }
    t + &more(items)
}

fn trace_rows(head: (&str, &str), rows: &Rows<TraceRow>) -> String {
    if rows.rows.is_empty() {
        return String::new();
    }
    let mut t = format!("| {} | {} |\n|---|---|\n", head.0, head.1);
    for r in &rows.rows {
        t.push_str(&format!(
            "| {} | {} |\n",
            named_line(&r.item),
            r.linked
                .iter()
                .map(|l| cell(l))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    t + &more(rows)
}

/// What stands beside the number of items changed: how many are now obsolete and in force
/// again, and how many have only a review.
fn became(s: &tyr_core::api::report::Since) -> String {
    let of = [
        (s.now_obsolete, Became::NowObsolete),
        (s.in_force, Became::InForce),
    ];
    let of: Vec<String> = (of.into_iter().filter(|(n, _)| *n > 0))
        .map(|(n, b)| format!("{n} {}", b.words()))
        .collect();
    let of = match of.is_empty() {
        true => String::new(),
        false => format!(" ({})", of.join(", ")),
    };
    match s.only_reviewed {
        0 => of,
        n => format!("{of} and {n} with only a review"),
    }
}

fn change_word(c: Change, became: Option<Became>) -> &'static str {
    match c {
        _ if became.is_some() => became.map_or("", Became::words),
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Retired => Became::NowObsolete.words(),
        Change::Removed => "removed",
    }
}

/// A word diff, marked as `marks` says, as a block quote that keeps the text's lines: its
/// Markdown (headings, lists) still renders. A mark never spans a line break.
/// A text change as a quote: changed words marked (`<del>`/`<ins>` or `~~`/`**`) after a
/// line's Markdown prefix (heading, list or quote marker), and a fenced code block with
/// changes as a `diff` block of its old and new lines, where marks would show as text.
fn word_diff(words: &[Words], marks: DiffMarks) -> String {
    // Only `<` escaped: the text's Markdown (a nested `>` quote, `&` entities) stays.
    let html = |t: &str| t.replace('<', "&lt;");
    let md = |b: &str| b.replace('~', "\\~").replace('*', "\\*");
    // A text all new (or all gone) reads better unmarked: the item's line says so.
    let whole = words.iter().all(|w| w.op == words[0].op);
    // The text in lines of pieces; no piece crosses a line.
    let mut lines: Vec<Vec<(Op, &str)>> = vec![Vec::new()];
    for w in words {
        for (k, piece) in w.text.split('\n').enumerate() {
            if k > 0 {
                lines.push(Vec::new());
            }
            if !piece.is_empty() {
                lines.last_mut().expect("a line").push((w.op, piece));
            }
        }
    }
    let side = |l: &[(Op, &str)], left_out: Op| -> String {
        (l.iter().filter(|(o, _)| *o != left_out))
            .map(|(_, t)| *t)
            .collect()
    };
    let changed = |l: &[(Op, &str)]| !whole && l.iter().any(|(o, _)| *o != Op::Equal);
    // An unchanged line as it reads (a text all gone reads as it was).
    let gone = whole && words.first().is_some_and(|w| w.op == Op::Delete);
    let plain = |l: &[(Op, &str)]| side(l, if gone { Op::Insert } else { Op::Delete });
    let mark = |op: Op, piece: &str| -> String {
        let body = piece.trim();
        if body.is_empty() || op == Op::Equal || whole {
            return html(piece);
        }
        let lead = &piece[..piece.len() - piece.trim_start().len()];
        let tail = &piece[piece.trim_end().len()..];
        let body = html(body);
        let marked = match (op, marks) {
            (Op::Delete, DiffMarks::Html) => format!("<del>{body}</del>"),
            (Op::Insert, DiffMarks::Html) => format!("<ins>{body}</ins>"),
            (Op::Delete, DiffMarks::Markdown) => format!("~~{}~~", md(&body)),
            (_, _) => format!("**{}**", md(&body)),
        };
        format!("{lead}{marked}{tail}")
    };
    let mut out = String::new();
    let mut k = 0;
    while k < lines.len() {
        let l = &lines[k];
        let (old, new) = (side(l, Op::Insert), side(l, Op::Delete));
        // A fenced code block: to its closing fence (or the text's end).
        if let Some((c, n)) = fence(&new).or_else(|| fence(&old)) {
            let mut end = k + 1;
            while end < lines.len() {
                let (o, n2) = (side(&lines[end], Op::Insert), side(&lines[end], Op::Delete));
                end += 1;
                if closes(&n2, c, n) || closes(&o, c, n) {
                    break;
                }
            }
            let block = &lines[k..end];
            if block.iter().any(|l| changed(l)) {
                let f = (c as char).to_string().repeat(n);
                out.push_str(&format!("{f}diff\n"));
                let inner = &block[1..block.len() - usize::from(block.len() > 1)];
                for l in inner {
                    let (o, n2) = (side(l, Op::Insert), side(l, Op::Delete));
                    if !changed(l) {
                        out.push_str(&format!(" {n2}\n"));
                        continue;
                    }
                    if l.iter().any(|(op, _)| *op == Op::Delete) {
                        out.push_str(&format!("-{o}\n"));
                    }
                    if l.iter().any(|(op, _)| *op == Op::Insert) {
                        out.push_str(&format!("+{n2}\n"));
                    }
                }
                out.push_str(&format!("{f}\n"));
            } else {
                for l in block {
                    out.push_str(&plain(l));
                    out.push('\n');
                }
            }
            k = end;
            continue;
        }
        if !changed(l) {
            out.push_str(&html(&plain(l)));
            out.push('\n');
            k += 1;
            continue;
        }
        // The line's Markdown prefix, as the new line has it (the old one, when the line
        // is gone), is written before any mark.
        let (basis, left_out) = match new.trim().is_empty() {
            true => (&old, Op::Insert),
            false => (&new, Op::Delete),
        };
        let p = prefix_len(basis);
        out.push_str(&html(&basis[..p]));
        let mut left = p;
        for &(op, piece) in l {
            let mut piece = piece;
            if left > 0 {
                if op == left_out {
                    // The other side's own marker, replaced by this one.
                    if piece.trim().is_empty() || prefix_len(piece) == piece.len() {
                        continue;
                    }
                } else {
                    let n = left.min(piece.len());
                    piece = &piece[n..];
                    left -= n;
                }
            }
            if !piece.is_empty() {
                out.push_str(&mark(op, piece));
            }
        }
        out.push('\n');
        k += 1;
    }
    (out.trim_end().lines())
        .map(|l| match l.trim_end() {
            "" => ">\n".to_string(),
            l => format!("> {l}\n"),
        })
        .collect()
}

/// A fence opening a code block in `line`: its character and length.
fn fence(line: &str) -> Option<(u8, usize)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = *t.as_bytes().first()?;
    let n = t.bytes().take_while(|&b| b == c).count();
    // Code in a line of text (```` ```a``` ````) is no fence.
    let code = c == b'`' && t[n..].contains('`');
    (matches!(c, b'`' | b'~') && n >= 3 && !code).then_some((c, n))
}

/// `line` closes a code block opened by `n` of `c`.
fn closes(line: &str, c: u8, n: usize) -> bool {
    let t = line.trim();
    t.len() >= n && t.bytes().all(|b| b == c)
}

/// The length of `line`'s Markdown prefix: indent, quote markers, then a heading's `#`s,
/// a list marker (`-`, `*`, `+`, `1.`, `1)`) with its task box, each with its spaces.
fn prefix_len(line: &str) -> usize {
    let b = line.as_bytes();
    let spaces = |mut i: usize| {
        while i < b.len() && matches!(b[i], b' ' | b'\t') {
            i += 1;
        }
        i
    };
    let spaced = |i: usize| i < b.len() && matches!(b[i], b' ' | b'\t');
    let mut i = spaces(0);
    while i < b.len() && b[i] == b'>' {
        i = spaces(i + 1);
    }
    let hashes = b[i..].iter().take_while(|&&c| c == b'#').count();
    if (1..=6).contains(&hashes) && spaced(i + hashes) {
        return spaces(i + hashes);
    }
    let start = i;
    if i < b.len() && matches!(b[i], b'-' | b'*' | b'+') && spaced(i + 1) {
        i = spaces(i + 1);
    } else {
        let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        let j = i + digits;
        if (1..=9).contains(&digits) && j < b.len() && matches!(b[j], b'.' | b')') && spaced(j + 1)
        {
            i = spaces(j + 1);
        }
    }
    let boxed = i > start
        && b.len() >= i + 3
        && b[i] == b'['
        && matches!(b[i + 1], b' ' | b'x' | b'X')
        && b[i + 2] == b']'
        && (b.len() == i + 3 || spaced(i + 3));
    if boxed {
        i = spaces(i + 3);
    }
    i
}

/// A changed field, in the list of changes: old and new value, or for a multiple field the
/// values gained and lost.
pub(super) fn field_line(f: &FieldDiff, marks: DiffMarks) -> String {
    // A long value is compared by words, as the text is.
    if f.is_long() {
        return long_field(f, marks);
    }
    let v = |v: &Option<String>| v.as_deref().map_or("(none)".to_string(), code);
    if f.added.is_empty() && f.removed.is_empty() {
        return format!("- {}: {} → {}\n", code(&f.name), v(&f.old), v(&f.new));
    }
    let list = |l: &[String]| l.iter().map(|x| code(x)).collect::<Vec<_>>().join(", ");
    let mut parts = Vec::new();
    if !f.added.is_empty() {
        parts.push(format!("+ {}", list(&f.added)));
    }
    if !f.removed.is_empty() {
        parts.push(format!("− {}", list(&f.removed)));
    }
    format!("- {}: {}\n", code(&f.name), parts.join("; "))
}

/// A long value's change as a word diff below its name, in the list of changes.
fn long_field(f: &FieldDiff, marks: DiffMarks) -> String {
    use crate::difftext::{ONLY_SPACING, same_words};
    let shown = |v: &Option<String>| match (v.as_deref().unwrap_or(""), f.markdown) {
        (v, true) => v.to_string(),
        (v, false) => as_written(v),
    };
    let (old, new) = (shown(&f.old), shown(&f.new));
    let (words, said) = match (&f.old, &f.new) {
        (None, _) => (tyr_core::diff::words("", &new), " added"),
        // All gone: as it was, with its line breaks.
        (_, None) => (tyr_core::diff::words("", &old), " removed"),
        (Some(o), Some(n)) if same_words(o, n) => {
            return format!("- {}: {ONLY_SPACING}\n", code(&f.name));
        }
        _ => (tyr_core::diff::words(&old, &new), ""),
    };
    let mut out = format!("- {}{said}:\n\n", code(&f.name));
    let quote = quoted(words, marks);
    // As written: each line on its own.
    let end = if f.markdown { "\n" } else { "  \n" };
    out.extend(quote.lines().map(|l| format!("  {l}{end}")));
    out.truncate(out.trim_end().len());
    out.push('\n');
    out.push('\n');
    out
}

/// Two texts compared by words, as [`word_diff`] writes them; one all new or all gone unmarked.
pub(super) fn marked(old: &str, new: &str, marks: DiffMarks) -> String {
    quoted(tyr_core::diff::words(old, new), marks)
}

fn quoted(words: Vec<tyr_core::diff::Words>, marks: DiffMarks) -> String {
    let words: Vec<Words> = (words.into_iter())
        .map(|w| Words {
            op: w.op,
            text: w.text,
        })
        .collect();
    word_diff(&words, marks)
}

/// A value that is not Markdown, so that Markdown shows it as written: what would format it
/// as character references (`<` is one already in [`word_diff`]).
fn as_written(v: &str) -> String {
    let line = |l: &str| {
        let indent = l.len() - l.trim_start().len();
        let text = &l[indent..];
        let mut out = "&#160;".repeat(l[..indent].chars().count());
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let mut before = ' ';
        for (k, c) in text.chars().enumerate() {
            let after = text.chars().nth(k + 1).unwrap_or(' ');
            let special = match c {
                '*' | '`' | '[' | ']' | '~' | '|' | '\\' | '&' => true,
                // Inside a name it formats nothing.
                '_' => !(before.is_alphanumeric() && after.is_alphanumeric()),
                '#' | '>' | '-' | '+' | '=' => k == 0,
                '.' | ')' => k == digits && k > 0,
                _ => false,
            };
            match special {
                true => out.push_str(&format!("&#{};", c as u32)),
                false => out.push(c),
            }
            before = c;
        }
        out
    };
    v.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn changed_item(c: &ReportChanged, marks: DiffMarks) -> String {
    let it = &c.item;
    let name = qualified(it);
    // A document is named by its path: its place says no more.
    let document = it.item_type == tyr_core::model::DOC_TYPE;
    let mut t = if document {
        format!(
            "#### {} {} (document, {})\n\n",
            cell(&name),
            title(&it.title),
            change_word(c.change, c.became)
        )
    } else {
        format!(
            "#### {} {} ({}, {}{}:{})\n\n",
            cell(&name),
            title(&it.title),
            change_word(c.change, c.became),
            it.project
                .as_ref()
                .map_or(String::new(), |p| format!("[{}] ", cell(p))),
            cell(&it.file),
            it.line
        )
    };
    if let Some(m) = &c.moved {
        t.push_str(&format!("- moved from {}\n", code(&m.from)));
    }
    if c.formatting_only {
        t.push_str("- only the way it is written changed\n");
    }
    if let Some(p) = &c.prose {
        t.push_str(&format!("- {}\n", p.describe(c.change == Change::Added)));
    }
    for f in &c.fields {
        t.push_str(&field_line(f, marks));
    }
    if let Some(d) = &c.derived {
        let fields: Vec<String> = d.fields.iter().map(|f| code(f)).collect();
        t.push_str(&format!(
            "- changes {} of {}\n",
            fields.join(", "),
            count(d.items, "item")
        ));
    }
    for l in &c.links {
        let target = (l.item.as_ref()).map_or_else(
            || tyr_core::scan::short_id(&l.target).to_string(),
            |i| i.name(),
        );
        let sign = match l.change {
            tyr_core::api::diff::LinkChange::Added => "link added",
            tyr_core::api::diff::LinkChange::Removed => "link removed",
            tyr_core::api::diff::LinkChange::Reviewed => "link reviewed",
            tyr_core::api::diff::LinkChange::Unreviewed => "review removed",
        };
        t.push_str(&format!(
            "- {sign}: {} → {}\n",
            code(&l.link_type),
            cell(&target)
        ));
    }
    if let Some(tc) = &c.text {
        match &tc.command {
            Some(cmd) => t.push_str(&format!(
                "- text changed: {} removed, {} added; see {}\n",
                count(tc.removed, "word"),
                count(tc.added, "word"),
                code(cmd)
            )),
            None => {
                if t.ends_with(")\n\n") {
                    t.push_str(&word_diff(&tc.words, marks));
                } else {
                    t.push_str(&format!("\n{}", word_diff(&tc.words, marks)));
                }
            }
        }
    }
    t
}

/// Whether a project's files are those of its commit.
fn state(r: &Revision) -> String {
    let state = match r.dirty {
        true => "uncommitted changes",
        false => "clean",
    };
    format!("{state}{}", super::stamp::left_out(r))
}

/// `(2 errors, 1 warning)`.
fn problems(errors: usize, warnings: usize) -> String {
    format!(
        "({}, {})",
        count(errors, "error"),
        count(warnings, "warning")
    )
}

/// The check's verdict, in the words of the report's first and last line.
fn check_said(c: &CheckVerdict) -> String {
    let word = if c.ok { Overall::Ok } else { Overall::Failed }.word();
    format!(
        "{word} ({}, {}{})",
        count(c.errors, "error"),
        count(c.warnings, "warning"),
        beside_problems(c)
    )
}

/// What stands beside the check's errors and warnings and is neither.
fn beside_problems(c: &CheckVerdict) -> String {
    let known = match c.known_gaps {
        0 => String::new(),
        n => format!(", {}", known_gaps::counted(n)),
    };
    known + &super::check::only_strict(c.only_strict)
}

/// `, 2 accepted`: what a change put on the list of known gaps, beside what it closed; nothing
/// for none.
fn accepted(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} accepted"),
    }
}

/// `, 1 no longer asked for`: what is gone and nobody repaired, beside what a change closed.
fn not_asked(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} no longer asked for"),
    }
}

/// `rows` by why they are gone, each reason where its first row is.
fn by_reason<T>(rows: &[T], reason: fn(&T) -> &String) -> Vec<(&str, Vec<&T>)> {
    let mut out: Vec<(&str, Vec<&T>)> = Vec::new();
    for r in rows {
        match out.iter_mut().find(|(why, _)| *why == reason(r)) {
            Some((_, of)) => of.push(r),
            None => out.push((reason(r), vec![r])),
        }
    }
    out
}

/// How many items are decided, in the report's first line: at most three of the fields counted.
fn decided_said(all: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut said = cell(&all[..all.len().min(SHOWN)].join(", "));
    if all.len() > SHOWN {
        said.push_str(&format!(" and {} more", all.len() - SHOWN));
    }
    said
}

/// The run's verdict, in the words of the report's first line and, but for a run without
/// events, its last.
fn events_said(e: &EventsVerdict) -> String {
    let problems = problems(e.errors, e.warnings);
    if e.events > 0 || e.errors > 0 {
        return format!("{} {problems}", e.overall.word());
    }
    // What was found says it all, but for a warning.
    let mut said = format!("none found in {}", count(e.files, "file"));
    if e.overall == Overall::Failed {
        said = format!("{}: {said}", e.overall.word());
    }
    if e.warnings > 0 {
        said.push_str(&format!(" {problems}"));
    }
    said
}

/// The paths a report is limited to, before its verdict: at most three, all are in the
/// manifest. Nothing for a report of the whole project.
fn only_said(scope: &[String]) -> String {
    const SHOWN: usize = 3;
    if scope.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = scope.iter().take(SHOWN).map(|p| code(p)).collect();
    let more = match scope.len().saturating_sub(SHOWN) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("**Only** {}{more} · ", shown.join(", "))
}

/// The report's last line: the check's verdict, and with a run's events the worst of both,
/// then each.
fn last_line(c: &CheckVerdict, events: Option<&EventsVerdict>) -> String {
    let check = if c.ok { Overall::Ok } else { Overall::Failed };
    let Some(e) = events else {
        return format!(
            "{}: {}, {}{}\n",
            check.word(),
            count(c.errors, "error"),
            count(c.warnings, "warning"),
            beside_problems(c)
        );
    };
    let strict = if c.strict { " --strict" } else { "" };
    let run = match e.overall {
        Overall::NoEvents => events_said(e).replacen("none found", "no events", 1),
        _ => format!("events{strict} {}", events_said(e)),
    };
    format!(
        "{}: check{strict} {}; {run}\n",
        check.min(e.overall).word(),
        check_said(c)
    )
}

impl Text for ReportResult {
    fn text(&self, _s: &Styles) -> String {
        let mut out = format!("{MARKER}\n");
        out.push_str(match self.mode {
            Mode::Baseline => "# tyr report: baseline\n\n",
            Mode::Change => "# tyr report: change\n\n",
        });
        if let Some(v) = &self.verdict {
            let c = &v.check;
            out.push_str(&only_said(&self.scope));
            out.push_str(&format!(
                "**Check{}:** {} · **Coverage:** {} of {} met, {}{}",
                if c.strict { " --strict" } else { "" },
                check_said(c),
                v.coverage.met,
                count(v.coverage.rules, "rule"),
                count(v.coverage.gaps, "missing link"),
                known_gaps::of_missing(v.coverage.gaps, v.coverage.known_gaps)
            ));
            if v.coverage.no_items > 0 {
                out.push_str(&format!(
                    ", {} with no items yet",
                    count(v.coverage.no_items, "rule")
                ));
            }
            if v.coverage.none_needed > 0 {
                out.push_str(&format!(
                    ", {} no item needs",
                    count(v.coverage.none_needed, "rule")
                ));
            }
            if v.coverage.excepted > 0 {
                out.push_str(&format!(
                    ", {} excepted",
                    count(v.coverage.excepted, "item")
                ));
            }
            if v.coverage.not_checked > 0 {
                out.push_str(&format!(
                    ", {} not checked",
                    count(v.coverage.not_checked, "rule")
                ));
            }
            for line in v.coverage.doubts.lines() {
                out.push_str(&format!(", **{}**", cell(&line)));
            }
            if !v.decided.is_empty() {
                out.push_str(&format!(" · **Decided:** {}", decided_said(&v.decided)));
            }
            if let (Some(sus), Some(un)) = (v.suspect, v.unreviewed) {
                out.push_str(&format!(
                    " · **Review:** {} suspect, {} unreviewed",
                    count(sus, "link"),
                    un
                ));
            }
            if v.events_not_given {
                out.push_str(" · **Events:** none given");
            }
            if let Some(e) = &v.events {
                let made = (e.made.as_ref()).map_or(String::new(), |m| format!(", {m}"));
                out.push_str(&format!(
                    " · **Events{}:** {}{made}",
                    if c.strict { " --strict" } else { "" },
                    events_said(e)
                ));
                for t in &e.types {
                    let outcomes: Vec<String> = (t.outcomes.iter())
                        .map(|(v, n)| format!("{n} {}", v.word()))
                        .collect();
                    let mut parts = vec![match outcomes.is_empty() {
                        true => count(t.targets, "target"),
                        false => outcomes.join(", "),
                    }];
                    if let Some(none) = without_result_short(t) {
                        parts[0].push_str(&format!(", {none}"));
                    }
                    for (link, per) in &t.through {
                        let st: Vec<String> = (status_counts(per, Doubts::of(t, link)).into_iter())
                            .map(|(_, said)| said)
                            .collect();
                        let st = match st.is_empty() {
                            true => "none".to_string(),
                            false => st.join(", "),
                        };
                        parts.push(format!("through {link}: {st}"));
                    }
                    out.push_str(&format!(" · **{}:** {}", cell(&t.label), parts.join("; ")));
                }
            }
            out.push_str("\n\n");
            if let Some(e) = &v.events
                && (!e.open.is_empty() || e.without_events.is_some() || !e.untested.is_empty())
            {
                let listed = |t: &tyr_core::api::events::TypeSection| {
                    !t.targets.is_empty() || t.through.iter().any(|x| !x.items.is_empty())
                };
                let below = (self.events.iter()).any(|e| e.types.iter().any(listed));
                out.push_str("**The run in short:**\n\n");
                out.push_str(&super::events::open_markdown(&e.open, below, cell, title));
                for line in e.without_events.iter().chain(&e.untested) {
                    out.push_str(&format!("- {}\n", cell(line)));
                }
                out.push('\n');
            }
            if let Some(ch) = &v.change {
                let mut parts = Vec::new();
                if ch.compared {
                    parts.push(format!(
                        "findings {} introduced, {} closed{}{}",
                        ch.findings_introduced,
                        ch.findings_closed,
                        not_asked(ch.findings_no_longer_asked),
                        accepted(ch.findings_accepted)
                    ));
                    parts.push(format!(
                        "gaps {} introduced, {} closed{}{}",
                        ch.gaps_introduced,
                        ch.gaps_closed,
                        not_asked(ch.gaps_no_longer_asked),
                        accepted(ch.gaps_accepted)
                    ));
                } else {
                    parts.push("findings and gaps not compared".to_string());
                }
                parts.push(format!("{} made suspect", count(ch.made_suspect, "link")));
                let after: Vec<String> = (ch.reviews_after.iter())
                    .map(|(after, n)| after.count(*n))
                    .collect();
                parts.push(format!(
                    "{} done{}",
                    count(ch.reviews_done, "review"),
                    match after.is_empty() {
                        true => String::new(),
                        false => format!(" ({})", after.join(", ")),
                    }
                ));
                if ch.reviews_removed > 0 {
                    parts.push(format!(
                        "**{} removed**",
                        count(ch.reviews_removed, "review")
                    ));
                }
                if ch.model_changed {
                    parts.push("**the model changed**".to_string());
                }
                if ch.inputs_changed {
                    parts.push("**inputs changed**".to_string());
                }
                if !ch.inputs_unknown.is_empty() {
                    let of: Vec<String> = ch.inputs_unknown.iter().map(|id| code(id)).collect();
                    parts.push(format!("**not known: what changed in {}**", of.join(", ")));
                }
                out.push_str(&format!("**The change:** {}\n\n", parts.join(" · ")));
                // Said too when nothing did: silence would read as if nobody had looked.
                let none = match self.scope.is_empty() {
                    true => "none in the project's folder",
                    false => "none under the paths given",
                };
                let outside = (ch.outside.as_ref()).map_or(none.into(), |o| o.words_as(code));
                out.push_str(&format!("**Outside of items:** {outside}\n\n"));
                for d in ch.decided.iter().filter(|d| !d.all_the_same()) {
                    out.push_str(&format!(
                        "**Decided at {}:** {} {}\n\n",
                        at_base(self.base.as_ref()),
                        cell(&d.item_type),
                        cell(&d.words())
                    ));
                }
                if ch.reviews_kept > 0 {
                    let more = match ch.reviews_kept > ch.first_kept.len() {
                        true => ", …",
                        false => "",
                    };
                    out.push_str(&format!(
                        "{}: {}{more}\n\n",
                        kept_line(ch.reviews_kept, self.base.as_ref()),
                        cell(&ch.first_kept.join(", "))
                    ));
                }
            }
        }
        // The manifest, always.
        let m = &self.manifest;
        let mut t = "| | |\n|---|---|\n".to_string();
        t.push_str(&format!(
            "| tyr | {}{} |\n",
            cell(&m.tyr),
            m.build
                .as_deref()
                .map_or(String::new(), |b| format!(" ({})", code(short(b))))
        ));
        t.push_str(&format!(
            "| model | {} sha256 {} |\n",
            code(&m.model.file),
            code(&m.model.sha256)
        ));
        if let Some(g) = &m.known_gaps {
            t.push_str(&format!(
                "| known gaps | {} {} |\n",
                code(&g.file),
                match g.sha256.is_empty() {
                    true => "cannot be read".to_string(),
                    false => format!("sha256 {}", code(&g.sha256)),
                }
            ));
        }
        if let Some(r) = &m.vcs {
            t.push_str(&format!(
                "| commit | {} |\n",
                match &r.commit {
                    Some(c) => format!("{} ({})", code(c), state(r)),
                    None => "no commit yet".to_string(),
                }
            ));
        }
        if let Some(p) = &m.problem {
            t.push_str(&format!("| version control | {} |\n", cell(p)));
        }
        t.push_str(&format!(
            "| options | {} |\n",
            match self.options.is_empty() {
                true => "none".to_string(),
                false => code_cell(&self.options.join(" ")),
            }
        ));
        for f in &m.event_files {
            t.push_str(&format!(
                "| events | {} sha256 {} |\n",
                code_cell(&f.file),
                code(&f.sha256)
            ));
        }
        for e in &m.externals {
            let mut about = Vec::new();
            if let Some(md) = &e.model {
                about.push(format!("model sha256 {}", code(short(&md.sha256))));
            }
            if let Some(r) = &e.vcs {
                about.push(match &r.commit {
                    Some(c) => format!("commit {} ({})", code(short(c)), state(r)),
                    None => "no commit yet".to_string(),
                });
            }
            about.extend(e.version_words().map(|v| cell(&v)));
            about.extend(e.problem.as_deref().map(cell));
            t.push_str(&format!(
                "| external {} | {} |\n",
                code(&e.id),
                about.join(", ")
            ));
        }
        if let Some(b) = &self.base {
            let label = match self.mode {
                Mode::Baseline => "since",
                Mode::Change => "base",
            };
            t.push_str(&version_line(label, b, &[]));
        }
        if let Some(h) = &self.head {
            let now = match h.rev == "working tree" {
                true => &m.externals[..],
                false => &[],
            };
            t.push_str(&version_line("head", h, now));
        }
        if !self.scope.is_empty() {
            t.push_str(&format!(
                "| scope | {} |\n",
                self.scope
                    .iter()
                    .map(|p| code(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        section(&mut out, "Manifest", &t);

        if let Some(items) = &self.items {
            let cols: Vec<String> = (items.rows.iter())
                .flat_map(|i| i.fields.keys().cloned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut t = String::new();
            for row in &self.decided {
                t.push_str(&format!("- **Decided:** {}\n", cell(row)));
            }
            if !self.decided.is_empty() {
                t.push('\n');
            }
            if !items.rows.is_empty() {
                t.push_str("| Item | Type | Title |");
                for c in &cols {
                    t.push_str(&format!(" {} |", cell(c)));
                }
                t.push_str(" Place | Hash |\n|---|---|---|");
                t.push_str(&"---|".repeat(cols.len()));
                t.push_str("---|---|\n");
                for i in &items.rows {
                    let name = &i.name;
                    t.push_str(&format!(
                        "| {}{} | {} | {} |",
                        cell(name),
                        if i.obsolete { " (obsolete)" } else { "" },
                        cell(&i.item_type),
                        title(&i.title)
                    ));
                    for c in &cols {
                        t.push_str(&format!(
                            " {} |",
                            i.fields.get(c).map(|v| cell(v)).unwrap_or_default()
                        ));
                    }
                    t.push_str(&format!(
                        " {}:{} | {} |\n",
                        cell(&i.file),
                        i.line,
                        code(&i.hash)
                    ));
                }
                t.push_str(&more(items));
            }
            section(&mut out, &format!("Items ({})", items.count), &t);
        }
        if let Some(rules) = &self.trace {
            let gaps: usize = rules.iter().map(|r| r.gaps.count).sum();
            let mut t = String::new();
            for r in rules {
                t.push_str(&format!(
                    "### {}\n\n{} of {} linked{}\n\n",
                    cell(&r.sentence),
                    r.covered,
                    r.total,
                    if r.severity == Severity::Warning {
                        " (a warning rule)"
                    } else {
                        ""
                    }
                ));
                if !r.gaps.rows.is_empty() {
                    t.push_str(&format!("**Missing ({}):**", r.gaps.count));
                    t.push_str(&match self.columns.is_empty() {
                        true => format!(" {}{}\n\n", names(&r.gaps.rows), more(&r.gaps).trim_end()),
                        false => format!("\n\n{}\n", field_table(&self.columns, &r.gaps)),
                    });
                }
                for k in &r.known_gaps {
                    t.push_str(&format!(
                        "**{}:** {}",
                        cell(&known_gaps::counted(k.items.count)),
                        cell(&k.reason)
                    ));
                    if !k.items.rows.is_empty() {
                        t.push_str(&match self.columns.is_empty() {
                            true => {
                                let more = more_inline(&k.items);
                                format!("\\\n{}{more}", names(&k.items.rows))
                            }
                            false => format!("\n\n{}", field_table(&self.columns, &k.items)),
                        });
                    }
                    t.push_str("\n\n");
                }
                if let Some(line) = test_gone_line(r.test_gone.count, &[]) {
                    let names = match r.test_gone.rows.is_empty() {
                        true => String::new(),
                        false => format!(
                            ": {}{}",
                            names(&r.test_gone.rows),
                            more_inline(&r.test_gone)
                        ),
                    };
                    t.push_str(&format!("**{}**{names}\n\n", cell(&line)));
                }
                if r.copies.count > 0 {
                    t.push_str(&format!(
                        "**Not counted, with the id of another item ({}):** {}{}\n\n",
                        r.copies.count,
                        names(&r.copies.rows),
                        more_inline(&r.copies)
                    ));
                }
                let other_version = other_version_line(&r.other_version);
                for line in may_be_in_line(&r.may_be_in)
                    .into_iter()
                    .chain(other_version)
                {
                    t.push_str(&format!("{}\n\n", cell(&line)));
                }
                if r.unchecked.count > 0 {
                    t.push_str(&format!(
                        "**Not checked ({}):** {}\n\n",
                        r.unchecked.count,
                        names(&r.unchecked.rows)
                    ));
                }
                for (k, x) in r.not_needed.iter().enumerate() {
                    let listed = |rows: &Rows<Named>| match rows.rows.is_empty() {
                        true => rows.count.to_string(),
                        false => format!("{}{}", names(&rows.rows), more_inline(rows)),
                    };
                    t.push_str(&format!(
                        "**Not needed ({}) by {}**, items {}: {}",
                        tyr_core::api::events::letter(k),
                        count(x.excepted.count, "item"),
                        code(&tyr_core::model::query_line(&x.items)),
                        cell(&x.reason),
                    ));
                    if !x.excepted.rows.is_empty() {
                        t.push_str(&format!("\\\n{}", listed(&x.excepted)));
                    }
                    if x.linked.count > 0 {
                        t.push_str(&format!(
                            "\\\nWith the link all the same: {}",
                            listed(&x.linked)
                        ));
                    }
                    t.push_str("\n\n");
                }
                // An outgoing rule's subjects link to the items they need.
                let outgoing = r.rule.contains('→');
                let (subjects, others) = match outgoing {
                    true => ("Links to", "Linked from"),
                    false => ("Linked from", "Links to"),
                };
                for (head, rows) in [
                    (("Item", subjects), &r.subjects),
                    (("Item", others), &r.others),
                ] {
                    let table = trace_rows(head, rows);
                    if !table.is_empty() {
                        t.push_str(&table);
                        t.push('\n');
                    }
                }
            }
            section(
                &mut out,
                &format!(
                    "Trace ({}, {})",
                    count(rules.len(), "rule"),
                    count(gaps, "gap")
                ),
                &t,
            );
        }
        if let Some(o) = &self.open {
            let mut t = String::new();
            let known: usize = o.known_gaps.iter().map(|g| g.items.count).sum();
            if o.findings.count == 0 && o.links.count == 0 && known == 0 {
                t.push_str("none open\n");
            }
            t.push_str(&diagnostics(&o.findings));
            if !o.links.rows.is_empty() {
                t.push('\n');
                t.push_str(&links(&o.links));
            }
            for g in &o.known_gaps {
                t.push_str(&format!(
                    "\n**{} without {}:** {}\n",
                    known_gaps::counted(g.items.count),
                    code(&g.missing),
                    cell(&g.reason)
                ));
                if !g.items.rows.is_empty() {
                    t.push_str(&match self.columns.is_empty() {
                        true => {
                            let more = more_inline(&g.items);
                            format!("\n{}{more}\n", names(&g.items.rows))
                        }
                        false => format!("\n{}", field_table(&self.columns, &g.items)),
                    });
                }
            }
            section(
                &mut out,
                &format!(
                    "Open ({}, {} to review{})",
                    count(o.findings.count, "finding"),
                    count(o.links.count, "link"),
                    match known {
                        0 => String::new(),
                        n => format!(", {}", known_gaps::counted(n)),
                    }
                ),
                &t,
            );
        }
        if let Some(l) = &self.reviewed {
            section(
                &mut out,
                &format!("Reviewed links ({})", l.count),
                &reviewed(l),
            );
        }
        if let Some(e) = &self.events {
            events_sections(&mut out, e, &self.columns);
        }
        if let Some(s) = &self.since {
            let mut t = String::new();
            if !s.changed.rows.is_empty() {
                t.push_str("| Item | Change | What | Place |\n|---|---|---|---|\n");
                for c in &s.changed.rows {
                    t.push_str(&format!(
                        "| {} {} | {} | {} | {}{}:{} |\n",
                        cell(&qualified(&c.item)),
                        title(&c.item.title),
                        change_word(c.change, c.became),
                        cell(&c.words()),
                        c.item
                            .project
                            .as_ref()
                            .map_or(String::new(), |p| format!("[{}] ", cell(p))),
                        cell(&c.item.file),
                        c.item.line
                    ));
                }
                t.push_str(&more(&s.changed));
            }
            t.push_str(&test_code(s.test_code_changed.as_ref()));
            t.push_str(&outside(s.outside.as_ref()));
            t.push_str(&affected_text(&s.affected, s.upstream.as_ref()));
            t.push_str(&model_text(&s.model));
            section(
                &mut out,
                &format!(
                    "Since {} ({} changed{}, {} affected{}{})",
                    self.base.as_ref().map_or("", |b| b.rev.as_str()),
                    count(s.changed.count - s.only_reviewed, "item"),
                    became(s),
                    s.affected.count,
                    also_changed(s.also_changed),
                    if s.model.changed {
                        ", the model changed"
                    } else {
                        ""
                    }
                ),
                &t,
            );
        }
        if let Some(c) = &self.changed {
            let mut t = String::new();
            for i in &c.rows {
                t.push_str(&changed_item(i, self.marks));
                t.push('\n');
            }
            t.push_str(&more(c));
            t.push_str(&test_code(self.test_code_changed.as_ref()));
            t.push_str(&outside(self.outside.as_ref()));
            let reviewed = match self.only_reviewed {
                0 => String::new(),
                n => format!(", and {n} with only a review"),
            };
            section(
                &mut out,
                &format!("Changed items ({}{reviewed})", c.count),
                &t,
            );
        }
        if let Some(r) = &self.decided_changed {
            let base = at_base(self.base.as_ref());
            section(
                &mut out,
                &format!("Decided at {base}, and not the same now ({})", r.count),
                &decided_changed(r),
            );
        }
        if let Some(i) = &self.impact {
            let mut t = affected_text(&i.affected, i.upstream.as_ref());
            if !i.made_suspect.rows.is_empty() {
                t.push_str("\n**Links made suspect:**\n\n");
                t.push_str(&links(&i.made_suspect));
            }
            section(
                &mut out,
                &format!(
                    "Impact ({} affected{}, {} made suspect)",
                    count(i.affected.count, "item"),
                    also_changed(i.also_changed),
                    count(i.made_suspect.count, "link")
                ),
                &t,
            );
        }
        if let Some(f) = &self.findings {
            let mut t = String::new();
            if !f.introduced.rows.is_empty() {
                t.push_str("**Introduced:**\n\n");
                t.push_str(&diagnostics(&f.introduced));
                t.push('\n');
            }
            if !f.closed.rows.is_empty() {
                t.push_str("**Closed:**\n\n");
                t.push_str(&diagnostics(&f.closed));
                t.push('\n');
            }
            if !f.accepted.rows.is_empty() {
                t.push_str("**Accepted as known gaps, still missing:**\n\n");
                t.push_str(&diagnostics(&f.accepted));
                t.push('\n');
            }
            if !f.no_longer_asked.rows.is_empty() {
                t.push_str("**No longer asked for:**\n\n");
                for (reason, of) in by_reason(&f.no_longer_asked.rows, |r| &r.reason) {
                    let rows: Vec<Diagnostic> = of.iter().map(|r| r.finding.clone()).collect();
                    let count = rows.len();
                    t.push_str(&format!("{}:\n\n", cell(reason)));
                    t.push_str(&diagnostics(&Rows { count, rows }));
                    t.push('\n');
                }
                t.push_str(&more(&f.no_longer_asked));
            }
            t.push_str(&format!("{} unchanged\n", count(f.unchanged, "finding")));
            section(
                &mut out,
                &format!(
                    "Findings ({} introduced, {} closed{}{})",
                    f.introduced.count,
                    f.closed.count,
                    not_asked(f.no_longer_asked.count),
                    accepted(f.accepted.count)
                ),
                &t,
            );
        }
        if let Some(g) = &self.gaps {
            let mut t = String::new();
            let (mut i, mut c, mut n_asked, mut a) = (0, 0, 0, 0);
            for r in g {
                i += r.introduced.count;
                c += r.closed.count;
                let n = |v: Option<[usize; 2]>| {
                    v.map_or("(no rule)".to_string(), |[a, b]| format!("{a} of {b}"))
                };
                t.push_str(&format!(
                    "- {}: {} → {}",
                    cell(&r.sentence),
                    n(r.before),
                    n(r.after)
                ));
                // The names, or with `summary` how many.
                let listed = |rows: &Rows<Named>| match rows.rows.is_empty() {
                    true => rows.count.to_string(),
                    false => format!("{}{}", names(&rows.rows), more_inline(rows)),
                };
                if r.introduced.count > 0 {
                    t.push_str(&format!("; missing now: {}", listed(&r.introduced)));
                    if let Some(line) = may_be_in_line(&r.may_be_in) {
                        t.push_str(&format!(" ({})", cell(&line)));
                    }
                }
                if r.closed.count > 0 {
                    t.push_str(&format!("; covered now: {}", listed(&r.closed)));
                }
                if r.no_longer_asked.count > 0 {
                    let rows = &r.no_longer_asked;
                    n_asked += rows.count;
                    if rows.rows.is_empty() {
                        t.push_str(&format!("; no longer asked for: {}", rows.count));
                    }
                    for (reason, of) in by_reason(&rows.rows, |r| &r.reason) {
                        let of: Vec<Named> = of.iter().map(|r| r.item.clone()).collect();
                        t.push_str(&format!(
                            "; no longer asked for ({}): {}",
                            cell(reason),
                            names(&of)
                        ));
                    }
                    t.push_str(&more_inline(rows));
                }
                if r.now_excepted.count > 0 {
                    t.push_str(&format!(
                        "; excepted now (the link is no longer needed): {}",
                        listed(&r.now_excepted)
                    ));
                }
                for k in &r.now_known {
                    a += k.items.count;
                    t.push_str(&format!(
                        "; {} accepted, still missing: {} ({})",
                        known_gaps::counted(k.items.count),
                        listed(&k.items),
                        cell(&k.reason)
                    ));
                }
                if let Some([was, now]) = r.known_gaps {
                    t.push_str(&format!("; known gaps {was} → {now}"));
                }
                t.push('\n');
            }
            if g.is_empty() {
                t.push_str("no rule's coverage changed\n");
            }
            section(
                &mut out,
                &format!(
                    "Coverage gaps ({i} introduced, {c} closed{}{})",
                    not_asked(n_asked),
                    accepted(a)
                ),
                &t,
            );
        }
        if let Some(r) = &self.reviews {
            let mut t = String::new();
            if !r.rows.is_empty() {
                t.push_str(REVIEW_WHY);
                t.push_str("| Item | Link | Target | Why |\n|---|---|---|---|\n");
                for l in &r.rows {
                    t.push_str(&format!(
                        "| {} | {} | {} | {} |\n",
                        cell(&l.item),
                        cell(&l.link_type),
                        cell(&l.target),
                        cell(&l.why)
                    ));
                }
                t.push_str(&more(r));
            }
            section(&mut out, &format!("Reviews done ({})", r.count), &t);
        }
        if let Some(r) = &self.reviews_kept {
            let mut t = String::new();
            if !r.rows.is_empty() {
                t.push_str(REVIEW_KEPT);
                t.push_str("| Item | Link | Target | Changed in the item |\n|---|---|---|---|\n");
                for l in &r.rows {
                    t.push_str(&format!(
                        "| {} | {} | {} | {} |\n",
                        cell(&l.item),
                        cell(&l.link_type),
                        cell(&l.target),
                        cell(&l.changed.join(", "))
                    ));
                }
                t.push_str(&more(r));
            }
            section(&mut out, &kept_line(r.count, self.base.as_ref()), &t);
        }
        if let Some(m) = &self.model {
            let t = model_text(m);
            section(
                &mut out,
                &format!(
                    "Model ({})",
                    if m.changed {
                        "changed: for the tool owner"
                    } else {
                        "unchanged"
                    }
                ),
                &t,
            );
        }
        if let Some(inputs) = &self.inputs {
            let mut t = String::new();
            // The head is the working tree unless `head` named a version.
            let tree = self.head.as_ref().is_none_or(|h| h.rev == "working tree");
            let at = |v: &Option<VersionInfo>, id: &str, now: &[ExternalStamp]| {
                external_at(
                    (v.iter().flat_map(|v| &v.externals)).find(|e| e.id == id),
                    now,
                )
            };
            let now = match tree {
                true => &self.manifest.externals[..],
                false => &[],
            };
            for i in inputs {
                let head = match (&i.head, tree) {
                    (Some(h), true) if i.base.as_ref() == Some(h) => "its working tree".to_string(),
                    _ => at(&self.head, &i.id, now),
                };
                t.push_str(&format!(
                    "**{}**: {} → {head}\n\n",
                    code(&i.id),
                    at(&self.base, &i.id, &[])
                ));
                for c in &i.changed.rows {
                    t.push_str(&format!(
                        "- {} ({})",
                        named_line(&c.item),
                        change_word(c.change, c.became)
                    ));
                    if !c.answer.is_empty() {
                        t.push_str(&format!(": {}", cell(&c.answer.join("; "))));
                    }
                    t.push('\n');
                }
                t.push_str(&more(&i.changed));
                t.push('\n');
            }
            for (id, available) in &self.inputs_unknown {
                t.push_str(&format!(
                    "{}: {}\n\n",
                    code(id),
                    match available {
                        true =>
                            "its version at the base is not known (a note says why). It is \
                             taken as it is now at both versions, so findings it caused are not \
                             among those introduced.",
                        false => "it is not available, so what changed in it was not compared.",
                    }
                ));
            }
            // Without the base's model there was nothing to compare; a note says so.
            let compared = self.base.as_ref().is_none_or(|b| b.model.is_some());
            if !compared {
                t.push_str("not compared: the model at the base does not load\n");
            } else if t.is_empty() {
                t.push_str("no external project's version moved\n");
            }
            let mut counts = match compared {
                true => count(inputs.len(), "project"),
                false => "not compared".to_string(),
            };
            if !self.inputs_unknown.is_empty() {
                counts.push_str(&format!(", {} not known", self.inputs_unknown.len()));
            }
            section(&mut out, &format!("Inputs ({counts})"), &t);
        }
        for n in &self.notes {
            out.push_str(&format!("note: {}\n", cell(n)));
        }
        if !self.notes.is_empty() {
            out.push('\n');
        }
        if let Some(v) = &self.verdict {
            out.push_str(&last_line(&v.check, v.events.as_ref()));
        }
        // One blank line between blocks: a section's parts each end in one.
        while out.contains("\n\n\n") {
            out = out.replace("\n\n\n", "\n\n");
        }
        out
    }
}

/// The events of a target, a line for each: but two or more that pass and say nothing beside it
/// are counted, with their sources, whose places the table of sources has.
fn result_lines(
    t: &tyr_core::api::events::TypeSection,
    r: &tyr_core::api::events::TargetRow,
) -> Vec<String> {
    let by = t.outcome.as_ref().map(|o| o.field.as_str());
    let plain = |e: &EventRow| {
        e.outcome == Some(Verdict::Pass)
            && e.source.is_some()
            && e.fields.keys().all(|f| Some(f.as_str()) == by)
    };
    let passed: Vec<usize> = (r.events.iter())
        .filter(|e| plain(e))
        .filter_map(|e| e.source)
        .collect();
    let counted = passed.len() > 1;
    let mut lines: Vec<String> = (r.events.iter())
        .filter(|e| !(counted && plain(e)))
        .map(|e| {
            format!(
                "{}{} ({}:{}{})",
                e.outcome
                    .map_or(String::new(), |v| format!("{}: ", v.word())),
                cell(&fields_line(&e.fields)),
                cell(&e.file),
                e.line,
                e.source.map_or(String::new(), |k| {
                    let run = super::events::run_of(t, k)
                        .map_or(String::new(), |r| format!(", {}", cell(r)));
                    format!(", source {}{run}", k + 1)
                })
            )
        })
        .collect();
    if counted {
        lines.push(format!(
            "{} pass: {}",
            passed.len(),
            source_numbers(&passed)
        ));
    }
    lines
}

/// "sources 1, 3 to 8": the sources at the places `of`, as the table numbers them.
fn source_numbers(of: &[usize]) -> String {
    let mut of: Vec<usize> = of.iter().map(|k| k + 1).collect();
    of.sort_unstable();
    of.dedup();
    let parts: Vec<String> = (of.chunk_by(|a, b| a + 1 == *b))
        .map(|run| match run {
            [one] => one.to_string(),
            [a, b] => format!("{a}, {b}"),
            _ => format!("{} to {}", run[0], run[run.len() - 1]),
        })
        .collect();
    let word = if of.len() == 1 { "source" } else { "sources" };
    format!("{word} {}", parts.join(", "))
}

/// The targets of an item, `from`, and what stands beside them and is no part of its status.
fn beside(from: String, i: &tyr_core::api::events::StatusRow) -> String {
    let said = super::events::beside_words(i).into_iter().map(|w| cell(&w));
    let all: Vec<String> = (std::iter::once(from).filter(|f| !f.is_empty()))
        .chain(said)
        .collect();
    all.join("; ")
}

/// A folded section per event type, under its label, then the problems of the events.
fn events_sections(out: &mut String, e: &tyr_core::api::events::EventsResult, columns: &[String]) {
    for t in &e.types {
        let mut b = String::new();
        if let Some(o) = &t.outcome {
            b.push_str(&format!(
                "Outcome by {}: pass {}; fail {}; any other value not concluded.\n\n",
                code(&o.field),
                o.pass
                    .iter()
                    .map(|v| code(v))
                    .collect::<Vec<_>>()
                    .join(", "),
                match o.fail.is_empty() {
                    true => "none".to_string(),
                    false => o
                        .fail
                        .iter()
                        .map(|v| code(v))
                        .collect::<Vec<_>>()
                        .join(", "),
                }
            ));
        }
        if !t.out_of_scope.is_empty() {
            b.push_str("Out of scope of this run, by the model's rules (ADR 0046):\n\n");
            for (k, r) in t.out_of_scope.iter().enumerate() {
                // A list, not a table: a query may hold `|`.
                b.push_str(&format!(
                    "- ({}) items {} in {}: {} ({})\n",
                    tyr_core::api::events::letter(k),
                    code(&r.items),
                    match &r.sources {
                        Some(x) => format!("runs where {}", code(x)),
                        None => "every run".to_string(),
                    },
                    cell(&r.reason).replace("\\|", "|"),
                    super::events::rule_counts(r)
                ));
            }
            b.push('\n');
        }
        if !t.sources.is_empty() {
            b.push_str("| Source | Type | Fields | Place | Holds |\n|---|---|---|---|---|\n");
            for (k, src) in t.sources.iter().enumerate() {
                b.push_str(&format!(
                    "| {} | {} | {} | {}:{} | {} |\n",
                    k + 1,
                    cell(&src.source_type),
                    cell(&fields_line(&src.fields)),
                    cell(&src.file),
                    src.line,
                    super::events::source_counts(src)
                        + if src.other_commit {
                            ", another commit"
                        } else {
                            ""
                        }
                ));
            }
            b.push('\n');
        }
        b.push_str(&super::events::run_groups(t, cell));
        if !e.group_by.is_empty() && t.through.is_empty() {
            b.push_str(&super::events::target_groups(&e.group_by, t, cell));
        }
        if !t.targets.is_empty() {
            b.push_str("| Target | Outcome | Events |\n|---|---|---|\n");
            for r in &t.targets {
                let events = result_lines(t, r);
                b.push_str(&format!(
                    "| **{}** {} | {} | {} |\n",
                    cell(&qualified(&r.item)),
                    title(&r.item.title),
                    match (r.outcome, super::events::target_words(r)) {
                        (None, _) => String::new(),
                        (Some(v), None) => v.word().to_string(),
                        (Some(v), Some(why)) => format!("{} {}", v.word(), cell(&why)),
                    },
                    events.join("<br>")
                ));
            }
            b.push('\n');
        }
        if !t.through.is_empty() {
            b.push_str(WHAT_A_PASS_SAYS);
        }
        for x in &t.through {
            b.push_str(&format!("Through {}:\n\n", code(&x.link)));
            for (k, e) in x.exceptions.iter().enumerate() {
                b.push_str(&format!(
                    "- No link needed ({}) by {}, items {}: {}\n",
                    tyr_core::api::events::letter(k),
                    count(e.count, "item"),
                    code(&tyr_core::model::query_line(&e.items)),
                    cell(&e.reason)
                ));
            }
            if let Some(line) = may_be_in_line(&x.may_be_in) {
                b.push_str(&format!("- {}\n", cell(&line)));
            }
            if !x.exceptions.is_empty() || !x.may_be_in.is_empty() {
                b.push('\n');
            }
            if !e.group_by.is_empty() {
                b.push_str(&super::events::through_groups(&e.group_by, x, cell));
            }
            // Its rows are left out with `--summary`.
            if x.items.is_empty() && x.left_out > 0 {
                continue;
            }
            // Where the model reviews this link: when each was judged.
            let reviews = (x.items.iter()).any(|i| i.targets.iter().any(|l| l.review.is_some()));
            if reviews {
                b.push_str(REVIEW_RECORDED);
            }
            let heads = (std::iter::once("Item".to_string()))
                .chain(columns.iter().map(|c| cell(c)))
                .chain(["Status", "Targets"].map(str::to_string))
                .chain(reviews.then(|| "Review recorded in".to_string()));
            b.push_str(&table_head(&heads.collect::<Vec<_>>()));
            for i in &x.items {
                let letter = tyr_core::api::events::letter;
                let from: Vec<String> = (i.targets.iter())
                    .map(|l| super::events::linking_words(l, &cell(&l.name)))
                    .collect();
                let status = match i.excused_by() {
                    Some(r) => format!("{} ({})", i.status.word(), letter(r)),
                    None => i.status.word().to_string(),
                };
                let recorded = match reviews {
                    true => format!(" {} |", review_cell(&i.targets)),
                    false => String::new(),
                };
                b.push_str(&format!(
                    "| **{}** {} |{} {} | {} |{recorded}\n",
                    cell(&qualified(&i.item)),
                    title(&i.item.title),
                    field_cells(columns, &i.fields),
                    status,
                    beside(from.join(", "), i)
                ));
            }
            b.push('\n');
        }
        section(
            out,
            &format!(
                "{} ({})",
                cell(&t.label),
                cell(&super::events::section_counts(t))
            ),
            &b,
        );
    }
    if !e.notes.is_empty() {
        let notes: String = e.notes.iter().map(|n| format!("- {}\n", cell(n))).collect();
        section(out, "Events: notes on the run", &(notes + "\n"));
    }
    if !e.diagnostics.is_empty() {
        let rows = Rows {
            count: e.diagnostics.len(),
            rows: e.diagnostics.clone(),
        };
        section(
            out,
            &format!(
                "Events: problems ({}, {})",
                count(e.errors, "error"),
                count(e.warnings, "warning")
            ),
            &match &e.whose_run {
                Some(line) => format!("{}\n{}\n\n", diagnostics(&rows), spans(line)),
                None => diagnostics(&rows),
            },
        );
    }
}

/// `45 reviews stand though the item they are written in changed since v1.0`.
fn kept_line(n: usize, base: Option<&VersionInfo>) -> String {
    let (stand, they) = match n {
        1 => ("stands", "it is"),
        _ => ("stand", "they are"),
    };
    format!(
        "{} {stand} though the item {they} written in changed since {}",
        count(n, "review"),
        at_base(base)
    )
}

/// The base by the name it was given.
fn at_base(base: Option<&VersionInfo>) -> String {
    base.map_or_else(|| "the base".to_string(), |b| cell(&b.rev))
}

/// What the list of the items that are not as they were decided says, and what it asks.
const DECIDED_CHANGED: &str = "Nothing here was set back by tyr. An item that changed and is still decided carries the yes that another content got: read whether it holds.\n\n";

/// The items decided at the base that are not the same now.
fn decided_changed(r: &Rows<DecidedChanged>) -> String {
    let mut t = String::new();
    if r.rows.is_empty() {
        return t;
    }
    t.push_str(DECIDED_CHANGED);
    t.push_str("| Item | Was | Now | What changed |\n|---|---|---|---|\n");
    for d in &r.rows {
        let value = || d.now.clone().unwrap_or_else(|| format!("no {}", d.field));
        let now = match d.became {
            DecidedNow::Changed | DecidedNow::Otherwise => value(),
            DecidedNow::NoLonger if d.now.as_ref() == Some(&d.was) => {
                format!("{}, which does not mean decided there now", d.was)
            }
            DecidedNow::NoLonger => value(),
            DecidedNow::Obsolete => "obsolete".to_string(),
            DecidedNow::Gone => "gone".to_string(),
            DecidedNow::NotCompared => "not known: two items have its id".to_string(),
        };
        t.push_str(&format!(
            "| {} {} | {} | {} | {} |\n",
            cell(&d.item.name),
            title(&d.item.title),
            cell(&d.was),
            cell(&now),
            cell(&d.parts.join(", "))
        ));
    }
    t.push_str(&more(r));
    t
}

/// What the list of the reviews that stand though their item changed says, and what it asks.
const REVIEW_KEPT: &str = "A review stands until the target changes: nothing waits for a review here. Read whether the changed item still fits its target.\n\n";

/// What the last column of the reviews done rests on.
const REVIEW_WHY: &str = "Why is told from the base and the head. The item itself may have changed after its review.\n\n";

/// What the last column of the items' table says, and what it does not.
const REVIEW_RECORDED: &str = "Of each link from a test, the last column names the commit that recorded its review, as the link stands now. It does not say who judged it, or when before that commit.\n\n";

/// The links whose review stands, each with the commit that recorded it.
fn reviewed(list: &Rows<Reviewed>) -> String {
    if list.count == 0 {
        return "none\n".to_string();
    }
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t =
        format!("{ALL_REVIEWED}| Item | Link | Target | Review recorded in |\n|---|---|---|---|\n");
    for l in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            cell(&l.item),
            cell(&l.link_type),
            cell(&l.target),
            cell(&l.reviewed_in.cell())
        ));
    }
    t + &more(list)
}

/// What stands above the list of the reviewed links.
const ALL_REVIEWED: &str = "Of each link whose target is as it was reviewed, the last column names the commit that recorded the review. It does not say who judged it, or when before that commit.\n\n";

/// The commit that recorded the review of the link from each of `targets`, or that it waits for
/// one: a line for each, named where there are several.
fn review_cell(targets: &[tyr_core::api::events::Linking]) -> String {
    let lines: Vec<String> = (targets.iter())
        .filter_map(|l| {
            let said = match &l.reviewed_in {
                Some(r) => r.cell(),
                None => l.review.clone()?,
            };
            Some(match targets.len() {
                1 => cell(&said),
                _ => format!("{}: {}", cell(&l.name), cell(&said)),
            })
        })
        .collect();
    lines.join("<br>")
}

/// `name=value` for each field.
fn fields_line(fields: &BTreeMap<String, serde_json::Value>) -> String {
    (fields.iter())
        .map(|(k, v)| format!("{k}={}", value_text(v)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn more_inline<T>(rows: &Rows<T>) -> String {
    match rows.more() {
        0 => String::new(),
        n => format!(" … and {n} more"),
    }
}

/// The tests whose code changed and whose item did not, in a line; nothing without one.
fn test_code(rows: Option<&Rows<Named>>) -> String {
    let Some(rows) = rows else {
        return String::new();
    };
    let items = match rows.count {
        1 => "its item did not",
        _ => "their items did not",
    };
    let named = match rows.rows.is_empty() {
        true => String::new(),
        false => format!(": {}{}", names(&rows.rows), more_inline(rows)),
    };
    let tests = count(rows.count, "test");
    format!("\nThe code below {tests} changed, {items}{named}\n")
}

/// The files changed outside of items, a line each; nothing where none did.
fn outside(o: Option<&Outside>) -> String {
    let Some(o) = o else {
        return String::new();
    };
    // At most three are named in a line of their own.
    if o.files.len() <= NAMED {
        return format!("\nOutside of items, {}\n", o.words_as(code));
    }
    let mut t = format!(
        "\nOutside of items, {} changed:\n\n",
        count(o.count, "file")
    );
    for f in &o.files {
        t.push_str(&format!("- {}\n", code(&shown_name(f))));
    }
    let others = o.in_other_projects;
    let mut rest = Vec::new();
    match o.count.saturating_sub(o.files.len() + others) {
        0 => {}
        n => rest.push(format!("{n} more")),
    }
    match others {
        0 => {}
        1 => rest.push("1 in the folder of another project".to_string()),
        n => rest.push(format!("{n} in folders of other projects")),
    }
    if !rest.is_empty() {
        t.push_str(&format!("\nand {}\n", rest.join(", and ")));
    }
    t
}

/// The items affected downstream, then the upstream ones linked to a change.
fn affected_text(
    list: &Rows<tyr_core::api::report::Affected>,
    upstream: Option<&Rows<tyr_core::api::report::Affected>>,
) -> String {
    affected_table("Affected", list)
        + &upstream.map_or_else(String::new, |u| {
            affected_table("Upstream, linked to a change", u)
        })
}

/// `, 1 more changed itself`, or nothing.
fn also_changed(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {}", tyr_core::api::history::also_changed(n)),
    }
}

fn affected_table(title: &str, list: &Rows<tyr_core::api::report::Affected>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = format!("\n| {title} | Distance | Via |\n|---|---|---|\n");
    for a in &list.rows {
        let mark = tyr_core::api::history::review_mark(a.review.as_deref(), a.reviewed);
        t.push_str(&format!(
            "| {} | {} | {} {}{} |\n",
            named_line(&a.item),
            a.distance,
            cell(&a.link),
            cell(&a.via),
            mark.map_or(String::new(), |m| format!(" ({m})"))
        ));
    }
    t + &more(list)
}

fn model_text(m: &tyr_core::api::report::ModelChanges) -> String {
    let mut t = String::new();
    if !m.weakened.is_empty() {
        t.push_str("\n**Rules weakened (for the tool owner):**\n\n");
        for w in &m.weakened {
            t.push_str(&format!("- {}\n", spans(w)));
        }
    }
    if !m.exceptions_changed.is_empty() {
        t.push_str("\n**Exceptions changed (for the tool owner):**\n\n");
        for x in &m.exceptions_changed {
            t.push_str(&format!("- {}\n", spans(x)));
        }
    }
    if !m.lines.is_empty() {
        t.push_str("\n**The model changed:**\n\n");
        for l in &m.lines {
            t.push_str(&format!("- {}\n", code(l)));
        }
    }
    for n in &m.notes {
        t.push_str(&format!("\nNote: {}\n", cell(n)));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(old: &str, new: &str, marks: DiffMarks) -> String {
        marked(old, new, marks)
    }

    /// <tyr-item id="6d57b674-a0da-4108-bed6-b156ac071aa9" type="unittest">
    /// Word diff keeps Markdown working: a changed heading, list item or quote keeps its
    /// marker before the marks, and a fenced code block with a change is shown as a `diff`
    /// block of its old and new lines, not with marks inside the code.
    /// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn word_diff_keeps_markdown_working() {
        let d = diff(
            "## Brake force\n\n- stops in 2 s\n> note one\n",
            "## Brake torque\n\n- stops in 3 s\n> note two\n",
            DiffMarks::Html,
        );
        assert!(
            d.contains("> ## Brake <del>force</del> <ins>torque</ins>"),
            "{d}"
        );
        assert!(d.contains("> - stops in <del>2</del>"), "{d}");
        assert!(d.contains("> > note <del>one</del>"), "{d}");
        let d = diff(
            "## Brake\n\nText.\n\n```c\nint x = 1;\nint y = 2;\n```\n",
            "## Brake\n\nText.\n\n```c\nint x = 5;\nint y = 2;\n```\n",
            DiffMarks::Markdown,
        );
        assert!(
            d.contains("> ```diff\n> -int x = 1;\n> +int x = 5;\n>  int y = 2;\n> ```\n"),
            "{d}"
        );
        assert!(!d.contains("**"), "{d}");
        // A text all gone reads as it was, unmarked.
        let d = diff("Gone for good.\n", "", DiffMarks::Html);
        assert_eq!(d, "> Gone for good.\n");
        // A heading whose level changed takes the new one.
        let d = diff("## Brake\n", "### Brake\n", DiffMarks::Html);
        assert!(d.starts_with("> ### Brake"), "{d}");
    }

    /// <tyr-item id="d67a18eb-de12-489a-950c-11b2e3330983" type="unittest">
    /// In the change report a long field is a word diff below its name, in the list of
    /// changes; one added is unmarked and said to be added; one only wrapped anew says
    /// so.
    /// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_field_as_a_word_diff() {
        let f = |old: Option<&str>, new: &str| FieldDiff {
            name: "why".into(),
            old: old.map(str::to_string),
            new: Some(new.into()),
            markdown: true,
            ..FieldDiff::default()
        };
        assert_eq!(
            long_field(&f(Some("- a\n- b 1"), "- a\n- b 2"), DiffMarks::Markdown),
            "- `why`:\n\n  > - a\n  > - b ~~1~~**2**\n\n"
        );
        assert_eq!(
            long_field(&f(None, "a\nb"), DiffMarks::Html),
            "- `why` added:\n\n  > a\n  > b\n\n"
        );
        assert_eq!(
            long_field(&f(Some("a\nb"), "a b"), DiffMarks::Html),
            "- `why`: only line breaks or spacing changed\n"
        );
        // All gone: its lines as they were.
        let gone = FieldDiff {
            new: None,
            ..f(Some("- a\n- b"), "")
        };
        assert_eq!(
            long_field(&gone, DiffMarks::Html),
            "- `why` removed:\n\n  > - a\n  > - b\n\n"
        );
        // Not Markdown: read as written.
        let plain = FieldDiff {
            markdown: false,
            ..f(Some("# no *head*\n1. a_b 1"), "# no *head*\n1. a_b 2")
        };
        assert_eq!(
            long_field(&plain, DiffMarks::Html),
            concat!(
                "- `why`:\n\n  > &#35; no &#42;head&#42;  \n",
                "  > 1&#46; a_b <del>1</del><ins>2</ins>\n\n"
            )
        );
    }
}
