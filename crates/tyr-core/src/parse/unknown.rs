//! Tags whose name starts with `tyr-` that tyr does not know: misspelt, in capitals, or written
//! for a newer tyr. They are read as text and reported, so that no item, link or field is left
//! out without a word.

use std::collections::HashMap;
use std::ops::Range;

use super::{ParseIssue, Parsed, TAGS, TagName, ends_name, next_tag, parse_tag_rest};
use crate::diagnostic::{Code, did_you_mean, edit_distance};

/// A tag of a name tyr does not know.
#[derive(Debug)]
pub struct UnknownTag {
    /// The name as written, `tyr-itme`.
    name: String,
    /// The tag of tyr's it was probably meant to be.
    near: Option<&'static str>,
    closing: bool,
    self_closing: bool,
    pub span: Range<usize>,
    /// The tag it makes a pair with, before or after it.
    pub partner: Option<Range<usize>>,
}

/// Whether `text` may hold a tag of tyr's, known or not: most files hold none, and are not
/// parsed.
pub(crate) fn may_hold_tags(text: &str) -> bool {
    tag_starts(text).next().is_some()
}

/// Where `text` has the `<` of what starts as a tag of tyr's, known or not.
fn tag_starts(text: &str) -> impl Iterator<Item = usize> {
    let b = text.as_bytes();
    memchr::memchr_iter(b'<', b).filter(|at| {
        // Every file is looked through: most other tags end here.
        if !matches!(b.get(at + 1), Some(b't' | b'T' | b'/')) {
            return false;
        }
        let rest = &text[at + 1..];
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        rest.starts_with("tyr-") || written_otherwise(rest).is_some()
    })
}

/// `text` without a tag of tyr's, known or not, showing the same where `&lt;` is read: what tyr
/// writes of a text that quotes one.
pub(crate) fn tags_as_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut done = 0;
    for at in tag_starts(text) {
        out.push_str(&text[done..at]);
        out.push_str("&lt;");
        done = at + 1;
    }
    out + &text[done..]
}

/// Whether the name at the start of `rest` begins as tyr's do, in any letters.
pub(super) fn begins_as_tyrs(rest: &str) -> bool {
    (rest.as_bytes().get(..3)).is_some_and(|b| b.eq_ignore_ascii_case(b"tyr"))
}

/// The tag of tyr's that `rest`, the text from a name on, writes with an underscore
/// (`tyr_item`) or in capitals (`TYR-ITEM`, `Tyr-Item`): one of tyr's names but for that, since
/// `<tyr_core::Item>` in a comment is code and `<TYR-HOME>` a placeholder. In capitals only a
/// tag that is read in a scanned file, with what may follow its name, and with an underscore
/// too (`<TYR_ITEM type="req">`) only before an attribute: a program may have such a name.
pub(crate) fn written_otherwise(rest: &str) -> Option<&'static str> {
    if !begins_as_tyrs(rest) {
        return None;
    }
    let (name, after) = rest.split_at(name_len(rest));
    let underscore = name.contains('_');
    let meant = name.to_ascii_lowercase().replace('_', "-");
    let (known, tag) = TAGS.iter().find(|(n, _)| *n == meant)?;
    let told = match name.bytes().any(|c| c.is_ascii_uppercase()) {
        false => name.starts_with("tyr_"),
        true if underscore => tag.is_some() && attribute_follows(after),
        true => tag.is_some() && after.chars().next().is_none_or(ends_name),
    };
    told.then_some(known)
}

/// Whether `after`, the text behind a name, goes on with an attribute, `name="`.
fn attribute_follows(after: &str) -> bool {
    let attribute = after.trim_start();
    let value = attribute[name_len(attribute)..].trim_start();
    attribute.len() < after.len()
        && name_len(attribute) > 0
        && (value.strip_prefix('=')).is_some_and(|v| v.trim_start().starts_with(['"', '\'']))
}

/// How long the name at the start of `rest` is: letters, digits, `-` and `_`.
fn name_len(rest: &str) -> usize {
    rest.find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(rest.len())
}

/// The name of the tag of tyr's starting at `start` (its `<`) of the scan view `s`; `Err` for
/// a name of tyr's form that is none of tyr's, `None` where no such tag starts.
pub(crate) fn tag_name_at(s: &str, start: usize) -> Option<Result<&'static str, UnknownTag>> {
    let rest = &s[start + 1..];
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name = &rest[..name_len(rest)];
    if rest[name.len()..].chars().next().is_none_or(ends_name)
        && let Some((n, _)) = TAGS.iter().find(|(n, _)| *n == name)
    {
        return Some(Ok(n));
    }
    unknown_at(s, start).map(Err)
}

