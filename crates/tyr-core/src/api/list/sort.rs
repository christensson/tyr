//! `list`'s `sort` (ADR 0042): the order of the matches by properties and fields, one
//! comparator for every front end (the web app sorts the rows it already holds with it).

use std::cmp::Ordering;

use serde_json::Value;

use crate::model::{FieldKind, WebLink};
use crate::refs::natural_cmp;
use crate::scan::{Document, Item, Project};
use crate::{Result, bail};

/// The properties `sort` takes besides fields.
pub const SORTABLE: [&str; 8] = [
    "key", "id", "short_id", "type", "title", "file", "line", "obsolete",
];

/// A value as `sort` compares it. Values of different kinds under one name (a field of the
/// same name with other kinds in two item types) order numbers, booleans, an enum's values,
/// text, then lists, so that the order is total.
#[derive(Debug, Clone, PartialEq)]
pub enum SortValue {
    Number(f64),
    /// False before true.
    Bool(bool),
    /// An enum's value: its place in the model's list (a value not in it, which `check`
    /// reports, after the listed ones), then its text.
    Ranked(usize, String),
    /// Text: by its lower-cased form with digits read as numbers, then as written.
    Text(String),
    /// A multiple field's values, in the field's order; a file and a line.
    List(Vec<SortValue>),
}

impl SortValue {
    fn kind(&self) -> u8 {
        match self {
            SortValue::Number(_) => 0,
            SortValue::Bool(_) => 1,
            SortValue::Ranked(..) => 2,
            SortValue::Text(_) => 3,
            SortValue::List(_) => 4,
        }
    }

    /// An enum's value `v` ranked by the model's `values`.
    pub fn ranked(values: &[String], v: &str) -> SortValue {
        let at = values.iter().position(|x| x == v).unwrap_or(values.len());
        SortValue::Ranked(at, v.to_string())
    }

    /// A file and a line: by path, then line (so `file` spells out the list's own order).
    pub fn place(file: &str, line: usize) -> SortValue {
        SortValue::List(vec![
            SortValue::Text(file.to_string()),
            SortValue::Number(line as f64),
        ])
    }

    /// A field's value of `kind` (`None`: a value the model does not type, such as a
    /// field another item type defines). `None` for a missing value: `null` or an empty
    /// multiple field.
    pub fn of(kind: Option<&FieldKind>, v: &Value) -> Option<SortValue> {
        Some(match v {
            Value::Null => return None,
            Value::Bool(b) => SortValue::Bool(*b),
            Value::Number(n) => SortValue::Number(n.as_f64().unwrap_or(0.0)),
            Value::String(s) => match kind {
                Some(FieldKind::Enum(values)) => SortValue::ranked(values, s),
                _ => SortValue::Text(s.clone()),
            },
            Value::Array(a) => {
                let mut values: Vec<SortValue> =
                    a.iter().filter_map(|v| SortValue::of(kind, v)).collect();
                if values.is_empty() {
                    return None;
                }
                values.sort_by(compare);
                SortValue::List(values)
            }
            // A url field by its title, as views show it.
            Value::Object(_) => match WebLink::from_json(v) {
                Some(link) => SortValue::Text(link.title),
                None => SortValue::Text(v.to_string()),
            },
        })
    }
}

/// Text compared as `sort` does: case aside with its digits read as numbers (`SW-2` before
/// `SW-10`, `a` beside `A`), then as written ([`natural_cmp`]), so that the order is total.
pub fn text_cmp(a: &str, b: &str) -> Ordering {
    folded_cmp(a, b).then_with(|| natural_cmp(a, b))
}

