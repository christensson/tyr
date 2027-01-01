//! Comparing two texts: by lines, with the changed words marked, and by words.
//!
//! This module knows nothing about items or version control: it gets two strings. The
//! API (`api::diff`) uses it on the texts of two versions of an item, and every frontend
//! renders the same result, so a diff never depends on what a version control system
//! prints.

use std::ops::Range;

use schemars::JsonSchema;
use serde::Serialize;
use similar::{Algorithm, DiffOp, DiffTag, capture_diff_slices, diff_ratio, group_diff_ops};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// In both texts.
    Equal,
    /// Only in the old text.
    Delete,
    /// Only in the new text.
    Insert,
}

/// A piece of a changed line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Seg {
    /// False for the words the line shares with the other version.
    pub changed: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Line {
    pub op: Op,
    /// The line's number in the old text (1-based); none for an inserted line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_line: Option<usize>,
    /// The line's number in the new text (1-based); none for a deleted line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_line: Option<usize>,
    pub text: String,
    /// The line in pieces, changed words apart from kept ones, when lines were replaced by
    /// similar ones; empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<Seg>,
}

/// Changed lines with the unchanged lines around them, as in a unified diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Hunk {
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Unchanged lines to keep around each change; `usize::MAX` for the whole text.
    pub context: usize,
    /// Treat texts with the same words as equal, and lines that differ only in
    /// whitespace as equal.
    pub ignore_whitespace: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            context: 3,
            ignore_whitespace: false,
        }
    }
}

/// The most characters a value has to be compared on one line, `old → new`.
pub const SHORT: usize = 40;

/// Whether a value that changed is compared as a text is, whole and with its changed words
/// marked, and not on one line as `old → new`: when either version has a line break or
/// more than [`SHORT`] characters. The one rule for every front end and the reports.
pub fn is_long(old: Option<&str>, new: Option<&str>) -> bool {
    (old.iter().chain(&new)).any(|v| v.contains('\n') || v.chars().nth(SHORT).is_some())
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether the two texts differ, under `opts`.
pub fn differ(old: &str, new: &str, opts: &Options) -> bool {
    if opts.ignore_whitespace {
        !old.split_whitespace().eq(new.split_whitespace())
    } else {
        !old.lines().eq(new.lines())
    }
}

/// The line diff of two texts in hunks; empty when they do not differ.
pub fn hunks(old: &str, new: &str, opts: &Options) -> Vec<Hunk> {
    if !differ(old, new, opts) {
        return Vec::new();
    }
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let ops = if opts.ignore_whitespace {
        let ka: Vec<String> = a.iter().map(|l| squash(l)).collect();
        let kb: Vec<String> = b.iter().map(|l| squash(l)).collect();
        capture_diff_slices(Algorithm::Myers, &strs(&ka), &strs(&kb))
    } else {
        capture_diff_slices(Algorithm::Myers, &a, &b)
    };
    let context = opts.context.min(a.len().max(b.len()));
    group_diff_ops(ops, context)
        .into_iter()
        .filter(|g| g.iter().any(|op| op.tag() != DiffTag::Equal))
        .map(|group| hunk(&a, &b, &group))
        .collect()
}

/// The words as `&str`: one copy of the diff in the wasm, not one per type.
pub(crate) fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// The lines two texts share, as pairs of their places in each, in order.
pub fn same_lines(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    capture_diff_slices(Algorithm::Myers, old, new)
        .iter()
        .filter(|op| op.tag() == DiffTag::Equal)
        .flat_map(|op| op.old_range().zip(op.new_range()))
        .collect()
}

fn hunk(a: &[&str], b: &[&str], group: &[DiffOp]) -> Hunk {
    let mut lines = Vec::new();
    let line = |op, o: Option<usize>, n: Option<usize>, text: &str, segments| Line {
        op,
        old_line: o.map(|i| i + 1),
        new_line: n.map(|i| i + 1),
        text: text.to_string(),
        segments,
    };
    for op in group {
        let (tag, or, nr) = op.as_tag_tuple();
        match tag {
            DiffTag::Equal => {
                for (o, n) in or.zip(nr) {
                    lines.push(line(Op::Equal, Some(o), Some(n), b[n], Vec::new()));
                }
            }
            DiffTag::Delete | DiffTag::Insert | DiffTag::Replace => {
                let (mut olds, mut news) = match tag {
                    DiffTag::Replace => inline(&a[or.clone()], &b[nr.clone()]),
                    _ => None,
                }
                .unwrap_or_default();
                olds.resize(or.len(), Vec::new());
                news.resize(nr.len(), Vec::new());
                for (o, segs) in or.zip(olds) {
                    lines.push(line(Op::Delete, Some(o), None, a[o], segs));
                }
                for (n, segs) in nr.zip(news) {
                    lines.push(line(Op::Insert, None, Some(n), b[n], segs));
                }
            }
        }
    }
    // As in a unified diff: an empty side is placed after the line before it.
    let span = |start: usize, end: usize| {
        let len = end - start;
        (if len == 0 { start } else { start + 1 }, len)
    };
    let ends = |range: fn(&DiffOp) -> std::ops::Range<usize>| {
        let start = group.first().map_or(0, |op| range(op).start);
        let end = group.last().map_or(0, |op| range(op).end);
        span(start, end)
    };
    let (old_start, old_len) = ends(DiffOp::old_range);
    let (new_start, new_len) = ends(DiffOp::new_range);
    Hunk {
        old_start,
        old_len,
        new_start,
        new_len,
        lines,
    }
}

/// Words, runs of blanks, and line ends, each a token.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let kind = |c: char| match c {
        '\n' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let mut start = 0;
    let mut prev: Option<u8> = None;
    for (i, c) in text.char_indices() {
        let k = kind(c);
        if let Some(p) = prev
            && (p != k || k == 0)
        {
            out.push(&text[start..i]);
            start = i;
        }
        prev = Some(k);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

type LineSegs = Vec<Vec<Seg>>;

/// The replaced lines and the lines that replaced them, each in pieces that mark the
/// changed words. `None` when the two have too little in common for that to help.
fn inline(old: &[&str], new: &[&str]) -> Option<(LineSegs, LineSegs)> {
    let old = old.join("\n");
    let new = new.join("\n");
    let ta = tokens(&old);
    let tb = tokens(&new);
    let ops = capture_diff_slices(Algorithm::Myers, &ta, &tb);
    if diff_ratio(&ops, ta.len(), tb.len()) < 0.4 {
        return None;
    }
    fn put(lines: &mut LineSegs, token: &str, changed: bool) {
        if token == "\n" {
            lines.push(Vec::new());
            return;
        }
        let line = lines.last_mut().expect("starts with one line");
        match line.last_mut() {
            Some(s) if s.changed == changed => s.text.push_str(token),
            _ => line.push(Seg {
                changed,
                text: token.to_string(),
            }),
        }
    }
    let mut olds: LineSegs = vec![Vec::new()];
    let mut news: LineSegs = vec![Vec::new()];
    for op in ops {
        let (tag, or, nr) = op.as_tag_tuple();
        let changed = tag != DiffTag::Equal;
        for i in or {
            put(&mut olds, ta[i], changed);
        }
        for i in nr {
            put(&mut news, tb[i], changed);
        }
    }
    Some((olds, news))
}

/// A run of words that are in both texts, only in the old one, or only in the new one,
/// with the whitespace after them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub op: Op,
    pub text: String,
    /// Removed from the middle of a line on: a `- ` it starts with began no entry of a list.
    pub within: bool,
}

/// Each word with the whitespace that follows it.
fn spaced_words(text: &str) -> Vec<(&str, &str)> {
    let text = text.trim_start();
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let w = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let after = &rest[w..];
        let s = after
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(after.len());
        out.push((&rest[..w], &after[..s]));
        rest = &after[s..];
    }
    out
}

