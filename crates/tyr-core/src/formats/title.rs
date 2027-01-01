//! Titles between Markdown and plain text: what a line shows when Markdown is rendered
//! ([`clean_title`]), and a plain title written so that it shows as itself
//! ([`title_as_markdown`]).

use std::borrow::Cow;

/// A title as plain text: the line as CommonMark renders it. Emphasis markers that pair are
/// left out, a link or image `[label](address)` is its label, a backslash before punctuation
/// gives that character, and every other character stays as written (`[°C]`, `2 * 3`, `t_max_`).
/// White space collapses. Code spans keep their backticks, since titles often name commands;
/// inside them nothing changes. `~~`, `<address>` and entities stay as they are.
pub fn clean_title(s: &str) -> String {
    clean(s, false)
}

/// [`clean_title`] in a source comment, where `__init__` is a name rather than bold text.
pub(super) fn clean_comment_title(s: &str) -> String {
    clean(s, true)
}

/// Whether a character of `s` may be markup; most titles hold none.
fn may_hold_markup(s: &str) -> bool {
    s.bytes()
        .any(|c| matches!(c, b'\\' | b'`' | b'*' | b'_' | b'['))
}

/// Whether `plain`, one of the functions above, leaves nothing of `s`.
pub(super) fn is_blank(s: &str, plain: fn(&str) -> String) -> bool {
    // A letter that starts it is no markup, so only another start needs the whole reading.
    match !s.starts_with(char::is_alphanumeric) && may_hold_markup(s) {
        true => plain(s).is_empty(),
        false => s.trim().is_empty(),
    }
}

/// A run of `*` or `_` that may open or close emphasis.
struct Delimiter {
    /// Its place in the text, and in the pieces.
    at: usize,
    piece: usize,
    byte: u8,
    /// Its length as written, and what of it is not used yet.
    written: usize,
    left: usize,
    opens: bool,
    closes: bool,
}

/// A `[` or `![` that may open a link or an image.
struct Bracket {
    piece: usize,
    image: bool,
    /// A link holds no other: `false` once one was made inside.
    active: bool,
    /// How many delimiters stand before it.
    delimiters: usize,
}

fn clean(s: &str, names: bool) -> String {
    if !may_hold_markup(s) {
        return collapsed(s.to_string());
    }
    collapsed(shown(s, names, &mut Vec::new()).concat())
}

/// Where the runs of `*` and `_` start of which emphasis uses some, in no order and some twice.
pub(crate) fn paired_marks(s: &str) -> Vec<usize> {
    let mut paired = Vec::new();
    shown(s, false, &mut paired);
    paired
}

/// The pieces of `s` that are shown, and in `paired` the runs of [`paired_marks`].
fn shown<'s>(s: &'s str, names: bool, paired: &mut Vec<usize>) -> Vec<&'s str> {
    let b = s.as_bytes();
    let mut pieces: Vec<&str> = Vec::new();
    let mut delimiters: Vec<Delimiter> = Vec::new();
    let mut brackets: Vec<Bracket> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        #[cfg(test)]
        crate::growth::step();
        match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                pieces.push(&s[i + 1..i + 2]);
                i += 2;
            }
            b'`' => {
                let end = code_span(b, i).unwrap_or_else(|| i + run(b, i));
                pieces.push(&s[i..end]);
                i = end;
            }
            b'<' => {
                let end = i + autolink(&b[i..]).unwrap_or(1);
                pieces.push(&s[i..end]);
                i = end;
            }
            c @ (b'!' | b'[') if c == b'[' || b.get(i + 1) == Some(&b'[') => {
                let image = c == b'!';
                let end = i + 1 + usize::from(image);
                brackets.push(Bracket {
                    piece: pieces.len(),
                    image,
                    active: true,
                    delimiters: delimiters.len(),
                });
                pieces.push(&s[i..end]);
                i = end;
            }
            b']' => {
                let link = brackets.pop().filter(|o| o.active).and_then(|open| {
                    let end = address_end(b, i + 1)?;
                    Some((open, end))
                });
                let Some((open, end)) = link else {
                    pieces.push(&s[i..i + 1]);
                    i += 1;
                    continue;
                };
                pieces[open.piece] = "";
                pair(&mut pieces, &mut delimiters, open.delimiters, paired);
                if !open.image {
                    // Those before one that is not active are not either.
                    let links = brackets.iter_mut().rev().filter(|o| !o.image);
                    links
                        .take_while(|o| {
                            #[cfg(test)]
                            crate::growth::step();
                            o.active
                        })
                        .for_each(|o| o.active = false);
                }
                i = end;
            }
            c @ (b'*' | b'_') => {
                let name = (names && c == b'_').then(|| dunder(s, i)).flatten();
                if let Some(end) = name {
                    pieces.push(&s[i..end]);
                    i = end;
                    continue;
                }
                let n = run(b, i);
                let (opens, closes) = flanking(s, i, i + n);
                if opens || closes {
                    delimiters.push(Delimiter {
                        at: i,
                        piece: pieces.len(),
                        byte: c,
                        written: n,
                        left: n,
                        opens,
                        closes,
                    });
                }
                pieces.push(&s[i..i + n]);
                i += n;
            }
            // Plain text, up to the next character that may be markup.
            _ => {
                let end = (b[i + 1..].iter())
                    .position(|c| {
                        matches!(c, b'\\' | b'`' | b'<' | b'!' | b'[' | b']' | b'*' | b'_')
                    })
                    .map_or(b.len(), |p| i + 1 + p);
                pieces.push(&s[i..end]);
                i = end;
            }
        }
    }
    pair(&mut pieces, &mut delimiters, 0, paired);
    pieces
}

