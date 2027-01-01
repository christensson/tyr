//! A text's code blocks in a change report: compared by lines and shown as a `diff` block,
//! where marks would show as text; the words around them as [`super::word_diff`] has them.
//!
//! The dangerous error is a line that the report leaves out, shows twice or joins to another:
//! so the lines come from the two texts, never from the words, which don't keep a removed
//! line's end nor a changed indent. Read without the `+` lines a block is the old one,
//! without the `-` lines the new one.

use tyr_core::api::report::{DiffMarks, Words};
use tyr_core::diff::{Op, same_lines};

use super::{by_words, marked_lines, quote, word_diff};

/// How many of the blocks that follow are looked at for the one that an old block became.
const AHEAD: usize = 8;

/// A block's lines, the fences included, and where it is, to the end of its last line.
type Placed<'a> = (std::ops::Range<usize>, Vec<&'a str>);

/// Whether `text` holds a fenced code block.
pub(super) fn holds_block(text: &str) -> bool {
    text.lines().any(|l| fence(l).is_some())
}

/// Two texts compared as a quote, of which one holds a code block. With `spacing`, lines that
/// differ only in white space differ.
pub(super) fn diff(old: &str, new: &str, spacing: bool, marks: DiffMarks) -> String {
    let none = |t: &str| t.trim().is_empty();
    // All new or all gone: as it is, which the item's line says.
    if none(old) || none(new) {
        let text = if none(new) { old } else { new };
        return word_diff(&by_words("", text), marks);
    }
    let (a, b) = (blocks(old), blocks(new));
    let pairs = paired(&a, &b, spacing);
    // Each block stands as one word in the texts that are compared by words, the two of a pair
    // as the same word.
    let mark = ('\u{e000}'..='\u{f8ff}')
        .find(|&c| !old.contains(c) && !new.contains(c))
        .unwrap_or('\u{e000}');
    let named = |text: &str, all: &[Placed], names: &[usize]| {
        let (mut out, mut at) = (String::new(), 0);
        for (k, (range, _)) in all.iter().enumerate() {
            out.push_str(&text[at..range.start]);
            out.push_str(&format!("{mark}{}{mark}", names[k]));
            at = range.end;
        }
        out + &text[at..]
    };
    // Both in the order of their blocks.
    let of_old: Vec<usize> = (0..pairs.len()).filter(|&k| pairs[k].0.is_some()).collect();
    let of_new: Vec<usize> = (0..pairs.len()).filter(|&k| pairs[k].1.is_some()).collect();
    let words = by_words(&named(old, &a, &of_old), &named(new, &b, &of_new));
    let mut out = String::new();
    let mut run: Vec<Words> = Vec::new();
    // What ends the line of a block is not of the words after it.
    let mut after_block = false;
    for w in words {
        for (k, piece) in w.text.split(mark).enumerate() {
            if k % 2 == 1 {
                lines_of(&mut out, &mut run, marks);
                let pair = piece.parse().ok().and_then(|n: usize| pairs.get(n));
                let Some(&(i, j)) = pair else { continue };
                let (old, new) = (i.map(|i| &*a[i].1), j.map(|j| &*b[j].1));
                match w.op {
                    Op::Equal => block(&mut out, old.unwrap_or(&[]), new.unwrap_or(&[]), spacing),
                    Op::Delete => block(&mut out, old.unwrap_or(&[]), &[], spacing),
                    Op::Insert => block(&mut out, &[], new.unwrap_or(&[]), spacing),
                }
                after_block = true;
                continue;
            }
            let mut piece = piece;
            if std::mem::take(&mut after_block) {
                let end = piece.strip_prefix("\r\n");
                let end = end.or_else(|| piece.strip_prefix(['\n', ' ']));
                piece = end.unwrap_or(piece);
            }
            if !piece.is_empty() {
                run.push(Words {
                    op: w.op,
                    text: piece.to_string(),
                });
            }
        }
    }
    lines_of(&mut out, &mut run, marks);
    quote(&out)
}

/// The words of `run`, which a block or the text's end follows, as lines.
fn lines_of(out: &mut String, run: &mut Vec<Words>, marks: DiffMarks) {
    let Some(last) = run.last() else { return };
    let ended = last.text.ends_with('\n');
    out.push_str(&marked_lines(run, false, marks));
    // The line after that end is the block's.
    if ended {
        out.pop();
    }
    run.clear();
}

/// The code blocks of `text`.
fn blocks(text: &str) -> Vec<Placed<'_>> {
    let mut out: Vec<Placed> = Vec::new();
    let mut open: Option<(u8, usize)> = None;
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        let line = l.strip_suffix('\n').unwrap_or(l);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let end = at + line.len();
        match open {
            None => {
                open = fence(line);
                if open.is_some() {
                    out.push((at..end, vec![line]));
                }
            }
            Some((c, n)) => {
                let (range, lines) = out.last_mut().expect("an open block");
                range.end = end;
                lines.push(line);
                if closes(line, c, n) {
                    open = None;
                }
            }
        }
        at += l.len();
    }
    out
}