/// The word diff of two texts: one running text with removed and added words marked.
/// Only words are compared, so a paragraph that was merely wrapped differently is equal.
/// Kept and added words carry the whitespace of the new text, always. Removed lines keep their
/// own line breaks (as `\n`), and begin with the breaks and the indent before them that the new
/// text has not there. What was removed within a line, and one line that others replaced, stays
/// on the line of the words around it. What ended the old text brings the space that is missing
/// there: before it where nothing follows, after it where other words replaced it.
pub fn words(old: &str, new: &str) -> Vec<Words> {
    let a = spaced_words(old);
    let b = spaced_words(new);
    let ka: Vec<&str> = a.iter().map(|w| w.0).collect();
    let kb: Vec<&str> = b.iter().map(|w| w.0).collect();
    let ops: Vec<(DiffTag, Range<usize>, Range<usize>)> =
        (capture_diff_slices(Algorithm::Myers, &ka, &kb).iter())
            .map(|op| op.as_tag_tuple())
            .collect();
    let kept = kept_by_lines(&a, &b, &ops);
    let mut out: Vec<Words> = Vec::new();
    // The removed words not yet given, and the next word of the new text.
    let mut gone = 0..0;
    let mut j = 0;
    for (tag, or, nr) in ops {
        for i in or.clone() {
            if kept[i] {
                removed(&mut out, &a, &b, std::mem::take(&mut gone), j, false);
                put(&mut out, Op::Equal, &[b[j].0, b[j].1], false);
                j += 1;
            } else {
                gone = if gone.is_empty() {
                    i..i + 1
                } else {
                    gone.start..i + 1
                };
            }
        }
        if matches!(tag, DiffTag::Insert | DiffTag::Replace) {
            removed(&mut out, &a, &b, std::mem::take(&mut gone), j, true);
            for w in &b[j..nr.end] {
                put(&mut out, Op::Insert, &[w.0, w.1], false);
            }
            j = nr.end;
        }
    }
    removed(&mut out, &a, &b, gone, j, false);
    out
}

