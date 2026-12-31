//! Tags in a run's files that were meant to be an event or a source and are not read as one:
//! a misspelt name (`<tyr-evnt target=…>`), or the right one after a `<` written as `&#60;`.
//! The result they hold may be a failure, so they are errors, not text (ADR 0044).
//!
//! Told only where the tag has the attribute that an event or a source cannot do without:
//! `<tyr-events>` as somebody's root element is none.

use std::collections::HashMap;
use std::ops::Range;

use super::{NAME, SOURCE};
use crate::diagnostic::edit_distance;
use crate::parse::swapped;

/// How the `<` of a tag is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Form {
    Raw,
    Escaped,
    /// As a number, `&#60;` or `&#x3c;`, which no reader here takes.
    Numbered,
}

/// The misspelt tags of `text`, one for each name and form, with where the first starts and what
/// is wrong. `read`: the tags read, in order, whose values may quote anything; `comments`: what
/// is skipped.
pub(super) fn find(
    text: &str,
    read: &[Range<usize>],
    comments: &[Range<usize>],
) -> Vec<(usize, String)> {
    let mut found: Vec<Found> = Vec::new();
    let mut seen: HashMap<(&str, Form), usize> = HashMap::new();
    let mut read = read.iter().peekable();
    let mut comments = comments.iter().peekable();
    for start in memchr::memchr2_iter(b'<', b'&', text.as_bytes()) {
        #[cfg(test)]
        crate::growth::step();
        let Some((form, len)) = opening(&text[start..]) else {
            continue;
        };
        let rest = &text[start + len..];
        let name = &rest[..name_len(rest)];
        let Some(meant) = meant(name, form) else {
            continue;
        };
        for ranges in [&mut read, &mut comments] {
            while ranges.peek().is_some_and(|r| r.end <= start) {
                ranges.next();
            }
        }
        let within = |r: Option<&&Range<usize>>| r.is_some_and(|r| r.contains(&start));
        let needed = if meant == SOURCE { "type" } else { "target" };
        if within(read.peek()) || within(comments.peek()) || !has(&rest[name.len()..], form, needed)
        {
            continue;
        }
        match seen.get(&(name, form)) {
            Some(&k) => found[k].others += 1,
            None => {
                seen.insert((name, form), found.len());
                found.push(Found {
                    start,
                    written: &text[start..start + len],
                    name,
                    form,
                    meant,
                    others: 0,
                });
            }
        }
    }
    (found.into_iter())
        .map(|f| (f.start, f.message()))
        .collect()
}

struct Found<'a> {
    start: usize,
    /// Its `<` as written.
    written: &'a str,
    name: &'a str,
    form: Form,
    meant: &'static str,
    others: usize,
}

impl Found<'_> {
    fn message(&self) -> String {
        let (name, meant) = (self.name, self.meant);
        let what = if meant == SOURCE { "source" } else { "event" };
        let wrong = match self.form {
            Form::Numbered => format!(
                "the `<` of this `{name}` is written as `{}`, which is not read: write `&lt;{meant}`",
                self.written
            ),
            _ => format!("`<{name}>` is no tag tyr knows; did you mean `<{meant}>`?"),
        };
        let others = match self.others {
            0 => String::new(),
            n => format!(" ({n} more in this file)"),
        };
        format!("{wrong} The {what} is lost, so no event of this file passes{others}")
    }
}

/// How the `<` at the start of `rest` is written and how long it is, if one is.
fn opening(rest: &str) -> Option<(Form, usize)> {
    if rest.starts_with('<') {
        return Some((Form::Raw, 1));
    }
    if rest.starts_with("&lt;") {
        return Some((Form::Escaped, 4));
    }
    let digits = rest.strip_prefix("&#")?;
    let (digits, code) = match digits.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, "3c"),
        None => (digits, "60"),
    };
    let own = digits.trim_start_matches('0');
    let is = own.get(..2).is_some_and(|d| d.eq_ignore_ascii_case(code));
    (is && own[2..].starts_with(';')).then(|| (Form::Numbered, rest.len() - own.len() + 3))
}

/// How long the name at the start of `rest` is; one longer than any that could be meant is cut.
fn name_len(rest: &str) -> usize {
    let part = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    (rest.char_indices().enumerate())
        .find(|(n, (_, c))| *n > SOURCE.len() + 4 || !part(*c))
        .map_or(rest.len(), |(_, (i, _))| i)
}

/// The one of the two names that `name` was meant to be, with letter case and `_` set aside: it,
/// one letter off or two neighbours swapped, or in the long one two letters off. `None` for a
/// name that is read, right or wrong, or is none of the two.
fn meant(name: &str, form: Form) -> Option<&'static str> {
    // Most names of a file: by their length alone.
    if name.len() + 1 < NAME.len() || name.len() > SOURCE.len() + 4 {
        return None;
    }
    if name == NAME || name == SOURCE {
        let right = if name == NAME { NAME } else { SOURCE };
        return (form == Form::Numbered).then_some(right);
    }
    let plain = name.to_lowercase().replace('_', "-");
    [NAME, SOURCE].into_iter().find(|n| {
        let most = match *n == SOURCE && plain.starts_with("tyr-") {
            true => 2,
            false => 1,
        };
        plain == **n || swapped(&plain, n) || edit_distance(&plain, n) <= most
    })
}

/// Whether the tag whose attributes start at `rest` has the attribute `name`, outside its
/// quoted values. The tag ends at its `>`, and at the next one's `<` at the latest.
fn has(rest: &str, form: Form, name: &str) -> bool {
    let b = rest.as_bytes();
    let mut quote: Option<&str> = None;
    let mut i = 0;
    let mut after_space = false;
    while i < b.len() {
        #[cfg(test)]
        crate::growth::step();
        // Bytes past a character's first: none of what is looked for starts there.
        let Some(here) = rest.get(i..) else {
            i += 1;
            continue;
        };
        let opens = here.starts_with('<') || form != Form::Raw && opening(here).is_some();
        let closes = ["&gt;", "&#62;", "&#x3e;", "&#x3E;"];
        let ends = here.starts_with('>')
            || form != Form::Raw && closes.iter().any(|c| here.starts_with(c));
        if opens || (quote.is_none() && ends) {
            return false;
        }
        let mark = ["\"", "'", "&quot;", "&apos;", "&#34;", "&#39;"];
        let mark = mark.into_iter().find(|q| here.starts_with(q));
        match (quote, mark) {
            (Some(q), Some(m)) if q == m => quote = None,
            (None, Some(m)) => quote = Some(m),
            (None, None) if after_space => {
                let own = here.get(..name.len());
                if own.is_some_and(|n| n.eq_ignore_ascii_case(name))
                    && here[name.len()..].trim_start().starts_with('=')
                {
                    return true;
                }
            }
            _ => {}
        }
        after_space = b[i].is_ascii_whitespace();
        i += mark.map_or(1, str::len);
    }
    false
}
