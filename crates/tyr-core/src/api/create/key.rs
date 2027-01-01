//! A new item's key, the same for every front end: which field holds it
//! ([`ItemType::key_field`](crate::model::ItemType::key_field)) and which value to offer
//! there ([`suggest_key`]).
//!
//! The rule itself ([`next_key`]) reads a list of [`Keyed`] values, so that the browser
//! applies it to the index it holds.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::api::Workspace;
use crate::graph::value_text;
use crate::model::{Direction, FieldDef, FieldKind, ItemType};
use crate::scan::Project;

/// An item with a value in the key field, as [`next_key`] reads it.
#[derive(Debug, Clone)]
pub struct Keyed<'a> {
    pub item_type: &'a str,
    pub file: &'a str,
    pub line: usize,
    pub value: Cow<'a, str>,
    /// The new item goes next to it.
    pub beside: bool,
    /// It is downstream of the item the new one goes downstream of.
    pub sibling: bool,
}

/// Where a new item goes, as far as its key depends on it; each as known.
#[derive(Debug, Clone, Default)]
pub struct KeyAt {
    /// The item it goes next to, by its index in the project.
    pub beside: Option<usize>,
    /// The item it goes downstream of.
    pub upstream: Option<usize>,
    /// Its file, relative to the project (that of `beside` when not given).
    pub file: Option<String>,
    /// The line it goes at (that of `beside` when not given; else the file's end).
    pub line: Option<usize>,
}

/// The part of a key before its number: `SW-BRK-` of `SW-BRK-12`; `None` without a number.
pub fn number_prefix(value: &str) -> Option<&str> {
    let p = value.trim_end_matches(|c: char| c.is_ascii_digit());
    (p.len() < value.len()).then_some(p)
}

/// The highest number after `prefix` in any of `values`, plus one, padded like that value.
pub fn free_after<'v>(values: impl Iterator<Item = &'v str>, prefix: &str) -> String {
    let mut best: Option<(u64, usize)> = None;
    for v in values {
        let Some(rest) = v.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(n) = rest.parse::<u64>()
            && best.is_none_or(|(b, _)| n > b)
        {
            best = Some((n, rest.len()));
        }
    }
    let (n, width) = best.map_or((1, 1), |(n, w)| (n.saturating_add(1), w));
    format!("{prefix}{n:0width$}")
}

/// The key to offer a new item of type `item_type` in `file` at `line` (`None`: its end):
/// the next free number after the prefix of the nearest numbered key of the type. Nearest
/// is, in this order: the item it goes next to; the last item downstream of the same item
/// in `file`; the item before `line` in `file`, else the first after it; the last
/// downstream of the same item elsewhere. Without any, the prefix most items of the type
/// have, else `fixed`, the one its pattern gives.
pub fn next_key(
    items: &[Keyed],
    item_type: &str,
    file: Option<&str>,
    line: Option<usize>,
    fixed: Option<&str>,
) -> Option<String> {
    let of_type = || {
        (items.iter())
            .filter(|k| k.item_type == item_type)
            .filter_map(|k| Some((k, number_prefix(&k.value)?)))
    };
    let here = || of_type().filter(|(k, _)| Some(k.file) == file);
    let common = || {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, p) in of_type() {
            *counts.entry(p).or_default() += 1;
        }
        (counts.into_iter())
            .max_by_key(|(p, n)| (*n, std::cmp::Reverse(*p)))
            .map(|(p, _)| p)
    };
    let near = |f: &dyn Fn(&Keyed) -> bool| {
        (here().filter(|(k, _)| f(k)))
            .max_by_key(|(k, _)| k.line)
            .map(|(_, p)| p)
    };
    let prefix = (of_type().find(|(k, _)| k.beside).map(|(_, p)| p))
        .or_else(|| near(&|k| k.sibling))
        .or_else(|| near(&|k| line.is_none_or(|l| k.line < l)))
        .or_else(|| here().min_by_key(|(k, _)| k.line).map(|(_, p)| p))
        .or_else(|| of_type().rfind(|(k, _)| k.sibling).map(|(_, p)| p))
        .or_else(common)
        .or(fixed)?;
    Some(free_after(items.iter().map(|k| k.value.as_ref()), prefix))
}

/// Whether the key field of an item type is no number to count up: its items stand at test functions
/// (`test_function`), and without a pattern the field may hold the function's name. The next free
/// number after `test_steps_of_5` would name a function that isn't there.
pub fn names_code(test_function: bool, has_pattern: bool) -> bool {
    test_function && !has_pattern
}

/// [`names_code`] of the field `f` of `def`.
pub fn may_name_code(def: &ItemType, f: &FieldDef) -> bool {
    names_code(def.test_function, matches!(f.kind, FieldKind::Pattern(_)))
}

