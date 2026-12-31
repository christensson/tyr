//! String literals that hold code, or that end as none of the plain rules says: a shell's
//! `"$(…)"`, a template of JavaScript, the long strings of C#, Lua and SQL. One table says what
//! may open within what, one reader follows it. What does not close, or lies deeper than
//! [`DEEP`], is no such literal: the caller then reads it by the plain rule, so that a construct
//! misread here hides no more of the file than it did without.

use std::collections::HashSet;

use super::memchr_nl;

/// So many literals and pieces of code within each other are followed.
const DEEP: usize = 16;

/// Searches may read the file so many times over; after that nothing long is looked for, so that
/// a file of openers without an end is read in linear time.
const OFTEN: usize = 32;

/// How far the searches of one file read, all together, and what they did not find.
#[derive(Default)]
pub(super) struct Spent {
    read: usize,
    /// Words that end no here-document below one of theirs, so nor below a later one.
    absent: HashSet<(bool, Vec<u8>)>,
}

impl Spent {
    /// Whether the text `b` may be searched once more.
    fn may(&self, b: &[u8]) -> bool {
        self.read <= b.len().saturating_mul(OFTEN)
    }

    /// `end`, found from `from`; nothing found has read to the end of `b`.
    fn searched(&mut self, b: &[u8], from: usize, end: Option<usize>) -> Option<usize> {
        let read = end.unwrap_or(b.len()).saturating_sub(from);
        #[cfg(test)]
        crate::growth::step_by(read);
        self.read += read;
        end
    }
}

/// What a literal or a piece of code within one ends with, and what may open in it.
pub(super) struct Inside {
    close: &'static [u8],
    /// A backslash takes the next character with it.
    escapes: bool,
    ends: Ends,
    /// Here-documents (a shell), or regular expressions (JavaScript), which may hold anything.
    skips: Skips,
    opens: &'static [(&'static [u8], &'static Inside)],
}

/// What the end of a line is to an [`Inside`].
#[derive(PartialEq)]
enum Ends {
    Nothing,
    /// The end of a comment.
    Closed,
    /// A literal without its quote: something was misread.
    Broken,
}

#[derive(PartialEq)]
enum Skips {
    Nothing,
    Heredocs,
    Regexes,
}

const fn text(close: &'static [u8], escapes: bool) -> Inside {
    Inside {
        close,
        escapes,
        ends: Ends::Nothing,
        skips: Skips::Nothing,
        opens: &[],
    }
}

static TO_LINE_END: Inside = Inside {
    ends: Ends::Closed,
    ..text(b"", false)
};

/// `"…"` of a shell.
pub(super) static SHELL: Inside = Inside {
    opens: &[
        (b"$(", &SHELL_CODE),
        (b"${", &SHELL_VALUE),
        (b"`", &SHELL_TICKS),
    ],
    ..text(b"\"", true)
};
static SHELL_CODE: Inside = Inside {
    skips: Skips::Heredocs,
    opens: &[
        (b"(", &SHELL_CODE),
        (b"\"", &SHELL),
        (b"$'", &SHELL_ESCAPED),
        (b"'", &SHELL_PLAIN),
        (b"`", &SHELL_TICKS),
        (b"${", &SHELL_WORDS),
        (b" #", &TO_LINE_END),
        (b"\t#", &TO_LINE_END),
        (b"\n#", &TO_LINE_END),
    ],
    ..text(b")", true)
};
/// `${…}` within double quotes, where a `'` is itself; `'"'` quotes the other quote.
static SHELL_VALUE: Inside = Inside {
    opens: &[
        (b"\"", &SHELL),
        (b"'\"", &SHELL_PLAIN),
        (b"$(", &SHELL_CODE),
        (b"${", &SHELL_VALUE),
        (b"`", &SHELL_TICKS),
    ],
    ..text(b"}", true)
};
static SHELL_TICKS: Inside = Inside {
    opens: &[
        (b"\"", &SHELL),
        (b"$'", &SHELL_ESCAPED),
        (b"'", &SHELL_PLAIN),
        (b"$(", &SHELL_CODE),
        (b"${", &SHELL_WORDS),
    ],
    ..text(b"`", true)
};
/// `${…}` outside double quotes: a ` #` in it starts no comment, a `'` quotes.
static SHELL_WORDS: Inside = Inside {
    opens: &[
        (b"\"", &SHELL),
        (b"$'", &SHELL_ESCAPED),
        (b"'", &SHELL_PLAIN),
        (b"$(", &SHELL_CODE),
        (b"${", &SHELL_WORDS),
        (b"`", &SHELL_TICKS),
    ],
    ..text(b"}", true)
};
static SHELL_PLAIN: Inside = text(b"'", false);
/// `$'…'`.
pub(super) static SHELL_ESCAPED: Inside = text(b"'", true);