/// `a` and `b` lower-cased and compared with their digits read as numbers, without copying
/// them.
fn folded_cmp(a: &str, b: &str) -> Ordering {
    let mut x = Folded::new(a).peekable();
    let mut y = Folded::new(b).peekable();
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (Some(cx), Some(cy)) if cx.is_ascii_digit() && cy.is_ascii_digit() => {
                // Two numbers: leading zeros aside, the longer is larger, else the first
                // digit that differs decides.
                while x.next_if_eq(&'0').is_some() {}
                while y.next_if_eq(&'0').is_some() {}
                let mut first = Ordering::Equal;
                loop {
                    let dx = x.next_if(char::is_ascii_digit);
                    let dy = y.next_if(char::is_ascii_digit);
                    match (dx, dy) {
                        (Some(dx), Some(dy)) => first = first.then(dx.cmp(&dy)),
                        (Some(_), None) => return Ordering::Greater,
                        (None, Some(_)) => return Ordering::Less,
                        (None, None) => break,
                    }
                }
                if first != Ordering::Equal {
                    return first;
                }
            }
            (Some(cx), Some(cy)) => {
                if cx != cy {
                    return cx.cmp(&cy);
                }
                x.next();
                y.next();
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

/// The characters of a text lower-cased, ASCII ones without the cost of Unicode's rules.
struct Folded<'a> {
    chars: std::str::Chars<'a>,
    rest: Option<std::char::ToLowercase>,
}

impl<'a> Folded<'a> {
    fn new(s: &'a str) -> Self {
        Folded {
            chars: s.chars(),
            rest: None,
        }
    }
}

impl Iterator for Folded<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        if let Some(c) = self.rest.as_mut().and_then(Iterator::next) {
            return Some(c);
        }
        self.rest = None;
        let c = self.chars.next()?;
        if c.is_ascii() {
            return Some(c.to_ascii_lowercase());
        }
        let mut lower = c.to_lowercase();
        let first = lower.next();
        self.rest = Some(lower);
        first
    }
}

/// Two values in ascending order.
pub fn compare(a: &SortValue, b: &SortValue) -> Ordering {
    use SortValue::*;
    match (a, b) {
        (Number(x), Number(y)) => x.total_cmp(y),
        (Bool(x), Bool(y)) => x.cmp(y),
        (Ranked(r, x), Ranked(s, y)) => r.cmp(s).then_with(|| text_cmp(x, y)),
        (Text(x), Text(y)) => text_cmp(x, y),
        (List(x), List(y)) => {
            for (x, y) in x.iter().zip(y) {
                let o = compare(x, y);
                if o != Ordering::Equal {
                    return o;
                }
            }
            x.len().cmp(&y.len())
        }
        _ => a.kind().cmp(&b.kind()),
    }
}

/// One name of `sort`: the name and whether it is descending (`-NAME`).
pub fn parse(name: &str) -> (&str, bool) {
    match name.trim().strip_prefix('-') {
        Some(n) => (n.trim(), true),
        None => (name.trim(), false),
    }
}

