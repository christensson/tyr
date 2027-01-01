//! The text of an item or a field, compared for a report: in lines of pieces that are in both
//! texts or in one, its code blocks by lines ([`super::code`]).

use super::tree::{Entry, Line, Part, Piece, Quote, Quoted, code};
use crate::api::diff::FieldDiff;
use crate::api::report::Words;
use crate::diff::{ONLY_SPACING, Op, same_words};

/// Two texts compared by words, and their code blocks by lines; one all new or all gone is in
/// one piece. With `spacing`, a line of code that differs only in white space differs.
pub(super) fn compared(old: &str, new: &str, spacing: bool) -> Quote {
    match super::code::holds_block(old) || super::code::holds_block(new) {
        true => Quote {
            lines: super::code::diff(old, new, spacing),
            plain: false,
        },
        false => of_words(&by_words(old, new)),
    }
}

/// A word diff, in the text's lines.
pub(super) fn of_words(words: &[Words]) -> Quote {
    // A text all new (or all gone) reads better unmarked: the item's line says so.
    let whole = words.iter().all(|w| w.op == words[0].op);
    Quote {
        lines: lines(words, whole),
        plain: false,
    }
}

pub(super) fn by_words(old: &str, new: &str) -> Vec<Words> {
    (crate::diff::words(old, new).into_iter())
        .map(|w| Words {
            op: w.op,
            text: w.text,
            within: w.within,
        })
        .collect()
}

/// The lines of a word diff, marked unless the text is all new or all gone (`whole`): after a
/// line's Markdown prefix (heading, list or quote marker); no piece crosses a line.
pub(super) fn lines(words: &[Words], whole: bool) -> Vec<Quoted> {
    let mut lines: Vec<Vec<(Op, &str)>> = vec![Vec::new()];
    // The lines that start with what was removed from the middle of one.
    let mut within = vec![false];
    for w in words {
        #[cfg(test)]
        crate::growth::step_by(w.text.len());
        for (k, piece) in w.text.split('\n').enumerate() {
            if k > 0 {
                lines.push(Vec::new());
                within.push(false);
            }
            if !piece.is_empty() {
                let line = lines.last_mut().expect("a line");
                if line.is_empty() && k == 0 && w.within {
                    *within.last_mut().expect("a line") = true;
                }
                line.push((w.op, piece));
            }
        }
    }
    (lines.iter().zip(within))
        .map(|(l, within)| Quoted::Words(pieces(l, whole, within)))
        .collect()
}

fn pieces(l: &[(Op, &str)], whole: bool, within: bool) -> Vec<Piece> {
    let equal = |text: &str| piece(Op::Equal, text);
    if whole || l.iter().all(|(o, _)| *o == Op::Equal) {
        return l.iter().map(|(_, t)| equal(t)).collect();
    }
    let side = |left_out: Op| -> String {
        (l.iter().filter(|(o, _)| *o != left_out))
            .map(|(_, t)| *t)
            .collect()
    };
    // The line's Markdown prefix, as the new line has it (the old one, when the line is gone),
    // stands before any changed word.
    let new = side(Op::Delete);
    let (basis, left_out) = match new.trim().is_empty() {
        true => (side(Op::Insert), Op::Insert),
        false => (new, Op::Delete),
    };
    let p = match within && left_out == Op::Insert {
        true => 0,
        false => prefix_len(&basis),
    };
    // A marker that began a line of the old text, and not all of it, is what the new one replaced.
    let old = side(Op::Insert);
    let old = old.trim_end();
    let marker = |text: &str| !within && prefix_len(text) == text.len() && old.len() > text.len();
    let mut out = Vec::new();
    // The indent of a kept line can end what was removed above it.
    if let Some(&(Op::Delete, indent)) = l.first()
        && p > 0
        && left_out == Op::Delete
        && indent.trim().is_empty()
    {
        out.push(equal(indent));
    }
    if p > 0 {
        out.push(equal(&basis[..p]));
    }
    let mut left = p;
    for &(op, text) in l {
        let mut text = text;
        if left > 0 {
            if op == left_out {
                // The other side's own marker, replaced by this one.
                if text.trim().is_empty() || marker(text) {
                    continue;
                }
            } else {
                let n = left.min(text.len());
                text = &text[n..];
                left -= n;
            }
        }
        let body = text.trim();
        if body.is_empty() || op == Op::Equal {
            out.extend((!text.is_empty()).then(|| equal(text)));
            continue;
        }
        // White space is never marked.
        let lead = text.len() - text.trim_start().len();
        let end = lead + body.len();
        out.extend((lead > 0).then(|| equal(&text[..lead])));
        out.push(piece(op, body));
        out.extend((end < text.len()).then(|| equal(&text[end..])));
    }
    out
}