/// `"…"` and `'…'` that end on their line.
static ON_A_LINE: Inside = Inside {
    ends: Ends::Broken,
    ..text(b"\"", true)
};
static ON_A_LINE_SINGLE: Inside = Inside {
    ends: Ends::Broken,
    ..text(b"'", true)
};

/// A template of JavaScript.
pub(super) static TEMPLATE: Inside = Inside {
    opens: &[(b"${", &JS_CODE)],
    ..text(b"`", true)
};
static JS_CODE: Inside = Inside {
    skips: Skips::Regexes,
    opens: &[
        (b"{", &JS_CODE),
        (b"`", &TEMPLATE),
        (b"\"", &ON_A_LINE),
        (b"'", &ON_A_LINE_SINGLE),
        (b"//", &TO_LINE_END),
        (b"/*", &text(b"*/", false)),
    ],
    ..text(b"}", false)
};

/// The code of `{…}` in a `$@"…"` of C#.
static CSHARP_CODE: Inside = Inside {
    opens: &[
        (b"{", &CSHARP_CODE),
        (b"@\"", &text(b"\"", false)),
        (b"\"", &ON_A_LINE),
        (b"'", &ON_A_LINE_SINGLE),
    ],
    ..text(b"}", false)
};

/// The index after the literal `first`, whose opener ends at `from`.
pub(super) fn nested(
    b: &[u8],
    from: usize,
    first: &'static Inside,
    spent: &mut Spent,
) -> Option<usize> {
    if !spent.may(b) {
        return None;
    }
    let end = follow(b, from, first, spent);
    spent.searched(b, from, end)
}

fn follow(b: &[u8], from: usize, first: &'static Inside, spent: &mut Spent) -> Option<usize> {
    let mut open = vec![first];
    let mut k = from;
    while let (Some(c), Some(top)) = (b.get(k), open.last()) {
        let rest = &b[k..];
        if *c == b'\n' && top.ends != Ends::Nothing {
            if top.ends == Ends::Broken {
                return None;
            }
            open.pop();
        } else if !top.close.is_empty() && rest.starts_with(top.close) {
            k += top.close.len();
            open.pop();
        } else if *c == b'\\' && top.escapes {
            k += 2;
        } else if let Some(end) = match top.skips {
            Skips::Heredocs => heredoc(b, k, spent),
            Skips::Regexes => regex(b, k, from, spent),
            Skips::Nothing => None,
        } {
            k = end;
        } else if let Some((o, inside)) = top.opens.iter().find(|(o, _)| rest.starts_with(o)) {
            if open.len() == DEEP {
                return None;
            }
            open.push(inside);
            k += o.len();
        } else {
            k += 1;
        }
        if open.is_empty() {
            return Some(k);
        }
    }
    None
}

/// The index after the regular expression at `k`, in code from `from` on: a `/` where a value
/// starts, up to the next one of its line that no brackets hold.
fn regex(b: &[u8], k: usize, from: usize, spent: &mut Spent) -> Option<usize> {
    if b[k] != b'/' || !spent.may(b) || matches!(b.get(k + 1), Some(b'/' | b'*')) {
        return None;
    }
    let before = b[from..k].trim_ascii_end();
    let value = |c: &u8| b"(,=:[!&|?{};+-*%>~^".contains(c);
    if !before.last().is_none_or(value) && !before.ends_with(b"return") {
        return None;
    }
    let mut class = false;
    let mut at = k + 1;
    let closed = loop {
        match b.get(at) {
            None | Some(b'\n') => break false,
            Some(b'\\') => at += 1,
            Some(b'[') => class = true,
            Some(b']') => class = false,
            Some(b'/') if !class => break true,
            _ => {}
        }
        at += 1;
    };
    spent.searched(b, k, Some(at));
    closed.then_some(at + 1)
}

