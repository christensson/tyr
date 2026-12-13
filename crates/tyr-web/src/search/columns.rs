//! Search's columns: the order its headings sort the matches in (`list`'s `sort`, ADR
//! 0038), with the core's comparator for the words the index matches.

use std::collections::HashMap;

use serde_json::Value;
use tyr_core::api::list::sort::{self, SortValue};

use crate::state::Row;

/// The names whose values the index holds for every item: words matched in it are put in
/// their order at once, before the server answers.
pub const LOCAL_SORTS: [&str; 7] = ["key", "title", "type", "status", "file", "line", "obsolete"];

/// A sort as `list` and the address take it: `NAME`, or `-NAME` descending.
pub fn sort_arg(sort: &(String, bool)) -> String {
    match sort.1 {
        true => format!("-{}", sort.0),
        false => sort.0.clone(),
    }
}

/// A sort from the address (`-NAME` descending).
pub fn parse_sort(s: &str) -> Option<(String, bool)> {
    let (name, descending) = sort::parse(s);
    (!name.is_empty()).then(|| (name.to_string(), descending))
}

/// What a click on heading `name` sorts by: ascending, again descending, a third time
/// the list's order; another heading starts ascending.
pub fn next_sort(now: Option<&(String, bool)>, name: &str) -> Option<(String, bool)> {
    match now {
        Some((n, false)) if n == name => Some((name.to_string(), true)),
        Some((n, true)) if n == name => None,
        _ => Some((name.to_string(), false)),
    }
}

/// Each item type's values of enum field `field`, in the model's order (from the model as
/// JSON).
pub fn enum_values(model: &Value, field: &str) -> HashMap<String, Vec<String>> {
    (model["items"].as_array().into_iter().flatten())
        .filter_map(|t| {
            let f = (t["fields"].as_array().into_iter().flatten())
                .find(|f| f["name"] == field && f["type"] == "enum")?;
            let values = (f["values"].as_array().into_iter().flatten())
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            Some((t["name"].as_str()?.to_string(), values))
        })
        .collect()
}

/// A row's value of a name of [`LOCAL_SORTS`], as `list` compares it; `statuses` the
/// values of `status` by item type.
pub fn row_value(
    row: &Row,
    name: &str,
    statuses: &HashMap<String, Vec<String>>,
) -> Option<SortValue> {
    Some(match name {
        "key" => SortValue::Text(row.key.clone()?),
        "title" => SortValue::Text(row.title()),
        "type" => SortValue::Text(row.ty.clone()),
        "status" => {
            let v = row.status.as_deref()?;
            match statuses.get(&row.ty) {
                Some(values) => SortValue::ranked(values, v),
                None => SortValue::Text(v.to_string()),
            }
        }
        "file" => SortValue::place(&row.file, row.line),
        "line" => SortValue::Number(row.line as f64),
        "obsolete" => SortValue::Bool(row.obsolete),
        _ => return None,
    })
}

/// `ids` (in the index's order) sorted as `list` would by `by`, when the index holds its
/// values; false, leaving them as they are, when only the server can.
pub fn presort(
    ids: &mut Vec<String>,
    row: impl Fn(&str) -> Option<Row>,
    by: &(String, bool),
    statuses: &HashMap<String, Vec<String>>,
) -> bool {
    if !LOCAL_SORTS.contains(&by.0.as_str()) {
        return false;
    }
    let keys: Vec<Vec<Option<SortValue>>> = (ids.iter())
        .map(|id| vec![row(id).and_then(|r| row_value(&r, &by.0, statuses))])
        .collect();
    sort::sort_by_keys(ids, &keys, &[by.1], None);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="8c2e5f17-04a9-4b6d-9e31-7a5d0c8b2f64" type="unittest">
    /// A heading sorts ascending, again descending, a third time back to the list's
    /// order, another heading ascending; the sort reads and writes as `-NAME`, and the
    /// words the index matched are put in the order `list` gives: an enum in the model's
    /// order, keys with their digits as numbers, items without a value last.
    /// <tyr-link type="verifies" target="031db0d1-3758-488a-8f72-c084b1ab4078"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_sort_as_list_does() {
        let asc = Some(("status".to_string(), false));
        let desc = Some(("status".to_string(), true));
        assert_eq!(next_sort(None, "status"), asc);
        assert_eq!(next_sort(asc.as_ref(), "status"), desc);
        assert_eq!(next_sort(desc.as_ref(), "status"), None);
        assert_eq!(next_sort(desc.as_ref(), "key"), Some(("key".into(), false)));
        assert_eq!(parse_sort("-status"), desc);
        assert_eq!(parse_sort("status"), asc);
        assert_eq!(parse_sort("-"), None);
        assert_eq!(sort_arg(&("status".into(), true)), "-status");

        let model = serde_json::json!({"items": [{"name": "req", "fields": [
            {"name": "status", "type": "enum", "values": ["draft", "review", "approved"]}]}]});
        let statuses = enum_values(&model, "status");
        let row = |id: &str, key: Option<&str>, status: Option<&str>| {
            let mut r = Row::test(id, key.unwrap_or_default(), "a.md", 1, &[]);
            r.key = key.map(str::to_string);
            r.ty = "req".into();
            r.status = status.map(str::to_string);
            r
        };
        let rows = [
            row("1", Some("R-10"), Some("approved")),
            row("2", Some("R-2"), Some("draft")),
            row("3", None, Some("review")),
            row("4", Some("R-1"), None),
            row("5", Some("R-3"), Some("draft")),
        ];
        let find = |id: &str| rows.iter().find(|r| r.id == id).cloned();
        let sorted = |by: (&str, bool)| {
            let mut ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            assert!(presort(
                &mut ids,
                find,
                &(by.0.to_string(), by.1),
                &statuses
            ));
            ids.concat()
        };
        assert_eq!(sorted(("status", false)), "25314");
        assert_eq!(sorted(("status", true)), "13254");
        assert_eq!(sorted(("key", false)), "42513");
        let mut ids = vec!["1".to_string()];
        assert!(!presort(&mut ids, find, &("asil".into(), false), &statuses));
    }
}