/// Which old block became which new one, in the order of the texts: the same lines, then what
/// stands between such a pair and the next and shares at least half of its lines, or is alone
/// there.
fn paired(a: &[Placed], b: &[Placed], spacing: bool) -> Vec<(Option<usize>, Option<usize>)> {
    let whole = |all: &[Placed]| -> Vec<String> {
        (all.iter())
            .map(|(_, lines)| keys(lines, spacing).join("\n"))
            .collect()
    };
    let (ka, kb) = (whole(a), whole(b));
    let ra: Vec<&str> = ka.iter().map(String::as_str).collect();
    let rb: Vec<&str> = kb.iter().map(String::as_str).collect();
    let mut same = same_lines(&ra, &rb);
    same.push((a.len(), b.len()));
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (to_i, to_j) in same {
        let alone = to_i - i == 1 && to_j - j == 1;
        while i < to_i {
            let became = (j..to_j.min(j + AHEAD)).find(|&j| alone || alike(&a[i].1, &b[j].1));
            if let Some(k) = became {
                out.extend((j..k).map(|j| (None, Some(j))));
                j = k + 1;
            }
            out.push((Some(i), became));
            i += 1;
        }
        out.extend((j..to_j).map(|j| (None, Some(j))));
        if to_i < a.len() || to_j < b.len() {
            out.push((Some(to_i), Some(to_j)));
        }
        (i, j) = (to_i + 1, to_j + 1);
    }
    out
}

/// Whether two blocks share at least half the lines of the longer one, its fences aside.
fn alike(a: &[&str], b: &[&str]) -> bool {
    let (a, b) = (inner(a), inner(b));
    2 * same_lines(a, b).len() >= a.len().max(b.len())
}

/// The lines between a block's fences.
fn inner<'l, 'a>(block: &'l [&'a str]) -> &'l [&'a str] {
    let end = block.len() - usize::from(closed(block));
    block.get(1..end).unwrap_or(&[])
}

fn closed(block: &[&str]) -> bool {
    let opened = block.first().and_then(|l| fence(l));
    block.len() > 1 && opened.is_some_and(|(c, n)| closes(block[block.len() - 1], c, n))
}

/// The lines as they are compared.
fn keys(lines: &[&str], spacing: bool) -> Vec<String> {
    (lines.iter())
        .map(|l| match spacing {
            true => l.to_string(),
            false => l.split_whitespace().collect::<Vec<_>>().join(" "),
        })
        .collect()
}

/// A block of both texts, or of one (the other empty): as it is where nothing changed, else its
/// lines as a `diff` block. The fences are among these where they changed themselves.
fn block(out: &mut String, old: &[&str], new: &[&str], spacing: bool) {
    let mut put = |lines: &[String]| {
        for l in lines {
            out.push_str(l);
            out.push('\n');
        }
    };
    let (ka, kb) = (keys(old, spacing), keys(new, spacing));
    if ka == kb {
        put(&new.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        return;
    }
    let of_one = old.is_empty() || new.is_empty();
    // The fence of a list's entry holds its marker too.
    let listed = |b: &[&str]| b.first().is_some_and(|l| marker(l.trim_start()) > 0);
    let fences =
        listed(old) || listed(new) || !of_one && (ka[0] != kb[0] || closed(old) != closed(new));
    let bare = of_one && inner(old).is_empty() && inner(new).is_empty();
    let (old, new) = match fences || bare {
        true => (old, new),
        false => (inner(old), inner(new)),
    };
    let (ka, kb) = (keys(old, spacing), keys(new, spacing));
    let ra: Vec<&str> = ka.iter().map(String::as_str).collect();
    let rb: Vec<&str> = kb.iter().map(String::as_str).collect();
    let mut lines = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut same = same_lines(&ra, &rb);
    same.push((old.len(), new.len()));
    for (to_i, to_j) in same {
        lines.extend(old[i..to_i].iter().map(|l| format!("-{l}")));
        lines.extend(new[j..to_j].iter().map(|l| format!("+{l}")));
        lines.extend(new.get(to_j).map(|l| format!(" {l}")));
        (i, j) = (to_i + 1, to_j + 1);
    }
    // No line of it closes the block around it.
    let longest = (lines.iter())
        .map(|l| l.trim_start().bytes().take_while(|&b| b == b'`').count())
        .max();
    let fence = "`".repeat(longest.map_or(3, |n| (n + 1).max(3)));
    lines.insert(0, format!("{fence}diff"));
    lines.push(fence);
    put(&lines);
}

/// A fence opening a code block in `line`: its character and length.
pub(in crate::render) fn fence(line: &str) -> Option<(u8, usize)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let t = &t[marker(t)..];
    let c = *t.as_bytes().first()?;
    let n = t.bytes().take_while(|&b| b == c).count();
    // Code in a line of text (```` ```a``` ````) is no fence.
    let code = c == b'`' && t[n..].contains('`');
    (matches!(c, b'`' | b'~') && n >= 3 && !code).then_some((c, n))
}

/// The length of the list marker that `line` starts with (`- `, `1. `), its spaces included.
pub(in crate::render) fn marker(line: &str) -> usize {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let sign = match digits {
        0 => line.starts_with(['-', '*', '+']),
        _ => line[digits..].starts_with(['.', ')']),
    };
    let rest = line.get(digits + 1..).unwrap_or_default();
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    match sign && (1..=4).contains(&spaces) {
        true => digits + 1 + spaces,
        false => 0,
    }
}

/// `line` closes a code block opened by `n` of `c`.
pub(in crate::render) fn closes(line: &str, c: u8, n: usize) -> bool {
    let t = line.trim();
    t.len() >= n && t.bytes().all(|b| b == c)
}

#[cfg(test)]
mod tests;
