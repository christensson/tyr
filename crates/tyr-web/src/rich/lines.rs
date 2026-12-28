//! A block's Markdown laid out in lines after the text it came from: its line breaks, the
//! escapes the user wrote, and what is never split or changed (code, links, references,
//! formulas).

use super::{interrupts, starts_block};
use tyr_core::markdown::math_at;

/// What stands at one place of a line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece {
    /// A backslash and the character after it.
    Escape,
    /// Code, its backticks included.
    Code,
    /// A formula, its dollars included.
    Formula,
    Char,
}

/// The piece at byte `i` of `s`, and its length.
pub(super) fn piece(s: &str, i: usize) -> (Piece, usize) {
    let mut c = s[i..].chars();
    let Some(ch) = c.next() else {
        return (Piece::Char, 0);
    };
    match ch {
        '\\' => (Piece::Escape, 1 + c.next().map_or(0, char::len_utf8)),
        '`' => {
            let run = |at: usize| s[at..].bytes().take_while(|b| *b == b'`').count();
            let n = run(i);
            let mut j = i + n;
            while let Some(k) = s[j..].find('`') {
                let m = run(j + k);
                if m == n {
                    return (Piece::Code, j + k + m - i);
                }
                j += k + m;
            }
            (Piece::Char, n)
        }
        '$' => match math_at(s, i) {
            Some(m) => (Piece::Formula, m.len),
            None => (Piece::Char, 1),
        },
        _ => (Piece::Char, ch.len_utf8()),
    }
}

/// Every piece of `s`, with its text.
pub(super) fn pieces(s: &str) -> impl Iterator<Item = (Piece, &str)> {
    let mut i = 0;
    std::iter::from_fn(move || {
        let (p, n) = piece(s, i);
        i += n;
        (n > 0).then(|| (p, &s[i - n..i]))
    })
}

/// Lines as one text: their ends as spaces, but for a line break that is kept (after a
/// backslash) and one in a formula, which is written back as it is.
pub(super) fn soft(lines: &str) -> String {
    let mut out = String::with_capacity(lines.len());
    for (p, t) in pieces(lines) {
        match p {
            Piece::Escape | Piece::Formula => out.push_str(t),
            Piece::Code | Piece::Char => out.push_str(&t.replace('\n', " ")),
        }
    }
    out
}