/// The tag starting at `start` (its `<`) of the scan view `s`, when its name is of tyr's
/// form and none of tyr's.
pub(super) fn unknown_at(s: &str, start: usize) -> Option<UnknownTag> {
    let rest = &s[start + 1..];
    let (closing, rest) = match rest.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    if !begins_as_tyrs(rest) {
        return None;
    }
    let name = &rest[..name_len(rest)];
    let after = &rest[name.len()..];
    let known = TAGS.iter().map(|(n, _)| *n).find(|n| *n == name);
    // An address or a path is no tag: `<tyr-users@example.org>`, `<tyr-item.h>`,
    // `<tyr-x:…>`, `<tyr-lib/a.h>`.
    let word = &after[..after
        .find(|c| ends_name(c) || c == '<')
        .unwrap_or(after.len())];
    #[cfg(test)]
    crate::growth::step_by(name.len() + word.len());
    let other = word.contains('@')
        || after.starts_with(['.', ':'])
        || (after.starts_with('/') && !after.starts_with("/>"));
    if other || (known.is_some() && after.chars().next().is_none_or(ends_name)) {
        return None;
    }
    let near = match name.strip_prefix("tyr-") {
        // `<tyr->`, `<tyr-…>` and `<tyr-1>` name nothing.
        Some(own) if !own.contains(char::is_alphabetic) => return None,
        Some(_) => known.or_else(|| near(name)),
        // With an underscore it is code directly after a word: `Vec<tyr_item>`.
        None if name.contains('_') && s[..start].ends_with(char::is_alphanumeric) => return None,
        None => Some(written_otherwise(rest)?),
    };
    let after = s.len() - after.len();
    let (self_closing, end) = match parse_tag_rest(s, after, closing) {
        Ok((_, self_closing, end)) => (self_closing, end),
        // Up to its `>`, or to where the next tag may start.
        Err(_) => {
            let rest = &s[after..];
            let end = rest
                .find(['<', '>'])
                .map(|p| p + usize::from(rest[p..].starts_with('>')));
            #[cfg(test)]
            crate::growth::step_by(end.unwrap_or(rest.len()));
            (false, after + end.unwrap_or(rest.len()))
        }
    };
    Some(UnknownTag {
        name: name.to_string(),
        near,
        closing,
        self_closing,
        span: start..end,
        partner: None,
    })
}

/// The unknown tags in `range` of the scan view `s`, where no tag of tyr's is read: the text
/// of a link or a field.
pub(super) fn unknown_in(s: &str, range: Range<usize>, out: &mut Vec<UnknownTag>) {
    let at = memchr::memchr_iter(b'<', &s.as_bytes()[range.clone()]);
    out.extend(at.filter_map(|at| unknown_at(s, range.start + at)));
}

/// The name of tyr's that `name` is a slip of: one letter off, two neighbours swapped, or two
/// letters off in a long name. Nearer than [`did_you_mean`] asks for, since a tag of a newer
/// tyr (`<tyr-test>`, `<tyr-title>`) is no misspelt `<tyr-list>` or `<tyr-table>`.
fn near(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase().replace('_', "-");
    let names = TAGS.map(|(n, _)| n);
    if let Some(n) = names.into_iter().find(|n| *n == lower) {
        return Some(n);
    }
    let own = lower.strip_prefix("tyr-")?;
    let owns = names.map(|n| &n["tyr-".len()..]);
    let to = (owns.into_iter().find(|n| swapped(own, n))).or_else(|| {
        did_you_mean(own, &owns)
            .filter(|to| own.chars().count() >= 8 || edit_distance(own, to) <= 1)
    })?;
    (names.into_iter().zip(owns).find(|(_, n)| *n == to)).map(|(n, _)| n)
}

/// Whether `a` is `b` with two neighbouring letters swapped.
pub(crate) fn swapped(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let first = a.iter().zip(&b).position(|(x, y)| x != y);
    a.len() == b.len()
        && first.is_some_and(|i| {
            i + 1 < a.len() && (a[i], a[i + 1]) == (b[i + 1], b[i]) && a[i + 2..] == b[i + 2..]
        })
}

impl UnknownTag {
    /// Whether it opens what was probably meant to be the tag `name`; `""`: none tyr knows.
    pub(crate) fn may_open(&self, name: &str) -> bool {
        !self.closing && self.near.unwrap_or_default() == name
    }