/// Skip a shell's here-documents starting with the `<<` at `i` (see
/// [`super::StringRule::Heredoc`]): the index after the last one's closing line. The rest of
/// the line goes with them. A here-string (`<<<`) is passed over whole.
pub(super) fn heredoc(b: &[u8], i: usize, spent: &mut Spent) -> Option<usize> {
    if !b[i..].starts_with(b"<<") {
        return None;
    }
    if b.get(i + 2) == Some(&b'<') {
        return Some(i + 3);
    }
    let (tabs, word, mut k) = heredoc_word(b, i + 2)?;
    let first = (tabs, word);
    if spent.absent.contains(&first) || !spent.may(b) {
        return None;
    }
    let body = memchr_nl(b, k) + 1;
    let end = heredoc_end(b, body, &first);
    let Some(mut closed) = spent.searched(b, body, end) else {
        spent.absent.insert(first);
        return None;
    };
    let mut words = Vec::new();
    // More of them on the line, not in its quotes nor its comment.
    let mut quote = None;
    while let Some(&c) = b.get(k).filter(|c| **c != b'\n') {
        k += 1;
        match quote {
            Some(q) => quote = Some(q).filter(|q| *q != c),
            None if c == b'\\' => k += 1,
            None if c == b'\'' || c == b'"' => quote = Some(c),
            None if c == b'#' && b[k - 2].is_ascii_whitespace() => break,
            None if c == b'<' && b.get(k) == Some(&b'<') => {
                if b.get(k + 1) == Some(&b'<') {
                    k += 2;
                } else if let Some((tabs, word, end)) = heredoc_word(b, k + 1) {
                    words.push((tabs, word));
                    k = end;
                }
            }
            None => {}
        }
    }
    for word in words {
        let end = heredoc_end(b, closed + 1, &word);
        match spent.searched(b, closed, end) {
            Some(end) => closed = end,
            None => break,
        }
    }
    Some(closed)
}

/// The end of the first line from `line` on that holds the word alone.
fn heredoc_end(b: &[u8], mut line: usize, (tabs, word): &(bool, Vec<u8>)) -> Option<usize> {
    while line < b.len() {
        let end = memchr_nl(b, line);
        let mut text = &b[line..end];
        while let ([b'\t', rest @ ..], true) = (text, *tabs) {
            text = rest;
        }
        if text.strip_suffix(b"\r").unwrap_or(text) == word.as_slice() {
            return Some(end);
        }
        line = end + 1;
    }
    None
}

/// The word after `<<`, without its quotes and backslashes, whether tabs before it are left out
/// (`<<-`), and the index after it.
fn heredoc_word(b: &[u8], mut k: usize) -> Option<(bool, Vec<u8>, usize)> {
    let tabs = b.get(k) == Some(&b'-');
    k += usize::from(tabs);
    while b.get(k).is_some_and(|&c| c == b' ' || c == b'\t') {
        k += 1;
    }
    // `1 << 2` is a shift.
    if b.get(k)?.is_ascii_digit() {
        return None;
    }
    let mut word = Vec::new();
    let mut quote = None;
    while let Some(&c) = b.get(k) {
        match quote {
            _ if c == b'\n' => break,
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == b'\'' || c == b'"' => quote = Some(c),
            None if c == b'\\' => {
                k += 1;
                word.push(*b.get(k).filter(|c| **c != b'\n' && **c != b'\r')?);
            }
            None if c.is_ascii_whitespace() || b";&|<>()".contains(&c) => break,
            None => word.push(c),
        }
        k += 1;
    }
    (!word.is_empty() && quote.is_none()).then_some((tabs, word, k))
}

/// Where `what` stands in `b` from `from` on.
fn find(b: &[u8], from: usize, what: &[u8], spent: &mut Spent) -> Option<usize> {
    if !spent.may(b) {
        return None;
    }
    let at = b.get(from..)?.windows(what.len()).position(|w| w == what);
    spent.searched(b, from, at.map(|p| from + p))
}