/// The value to offer for the unique field `field` of a new item of type `item_type` that
/// goes `at`: [`next_key`] over the project's items. `None` when no item of the type has a
/// numbered value and the field's pattern gives no prefix, or the field may hold the name of a
/// test function ([`names_code`]).
pub fn suggest_key(ws: &Workspace, item_type: &str, field: &str, at: &KeyAt) -> Option<String> {
    let project = ws.project();
    let def = project.model.item_type(item_type);
    let def = def.and_then(|d| Some((d, d.field(field)?)));
    if def.is_some_and(|(d, f)| may_name_code(d, f)) {
        return None;
    }
    let siblings: Vec<usize> = (at.upstream)
        .map(|u| ws.graph().neighbours(project, u, Direction::Down))
        .into_iter()
        .flatten()
        .map(|e| e.other)
        .collect();
    let items: Vec<Keyed> = (project.items.iter().enumerate())
        .filter_map(|(i, it)| {
            Some(Keyed {
                item_type: &it.item_type,
                file: &it.file,
                line: it.line,
                value: value_text(it.fields.get(field)?).into(),
                beside: at.beside == Some(i),
                sibling: siblings.contains(&i),
            })
        })
        .collect();
    let beside = at.beside.map(|i| &project.items[i]);
    let file = (at.file.as_deref()).or(beside.map(|b| b.file.as_str()));
    let fixed = def.and_then(|(_, f)| super::fixed_prefix(&f.kind));
    next_key(
        &items,
        item_type,
        file,
        at.line.or(beside.map(|b| b.line)),
        fixed.as_deref(),
    )
}

/// The free value after a taken one: the next number after its prefix (`SW-BRK-2`, taken,
/// gives `SW-BRK-9`). `None` for a value that does not end in a number.
pub fn free_instead(
    project: &Project,
    field: &str,
    value: &str,
    taken: &[(String, String)],
) -> Option<String> {
    let prefix = number_prefix(value)?;
    Some(super::next_free_past(project, field, prefix, taken))
}

/// How a refusal says that `value` is taken; [`says_taken`] finds it in a message.
pub(crate) fn must_be_unique(field: &str, value: &str) -> String {
    format!("field '{field}' must be unique, but '{value}' is ")
}

/// Whether `message` refuses a write because `value` of `field` is taken: a front end that
/// has only the message (the browser) then offers the next free one.
pub fn says_taken(message: &str, field: &str, value: &str) -> bool {
    message.contains(&must_be_unique(field, value))
}

/// For an item written without a key though its type has a field for one, also when
/// another unique field names it: how to give it one (`` no key: `tyr set 1a2b3c4d key=SW-BRK-#` gives it the next free one ``).
pub(crate) fn how_to_key(ws: &Workspace, i: usize) -> Option<String> {
    let it = ws.item(i);
    let def = ws.project().model.item_type(&it.item_type)?;
    let f = def.key_field()?;
    if it.fields.contains_key(&f.name) || may_name_code(def, f) {
        return None;
    }
    let at = KeyAt {
        beside: Some(i),
        ..Default::default()
    };
    let next = suggest_key(ws, &it.item_type, &f.name, &at);
    let prefix = next.as_deref().and_then(number_prefix);
    Some(crate::hint!(
        "no key: `tyr set {} {}` gives it the next free one",
        it.short_id(),
        crate::shell::joined(
            &f.name,
            &format!("{}#", prefix.unwrap_or("PREFIX-")),
            str::to_string
        )
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyed(item_type: &'static str, file: &'static str, line: usize, v: &str) -> Keyed<'static> {
        Keyed {
            item_type,
            file,
            line,
            value: v.to_string().into(),
            beside: false,
            sibling: false,
        }
    }

    /// <tyr-item id="003bfc72-1df3-4aab-b8a5-9974aee22bd4" type="unittest">
    /// With several prefixes in use, the key offered follows the item the new one goes
    /// next to, then a sibling in the file, the item above it, the one below, a sibling
    /// elsewhere, the type's most used prefix and last the pattern's own; a neighbour
    /// without a number is passed over, and the number counts items of every type.
    /// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_nearest_numbered_key_gives_the_prefix() {
        let mut items = vec![
            keyed("req", "a.md", 1, "PED-1"),
            keyed("req", "a.md", 10, "LMP-07"),
            keyed("req", "a.md", 20, "odd"),
            keyed("req", "b.md", 1, "HRN-1"),
            keyed("req", "b.md", 9, "HRN-2"),
            keyed("test", "c.md", 1, "PED-5"),
        ];
        let next = |items: &[Keyed], file: Option<&str>, line: Option<usize>| {
            next_key(items, "req", file, line, Some("REQ-")).unwrap()
        };
        assert_eq!(next(&items, Some("a.md"), Some(5)), "PED-6");
        assert_eq!(next(&items, Some("a.md"), None), "LMP-08");
        assert_eq!(next(&items, Some("b.md"), Some(1)), "HRN-3");
        assert_eq!(next(&items, Some("new.md"), None), "HRN-3");
        assert_eq!(next(&items, None, None), "HRN-3");
        items[0].sibling = true;
        assert_eq!(next(&items, Some("a.md"), None), "PED-6");
        assert_eq!(next(&items, Some("b.md"), None), "HRN-3");
        assert_eq!(next(&items, Some("new.md"), None), "PED-6");
        items[1].beside = true;
        assert_eq!(next(&items, Some("a.md"), Some(1)), "LMP-08");
        items[1].beside = false;
        items[2].beside = true;
        assert_eq!(next(&items, Some("b.md"), None), "HRN-3");
        // Nothing of the type is numbered.
        assert_eq!(next(&items[2..3], Some("a.md"), None), "REQ-1");
        assert_eq!(next_key(&items[2..3], "req", None, None, None), None);
        assert_eq!(free_after(["7", "x"].into_iter(), ""), "8");
    }
}
