//! What became of an item that two versions have: made obsolete, or put in force again. The one
//! place that decides it, and its words, for `diff`, `log`, `impact`, both reports, the release
//! notes and both UIs. In JSON a report's `change` says `retired` of the first, as it did.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::diff::{FieldDiff, ItemDiff};
use crate::scan::Item;

/// `now_obsolete`: it is marked obsolete and was not; `in_force`: it was and is no more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Became {
    NowObsolete,
    InForce,
}

impl Became {
    /// From the item as it `was` to the item as it `is`.
    pub fn of(was: &Item, is: &Item) -> Option<Self> {
        match (was.obsolete, is.obsolete) {
            (false, true) => Some(Became::NowObsolete),
            (true, false) => Some(Became::InForce),
            _ => None,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Became::NowObsolete => "now obsolete",
            Became::InForce => "in force again",
        }
    }

    /// As JSON has it, for a browser.
    pub fn parse(name: Option<&str>) -> Option<Self> {
        match name? {
            "now_obsolete" => Some(Became::NowObsolete),
            "in_force" => Some(Became::InForce),
            _ => None,
        }
    }
}

/// The fields of `d`, an item in both versions, that changed, for a line about it: a value that
/// is read on one line with its old and new one, any other by its name alone, never cut.
/// `obsolete` is not among them: [`Became`] says it.
pub(super) fn changes(d: &ItemDiff) -> Vec<FieldDiff> {
    let own = d.fields.iter().filter(|f| f.name != "obsolete");
    own.map(|f| match f.markdown || f.is_long() {
        true => FieldDiff {
            name: f.name.clone(),
            markdown: f.markdown,
            ..Default::default()
        },
        false => f.clone(),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::history::document::field_words;

    /// <tyr-item id="0e2ab3a5-3a63-4ec4-a5bb-2d9a4e8b7c61" type="unittest">
    /// A row on a changed item gives a field's short value with the old and the new one, also
    /// one that came or went; a value longer than one line has by its field's name alone, as
    /// Markdown and two values that read the same, never a cut one; and not `obsolete`.
    /// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
    /// <tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_row_shows_whole_values_or_names_the_field() {
        let field = |name: &str, old: Option<&str>, new: Option<&str>| FieldDiff {
            name: name.into(),
            old: old.map(str::to_string),
            new: new.map(str::to_string),
            ..Default::default()
        };
        let long = |end: &str| format!("{}{end}", "a".repeat(40));
        let item = serde_json::json!({"id": "a", "short_id": "a", "type": "req", "title": "T",
            "file": "a.md", "line": 1, "end_line": 1});
        let mut d = crate::api::diff::unchanged(serde_json::from_value(item).unwrap());
        d.fields = vec![
            field("obsolete", None, Some("true")),
            field("class", Some("2"), Some("1")),
            field("status", Some("draft"), None),
            field("owner", None, Some("me")),
            field("why", Some(&long("1")), Some(&long("2"))),
            field("exact", Some(&long("")), Some("a")),
            field("spaced", Some("a b"), Some("a  b")),
            field("blank", None, Some("")),
            FieldDiff {
                markdown: true,
                ..field("note", Some("*a*"), Some("a"))
            },
            FieldDiff {
                added: vec!["c".into()],
                removed: vec!["b".into()],
                ..field("tags", Some("a, b"), Some("a, c"))
            },
        ];
        let rows: Vec<String> = (changes(&d).iter()).map(|f| field_words(f, true)).collect();
        let exact = format!("exact: {} → a", long(""));
        let expected = [
            "class: 2 → 1",
            "status: draft → (none)",
            "owner: (none) → me",
            "why changed",
            &exact,
            "spaced changed",
            "blank changed",
            "note changed",
            "tags: +c -b",
        ];
        assert_eq!(rows, expected);
        // The value of a long one is in `tyr diff`, not here.
        let long = changes(&d).into_iter().find(|f| f.name == "why").unwrap();
        assert_eq!((long.old, long.new), (None, None));
    }
}