/// `text` with its white space collapsed: one space between words, none around them.
fn collapsed(text: String) -> String {
    let b = text.as_bytes();
    let plain = b.first() != Some(&b' ')
        && b.last() != Some(&b' ')
        && b.iter().all(|c| (b' '..0x7f).contains(c))
        && !text.contains("  ");
    match plain {
        true => text,
        false => text.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// Pair the delimiters from `from` on, as CommonMark's "process emphasis" does: what a pair
/// uses is cut from its pieces, and its runs are added to `paired`. None is looked at again.
fn pair(
    pieces: &mut [&str],
    delimiters: &mut Vec<Delimiter>,
    from: usize,
    paired: &mut Vec<usize>,
) {
    // Below which no opener was found for a closer of this byte, that also opens or not, and
    // of this length modulo 3.
    let mut bottom = [[[from; 3]; 2]; 2];
    // The openers before the closer that are not used up, and stand inside no pair.
    let mut openers: Vec<usize> = Vec::new();
    let mut closer = from;
    while closer < delimiters.len() {
        let c = &delimiters[closer];
        let mut found = None;
        if c.closes && c.left > 0 {
            let low = &mut bottom[usize::from(c.byte == b'_')][usize::from(c.opens)][c.written % 3];
            let fits = |k: usize| {
                #[cfg(test)]
                crate::growth::step();
                let o = &delimiters[k];
                // The "multiple of 3" rule keeps `*foo**bar*` one emphasis.
                let odd = (o.closes || c.opens)
                    && (o.written + c.written).is_multiple_of(3)
                    && !(o.written.is_multiple_of(3) && c.written.is_multiple_of(3));
                o.byte == c.byte && !odd
            };
            found = (openers.iter().enumerate().rev())
                .take_while(|(_, k)| **k >= *low)
                .find(|(_, k)| fits(**k))
                .map(|(at, k)| (at, *k));
            if found.is_none() {
                *low = closer;
            }
        }
        let Some((at, opener)) = found else {
            if c.opens && c.left > 0 {
                openers.push(closer);
            }
            closer += 1;
            continue;
        };
        let used = if c.left >= 2 && delimiters[opener].left >= 2 {
            2
        } else {
            1
        };
        for k in [opener, closer] {
            let d = &mut delimiters[k];
            d.left -= used;
            paired.push(d.at);
            pieces[d.piece] = &pieces[d.piece][used..];
        }
        // What stands between the two pairs with nothing outside them.
        openers.truncate(at + usize::from(delimiters[opener].left > 0));
    }
    delimiters.truncate(from);
}

/// Whether the run of `*` or `_` at `from..to` can open and close emphasis.
fn flanking(s: &str, from: usize, to: usize) -> (bool, bool) {
    let before = s[..from].chars().next_back().unwrap_or(' ');
    let after = s[to..].chars().next().unwrap_or(' ');
    let (space_before, space_after) = (before.is_whitespace(), after.is_whitespace());
    let (mark_before, mark_after) = (punctuation(before), punctuation(after));
    let left = !space_after && (!mark_after || space_before || mark_before);
    let right = !space_before && (!mark_before || space_after || mark_after);
    match s.as_bytes()[from] {
        b'_' => (
            left && (!right || mark_before),
            right && (!left || mark_after),
        ),
        _ => (left, right),
    }
}

/// Whether `c` is punctuation to CommonMark as code hosts render it: ASCII punctuation, and
/// Unicode's category P. The standard library has no categories, so these are the ones of the
/// scripts and symbols most written; one of another script counts as a letter. Symbols such as
/// `°` do too: newer versions of CommonMark take them as punctuation, and
/// [`title_as_markdown`] writes what both read alike.
fn punctuation(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation();
    }
    matches!(c, '\u{a1}' | '\u{a7}' | '\u{ab}' | '\u{b6}'..='\u{b7}' | '\u{bb}' | '\u{bf}' | '\u{37e}' | '\u{387}' | '\u{55a}'..='\u{55f}' | '\u{589}'..='\u{58a}' | '\u{5be}' | '\u{5c0}' | '\u{5c3}' | '\u{5c6}' | '\u{5f3}'..='\u{5f4}' | '\u{609}'..='\u{60a}' | '\u{60c}'..='\u{60d}' | '\u{61b}' | '\u{61d}'..='\u{61f}' | '\u{66a}'..='\u{66d}' | '\u{6d4}' | '\u{964}'..='\u{965}' | '\u{970}' | '\u{e4f}' | '\u{e5a}'..='\u{e5b}' | '\u{10fb}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{2043}' | '\u{2045}'..='\u{2051}' | '\u{2053}'..='\u{205e}' | '\u{207d}'..='\u{207e}' | '\u{208d}'..='\u{208e}' | '\u{2308}'..='\u{230b}' | '\u{2329}'..='\u{232a}' | '\u{2768}'..='\u{2775}' | '\u{27c5}'..='\u{27c6}' | '\u{27e6}'..='\u{27ef}' | '\u{2983}'..='\u{2998}' | '\u{29d8}'..='\u{29db}' | '\u{29fc}'..='\u{29fd}' | '\u{2e00}'..='\u{2e2e}' | '\u{2e30}'..='\u{2e4f}' | '\u{2e52}'..='\u{2e5d}' | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{301f}' | '\u{3030}' | '\u{303d}' | '\u{30a0}' | '\u{30fb}' | '\u{fe10}'..='\u{fe19}' | '\u{fe30}'..='\u{fe61}' | '\u{fe63}' | '\u{fe68}' | '\u{fe6a}'..='\u{fe6b}' | '\u{ff01}'..='\u{ff03}' | '\u{ff05}'..='\u{ff0a}' | '\u{ff0c}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff1b}' | '\u{ff1f}'..='\u{ff20}' | '\u{ff3b}'..='\u{ff3d}' | '\u{ff3f}' | '\u{ff5b}' | '\u{ff5d}' | '\u{ff5f}'..='\u{ff65}')
}

/// How often the byte at `i` stands there in a row.
pub(crate) fn run(b: &[u8], i: usize) -> usize {
    b[i..].iter().take_while(|&&c| c == b[i]).count()
}

/// Where the code span that opens at `i` ends: after the next run of as many backticks.
pub(crate) fn code_span(b: &[u8], i: usize) -> Option<usize> {
    let n = run(b, i);
    let mut k = i + n;
    while k < b.len() {
        #[cfg(test)]
        crate::growth::step();
        if b[k] != b'`' {
            k += 1;
            continue;
        }
        let m = run(b, k);
        k += m;
        if m == n {
            return Some(k);
        }
    }
    None
}

/// The length of the `<address>` that starts `b`, whose characters are no markup.
fn autolink(b: &[u8]) -> Option<usize> {
    // An address holds no blank and no other `<`.
    let end = 1 + b[1..].iter().position(|&c| {
        #[cfg(test)]
        crate::growth::step();
        c <= b' ' || matches!(c, b'<' | b'>')
    })?;
    if b[end] != b'>' {
        return None;
    }
    let address = &b[1..end];
    let scheme = address.iter().position(|&c| c == b':')?;
    let named = (2..=32).contains(&scheme)
        && address[0].is_ascii_alphabetic()
        && (address[..scheme].iter())
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'));
    named.then_some(end + 1)
}

/// Where the address of a link ends whose `(` stands at `i`: `(address)`, `(<address>)`, with
/// a title in quotes or parentheses or without.
fn address_end(b: &[u8], i: usize) -> Option<usize> {
    let blank = |mut k: usize| {
        while b.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        k
    };
    if b.get(i) != Some(&b'(') {
        return None;
    }
    let mut k = blank(i + 1);
    if b.get(k) == Some(&b'<') {
        k += 1;
        while *b.get(k)? != b'>' {
            match b[k] {
                b'<' => return None,
                b'\\' if b.get(k + 1).is_some_and(u8::is_ascii_punctuation) => k += 2,
                _ => k += 1,
            }
        }
        k += 1;
    } else {
        let mut depth = 0;
        loop {
            match *b.get(k)? {
                b'\\' if b.get(k + 1).is_some_and(u8::is_ascii_punctuation) => k += 1,
                b'(' if depth == 32 => return None,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                c if c.is_ascii_whitespace() => break,
                c if c.is_ascii_control() => return None,
                _ => {}
            }
            k += 1;
        }
        if depth > 0 {
            return None;
        }
    }
    let after = blank(k);
    if after > k
        && let Some(&open @ (b'"' | b'\'' | b'(')) = b.get(after)
    {
        let close = if open == b'(' { b')' } else { open };
        k = after + 1;
        while *b.get(k)? != close {
            match b[k] {
                b'(' if open == b'(' => return None,
                b'\\' if b.get(k + 1).is_some_and(u8::is_ascii_punctuation) => k += 2,
                _ => k += 1,
            }
        }
        k = blank(k + 1);
    } else {
        k = after;
    }
    (b.get(k) == Some(&b')')).then_some(k + 1)
}

/// Where the name with two underscores around it ends that starts at `i` (`__init__`).
fn dunder(s: &str, i: usize) -> Option<usize> {
    let rest = &s[i..];
    if s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let word = rest[..end].strip_prefix("__")?.strip_suffix("__")?;
    word.contains(char::is_alphanumeric).then_some(i + end)
}

/// The title `t`, Markdown, as it is written in a heading: `#`s at its end after a space, which
/// would close the heading and be lost, get a backslash (`Fix \#`).
pub(crate) fn title_in_heading(t: &str) -> Cow<'_, str> {
    let words = t.trim_end_matches('#');
    match words.len() < t.len() && (words.is_empty() || words.ends_with(char::is_whitespace)) {
        true => Cow::Owned(format!("{words}\\{}", &t[words.len()..])),
        false => Cow::Borrowed(t),
    }
}

