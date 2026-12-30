//! Merge conflicts in the YAML files tyr reads: the model, the index and the list of known
//! gaps. They hold no examples, so every marker line counts.

use std::ops::Range;

use super::sides::{Parts, parts};

/// A conflict of a YAML file.
pub(crate) struct Conflict {
    /// Its first line and its last, 1-based.
    pub lines: (usize, usize),
    all: Range<usize>,
    parts: Option<Parts>,
}

/// A conflict's text in the place of its lines.
pub(crate) enum Keep {
    First,
    Second,
    /// The first side, what is given, and the second.
    Both(String),
}

/// How much a message says of the text to delete.
pub(crate) const DELETE: &str = "delete the marker lines";
const DELETE_OLD: &str =
    "delete the marker lines, with the old text between `|||||||` and `=======`";

impl Conflict {
    /// How the marker lines go.
    pub(crate) fn delete(&self) -> &'static str {
        match self.parts.as_ref().is_some_and(|p| p.old) {
            true => DELETE_OLD,
            false => DELETE,
        }
    }

    /// Where the conflict begins in the text.
    pub(crate) fn start(&self) -> usize {
        self.all.start
    }

    /// Where its `=======` stands: the byte its line begins at; `None` when the parts
    /// cannot be told.
    pub(crate) fn middle(&self) -> Option<usize> {
        self.parts.as_ref().map(|p| p.base.end)
    }
}

/// The conflicts of `text`, in order.
pub(crate) fn conflicts(text: &str) -> Vec<Conflict> {
    if memchr::memmem::find(text.as_bytes(), b"<<<<<<<").is_none() {
        return Vec::new();
    }
    let index = crate::scan::LineIndex::new(text);
    (super::triples(text).into_iter())
        .map(|all| Conflict {
            lines: (index.line(all.start), index.line(all.end)),
            parts: parts(text, &all),
            all,
        })
        .collect()
}

/// `text` with each of its conflicts `all` resolved as `keep` says by its place; `None` when
/// the sides of one cannot be told apart.
pub(crate) fn resolved(
    text: &str,
    all: &[Conflict],
    keep: impl Fn(usize) -> Keep,
) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (k, c) in all.iter().enumerate() {
        let p = c.parts.as_ref()?;
        out.push_str(&text[at..c.all.start]);
        let (first, second) = (&text[p.first.clone()], &text[p.second.clone()]);
        match keep(k) {
            Keep::First => out.push_str(first),
            Keep::Second => out.push_str(second),
            Keep::Both(between) => {
                out.push_str(first);
                out.push_str(&between);
                out.push_str(second);
            }
        }
        let rest = &text[c.all.end..];
        at = c.all.end + rest.find('\n').map_or(rest.len(), |i| i + 1);
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// The first marker line left of a conflict that is not whole any more, 1-based.
pub(crate) fn left_over(text: &str) -> Option<usize> {
    (text.lines()).position(super::is_marker).map(|n| n + 1)
}

/// What to say of such a line.
pub(crate) const LEFT_OVER: &str = "a marker line of a merge conflict is left: delete it, and \
                                    see that what both sides wrote stands there once";
