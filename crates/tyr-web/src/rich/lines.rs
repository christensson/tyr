//! A block's Markdown laid out in lines after the text it came from: its line breaks, the
//! escapes the user wrote, and what is never split or changed (code, links, references,
//! formulas).

use super::{Inline, interrupts, marked, starts_block};
use tyr_core::markdown::Marks;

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

/// The piece at byte `i` of `s`, whose `marks` these are, and its length.
fn piece(s: &str, marks: &Marks, i: usize) -> (Piece, usize) {
    let mut c = s[i..].chars();
    let Some(ch) = c.next() else {
        return (Piece::Char, 0);
    };
    match ch {
        '\\' => (Piece::Escape, 1 + c.next().map_or(0, char::len_utf8)),
        '`' => match marks.code_len(i) {
            Some(n) => (Piece::Code, n),
            None => (
                Piece::Char,
                s[i..].bytes().take_while(|b| *b == b'`').count(),
            ),
        },
        // Around one of [`Whole`] it is none: that one's dollars would end it.
        '$' => match (marks.math_at(i)).filter(|m| !m.src.contains(|c| c as u32 >= PLANE)) {
            Some(m) => (Piece::Formula, m.len),
            None => (Piece::Char, 1),
        },
        _ => (Piece::Char, ch.len_utf8()),
    }
}

/// Every piece of `s`, with its text.
pub(super) fn pieces(s: &str) -> impl Iterator<Item = (Piece, &str)> {
    let (marks, mut i) = (Marks::of(s), 0);
    std::iter::from_fn(move || {
        let (p, n) = piece(s, &marks, i);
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

/// Formulas while the text around them is laid out: each one character of a private plane,
/// so that nothing beside it makes it text. `base`: the first of them.
#[derive(Default)]
pub(super) struct Whole {
    base: u32,
    of: Vec<String>,
}

/// The private plane the characters of [`Whole`] are from.
const PLANE: u32 = 0xF_0000;

impl Whole {
    /// `runs` with such a character for each formula, none that the text itself has.
    pub(super) fn of(runs: &[Inline]) -> (Whole, Vec<Inline>) {
        let used = runs.iter().filter_map(|r| match r.parts().0 {
            Inline::Text { text, .. } | Inline::Link { text, .. } | Inline::Code(text) => {
                text.chars().max()
            }
            _ => None,
        });
        let base = used.max().map_or(PLANE, |c| PLANE.max(c as u32 + 1));
        let mut whole = Whole {
            base,
            of: Vec::new(),
        };
        let runs = runs.iter().map(|r| match r.parts() {
            // A `\$` is an escape as any other.
            (Inline::AsWritten(src), bold, italic) if src != r"\$" => {
                let Some(c) = char::from_u32(base + whole.of.len() as u32) else {
                    return r.clone();
                };
                whole.of.push(src.clone());
                marked(Inline::AsWritten(c.to_string()), bold, italic)
            }
            _ => r.clone(),
        });
        let runs = runs.collect();
        (whole, runs)
    }

    /// Each formula on one line: a heading has no other.
    pub(super) fn on_one_line(mut self) -> Whole {
        self.of.iter_mut().for_each(|f| *f = f.replace('\n', " "));
        self
    }

    fn get(&self, c: char) -> Option<&str> {
        let k = (c as u32).checked_sub(self.base)?;
        self.of.get(k as usize).map(String::as_str)
    }

    /// `s` with the formulas themselves.
    pub(super) fn back(&self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match self.get(c) {
                Some(src) => out.push_str(src),
                None => out.push(c),
            }
        }
        out
    }
}

/// A word, what the line it starts is indented by (`None` where it starts none), and how
/// many spaces stand before it in its line.
type Word = (String, Option<String>, usize);

/// Markdown text as words: split at spaces and line ends outside code, formulas, […](…) and
/// references, and after a line break, which ends its word (`\` and the newline).
pub(super) fn words(s: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut cur = String::new();
    let (mut starts, mut link, mut tag, mut spaces) = (None, 0i32, false, 0);
    let (marks, mut i) = (Marks::of(s), 0);
    while i < s.len() {
        let (p, n) = piece(s, &marks, i);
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
                words.push((std::mem::take(&mut cur), starts.take(), spaces));
                spaces = 0;
            }
            spaces = if t == " " { spaces + 1 } else { 0 };
            if t.ends_with('\n') {
                let line = &s[i..];
                let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                starts = Some(line[..indent].to_string());
                i += indent;
            }
        }
    }
    if !cur.is_empty() {
        words.push((cur, starts, spaces));
    }
    words
}

/// A character of a word, whether a backslash stands before it that is no character of its
/// own, and whether it is text, or in a formula typed as text: neither in code, a link, a
/// reference or a formula of `whole`.
struct Unit {
    ch: char,
    escaped: bool,
    text: bool,
    formula: bool,
}