/// Two items' values of the sort's names, compared by name in order, `descending[i]` for
/// name `i`; a missing value comes after the others in both directions.
pub fn compare_keys(
    a: &[Option<SortValue>],
    b: &[Option<SortValue>],
    descending: &[bool],
) -> Ordering {
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        let o = match (x, y) {
            (Some(x), Some(y)) => {
                let o = compare(x, y);
                if descending.get(i).copied().unwrap_or(false) {
                    o.reverse()
                } else {
                    o
                }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

/// `items` ordered by `keys` (one per item, in the same order), ties in their order in
/// `items`; only the first `upto` are needed (`offset + limit`), so only they are sorted
/// whole: the rest are dropped.
pub fn sort_by_keys<T>(
    items: &mut Vec<T>,
    keys: &[Vec<Option<SortValue>>],
    descending: &[bool],
    upto: Option<usize>,
) {
    debug_assert_eq!(items.len(), keys.len());
    // By position: the position is the last tie-break, so that an unstable sort gives what
    // a stable one would.
    let cmp = |&a: &usize, &b: &usize| compare_keys(&keys[a], &keys[b], descending).then(a.cmp(&b));
    let mut order: Vec<usize> = (0..items.len()).collect();
    match upto {
        Some(0) => order.clear(),
        Some(n) if n < order.len() => {
            order.select_nth_unstable_by(n - 1, cmp);
            order.truncate(n);
        }
        _ => {}
    }
    order.sort_unstable_by(cmp);
    let mut taken: Vec<Option<T>> = items.drain(..).map(Some).collect();
    items.extend(order.into_iter().filter_map(|i| taken[i].take()));
}

/// `sort`'s names as name and whether descending, each one `known` (a property or field
/// that sorts); `takes` names them for the refusal.
pub(super) fn names<'a>(
    sort: &'a [String],
    known: impl Fn(&str) -> bool,
    takes: &str,
) -> Result<Vec<(&'a str, bool)>> {
    sort.iter()
        .map(|s| {
            let (name, descending) = parse(s);
            if name.is_empty() {
                bail!(
                    InvalidInput,
                    "sort names a property or field, -NAME for descending; got '{s}'"
                );
            }
            if !known(name) {
                bail!(
                    InvalidInput,
                    "'{name}' cannot order the list (sort takes {takes}, each as -NAME for descending)"
                );
            }
            Ok((name, descending))
        })
        .collect()
}

/// Refuses `sort` beside `count` or `group_by`, which give no items to order.
pub(super) fn alone(args: &super::ListArgs) -> Result<()> {
    if !args.sort.is_empty() && (args.count || !args.group_by.is_empty()) {
        bail!(
            InvalidInput,
            "sort orders the items; leave it out with count or group_by"
        );
    }
    Ok(())
}

/// An item's value of `name`, a property of [`SORTABLE`] or a field (of its own type's
/// kind); `None` when it has none.
pub(super) fn item_value(p: &Project, it: &Item, name: &str) -> Option<SortValue> {
    Some(match name {
        "key" => SortValue::Text(crate::graph::item_key(p, it)?),
        "id" => SortValue::Text(it.id.clone()),
        "short_id" => SortValue::Text(it.short_id().to_string()),
        "type" => SortValue::Text(it.item_type.clone()),
        "title" => SortValue::Text(it.title.clone()),
        "file" => SortValue::place(&it.file, it.line),
        "line" => SortValue::Number(it.line as f64),
        "obsolete" => SortValue::Bool(it.obsolete),
        f => {
            let kind = (p.model.item_type(&it.item_type))
                .and_then(|d| d.field(f))
                .map(|d| &d.kind);
            return SortValue::of(kind, it.fields.get(f)?);
        }
    })
}

/// A document's value of `name` (its properties and fields, as `select` takes them).
pub(super) fn doc_value(p: &Project, d: &Document, name: &str) -> Option<SortValue> {
    match name {
        "file" => Some(SortValue::place(&d.key, d.line)),
        "line" => Some(SortValue::Number(d.line as f64)),
        "short_id" => Some(SortValue::Text(d.id.clone())),
        f => {
            let kind = p.model.documents.field(f).map(|d| &d.kind);
            SortValue::of(kind, &d.value(f)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::list::{ListArgs, list};
    use crate::api::{Access, Workspace};

    /// A project of one type with a field of every kind, its items in `r.md` (`id` its
    /// number, attributes as given, the title after) and two in `s.md`.
    fn project(items: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            concat!(
                "items:\n",
                "  - name: req\n",
                "    fields:\n",
                "      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\n",
                "      - {name: prio, type: int}\n",
                "      - {name: weight, type: float}\n",
                "      - {name: done, type: bool}\n",
                "      - {name: level, type: {type: enum, values: [low, mid, high]}}\n",
                "      - {name: tags, type: {type: enum, values: [z, y, x]}, multiple: true}\n",
                "      - {name: page, type: url}\n",
                "      - {name: owner, type: string}\n",
            ),
        )
        .unwrap();
        let item = |n: usize, (attrs, title): &(&str, &str)| {
            format!(
                "<tyr-item id=\"00000000-0000-4000-8000-{n:012}\" type=\"req\" {attrs}>\n{title}\n</tyr-item>\n\n"
            )
        };
        let (r, s) = items.split_at(items.len().saturating_sub(2));
        let file = |from: usize, items: &[(&str, &str)]| {
            (items.iter().enumerate())
                .map(|(i, it)| item(from + i, it))
                .collect::<String>()
        };
        std::fs::write(d.path().join("r.md"), file(0, r)).unwrap();
        std::fs::write(d.path().join("s.md"), file(r.len(), s)).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        (d, ws)
    }

    /// The titles `list` gives with `args`.
    fn titles(ws: &Workspace, args: ListArgs) -> Vec<String> {
        let r = list(ws, &args).unwrap();
        r.items.into_iter().map(|i| i.summary.title).collect()
    }

    fn sorted(ws: &Workspace, by: &[&str]) -> Vec<String> {
        titles(
            ws,
            ListArgs {
                sort: by.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
        )
    }

    const ITEMS: [(&str, &str); 5] = [
        (
            "key=\"R-10\" prio=\"2\" weight=\"1.5\" done=\"true\" level=\"high\" tags=\"x, z\" page=\"[Zeta](https://example.com/z)\" owner=\"bob\"",
            "a",
        ),
        (
            "key=\"R-2\" prio=\"10\" weight=\"0.25\" done=\"false\" level=\"low\" tags=\"y\" page=\"[alpha](https://example.com/a)\" owner=\"Alice\"",
            "b",
        ),
        ("key=\"R-1\" level=\"mid\" tags=\"\" owner=\"alice\"", "c"),
        ("prio=\"-3\" weight=\"7\" level=\"mid\" tags=\"z\"", "d"),
        ("key=\"R-3\" level=\"low\" owner=\"Alice 10\"", "e"),
    ];

    /// <tyr-item id="1d0c3b6e-27a8-4f51-9e0d-5c8a6b2f4e71" type="unittest">
    /// `sort` orders numbers by value, booleans false first, an enum's values in the
    /// model's order, text case aside with its digits read as numbers, a url by its title,
    /// a multiple field by its values in the field's order, `file` by path then line, and
    /// each name given `-` descending.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_orders_each_kind() {
        let (_d, ws) = project(&ITEMS);
        let cases: [(&[&str], &str); 12] = [
            (&["key"], "cbead"),
            (&["-key"], "aebcd"),
            (&["prio"], "dabce"),
            (&["weight"], "badce"),
            (&["done"], "bacde"),
            (&["level"], "becda"),
            (&["-level"], "acdbe"),
            (&["tags"], "dabce"),
            (&["page"], "bacde"),
            (&["owner"], "bcead"),
            (&["-file"], "edcba"),
            (&["level", "-prio"], "bedca"),
        ];
        for (by, want) in cases {
            assert_eq!(sorted(&ws, by).concat(), want, "{by:?}");
        }
    }

    /// <tyr-item id="6a2f8e04-93c1-4d7b-8b5e-0f4c7d1a9e36" type="unittest">
    /// Items without the value come after the others whether the sort is ascending or
    /// descending.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_puts_missing_last_both_ways() {
        let (_d, ws) = project(&ITEMS);
        assert_eq!(sorted(&ws, &["prio"]).concat(), "dabce");
        assert_eq!(sorted(&ws, &["-prio"]).concat(), "badce");
        assert_eq!(sorted(&ws, &["-weight", "key"]).concat(), "dabce");
    }

    /// <tyr-item id="c47e1b95-5d2a-4f08-a6c3-8e9b0d2f7a14" type="unittest">
    /// Items alike under `sort` keep the order `list` gives without it: project order, and
    /// with `search` those with the words in the title before those with them in the text.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_ties_keep_list_order() {
        let (_d, ws) = project(&[
            ("level=\"mid\"", "one\n\nAbout pumps."),
            ("level=\"low\"", "two pumps"),
            ("level=\"mid\"", "three pumps"),
            ("level=\"mid\"", "four\n\nOf pumps."),
            ("level=\"low\"", "five"),
        ]);
        assert_eq!(
            sorted(&ws, &["level"]),
            ["two pumps", "five", "one", "three pumps", "four"]
        );
        let by_words = ListArgs {
            search: Some("pumps".into()),
            sort: vec!["level".into()],
            ..Default::default()
        };
        assert_eq!(
            titles(&ws, by_words),
            ["two pumps", "three pumps", "one", "four"]
        );
    }

    /// <tyr-item id="5e0b7d23-41f8-4c96-9a2e-b3d6c8f1e057" type="unittest">
    /// With `sort`, `offset` and `limit` page the sorted list, so that the next page goes
    /// on where the last one ended, and `count` says how many matched.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_pages_continue() {
        let (_d, ws) = project(&ITEMS);
        let page = |offset, limit| {
            let r = list(
                &ws,
                &ListArgs {
                    sort: vec!["-level".into()],
                    offset: Some(offset),
                    limit: Some(limit),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(r.count, Some(5));
            r.items
                .into_iter()
                .map(|i| i.summary.title)
                .collect::<String>()
        };
        assert_eq!(page(0, 2) + &page(2, 2) + &page(4, 2), "acdbe");
        assert_eq!(page(1, 3), "cdb");
    }

    /// <tyr-item id="0f93c6a8-7b14-4e2d-95a1-d8e7c2b4f630" type="unittest">
    /// `sort` refuses the properties that do not sort (`text`, `links`), unknown names and
    /// being given with `count` or `group_by`, naming what sorts; documents sort by their
    /// title and refuse a property they lack.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sort_refuses() {
        let (_d, ws) = project(&ITEMS);
        for (by, count, group_by) in [
            ("text", false, vec![]),
            ("-links", false, vec![]),
            ("size", false, vec![]),
            ("-", false, vec![]),
            ("key", true, vec![]),
            ("key", false, vec!["level".to_string()]),
        ] {
            let e = list(
                &ws,
                &ListArgs {
                    sort: vec![by.into()],
                    count,
                    group_by,
                    ..Default::default()
                },
            )
            .unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{by}");
            if !count {
                assert!(
                    e.message.contains("sort takes key, id")
                        || e.message.contains("group_by")
                        || e.message.contains("got '-'"),
                    "{e}"
                );
            }
        }
        let e = list(
            &ws,
            &ListArgs {
                sort: vec!["size".into()],
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(e.message.contains(", level"), "{e}");
        let docs = |by: &str| {
            list(
                &ws,
                &ListArgs {
                    types: vec![crate::model::DOC_TYPE.into()],
                    sort: vec![by.into()],
                    ..Default::default()
                },
            )
        };
        let keys = |r: crate::api::list::ListResult| {
            (r.items.into_iter())
                .map(|i| i.summary.key.unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(docs("-file").unwrap()), ["s.md", "r.md"]);
        assert_eq!(keys(docs("key").unwrap()), ["r.md", "s.md"]);
        let e = docs("prio").unwrap_err();
        assert!(e.message.contains("sort takes name, key, dir"), "{e}");
    }

    fn text(s: &str) -> SortValue {
        SortValue::Text(s.into())
    }

    /// <tyr-item id="758f387e-455c-45e2-9f48-516c30590a25" type="unittest">
    /// Text sorts with its digits read as numbers and case aside, non-ASCII letters after.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_reads_digits_as_numbers_and_folds_case() {
        let mut v = vec!["SW-10", "sw-2", "SW-2", "Beta", "alpha", "Ä", "a"];
        v.sort_by(|a, b| text_cmp(a, b));
        assert_eq!(v, ["a", "alpha", "Beta", "SW-2", "sw-2", "SW-10", "Ä"]);
        assert_eq!(text_cmp("x007", "x7"), natural_cmp("x007", "x7"));
    }

    /// <tyr-item id="f3485a90-c87e-4646-9c67-30fa717554e8" type="unittest">
    /// Values of different kinds sort numbers first, then booleans, an enum's values, text
    /// and lists.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn kinds_order_numbers_bools_enums_text_lists() {
        let mut v = [
            SortValue::List(vec![text("a")]),
            text("a"),
            SortValue::Ranked(0, "QM".into()),
            SortValue::Bool(false),
            SortValue::Number(3.0),
        ];
        v.sort_by(compare);
        assert_eq!(v[0], SortValue::Number(3.0));
        assert!(matches!(v[4], SortValue::List(_)));
    }

    /// <tyr-item id="16117be0-ce6a-4f8b-a1b3-b434b381b160" type="unittest">
    /// Sorting only the first rows a page needs gives them in the order of a full stable
    /// sort.
    /// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn partial_sort_equals_full_stable_sort() {
        let values = [3, 1, 2, 1, 3, 2, 1, 0, 2, 3];
        let keys: Vec<Vec<Option<SortValue>>> = values
            .iter()
            .map(|&v| vec![(v > 0).then_some(SortValue::Number(v as f64))])
            .collect();
        let mut full: Vec<usize> = (0..values.len()).collect();
        sort_by_keys(&mut full, &keys, &[true], None);
        assert_eq!(full, [0, 4, 9, 2, 5, 8, 1, 3, 6, 7]);
        for n in 0..=values.len() {
            let mut part: Vec<usize> = (0..values.len()).collect();
            sort_by_keys(&mut part, &keys, &[true], Some(n));
            assert_eq!(part, full[..n]);
        }
    }
}
