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

/// What the message on a file that cannot be read begins with, after its name and a line.
pub(crate) const BEGINS: [&str; 2] = [
    "a merge conflict is not resolved (to line ",
    "a marker line of a merge conflict is left: ",
];

/// What follows [`told`] of a file of the opened project: until it can be read, no other
/// file is looked at.
pub(crate) const AGAIN: &str = "; then run `tyr check` again, which names conflicts in other files";

/// Why `file`, which holds `text`, cannot be read, when that is a merge conflict: as
/// `FILE:LINE: …`. Asked only of a text that was refused, so that a right one costs nothing.
/// What the two sides mean together nobody can tell from here.
pub(crate) fn told(file: &str, text: &str) -> Option<String> {
    #[cfg(test)]
    crate::growth::step_by(text.len());
    let all = conflicts(text);
    let Some(first) = all.first() else {
        return Some(format!("{file}:{}: {LEFT_OVER}", left_over(text)?));
    };
    let more = match all.len() - 1 {
        0 => String::new(),
        n => format!(", and {n} more below"),
    };
    let delete = match all.iter().any(|c| c.delete() != DELETE) {
        true => DELETE_OLD,
        false => DELETE,
    };
    Some(format!(
        "{file}:{}: {}{}{more}): keep one side, or what both changed, and {delete}",
        first.lines.0, BEGINS[0], first.lines.1
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="997b574c-1808-4741-931b-803b50e2d79f" type="unittest">
    /// What a model that cannot be read says of the conflicts in it, by how many there are,
    /// with the old text and of a line left over; and what reading costs: a right model, also
    /// one with indented marker lines, is not searched for any.
    /// <tyr-link type="verifies" target="99424988-9c5a-4c92-9ffb-b88473168c9b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_right_model_is_not_searched() {
        let load = |text: &str| {
            let (root, path) = ("/proj".as_ref(), "/proj/tyr-model.yaml".as_ref());
            crate::growth::steps(|| crate::model::Model::from_str(text, root, path))
        };
        let right = "description: |\n  <<<<<<< a\n  =======\n  >>>>>>> b\nitems:\n  - name: a\n";
        let (model, cost) = load(right);
        assert!(model.is_ok());
        let (longer, more) = load(&format!("{right}{}", "# A remark.\n".repeat(1000)));
        assert!(longer.is_ok() && more == cost, "{cost} and {more} steps");

        let conflict = "<<<<<<< a\n  - name: b\n=======\n  - name: c\n>>>>>>> b\n";
        let old = conflict.replace("=======", "||||||| 1a2b3c4\n  - name: d\n=======");
        let keep = "keep one side, or what both changed, and delete the marker lines";
        for (text, says) in [
            (
                conflict.to_string(),
                format!("7: {}11): {keep};", BEGINS[0]),
            ),
            (
                format!("{conflict}{old}"),
                format!(
                    "7: {}11, and 1 more below): {keep}, with the old text between `|||||||` and \
                     `=======`; then run",
                    BEGINS[0]
                ),
            ),
            // Wrong in another way too: the conflict is told.
            (
                format!("  - nam: c\n{conflict}"),
                format!("8: {}12)", BEGINS[0]),
            ),
            ("=======\n".into(), format!("7: {LEFT_OVER}")),
        ] {
            for text in [
                format!("{right}{text}"),
                format!("{right}{text}").replace('\n', "\r\n"),
            ] {
                let e = load(&text).0.unwrap_err();
                let wanted = format!("tyr-model.yaml:{says}");
                assert!(e.message.starts_with(&wanted), "{wanted}\n{e}");
            }
        }
    }
}