fn units(word: &str, whole: &Whole) -> Vec<Unit> {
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
            Piece::Char if t.chars().any(|c| whole.get(c).is_some()) => {
                out.extend(whole.back(t).chars().map(|ch| Unit {
                    ch,
                    escaped: false,
                    text: false,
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
pub(super) fn common<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let lead = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = (a[lead..].iter().rev())
        .zip(b[lead..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (h, w) = (a.len() - lead - tail, b.len() - lead - tail);
    let mut pairs: Vec<(usize, usize)> = (0..lead).map(|k| (k, k)).collect();
    // Too long to compare one by one: what is between is new.
    if h * w <= 4_000_000 {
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
/// without one, it is markup. In a formula before any that has none, if both its dollars
/// stayed: with a letter right before it, it was text, shown without them.
fn as_escaped(new: &mut [String], old: &[Word], whole: &Whole) {
    if !old.iter().any(|(w, ..)| w.contains('\\')) {
        return;
    }
    let was: Vec<Unit> = old.iter().flat_map(|(w, ..)| units(w, whole)).collect();
    let mut now: Vec<Vec<Unit>> = new.iter().map(|w| units(w, whole)).collect();
    let mut flat: Vec<&mut Unit> = now.iter_mut().flatten().collect();
    let chars = |u: &mut dyn Iterator<Item = &Unit>| u.map(|u| u.ch).collect::<Vec<_>>();
    let pairs = common(
        &chars(&mut was.iter()),
        &chars(&mut flat.iter().map(|u| &**u)),
    );
    // The formulas typed as text whose first and last characters both stayed.
    let stayed: std::collections::HashSet<usize> = pairs.iter().map(|p| p.1).collect();
    let mut known = vec![false; flat.len()];
    let mut j = 0;
    while j < flat.len() {
        let n = flat[j..].iter().take_while(|u| u.formula).count();
        if n > 0 && stayed.contains(&j) && stayed.contains(&(j + n - 1)) {
            known[j..j + n].fill(true);
        }
        j += n.max(1);
    }
    for &(i, j) in &pairs {
        let is_slash = |k: usize| flat.get(k).is_some_and(|u| u.formula && u.ch == '\\');
        let slash = j > 0 && is_slash(j - 1) || is_slash(j) && is_slash(j + 1);
        let (w, n) = (&was[i], &mut flat[j]);
        let markup = matches!(n.ch, '\\' | '*' | '`' | '[' | ']' | '$');
        let fits = n.text && !markup || known[j] && !slash && n.ch != '$';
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

/// How many spaces stand before each of the words `new`, `from` the words `old` (`None`: a
/// new one): those after a word stay with it, so a sentence added after two spaces, or one
/// taken out, leaves them where they were. After a new word there is one, but as many as
/// after the word it stands for, or the one before it, if that ends in the same `.` or `:`.
fn spaces(new: &[String], old: &[Word], from: &[Option<usize>]) -> Vec<usize> {
    let ends = |w: &str| w.chars().last().filter(|c| !c.is_alphanumeric());
    let after = |w: usize| old.get(w + 1).map_or(1, |o| o.2.max(1));
    let mut last: Option<usize> = None;
    (0..new.len())
        .map(|k| {
            // The word that stood before this one, and the last one that stayed.
            let was = [from[k].and_then(|w| w.checked_sub(1)), last];
            let n = match k.checked_sub(1).map(|p| (from[p], ends(&new[p]))) {
                None => 1,
                Some((Some(w), _)) => after(w),
                Some((None, end)) => (was.into_iter().flatten())
                    .find(|w| end.is_some() && end == ends(&old[*w].0))
                    .map_or(1, after),
            };
            last = from[k].or(last);
            n
        })
        .collect()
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
/// escapes in it and the spaces after it; only a line grown past the width is wrapped. A text with lines of a
/// sentence each keeps them so. The formulas of `whole` are put back.
pub(super) fn laid_as(s: &str, like: &Like, whole: &Whole) -> String {
    let mut new: Vec<String> = words(s).into_iter().map(|w| w.0).collect();
    let mut old: Vec<Word> = Vec::new();
    for l in &like.texts {
        let lines: Vec<&str> = l.lines().map(str::trim_end).collect();
        // Where a text starts is no break of another one.
        old.extend(words(lines.join("\n").trim_start()));
    }
    let now: Vec<String> = (new.iter())
        .map(|w| one_line(&whole.back(&key(w))))
        .collect();
    let was: Vec<String> = old.iter().map(|w| key(&w.0)).collect();
    let mut breaks: Vec<Option<String>> = vec![None; new.len()];
    let mut from: Vec<Option<usize>> = vec![None; new.len()];
    // The words that stayed, then the end of both.
    let mut pairs = common(&was, &now);
    pairs.push((old.len(), new.len()));
    // Words changed keep the breaks before them too: all where they changed one for one,
    // else the first.
    let (mut i, mut j) = (0, 0);
    for (a, b) in pairs {
        let (was, now) = (a - i, b - j);
        for k in 0..if was == now { was } else { was.min(now).min(1) } {
            if !opens_alone(&whole.back(&new[j + k])) {
                breaks[j + k] = old[i + k].1.clone();
            }
        }
        if was == now {
            (0..was).for_each(|k| from[j + k] = Some(i + k));
        }
        as_escaped(&mut new[j..b], &old[i..a], whole);
        if let Some((w, starts, _)) = old.get(a)
            && b < new.len()
        {
            from[b] = Some(a);
            breaks[b] = starts.clone();
            // Code, a link or a formula over a line's end.
            if w.trim_end().contains('\n') && one_line(w) == one_line(&whole.back(&new[b])) {
                new[b] = w.clone();
            } else {
                as_escaped(&mut new[b..=b], &old[a..=a], whole);
            }
        }
        (i, j) = (a + 1, b + 1);
    }
    for w in &mut new {
        *w = whole.back(w);
    }
    lay(&new, &breaks, &spaces(&new, &old, &from), like)
}

/// Whether code or a formula could open a block where a line starts with it.
fn opens_alone(word: &str) -> bool {
    word.starts_with("```") || word.starts_with("$$") && word.ends_with("$$")
}

/// Words laid out in lines, `spaces` before each: a new line where `breaks` says and before a word that would
/// pass the width, but never before code or a formula that would open a block there; after
/// a word that ends in a line break always. A line that would start a block is escaped.
fn lay(words: &[String], breaks: &[Option<String>], spaces: &[usize], like: &Like) -> String {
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
    for ((word, kept), spaces) in words.iter().zip(breaks).zip(spaces) {
        let (word, broken) = match word.strip_suffix("\\\n") {
            Some(w) => (w, true),
            None => (word.as_str(), false),
        };
        let mut parts = word.split('\n');
        let part = parts.next().unwrap_or("");
        let past = like
            .width
            .is_some_and(|w| long(&lead) + long(&line) + spaces + long(part) > w)
            && !opens_alone(word);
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
            line.push_str(&" ".repeat(*spaces));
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
    if line.starts_with(['`', '<']) {
        return false;
    }
    let under = tyr_core::markdown::setext_underline(line).is_some() || line == "-";
    under
        || match rest.is_empty() {
            true => interrupts(line),
            false => starts_block(line),
        }
}

#[cfg(test)]
mod tests {
    use super::super::{Edited, Kind, blocks, content, text, write_block};
    use super::Inline;

    /// `src` with `from` written `to` in its text, each space one, as a browser gives it.
    fn edited(src: &str, from: &str, to: &str) -> String {
        let b = &blocks(src).0[0];
        let mut runs = content(b).unwrap().remove(0);
        for r in &mut runs {
            if let Inline::Text { text: t, .. } = r {
                let edges = (t.starts_with(' '), t.ends_with(' '));
                let words = t.replacen(from, to, 1);
                let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                *t = format!(
                    "{}{words}{}",
                    ["", " "][edges.0 as usize],
                    ["", " "][edges.1 as usize]
                );
            }
        }
        let e = match b.kind {
            Kind::Heading(n) => Edited::Heading(n, runs),
            Kind::Quote => Edited::Quote(vec![Edited::Paragraph(runs)]),
            _ => Edited::Paragraph(runs),
        };
        write_block(&e, Some(src))
    }

    /// <tyr-item id="2bbf47ff-6a79-4547-91e1-8350be80b352" type="unittest">
    /// An edited paragraph, quote or heading keeps the spaces between its words where nobody
    /// typed: two after each full stop, also beside the word changed, at a line's end, beside
    /// a formula and code, and around a sentence added or taken out.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edits_keep_double_spaces() {
        let src =
            "Start in order.  Each step takes at most 5 ms.  No step is\nskipped.  All   end.";
        for (from, to) in [
            ("most", "most now"),
            ("Each", "Every"),
            ("order.", "turn."),
            ("is", "is ever"),
            ("skipped.", "left out."),
            ("ms.", "ms. New here."),
            ("Each step", "A"),
        ] {
            assert_eq!(
                edited(src, from, to).replace("ms. New", "ms.  New"),
                src.replacen(from, to, 1).replace("ms. New", "ms.  New"),
                "{from}"
            );
        }
        let out = edited(src, "Each step takes at most 5 ms.", "");
        assert_eq!(out, src.replace("Each step takes at most 5 ms.  ", ""));
        assert!(edited(src, "ms.", "ms. New here.").contains("ms.  New here.  No"));
        for src in [
            "The  value  $x  + 1$  is  word  `a  b`  here.",
            "> A  word.  And  more.",
            "## A  word  here",
        ] {
            assert_eq!(edited(src, "word", "change"), src.replace("word", "change"));
        }
        // Wrapped at the width with them.
        let long = format!("{}\nlast", "wwww  ".repeat(12).trim());
        let out = edited(&long, "last", "last  xxxx");
        assert_eq!(out, long.replace("last", "last xxxx"));
        assert_eq!(
            write_block(&Edited::Paragraph(vec![text("a  b")]), None),
            "a b"
        );
    }
}