fn put(out: &mut Vec<Words>, op: Op, texts: &[&str], within: bool) {
    #[cfg(test)]
    crate::growth::step();
    if out.last().is_none_or(|w| w.op != op) {
        let text = String::new();
        out.push(Words { op, text, within });
    }
    let w = out.last_mut().expect("pushed above");
    texts.iter().for_each(|t| w.text.push_str(t));
}

/// Whether word `i`, or the end of the text, stands at the start of a line.
fn starts_line(words: &[(&str, &str)], i: usize) -> bool {
    i == 0 || i == words.len() || words[i - 1].1.contains('\n')
}

/// Which words of the old text are kept. Of entries that start alike the comparison can take the
/// start of one and the end of the next: where whole lines were removed and nothing else, those
/// lines are the removed words.
fn kept_by_lines(
    a: &[(&str, &str)],
    b: &[(&str, &str)],
    ops: &[(DiffTag, Range<usize>, Range<usize>)],
) -> Vec<bool> {
    let mut kept = vec![false; a.len()];
    // Where a line of both texts starts, with nothing added since.
    let mut from: Option<(usize, usize)> = None;
    for (tag, or, nr) in ops {
        if *tag == DiffTag::Equal {
            for (i, j) in or.clone().zip(nr.clone()) {
                if starts_line(a, i) && starts_line(b, j) {
                    whole_lines(&mut kept, a, b, from, (i, j));
                    from = Some((i, j));
                }
                kept[i] = true;
            }
        } else if nr.is_empty() {
            from = from.or((starts_line(a, or.start) && starts_line(b, nr.start))
                .then_some((or.start, nr.start)));
        } else {
            from = None;
        }
    }
    whole_lines(&mut kept, a, b, from, (a.len(), b.len()));
    kept
}

/// Between two such places: if the lines of the old text, some of them left out, are the words
/// of the new one, those left out are what was removed.
fn whole_lines(
    kept: &mut [bool],
    a: &[(&str, &str)],
    b: &[(&str, &str)],
    from: Option<(usize, usize)>,
    (to_i, to_j): (usize, usize),
) {
    let Some((from_i, from_j)) = from else { return };
    if to_i - from_i == to_j - from_j {
        return;
    }
    // First with each kept line a line of the new text, then also where it was wrapped anew.
    for wrapped in [false, true] {
        let mut j = from_j;
        let mut stays = Vec::with_capacity(to_i - from_i);
        for line in a[from_i..to_i].split_inclusive(|w| w.1.contains('\n')) {
            #[cfg(test)]
            crate::growth::step_by(line.len());
            let same = line.len() <= to_j - j
                && (wrapped || starts_line(b, j + line.len()))
                && line.iter().zip(&b[j..]).all(|(a, b)| a.0 == b.0);
            stays.extend(line.iter().map(|_| same));
            j += if same { line.len() } else { 0 };
        }
        if j == to_j {
            kept[from_i..to_i].copy_from_slice(&stays);
            return;
        }
    }
}

/// The words `gone` of the old text, before word `j` of the new one, which `replaced` them.
fn removed(
    out: &mut Vec<Words>,
    a: &[(&str, &str)],
    b: &[(&str, &str)],
    gone: Range<usize>,
    j: usize,
    replaced: bool,
) {
    let Some(last) = gone.clone().last() else {
        return;
    };
    // A text's last white space: its line breaks, and the indent after them.
    let breaks = |space: &str| space.matches('\n').count();
    fn indent(space: &str) -> &str {
        space.rsplit('\n').next().unwrap_or_default()
    }
    let lines = a[gone.start..last].iter().any(|w| w.1.contains('\n'));
    // A new line begins after them anyhow, and they are more than words of one line.
    let apart = starts_line(b, j) && (lines || !replaced);
    let starts = starts_line(a, gone.start);
    let before = match gone.start {
        0 => "",
        i => a[i - 1].1,
    };
    if let Some(w) = out.last().filter(|_| apart && starts) {
        let has = &w.text[w.text.trim_end().len()..];
        let lead = match breaks(before).saturating_sub(breaks(has)) {
            0 => (indent(before).strip_prefix(indent(has)).unwrap_or_default()).to_string(),
            n => "\n".repeat(n) + indent(before),
        };
        put(out, Op::Delete, &[&lead], !starts);
    }
    // The new text ended with the word before them, and has no space there.
    if !starts && (out.last()).is_some_and(|w| !w.text.ends_with(char::is_whitespace)) {
        put(out, Op::Delete, &[before], !starts);
    }
    for w in &a[gone.start..last] {
        put(out, Op::Delete, &[w.0, &w.1.replace("\r\n", "\n")], !starts);
    }
    let (word, space) = a[last];
    let space = match space.contains('\n') {
        // What follows has the indent that the new text gives it.
        true if apart && (starts || lines) => {
            let own = space.len() - indent(space).len();
            let next = match j {
                0 => "",
                _ if j == b.len() => indent(space),
                _ => indent(b[j - 1].1),
            };
            space[..own].replace("\r\n", "\n") + next
        }
        true => " ".into(),
        // The old text ended here.
        false if space.is_empty() && replaced => match apart {
            true => "\n".repeat(breaks(before).max(1)),
            false => " ".into(),
        },
        false => space.into(),
    };
    put(out, Op::Delete, &[word, &space], !starts);
}