/// The plain title `t` as Markdown that shows it: [`clean_title`] of the result is `t`. Outside
/// code spans `\`, brackets, a backtick that opens no code span, and the `*` and `_` that could
/// be emphasis get a backslash; one between two letters or digits (`snake_case`, `2*3`) only
/// where it would be left out otherwise. A `<` is an entity there, so that it starts no tag; in
/// a code span only one that would start a tag of tyr's.
pub fn title_as_markdown(t: &str) -> String {
    title_written(t, |c| (c == '<').then_some("&lt;"))
}

/// [`title_as_markdown`] where HTML is read too: `&`, `<` and `>` are entities.
pub fn title_as_markdown_in_html(t: &str) -> String {
    title_written(t, |c| match c {
        '&' => Some("&amp;"),
        '<' => Some("&lt;"),
        '>' => Some("&gt;"),
        _ => None,
    })
}

fn title_written(t: &str, entity: fn(char) -> Option<&'static str>) -> String {
    // In words first as they are, then escaped too when that would not read back.
    let slashed = |c| match c {
        '<' => Some("\\<"),
        _ => None,
    };
    let in_words = t.contains(['*', '_']) && clean_title(&escaped(t, slashed, false)) != *t;
    escaped(t, entity, in_words)
}

fn escaped(t: &str, entity: fn(char) -> Option<&'static str>, in_words: bool) -> String {
    let b = t.as_bytes();
    let mut out = String::with_capacity(t.len() + 8);
    let mut i = 0;
    while i < b.len() {
        let c = t[i..].chars().next().expect("a character");
        match c {
            '`' => {
                let Some(end) = code_span(b, i) else {
                    let n = run(b, i);
                    out.push_str(&"\\`".repeat(n));
                    i += n;
                    continue;
                };
                // A tag of tyr's name is never written, not even in code.
                let code = t[i..end].replace("<tyr-", "&lt;tyr-");
                out.push_str(&code.replace("</tyr-", "&lt;/tyr-"));
                i = end;
                continue;
            }
            '\\' | '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '*' | '_' => {
                let n = run(b, i);
                let (before, after) = (t[..i].chars().next_back(), t[i + n..].chars().next());
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
                let mark = match word(before) && word(after) {
                    true => in_words,
                    false => !(space(before) && space(after)),
                };
                for _ in 0..n {
                    out.push_str(if mark { "\\" } else { "" });
                    out.push(c);
                }
                i += n;
                continue;
            }
            _ => match entity(c) {
                Some(e) => out.push_str(e),
                None => out.push(c),
            },
        }
        i += c.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title as written, and as shown.
    const TITLES: &[(&str, &str)] = &[
        ("Range [°C]", "Range [°C]"),
        ("Limit t_max_ of the store", "Limit t_max_ of the store"),
        ("Array a[0] and b[1]", "Array a[0] and b[1]"),
        (r"Keep \#3 and \*all\*", "Keep #3 and *all*"),
        (r"\+4 °C", "+4 °C"),
        ("Multiplies 2 * 3", "Multiplies 2 * 3"),
        ("f(char *p, int *q) returns", "f(char *p, int *q) returns"),
        ("SELECT * FROM t", "SELECT * FROM t"),
        ("Reads /dev/* at start", "Reads /dev/* at start"),
        ("x_ and _y", "x_ and _y"),
        ("returns int*", "returns int*"),
        ("Return 2 * 3 as **six**", "Return 2 * 3 as six"),
        ("__init__ works", "init works"),
        ("See [the guide](g.md) now", "See the guide now"),
        ("**bold** kept *it*", "bold kept it"),
        ("snake_case and 2*3", "snake_case and 2*3"),
        ("5 *3* 2", "5 3 2"),
        (r"C:\dir\x", r"C:\dir\x"),
        ("tick ` alone", "tick ` alone"),
        ("`a[0]` ``b ` c`` `*d*`", "`a[0]` ``b ` c`` `*d*`"),
        ("a < b > c & d | e", "a < b > c & d | e"),
        ("[text][1] and [x] and [^1]", "[text][1] and [x] and [^1]"),
        ("![alt *a*](i.png) x", "alt a x"),
        ("[a](<b c> \"t\") [d](e f)", "a [d](e f)"),
        ("[see [it](x)](y)", "[see it](y)"),
        ("<https://x.org/_a_> *b*", "<https://x.org/_a_> b"),
        ("😀 *smile* 😀 _°C", "😀 smile 😀 _°C"),
        ("שלום *עולם*", "שלום עולם"),
        ("1. First", "1. First"),
        ("a\t b\u{a0} c", "a b c"),
    ];

    /// Titles of all kinds of characters, the same ones on every run.
    fn generated(n: usize) -> impl Iterator<Item = String> {
        const PARTS: &[&str] = &[
            "*",
            "**",
            "***",
            "_",
            "__",
            "`",
            "``",
            "[",
            "]",
            "(",
            "](u)",
            "![",
            "\\",
            "\\*",
            "a",
            "b1",
            "é",
            " ",
            " ",
            "°C",
            "—",
            "ש",
            "😀",
            "#",
            "<",
            ">",
            "&",
            "|",
            "<https://a_b_>",
        ];
        let mut seed = 7u64;
        let mut next = move |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        (0..n).map(move |_| {
            let t: String = (0..1 + next(11))
                .map(|_| PARTS[next(PARTS.len())])
                .collect();
            t.split_whitespace().collect::<Vec<_>>().join(" ")
        })
    }

    /// <tyr-item id="49654d3b-f717-4b99-9297-eba045c83d88" type="unittest">
    /// A title is its line as CommonMark renders it: only markup goes, `[°C]`, `2 * 3`, `t_max_`
    /// and an escaped character stay, and code spans keep their backticks; 200 lines of mixed
    /// markup read as another program for CommonMark reads them. In a comment `__init__` stays.
    /// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_title_reads_as_rendered() {
        for (written, shown) in TITLES {
            assert_eq!(clean_title(written), *shown, "{written}");
        }
        assert_eq!(clean_comment_title("__init__ works"), "__init__ works");
        assert_eq!(clean_comment_title("`a` __x_1__.py"), "`a` __x_1__.py");
        assert_eq!(clean_comment_title("__two words__ _x_"), "two words x");
        // Lines and what markdown-it-py 3.0 (`commonmark`) shows of them, code spans with
        // their backticks: line, tab, text.
        let cases = include_str!("title_commonmark.txt");
        assert_eq!(cases.lines().count(), 200);
        let squeezed = |t: &str| t.split_whitespace().collect::<String>();
        for l in cases.lines() {
            let (written, shown) = l.split_once('\t').unwrap();
            assert_eq!(
                squeezed(&clean_title(written)),
                squeezed(shown),
                "{written}"
            );
        }
    }

    /// <tyr-item id="ad30c172-3c5b-4e39-abab-878f41e614a3" type="unittest">
    /// Reading a line 16 times as long with much markup, paired or not, takes less than 64
    /// times the counted steps and allocations (quadratic: 256 times).
    /// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_title_takes_linear_time() {
        use crate::growth::{LIMIT, growth};
        let nested = |n: usize| format!("{}{}", "*a ".repeat(n), "a* ".repeat(n));
        let unclosed = |n: usize| "_ <<<".repeat(n);
        let links = |n: usize| format!("{}{}", "[".repeat(n), "a](u)".repeat(n));
        let mixed = |n: usize| "*a _b ".repeat(n) + &"c** ".repeat(n);
        // Closing marks without an opening one of their kind, and links after open brackets.
        let strangers = |n: usize| "*a ".repeat(n) + &"b_ ".repeat(n);
        let brackets = |n: usize| "[".repeat(n) + &"[a](u) ".repeat(n);
        for (name, of) in [
            ("strangers", &strangers as &dyn Fn(usize) -> String),
            ("brackets", &brackets),
            ("nested", &nested),
            ("unclosed", &unclosed),
            ("links", &links),
            ("mixed", &mixed),
        ] {
            let (small, large) = (of(500), of(8000));
            let read = |t: &str| drop(std::hint::black_box(clean_title(t)));
            let g = growth(500, || read(&small), || read(&large));
            assert!(g.ratio() < LIMIT, "{name}: {g}");
        }
    }

    /// <tyr-item id="9e3b1ffd-2015-43de-ba99-d83ca754b345" type="unittest">
    /// A title written into Markdown reads back as itself, for every title of a table and
    /// 10,000 generated ones; a character is escaped only where Markdown would take it as
    /// markup. In a heading, `#`s at a title's end do not close it.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_title_written_as_markdown_reads_back() {
        let titles = TITLES.iter().map(|t| t.1.to_string());
        for t in titles.chain(generated(10_000)) {
            let written = title_as_markdown(&t);
            assert_eq!(clean_title(&written).replace("&lt;", "<"), t, "{written}");
        }
        for (t, written) in [
            ("SW-1: snake_case, 2*3", "SW-1: snake_case, 2*3"),
            ("2*3*4", r"2\*3\*4"),
            ("Multiplies 2 * 3", "Multiplies 2 * 3"),
            ("int *q, t_", r"int \*q, t\_"),
            ("`a[0]<b>` [°C] <b>", r"`a[0]<b>` \[°C\] &lt;b>"),
            ("`<tyr-ref>` ` x", r"`&lt;tyr-ref>` \` x"),
        ] {
            assert_eq!(title_as_markdown(t), written);
        }
        assert_eq!(title_as_markdown_in_html("a & b*"), r"a &amp; b\*");
        for (t, written) in [
            ("Fix #", r"Fix \#"),
            ("Fix ##", r"Fix \##"),
            ("#", r"\#"),
            ("C#", "C#"),
            (r"Fix \#", r"Fix \#"),
        ] {
            assert_eq!(title_in_heading(t), written);
        }
    }
}