    fn message(&self) -> String {
        let name = &self.name;
        let slash = if self.closing { "/" } else { "" };
        match self.near {
            Some(near) if near == name => format!(
                "`<{slash}{name}` is no tag and is read as text: only a space, `/>` or `>` may follow the name"
            ),
            Some(near) => format!(
                "`<{slash}{name}>` is no tag tyr knows: it is read as text; did you mean `<{slash}{near}>`?"
            ),
            None => format!(
                "`<{slash}{name}>` is no tag this tyr knows, and is read as text: written for a newer tyr, or an example, which goes in backticks within a line of text"
            ),
        }
    }
}

/// Report the unknown tags of `out`, read from the scan view `s`, in order: a pair of one
/// name once, at its opening tag, and a pair of which one tag is misspelt once, at that tag.
pub(super) fn report(out: &mut Parsed, s: &str) {
    if out.unknown.is_empty() {
        return;
    }
    let mut open: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut pairs = Vec::new();
    for (i, u) in out.unknown.iter().enumerate() {
        if u.closing {
            if let Some(o) = open.get_mut(u.name.as_str()).and_then(Vec::pop) {
                pairs.push((o, i));
            }
        } else if !u.self_closing {
            open.entry(&u.name).or_default().push(i);
        }
    }
    let mut closes = vec![false; out.unknown.len()];
    for (o, c) in pairs {
        out.unknown[o].partner = Some(out.unknown[c].span.clone());
        closes[c] = true;
    }
    let mut closes = closes.into_iter();
    out.unknown.retain(|_| !closes.next().unwrap_or(false));
    explain_lone_tags(out, s);
    out.issues.extend(out.unknown.iter().map(|u| ParseIssue {
        offset: u.span.start,
        code: Code::UnknownTag,
        message: u.message(),
    }));
}

/// Take out the issues of a tag without its other half where an unknown tag is that half,
/// misspelt: `<tyr-itme>…</tyr-item>`, `<tyr-item>…</tyr-itme>`. Only where no other tag of
/// the name, and no item's, stands between the two: a tag missing beside is a finding of its
/// own.
fn explain_lone_tags(out: &mut Parsed, s: &str) {
    let kind = |u: &UnknownTag| {
        let near = u.near.filter(|_| u.partner.is_none() && !u.self_closing)?;
        TAGS.iter().find(|(n, _)| *n == near)?.1
    };
    if out.unknown.iter().all(|u| kind(u).is_none()) {
        return;
    }
    /// A tag missing its other half: an unknown one, or that of an issue.
    enum Half {
        Unknown(usize),
        Issue(usize),
    }
    // Both kinds as (where, name, closing, span, which), in file order.
    let mut halves: Vec<(TagName, bool, Range<usize>, Half)> = Vec::new();
    for (i, u) in out.unknown.iter().enumerate() {
        halves.extend(kind(u).map(|k| (k, u.closing, u.span.clone(), Half::Unknown(i))));
    }
    for (i, issue) in out.issues.iter().enumerate() {
        if matches!(
            issue.code,
            Code::StrayClose | Code::UnterminatedItem | Code::UnterminatedNode
        ) && let Some(t) = next_tag(s, issue.offset, &mut Parsed::default())
        {
            halves.push((t.name, t.closing, t.span, Half::Issue(i)));
        }
    }
    halves.sort_by_key(|h| h.2.start);
    // The last opening half of each name that waits for its closing one.
    let mut open: HashMap<TagName, (Range<usize>, Half)> = HashMap::new();
    let mut explained = std::collections::HashSet::new();
    for (name, closing, span, half) in halves {
        if !closing {
            open.insert(name, (span, half));
            continue;
        }
        let Some((opened, other)) = open.remove(&name) else {
            continue;
        };
        let (u, issue, partner) = match (other, half) {
            (Half::Unknown(u), Half::Issue(i)) => (u, i, &span),
            (Half::Issue(i), Half::Unknown(u)) => (u, i, &opened),
            _ => continue,
        };
        let own = TAGS.iter().find(|(_, t)| *t == Some(name));
        let between = &s[opened.end..span.start];
        #[cfg(test)]
        crate::growth::step_by(between.len());
        if own.is_some_and(|(n, _)| !between.contains(n) && !between.contains("tyr-item")) {
            out.unknown[u].partner = Some(partner.clone());
            explained.insert(issue);
        }
    }
    let mut i = 0;
    out.issues.retain(|_| {
        i += 1;
        !explained.contains(&(i - 1))
    });
}

/// What is wrong with the first unknown tag of `text`, Markdown to be written: `None`
/// without one.
pub(crate) fn unknown_in_text(text: &str) -> Option<String> {
    if !may_hold_tags(text) {
        return None;
    }
    let scan = crate::formats::code_but_tags_blanked(text);
    let mut found = Vec::new();
    unknown_in(&scan, 0..scan.len(), &mut found);
    found.first().map(UnknownTag::message)
}