/// The formulas of a text, their white space as one space.
pub(super) fn formulas(s: &str) -> Vec<String> {
    let formula = |(p, t): (Piece, &str)| {
        (p == Piece::Formula).then(|| t.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    pieces(s).filter_map(formula).collect()
}

/// A word, and what the line it starts is indented by; `None` where it starts none.
type Word = (String, Option<String>);

/// Markdown text as words: split at spaces and line ends outside code, formulas, […](…) and
/// references, and after a line break, which ends its word (`\` and the newline).
pub(super) fn words(s: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut cur = String::new();
    let (mut starts, mut link, mut tag) = (None, 0i32, false);
    let mut i = 0;
    while i < s.len() {
        let (p, n) = piece(s, i);
        let t = &s[i..i + n];
        i += n;
        let mut end = t == "\\\n";
        if p == Piece::Char {
            match t {
                "[" => link += 1,
                ")" if link > 0 => link -= 1,
                "<" if s[i..].starts_with("tyr-ref") => tag = true,
                ">" if tag && (cur.ends_with("</tyr-ref") || cur.ends_with('/')) => tag = false,
                " " | "\n" if link == 0 && !tag => end = true,
                _ => {}
            }
        }
        if !end || t.len() > 1 {
            cur.push_str(t);
        }
        if end {
            if !cur.is_empty() {
                words.push((std::mem::take(&mut cur), starts.take()));
            }
            if t.ends_with('\n') {
                let line = &s[i..];
                let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                starts = Some(line[..indent].to_string());
                i += indent;
            }
        }
    }
    if !cur.is_empty() {
        words.push((cur, starts));
    }
    words
}

/// A character of a word, whether a backslash stands before it that is no character of its
/// own, and whether it is text, or in a formula: neither in code, a link or a reference.
struct Unit {
    ch: char,
    escaped: bool,
    text: bool,
    formula: bool,
}

fn units(word: &str) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut link = false;
    // A reference is a word's own: its text holds no escapes of the user's.
    let tag = word.contains("<tyr-ref");
    for (p, t) in pieces(word) {
        link |= p == Piece::Char && t == "[";
        let text = !link && !tag;
        match p {
            Piece::Escape if t[1..].starts_with(|c: char| c.is_ascii_punctuation()) => {
                out.extend(t[1..].chars().map(|ch| Unit {
                    ch,
                    escaped: true,
                    text,
                    formula: false,
                }));
            }
            _ => out.extend(t.chars().map(|ch| Unit {
                ch,
                escaped: false,
                text: text && p == Piece::Char,
                formula: text && p == Piece::Formula,
            })),
        }
        link &= !(p == Piece::Char && t == ")");
    }
    out
}

/// The parts that two texts have in common, as pairs of places in both, in order: what is the
/// same from the start and from the end, and between these their longest common sequence.
fn common<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let lead = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = (a[lead..].iter().rev())
        .zip(b[lead..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (h, w) = (a.len() - lead - tail, b.len() - lead - tail);
    let mut pairs: Vec<(usize, usize)> = (0..lead).map(|k| (k, k)).collect();
    // Too long to compare one by one: what is between is new.
    if h * w <= 250_000 {
        let (a, b) = (&a[lead..], &b[lead..]);
        let mut len = vec![vec![0u32; w + 1]; h + 1];
        for i in (0..h).rev() {
            for j in (0..w).rev() {
                len[i][j] = if a[i] == b[j] {
                    len[i + 1][j + 1] + 1
                } else {
                    len[i + 1][j].max(len[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < h && j < w {
            if a[i] == b[j] {
                pairs.push((lead + i, lead + j));
                (i, j) = (i + 1, j + 1);
            } else if len[i + 1][j] >= len[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..tail).map(|k| (lead + h + k, lead + w + k)));
    pairs
}

/// The words `new`, in the place of `old`, with the backslashes the user wrote before the
/// characters that stayed. Never before a character that is always escaped as text: there
/// without one, it is markup. In a formula before any that has none: with a letter right
/// before its `$` it was text, shown without them.
fn as_escaped(new: &mut [String], old: &[Word]) {
    if !old.iter().any(|(w, _)| w.contains('\\')) {
        return;
    }
    let was: Vec<Unit> = old.iter().flat_map(|(w, _)| units(w)).collect();
    let mut now: Vec<Vec<Unit>> = new.iter().map(|w| units(w)).collect();
    let mut flat: Vec<&mut Unit> = now.iter_mut().flatten().collect();
    let chars = |u: &mut dyn Iterator<Item = &Unit>| u.map(|u| u.ch).collect::<Vec<_>>();
    let pairs = common(
        &chars(&mut was.iter()),
        &chars(&mut flat.iter().map(|u| &**u)),
    );
    for &(i, j) in &pairs {
        let is_slash = |k: usize| flat.get(k).is_some_and(|u| u.formula && u.ch == '\\');
        let slash = j > 0 && is_slash(j - 1) || is_slash(j) && is_slash(j + 1);
        let (w, n) = (&was[i], &mut flat[j]);
        let markup = matches!(n.ch, '\\' | '*' | '`' | '[' | ']' | '$');
        let fits = n.text && !markup || n.formula && !slash && n.ch != '$';
        n.escaped |= w.escaped && w.text && fits;
    }
    // Two characters that are markup together, the user escaped the second alone.
    for (i, j) in pairs {
        let second = flat.get(j + 1).is_some_and(|u| u.escaped);
        if second && !was[i].escaped && matches!(flat[j].ch, '<' | '~') {
            flat[j].escaped = false;
        }
    }
    for (word, units) in new.iter_mut().zip(now) {
        word.clear();
        for u in units {
            if u.escaped {
                word.push('\\');
            }
            word.push(u.ch);
        }
    }
}

/// Lines as one, without what they are indented by.
fn one_line(s: &str) -> String {
    let lines: Vec<&str> = s.split('\n').collect();
    match lines.as_slice() {
        [one] => one.to_string(),
        lines => lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" "),
    }
}

/// A word as it reads: without backslashes, a line's end in it or after it left out.
fn key(w: &str) -> String {
    let mut out = String::with_capacity(w.len());
    for (p, t) in pieces(w.strip_suffix("\\\n").unwrap_or(w)) {
        match p {
            Piece::Escape => out.push_str(&t[1..]),
            _ => out.push_str(t),
        }
    }
    one_line(&out)
}

/// What a block's text is written like.
pub(super) struct Like<'a> {
    /// The text or texts it came from.
    pub texts: Vec<&'a str>,
    /// The width they were wrapped at.
    pub width: Option<usize>,
    /// What precedes its first line, and the others.
    pub first: &'a str,
    pub rest: &'a str,
    /// It stands where it stood: its lines keep what they were indented by.
    pub in_place: bool,
}

/// Markdown text (`s`) written as the text it came from: a line break before a word that kept
/// its place stays (the words matched as their longest common sequence), and so do the
/// escapes in it; only a line grown past the width is wrapped. A text with lines of a
/// sentence each keeps them so.
pub(super) fn laid_as(s: &str, like: &Like) -> String {
    let mut new: Vec<String> = words(s).into_iter().map(|w| w.0).collect();
    let mut old: Vec<Word> = Vec::new();
    for l in &like.texts {
        let lines: Vec<&str> = l.lines().map(str::trim_end).collect();
        // Where a text starts is no break of another one.
        old.extend(words(lines.join("\n").trim_start()));
    }
    let now: Vec<String> = new.iter().map(|w| key(w)).collect();
    let was: Vec<String> = old.iter().map(|w| key(&w.0)).collect();
    let mut breaks: Vec<Option<String>> = vec![None; new.len()];
    // The words that stayed, then the end of both.
    let mut pairs = common(&was, &now);
    pairs.push((old.len(), new.len()));
    // Words changed keep the breaks before them too: all where they changed one for one,
    // else the first.
    let (mut i, mut j) = (0, 0);
    for (a, b) in pairs {
        let (was, now) = (a - i, b - j);
        for k in 0..if was == now { was } else { was.min(now).min(1) } {
            if !opens_alone(&new[j + k]) {
                breaks[j + k] = old[i + k].1.clone();
            }
        }
        as_escaped(&mut new[j..b], &old[i..a]);
        if let Some((w, starts)) = old.get(a)
            && b < new.len()
        {
            breaks[b] = starts.clone();
            // Code, a link or a formula over a line's end.
            if w.trim_end().contains('\n') && one_line(w) == one_line(&new[b]) {
                new[b] = w.clone();
            } else {
                as_escaped(&mut new[b..=b], &old[a..=a]);
            }
        }
        (i, j) = (a + 1, b + 1);
    }
    lay(&new, &breaks, like)
}

/// Whether code or a formula could open a block where a line starts with it.
fn opens_alone(word: &str) -> bool {
    word.starts_with("```") || word.starts_with("$$") && word.ends_with("$$")
}

/// Words laid out in lines: a new line where `breaks` says and before a word that would
/// pass the width, but never before code or a formula that would open a block there; after
/// a word that ends in a line break always. A line that would start a block is escaped.
fn lay(words: &[String], breaks: &[Option<String>], like: &Like) -> String {
    let rest = like.rest;
    let indent = |was: Option<&str>| was.filter(|_| like.in_place).unwrap_or(rest).to_string();
    let mut out = String::new();
    // What precedes the line, the line, and whether it starts with a word: not the block's
    // first, nor a part of one.
    let (mut lead, mut line, mut whole) = (like.first.to_string(), String::new(), false);
    let end = |out: &mut String, lead: &str, line: &str, whole: bool| {
        out.push_str(lead);
        let digits = match whole && opens_block(line, rest) {
            true => line.bytes().take_while(u8::is_ascii_digit).count(),
            false => line.len(),
        };
        out.push_str(&line[..digits]);
        if digits < line.len() {
            out.push('\\');
            out.push_str(&line[digits..]);
        }
    };
    let long = |s: &str| s.chars().count();
    for (word, kept) in words.iter().zip(breaks) {
        let (word, broken) = match word.strip_suffix("\\\n") {
            Some(w) => (w, true),
            None => (word.as_str(), false),
        };
        let mut parts = word.split('\n');
        let part = parts.next().unwrap_or("");
        let past = like
            .width
            .is_some_and(|w| long(&lead) + long(&line) + 1 + long(part) > w && !opens_alone(word));
        if !line.is_empty() && (kept.is_some() || past) {
            end(&mut out, &lead, &line, whole);
            out.push('\n');
            (lead, whole) = (indent(kept.as_deref()), true);
            line.clear();
        } else if line.is_empty() && whole {
            // After a line break.
            lead = indent(kept.as_deref());
        }
        if !line.is_empty() && !word.is_empty() {
            line.push(' ');
        }
        line.push_str(part);
        // Its own line ends, where no line of it would start a block here.
        let fits = !(word.split('\n').skip(1)).any(|l| opens_block(l.trim_start(), rest));
        for part in parts {
            let text = part.trim_start();
            if fits {
                end(&mut out, &lead, &line, whole);
                out.push('\n');
                let was = &part[..part.len() - text.len()];
                (lead, whole) = (indent(Some(was).filter(|w| !w.is_empty())), false);
                line.clear();
            } else {
                line.push(' ');
            }
            line.push_str(text);
        }
        if broken {
            line.push('\\');
            end(&mut out, &lead, &line, whole);
            out.push('\n');
            (lead, whole) = (rest.to_string(), true);
            line.clear();
        }
    }
    if !line.is_empty() || words.is_empty() {
        end(&mut out, &lead, &line, whole);
    }
    out
}

/// Whether `line`, after the first of its block, would start a block: in a list's item
/// (behind `rest`) any marker does, in a paragraph only what ends one.
pub(super) fn opens_block(line: &str, rest: &str) -> bool {
    // Code, a reference or another tag is no text to escape.
    if line.starts_with('`') {
        return false;
    }
    if let Some(tag) = line.strip_prefix('<') {
        return !tag.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c));
    }
    let under = tyr_core::markdown::setext_underline(line).is_some() || line == "-";
    under
        || match rest.is_empty() {
            true => interrupts(line),
            false => starts_block(line),
        }
}