/// The index after a C# string that starts at `i`: `@"…"`, where `""` is a quote, or as many
/// quotes as open it, three or more; with any `$` before, which makes the `{…}` of `@"…"` code.
pub(super) fn csharp(b: &[u8], i: usize, spent: &mut Spent) -> Option<usize> {
    if i > 0 && b"@$".contains(&b[i - 1]) {
        return None;
    }
    let marks = b[i..].iter().take_while(|c| b"@$".contains(c)).count();
    let quotes = |at: usize| {
        b[at.min(b.len())..]
            .iter()
            .take_while(|c| **c == b'"')
            .count()
    };
    let (open, n) = (i + marks, quotes(i + marks));
    #[cfg(test)]
    crate::growth::step_by(marks + n);
    let verbatim = b[i..open].contains(&b'@');
    if n == 0 || !verbatim && n < 3 {
        return None;
    }
    if !spent.may(b) {
        return None;
    }
    let mut k = if verbatim { open + 1 } else { open + n };
    let holes = verbatim && b[i..open].contains(&b'$');
    let end = loop {
        let special = |c: &u8| *c == b'"' || holes && *c == b'{';
        let Some(at) = b[k..].iter().position(special) else {
            break None;
        };
        if b[k + at] == b'{' {
            k += at + 1;
            // `{{` is a brace.
            if b.get(k) == Some(&b'{') {
                k += 1;
            } else if let Some(end) = nested(b, k, &CSHARP_CODE, spent) {
                k = end;
            }
            continue;
        }
        let run = quotes(k + at);
        k += at + run;
        if if verbatim { run % 2 == 1 } else { run >= n } {
            break Some(k);
        }
    };
    spent.searched(b, open, end)
}

/// The index after a long string of Lua that starts at `i`: `[[…]]`, `[=[…]=]`.
pub(super) fn long_brackets(b: &[u8], i: usize, spent: &mut Spent) -> Option<usize> {
    let level = b[i + 1..].iter().take_while(|c| **c == b'=').count();
    if b[i] != b'[' || b.get(i + 1 + level) != Some(&b'[') {
        return None;
    }
    let close = [b"]".as_slice(), &b[i + 1..i + 1 + level], b"]"].concat();
    let end = find(b, i + 2 + level, &close, spent)?;
    Some(end + close.len())
}

/// The length of the `$tag$` at `i`. Oracle's `$$PLSQL_UNIT` is a name, no string.
pub(super) fn dollar_tag(b: &[u8], i: usize) -> Option<usize> {
    let name = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c >= 0x80;
    if b[i] != b'$' || i > 0 && (name(&b[i - 1]) || b[i - 1] == b'$') {
        return None;
    }
    let len = b[i + 1..].iter().take_while(|c| name(c)).count() + 2;
    let after = &b[(i + len).min(b.len())..];
    if len == 2 && (after.get(..6)).is_some_and(|w| w.eq_ignore_ascii_case(b"plsql_")) {
        // But `$$plsql_x$$` is one.
        let end = after.iter().position(|c| !name(c)).unwrap_or(after.len());
        if !after[end..].starts_with(b"$$") {
            return None;
        }
    }
    (b.get(i + len - 1) == Some(&b'$') && !b[i + 1].is_ascii_digit()).then_some(len)
}

/// Where the `$tag$` stands, `len` long, that closes the string of PostgreSQL that starts at `i`.
pub(super) fn dollars(b: &[u8], i: usize, len: usize, spent: &mut Spent) -> Option<usize> {
    find(b, i + len, &b[i..i + len], spent)
}

/// The words before `i`, the last first: of what stands close before it.
fn words_before(b: &[u8], i: usize) -> impl Iterator<Item = &[u8]> {
    let words = b[i.saturating_sub(200)..i].rsplit(|c| c.is_ascii_whitespace());
    words.filter(|w| !w.is_empty())
}

/// Whether the word before `i` is one of `names`, in any letter case.
pub(super) fn word_before(b: &[u8], i: usize, names: &[&str]) -> bool {
    words_before(b, i).next().is_some_and(|w| is_one(w, names))
}

fn is_one(word: &[u8], names: &[&str]) -> bool {
    (names.iter()).any(|n| word.eq_ignore_ascii_case(n.as_bytes()))
}

/// Whether the string whose code before it ends at `i` is the body of a function (`AS $$`) or a
/// block (`DO $$`, `DO LANGUAGE plpgsql $$`, Snowflake's `EXECUTE IMMEDIATE $$`): code, whose
/// comments are comments.
pub(super) fn is_body(b: &[u8], i: usize) -> bool {
    let mut words = words_before(b, i).skip(1);
    word_before(b, i, &["as", "do", "immediate"])
        || words.next().is_some_and(|w| is_one(w, &["language"]))
            && words.next().is_some_and(|w| is_one(w, &["do"]))
}

#[cfg(test)]
mod tests;