fn piece(op: Op, text: &str) -> Piece {
    Piece {
        op,
        parts: vec![Part::Text(text.to_string())],
    }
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
pub(super) fn field(f: &FieldDiff) -> Entry {
    // A long value is compared by words, as the text is.
    if f.is_long() {
        return long_field(f);
    }
    let name = code(&f.name).say(": ");
    let v = |l: Line, v: &Option<String>| match v {
        Some(v) => l.code(v),
        None => l.say("(none)"),
    };
    if f.added.is_empty() && f.removed.is_empty() {
        return v(v(name, &f.old).say(" → "), &f.new).into();
    }
    let list = |sign: &str, l: &[String]| {
        let all = Line::join(l.iter().map(code), ", ");
        (!l.is_empty()).then(|| Line::default().say(sign).and(all))
    };
    let parts = [list("+ ", &f.added), list("− ", &f.removed)];
    name.and(Line::join(parts.into_iter().flatten(), "; "))
        .into()
}

/// A long value's change as a word diff below its name, in the list of changes.
pub(super) fn long_field(f: &FieldDiff) -> Entry {
    let shown = |v: &Option<String>| match (v.as_deref().unwrap_or(""), f.markdown) {
        (v, true) => v.to_string(),
        (v, false) => as_written(v),
    };
    let (old, new) = (shown(&f.old), shown(&f.new));
    let (was, is, said) = match (&f.old, &f.new) {
        (None, _) => ("", &new, " added:"),
        // All gone: as it was, with its line breaks.
        (_, None) => ("", &old, " removed:"),
        (Some(o), Some(n)) if same_words(o, n) => {
            return code(&f.name).say(format!(": {ONLY_SPACING}")).into();
        }
        _ => (&*old, &new, ":"),
    };
    let mut quote = compared(was, is, true);
    if !f.markdown {
        signs(&mut quote);
    }
    Entry {
        line: code(&f.name).say(said),
        below: Vec::new(),
        quote: Some(quote),
    }
}

/// A value that is not Markdown, with each sign that Markdown would read as markup, and each
/// space of an indent, as `&#N;`: one that is such a sign in one text and none in the other
/// is another word, and an indent is part of its word. [`signs`] takes them out again.
fn as_written(v: &str) -> String {
    let line = |l: &str| {
        let indent = l.len() - l.trim_start().len();
        let text = &l[indent..];
        let mut out = "&#160;".repeat(l[..indent].chars().count());
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let mut before = ' ';
        let mut chars = text.chars().enumerate().peekable();
        while let Some((k, c)) = chars.next() {
            let after = chars.peek().map_or(' ', |(_, c)| *c);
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

/// The `&#N;` of [`as_written`] as [`Part::Sign`]: every `&` of the text itself is one, so that
/// none is taken for a sign that isn't.
fn signs(q: &mut Quote) {
    q.plain = true;
    let of = |t: String| {
        let mut out = Vec::new();
        let mut rest = &*t;
        while let Some(at) = rest.find("&#") {
            let after = &rest[at + 2..];
            let sign = after.split_once(';').and_then(|(n, rest)| {
                let c = n.parse().ok().and_then(char::from_u32)?;
                Some((c, rest))
            });
            // Never: a word is not cut in two.
            let Some((c, left)) = sign else { break };
            out.extend((at > 0).then(|| Part::Text(rest[..at].to_string())));
            out.push(Part::Sign(c));
            rest = left;
        }
        out.extend((!rest.is_empty()).then(|| Part::Text(rest.to_string())));
        out
    };
    for l in &mut q.lines {
        let Quoted::Words(pieces) = l else { continue };
        for p in pieces {
            let parts = std::mem::take(&mut p.parts);
            p.parts = (parts.into_iter())
                .flat_map(|p| match p {
                    Part::Text(t) => of(t),
                    sign => vec![sign],
                })
                .collect();
        }
    }
}