/// A three-way merge of two edits of one text: what [`merge`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub text: String,
    /// How many lines of `base` theirs changed (deleted, replaced, or inserted at), as
    /// taken into the merge.
    pub theirs_lines: usize,
}

/// Where two edits of one text touch the same lines, so that they cannot be merged: the
/// first such line of the base (1-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conflict {
    pub line: usize,
}

/// A run of changed lines of one side: base lines `from..to` become `with`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Change<'a> {
    from: usize,
    to: usize,
    with: Vec<&'a str>,
}

fn changes<'a>(base: &[&str], side: &[&'a str]) -> Vec<Change<'a>> {
    let mut out: Vec<Change<'a>> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, base, side) {
        if op.tag() == DiffTag::Equal {
            continue;
        }
        let (old, new) = (op.old_range(), op.new_range());
        match out.last_mut() {
            // Next to the last change (a delete followed by an insert): one change.
            Some(c) if c.to == old.start => {
                c.to = old.end;
                c.with.extend_from_slice(&side[new]);
            }
            _ => out.push(Change {
                from: old.start,
                to: old.end,
                with: side[new].to_vec(),
            }),
        }
    }
    out
}

/// [`changes`] found from the end of the texts: among lines that repeat, a change stands as
/// early as it can there, and as late as it can in [`changes`].
fn changes_from_the_end<'a>(base: &[&str], side: &[&'a str]) -> Vec<Change<'a>> {
    let turned = |lines: &[&'a str]| lines.iter().rev().copied().collect::<Vec<_>>();
    let base: Vec<&str> = base.iter().rev().copied().collect();
    let mut out = changes(&base, &turned(side));
    out.reverse();
    for c in &mut out {
        (c.from, c.to) = (base.len() - c.to, base.len() - c.from);
        c.with.reverse();
    }
    out
}

/// The lines of `text`, each with its line end (CR LF kept).
fn lines_of(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Merge `mine` and `theirs`, two edits of `base`, by lines: each side's changes are kept
/// where the other side left the lines as they were. Changes of both sides to the same
/// lines, or to lines next to each other, are a [`Conflict`], unless they are the same. So
/// are changes near lines that repeat, where it is not sure which of them was changed: an
/// entry added between two that start alike could else take the other side's change to the
/// one below it.
pub fn merge(base: &str, mine: &str, theirs: &str) -> Result<Merged, Conflict> {
    let b = lines_of(base);
    let (m, t) = (lines_of(mine), lines_of(theirs));
    let merged = put_together(&b, changes(&b, &m), changes(&b, &t), true)?;
    let (m, t) = (changes_from_the_end(&b, &m), changes_from_the_end(&b, &t));
    let line = t.first().map_or(1, |c| c.from + 1);
    match put_together(&b, m, t, false) {
        Ok(other) if other.text == merged.text => Ok(merged),
        Ok(_) => Err(Conflict { line }),
        Err(c) => Err(c),
    }
}

/// `base` with the changes of both sides. Those that meet are a conflict; with `apart` also
/// those that only stand next to each other.
fn put_together(
    b: &[&str],
    mine: Vec<Change>,
    theirs: Vec<Change>,
    apart: bool,
) -> Result<Merged, Conflict> {
    let mut all: Vec<(bool, Change)> = (mine.into_iter().map(|c| (false, c)))
        .chain(theirs.into_iter().map(|c| (true, c)))
        .collect();
    crate::sort::by_key(&mut all, |(theirs, c)| (c.from, c.to, *theirs));
    let mut out = String::new();
    let mut at = 0;
    let mut theirs_lines = 0;
    let mut i = 0;
    while i < all.len() {
        // The changes that touch each other: this one and those starting before its end.
        let mut j = i + 1;
        let (start, mut end) = (all[i].1.from, all[i].1.to);
        while j < all.len() {
            let c = &all[j].1;
            // Two that add at one place touch in any case: nobody knows their order.
            let both_add = c.to == start && end == start;
            if c.from > end || (!apart && c.from == end && !both_add) {
                break;
            }
            end = end.max(c.to);
            j += 1;
        }
        let group = &all[i..j];
        let one = match group {
            [(_, c)] => c,
            // Both sides made the same change.
            [(false, a), (true, b)] if a == b => a,
            _ => {
                return Err(Conflict {
                    line: group[0].1.from + 1,
                });
            }
        };
        if group.iter().any(|(theirs, _)| *theirs) {
            theirs_lines += (one.to - one.from).max(one.with.len());
        }
        out.extend(b[at..one.from].iter().copied());
        out.extend(one.with.iter().copied());
        at = one.to;
        i = j;
    }
    out.extend(b[at..].iter().copied());
    Ok(Merged {
        text: out,
        theirs_lines,
    })
}

/// How many lines `new` has that `old` lacks, and `old` that `new` lacks: a changed line
/// counts as both.
pub fn added_and_removed(old: &str, new: &str) -> (usize, usize) {
    let (a, b) = (lines_of(old), lines_of(new));
    let same = same_lines(&a, &b).len();
    (b.len() - same, a.len() - same)
}

/// `typed`, a text as a browser's text box gives it (each line ending in LF), with the line
/// ends that `from`, the text it was filled with, has: each line kept from there its own, a
/// new one that of the line before it, at the start that of the first line. So a line nobody
/// touched keeps its bytes.
pub fn with_line_ends_of(from: &str, typed: &str) -> String {
    if !from.contains('\r') {
        return typed.to_string();
    }
    let (mut texts, mut ends) = (Vec::new(), Vec::new());
    let mut rest = from;
    while !rest.is_empty() {
        let at = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let end = match &rest[at..] {
            r if r.starts_with("\r\n") => "\r\n",
            r if r.starts_with('\r') => "\r",
            r if r.starts_with('\n') => "\n",
            _ => "",
        };
        texts.push(&rest[..at]);
        ends.push(end);
        rest = &rest[at + end.len()..];
    }
    let new: Vec<&str> = typed.split_terminator('\n').collect();
    let mut kept = vec![None; new.len()];
    for (o, n) in same_lines(&texts, &new) {
        kept[n] = Some(ends[o]).filter(|e| !e.is_empty());
    }
    let mut last = ends[0];
    let mut out = String::with_capacity(typed.len() + new.len());
    for (k, line) in new.iter().enumerate() {
        last = kept[k].unwrap_or(last);
        out.push_str(line);
        if k + 1 < new.len() || typed.ends_with('\n') {
            out.push_str(last);
        }
    }
    out
}

/// A text as a browser's text box holds it: every line ending in LF.
pub fn in_text_box(text: &str) -> String {
    match text.contains('\r') {
        true => text.replace("\r\n", "\n").replace('\r', "\n"),
        false => text.to_string(),
    }
}

/// What is said of a long value whose words are the same.
pub const ONLY_SPACING: &str = "only line breaks or spacing changed";

/// Whether two texts have the same words, however they are spaced.
pub fn same_words(old: &str, new: &str) -> bool {
    old.split_whitespace().eq(new.split_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unified(hs: &[Hunk]) -> String {
        let mut out = String::new();
        for h in hs {
            out.push_str(&format!(
                "@@ -{},{} +{},{} @@\n",
                h.old_start, h.old_len, h.new_start, h.new_len
            ));
            for l in &h.lines {
                let sign = match l.op {
                    Op::Equal => ' ',
                    Op::Delete => '-',
                    Op::Insert => '+',
                };
                out.push_str(&format!("{sign}{}\n", l.text));
            }
        }
        out
    }

    /// <tyr-item id="1e29e162-96c9-4363-886c-5986e8ec9751" type="unittest">
    /// A line diff in hunks with context and line numbers; changed words marked in
    /// replaced lines that resemble each other and not in unrelated ones; empty sides;
    /// whitespace-only and re-wrapped changes ignored on request.
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_hunks() {
        let old = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";
        let new = "one\ntwo\nthree\nfour\nFIVE\nsix\nseven\neight\nnine\nten\n";
        let o = Options {
            context: 1,
            ..Options::default()
        };
        assert_eq!(
            unified(&hunks(old, new, &o)),
            "@@ -4,3 +4,3 @@\n four\n-five\n+FIVE\n six\n@@ -9,1 +9,2 @@\n nine\n+ten\n"
        );
        // With enough context the hunks join; the whole text for the largest context.
        let all = hunks(
            old,
            new,
            &Options {
                context: usize::MAX,
                ..o
            },
        );
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].old_len, all[0].new_len), (9, 10));
        let l = &all[0].lines[4];
        assert_eq!((l.op, l.old_line, l.new_line), (Op::Delete, Some(5), None));
        assert!(hunks(old, old, &o).is_empty());

        // Similar lines: the changed words are marked on both sides.
        let h = hunks(
            "The brake shall engage when the pedal is pressed.\n",
            "The brake shall engage within 100 ms when the pedal is pressed.\n",
            &o,
        );
        let ins = &h[0].lines[1];
        assert_eq!(ins.op, Op::Insert);
        let changed: Vec<&str> = ins
            .segments
            .iter()
            .filter(|s| s.changed)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(changed.concat().trim(), "within 100 ms");
        let whole: String = ins.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(whole, ins.text);
        assert!(h[0].lines[0].segments.iter().all(|s| !s.changed));
        // Unrelated lines are not marked word by word.
        let h = hunks("alpha beta gamma\n", "one two three four\n", &o);
        assert!(h[0].lines.iter().all(|l| l.segments.is_empty()));

        // Empty sides.
        assert_eq!(
            unified(&hunks("", "a\nb\n", &o)),
            "@@ -0,0 +1,2 @@\n+a\n+b\n"
        );
        assert_eq!(unified(&hunks("a\n", "", &o)), "@@ -1,1 +0,0 @@\n-a\n");

        // Whitespace: indentation and re-wrapping are changes unless ignored.
        let w = Options {
            ignore_whitespace: true,
            ..o
        };
        let wrapped = ("a b c\nd e\n", "a b\nc d e\n");
        assert!(!hunks(wrapped.0, wrapped.1, &o).is_empty());
        assert!(hunks(wrapped.0, wrapped.1, &w).is_empty());
        assert!(!differ(wrapped.0, wrapped.1, &w) && differ(wrapped.0, wrapped.1, &o));
        assert_eq!(
            unified(&hunks("a\n  b\nc\n", "a\nb\nC\n", &w)),
            "@@ -2,2 +2,2 @@\n b\n-c\n+C\n"
        );
    }

    /// <tyr-item id="191a1b4d-5035-4e4a-8fef-37184b201e92" type="unittest">
    /// A word diff gives runs of kept, removed and added words; a text that was only
    /// wrapped differently is all kept, with the new text's line breaks. A text all gone or
    /// all new keeps its own.
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn word_runs() {
        let w = words(
            "The brake shall engage\nwhen the pedal is pressed.\n",
            "The brake shall\nengage within 100 ms when the pedal is released.\n",
        );
        let show: Vec<(Op, &str)> = w.iter().map(|w| (w.op, w.text.as_str())).collect();
        assert_eq!(
            show,
            [
                (Op::Equal, "The brake shall\nengage "),
                (Op::Insert, "within 100 ms "),
                (Op::Equal, "when the pedal is "),
                (Op::Delete, "pressed. "),
                (Op::Insert, "released.\n"),
            ]
        );
        let same = words("a b\nc\n", "a\nb c\n");
        assert_eq!(same.len(), 1);
        assert_eq!((same[0].op, same[0].text.as_str()), (Op::Equal, "a\nb c\n"));
        assert!(words("", "").is_empty());
        let text = "# Brake\n\nIt stops.\n- soon\n";
        for (old, new, op) in [(text, "", Op::Delete), ("", text, Op::Insert)] {
            let w = words(old, new);
            assert_eq!(w.len(), 1);
            assert_eq!((w[0].op, w[0].text.as_str()), (op, text));
        }
    }

    /// <tyr-item id="11bbd63a-cd62-461e-860a-0fa17e07a767" type="unittest">
    /// Lines removed from a text that stays keep their own line breaks and blank lines in a word
    /// diff, at its start, in its middle and at its end, entries that start alike whole; a
    /// word removed within a line or at its end, and a line that others replaced, make no new
    /// line. Words that ended the text stand apart from the word before them and from those that
    /// replaced them. CR LF makes no change and is not in what was removed.
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn removed_lines_keep_their_breaks() {
        // As a text: `[-removed-]`, `{+added+}`.
        let cases = [
            // A paragraph: at the start, in the middle, at the end; two; the last two lines.
            ("A b.\n\nC.\n", "C.\n", "[-A b.\n\n-]C.\n"),
            ("A.\n\nB c.\n\nD.\n", "A.\n\nD.\n", "A.\n\n[-B c.\n\n-]D.\n"),
            ("A.\n\nB c.\n", "A.\n", "A.\n[-\nB c.\n-]"),
            ("A.\n\nB\nc.", "A.", "A.[-\n\nB\nc.-]"),
            (
                "A.\n\nB.\n\nC.\n\nD.",
                "A.\n\nD.",
                "A.\n\n[-B.\n\nC.\n\n-]D.",
            ),
            // Entries that start alike, one nested.
            (
                "- when a;\n- when b;\n  - when c\n- when d\n",
                "- when a;\n- when d\n",
                "- when a;\n[-- when b;\n  - when c\n-]- when d\n",
            ),
            (
                "- the pump stops the valve\n- the valve opens\n",
                "- the valve opens\n",
                "[-- the pump stops the valve\n-]- the valve opens\n",
            ),
            ("- a\n  - b\n- c\n", "- a\n- c\n", "- a\n[-  - b\n-]- c\n"),
            ("- a\n  - b\n  - c", "- a\n  - c", "- a\n  [-- b\n  -]- c"),
            (
                "- a\n  - b\n  - c\n- d",
                "- a\n- c\n- d",
                "- a\n[-  - b\n-]- c\n- d",
            ),
            (
                "- when a\n- when a and b\n- c",
                "- when a and b\n- c",
                "[-- when a\n-]- when a and b\n- c",
            ),
            // Wrapped anew below it too.
            (
                "- a b\n- a c\n  d e\n",
                "- a c d\n  e\n",
                "[-- a b\n-]- a c d\n  e\n",
            ),
            // Within a line, at its end, at the text's, and a word that is a line.
            ("a b c\nd", "a c\nd", "a [-b -]c\nd"),
            ("a b\nc", "a\nc", "a\n[-b -]c"),
            ("a b\n", "a\n", "a\n[-b -]"),
            ("a\nb\nc\n", "a\nc\n", "a\n[-b\n-]c\n"),
            // Joined, and wrapped anew.
            ("A.\n\nB.\n", "A. B.\n", "A. B.\n"),
            ("A.\n\nB.\n\nC.\n", "A. C.\n", "A. [-B. -]C.\n"),
            ("a b\nc d\n", "a\nb c\nd\n", "a\nb c\nd\n"),
            // From the middle of a line on.
            ("a b.\n\nC.\n\nD.", "a\n\nD.", "a\n\n[-b.\n\nC.\n\n-]D."),
            ("a b\nc d e\n", "a e\n", "a [-b\nc d -]e\n"),
            // Replaced.
            (
                "A.\n\nB.\n\nC.",
                "A.\n\nX.\n\nC.",
                "A.\n\n[-B. -]{+X.\n\n+}C.",
            ),
            (
                "# B\n\nIt b.\n\nC.",
                "D.\n\nC.",
                "[-# B\n\nIt b.\n\n-]{+D.\n\n+}C.",
            ),
            ("A.\n\nb\nc", "A.\n\nd", "A.\n\n[-b\nc\n\n-]{+d+}"),
            ("a b", "a c", "a [-b -]{+c+}"),
            // The words that end the text: the space before them is theirs.
            ("It stops. Now.", "It stops.", "It stops.[- Now.-]"),
            ("a\n- b  c d", "a\n- b", "a\n- b[-  c d-]"),
            ("a b\nc", "a", "a[- b\nc-]"),
            ("a b c", "a d", "a [-b c -]{+d+}"),
        ];
        for (old, new, want) in cases {
            for ends in ["\n", "\r\n"] {
                let (old, new) = (old.replace('\n', ends), new.replace('\n', ends));
                let w = words(&old, &new);
                let of = |ops: [Op; 2]| -> Vec<&str> {
                    (w.iter().filter(|w| ops.contains(&w.op)))
                        .flat_map(|w| w.text.split_whitespace())
                        .collect()
                };
                // No word is lost, the new text keeps every byte.
                assert!(
                    of([Op::Equal, Op::Delete])
                        .into_iter()
                        .eq(old.split_whitespace())
                );
                let now = w.iter().filter(|w| w.op != Op::Delete);
                assert_eq!(now.map(|w| w.text.as_str()).collect::<String>(), new);
                let shown: String = (w.iter())
                    .map(|w| match w.op {
                        Op::Equal => w.text.clone(),
                        Op::Delete => format!("[-{}-]", w.text),
                        Op::Insert => format!("{{+{}+}}", w.text),
                    })
                    .collect();
                assert!(ends == "\n" || !shown.replace("\r\n", "").contains('\r'));
                assert!(
                    w.iter()
                        .all(|w| w.op != Op::Delete || !w.text.contains('\r'))
                );
                assert_eq!(shown.replace("\r\n", "\n"), want, "{old:?} {new:?}");
            }
        }
        // Linear in the text, however many entries were removed.
        let text = |n: usize, one: &str| -> String {
            (0..n).map(|k| format!("- entry {k}\n{one}")).collect()
        };
        let of = |n| (text(n, "- entry of old\n"), text(n, ""));
        let (small, large) = (of(50), of(800));
        let run = |(a, b): &(String, String)| drop(words(a, b));
        let g = crate::growth::growth(50, || run(&small), || run(&large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }

    /// <tyr-item id="f86d646d-414b-4682-9e26-ced96eeba4eb" type="unittest">
    /// Two edits of one text merge by lines: a title change and a body change both stay,
    /// the same change on both sides is taken once, CR LF line ends are kept, and changes
    /// to the same or neighbouring lines are a conflict at the first such line.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn three_way_merge() {
        let base = "### Title\n\nFirst line.\nSecond line.\nThird line.\n";
        let theirs = "### New title\n\nFirst line.\nSecond line.\nThird line.\n";
        let mine = "### Title\n\nFirst line.\nSecond line.\nThird line, longer.\nFourth.\n";
        let m = merge(base, mine, theirs).unwrap();
        assert_eq!(
            m.text,
            "### New title\n\nFirst line.\nSecond line.\nThird line, longer.\nFourth.\n"
        );
        assert_eq!(m.theirs_lines, 1);
        // Nothing of theirs changed: mine as it is.
        assert_eq!(merge(base, mine, base).unwrap().text, mine);
        assert_eq!(merge(base, mine, base).unwrap().theirs_lines, 0);
        // The same change on both sides.
        assert_eq!(merge(base, theirs, theirs).unwrap().text, theirs);
        // Neighbouring lines: a conflict, at the first line either side changed.
        let next = "### Title\n\nFirst line.\nSecond line, theirs.\nThird line.\n";
        assert_eq!(merge(base, mine, next), Err(Conflict { line: 4 }));
        // The same line changed apart.
        let other = "### Title\n\nFirst line.\nSecond line.\nThird, theirs.\n";
        assert_eq!(merge(base, mine, other), Err(Conflict { line: 5 }));
        // CR LF kept, a line inserted by theirs at the end and one changed by mine.
        let crlf = "a\r\nb\r\nc\r\n";
        let m = merge(crlf, "A\r\nb\r\nc\r\n", "a\r\nb\r\nc\r\nd\r\n").unwrap();
        assert_eq!(m.text, "A\r\nb\r\nc\r\nd\r\n");
        assert_eq!(m.theirs_lines, 1);
        // Every line counts, of one change too: four added after one, two for one, two gone.
        let lines = |theirs| {
            merge("a\nb\nc\n", "a\nb\nc\n", theirs)
                .unwrap()
                .theirs_lines
        };
        assert_eq!(lines("a\n1\n2\n3\n4\nb\nc\n"), 4);
        assert_eq!(lines("a\nB\nB2\nc\n"), 2);
        assert_eq!(lines("a\n"), 2);
    }

    /// <tyr-item id="8feb488f-cba6-4dbe-86c8-ffeed1631e43" type="unittest">
    /// An entry added between two that start alike is no safe merge with a change of the
    /// lines they share: the change could end in the other entry. A paragraph added after one
    /// that was changed, where only the empty line repeats, is one, and so are two entries
    /// added in different places.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_merge_among_lines_that_repeat() {
        let rule = |name: &str, from: &str| {
            format!("  - name: {name}\n    review: true\n    from: [{from}]\n")
        };
        let of = |rules: &[String]| format!("links:\n{}", rules.concat());
        let (test, analysis) = (rule("verifies", "test"), rule("verifies", "analysis"));
        let base = of(&[test.clone(), analysis.clone()]);
        // They add a rule between the two; I rename the second.
        let theirs = of(&[test.clone(), rule("verifies", "review"), analysis.clone()]);
        let mine = of(&[test.clone(), rule("analyses", "analysis")]);
        assert!(merge(&base, &mine, &theirs).is_err());
        assert!(merge(&base, &theirs, &mine).is_err());
        // One added at the end stands in no other's way.
        let theirs = of(&[test.clone(), analysis.clone(), rule("verifies", "review")]);
        let mine = of(&[rule("tests", "test"), analysis.clone()]);
        assert_eq!(
            merge(&base, &mine, &theirs).unwrap().text,
            of(&[rule("tests", "test"), analysis, rule("verifies", "review")])
        );
        let m = merge(
            "One.\n\nTwo.\n",
            "One, mine.\n\nTwo.\n",
            "One.\n\nNew.\n\nTwo.\n",
        );
        assert_eq!(m.unwrap().text, "One, mine.\n\nNew.\n\nTwo.\n");
    }

    /// <tyr-item id="741deda6-d969-4cc6-ab78-e1e417653178" type="unittest">
    /// A text from a browser's text box gets the line ends of the text the box was filled
    /// with: unchanged it is that text byte for byte, with CR LF, CR, a mix of them, a byte
    /// order mark, and with or without a last line end; a changed line keeps the others as they
    /// were.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_ends_survive_a_text_box() {
        for from in [
            "a\r\nb\r\n",
            "a\r\nb",
            "\u{feff}a\r\nb\nc\rd\r\n\r\n",
            "a\nb\n",
            "",
            "\r\n",
        ] {
            assert_eq!(with_line_ends_of(from, &in_text_box(from)), from);
        }
        let from = "a\r\nb\nc\r\nd";
        assert_eq!(
            with_line_ends_of(from, "a\nB\nnew\nc\nd"),
            "a\r\nB\r\nnew\r\nc\r\nd"
        );
        assert_eq!(
            with_line_ends_of(from, "a\nb\nc\nd\n"),
            "a\r\nb\nc\r\nd\r\n"
        );
        assert_eq!(with_line_ends_of(from, "new\na\nb"), "new\r\na\r\nb");
        assert_eq!(added_and_removed("a\nb\nc\n", "a\nB\nc\nd\n"), (2, 1));
        assert_eq!(added_and_removed("a\n", "a\n"), (0, 0));
    }

    /// <tyr-item id="a4c29297-58b6-46b0-9273-d7f9a0995ae3" type="unittest">
    /// A value is long from 41 characters on, counted as characters and not bytes, or
    /// with a line break, in either version, also when the other has none.
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_and_short_values() {
        let of = |n: usize| "é".repeat(n);
        assert!(!is_long(Some(&of(40)), Some(&of(40))));
        assert!(is_long(Some(&of(41)), Some("x")));
        assert!(is_long(Some("x"), Some(&of(41))));
        assert!(is_long(None, Some(&of(41))) && !is_long(None, Some(&of(40))));
        assert!(is_long(Some("a\nb"), None));
        assert!(!is_long(None, None));
    }
}
