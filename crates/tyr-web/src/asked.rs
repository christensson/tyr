//! What a new item is asked for (New after, New downstream, Make items): the fields its
//! type requires, its other fields for one that may be given them, and its key, offered as the next free one by the core's rule
//! ([`tyr_core::api::create::key`]) over the index.

use serde_json::Value;
use tyr_core::api::create::key::{Keyed, names_code, next_key, says_taken};
use tyr_core::api::create::pattern_prefix;
use tyr_core::model::key_of;

use crate::state::{Index, other_names};

/// A field a new item is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub name: String,
    /// The values to choose from (an enum's, a bool's): nothing is chosen at first.
    pub values: Vec<String>,
    pub required: bool,
    pub unique: bool,
    /// Several of its values, or several typed.
    pub multiple: bool,
    /// Neither required nor the key: offered under **More fields**.
    pub optional: bool,
    /// The type's key.
    pub key: bool,
    /// Its kind (`int`, `text`, …), as [`crate::edit::FieldSpec::ty`].
    pub kind: String,
    /// What is typed: a pattern, or a kind.
    pub hint: String,
}

impl Asked {
    /// Whether it takes a text of several lines, as [`crate::edit::FieldSpec::long`].
    pub fn long(&self) -> bool {
        self.kind == "text" || self.kind == "markdown"
    }
    /// Whether it is typed for each item: no fixed value, nor a key offered.
    pub fn typed(&self) -> bool {
        self.values.is_empty() && (!self.unique || self.optional)
    }

    /// Whether `x`, answered before, is a value it takes.
    pub fn takes(&self, x: &str) -> bool {
        let one = |x: &str| self.values.iter().any(|v| v == x);
        self.values.is_empty()
            || match self.multiple {
                true => x.split(',').all(one),
                false => one(x),
            }
    }

    /// The values held in `x` that it does not have (any more): the model changed while the
    /// form was open, or since it was left.
    pub fn lost<'x>(&self, x: &'x str) -> Vec<&'x str> {
        let held = match self.multiple {
            true => x.split(',').collect(),
            false => vec![x],
        };
        let gone = |v: &&str| !v.is_empty() && !self.takes(v);
        held.into_iter().filter(gone).collect()
    }

    /// What is missing with `x` held, of a field called `name`: a required value, or another
    /// one for a value it lost.
    pub fn missing(&self, x: &str, name: String) -> Option<String> {
        match self.lost(x).is_empty() {
            false => Some(format!("another {name}")),
            true => (self.required && x.is_empty()).then_some(name),
        }
    }
}

/// The fields a new item of type `ty` in model `m` (as `tyr model` gives it) is asked for:
/// the required ones and the type's key, as the terminal UI's, and the others it can be
/// given (`optional`), never a derived one.
pub fn asked(m: &Value, ty: &str) -> Vec<Asked> {
    asked_and_key(m, ty).0
}

/// The field that holds the key of an item of type `ty`, where it can be typed: none where
/// a derived field, or one with fixed values, is what tyr names the items by.
pub fn key_field(m: &Value, ty: &str) -> Option<Asked> {
    let (mut fields, key) = asked_and_key(m, ty);
    let all = (m["items"].as_array()?.iter()).find(|t| t["name"] == ty)?["fields"].as_array()?;
    let names_it = (all.iter().find(|f| f["name"] == "key"))
        .or_else(|| all.iter().find(|f| f["unique"] == true))?;
    if names_it["name"].as_str() != key.as_deref() {
        return None;
    }
    let at = fields.iter().position(|f| Some(&f.name) == key.as_ref())?;
    Some(fields.swap_remove(at))
}

/// [`asked`], and the name of the type's key field.
fn asked_and_key(m: &Value, ty: &str) -> (Vec<Asked>, Option<String>) {
    let fields: Vec<&Value> = (m["items"].as_array().into_iter().flatten())
        .find(|t| t["name"] == ty)
        .and_then(|t| t["fields"].as_array())
        .into_iter()
        .flatten()
        .collect();
    let can = |f: &Value| {
        f["unique"] == true
            && f.get("derive").is_none()
            && f["type"] != "enum"
            && f["type"] != "bool"
    };
    let key = key_of((fields.iter()).map(|f| (f["name"].as_str().unwrap_or(""), can(f))));
    let name = key.and_then(|k| fields[k]["name"].as_str().map(str::to_string));
    let asked = (fields.into_iter().enumerate())
        .filter(|(i, f)| f["required"] == true || key == Some(*i) || f["derive"].is_null())
        .map(|(i, f)| Asked {
            name: f["name"].as_str().unwrap_or("").to_string(),
            // A bool's values are chosen too.
            values: match f["type"].as_str() {
                Some("bool") => vec!["true".into(), "false".into()],
                _ => (f["values"].as_array().into_iter().flatten())
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
            },
            required: f["required"] == true,
            unique: f["unique"] == true,
            multiple: f["multiple"] == true,
            optional: f["required"] != true && key != Some(i),
            key: key == Some(i),
            kind: f["type"].as_str().unwrap_or("").to_string(),
            hint: (f["regex"].as_str().or(f["type"].as_str()))
                .unwrap_or("")
                .to_string(),
        })
        .collect();
    (asked, name)
}

/// Where a new item goes, as far as its key depends on it.
#[derive(Clone, Copy, Default)]
pub struct At<'a> {
    /// The id of the item it goes next to.
    pub beside: Option<&'a str>,
    /// The id of the item it goes downstream of.
    pub upstream: Option<&'a str>,
    pub file: &'a str,
    pub line: Option<usize>,
}

/// A value the server refused as taken, and what it said; empty: none.
pub type Refused = (String, String);

/// Why the value given for the field `name` was refused as taken, if it was.
pub fn why_refused<'r>(r: &'r Refused, name: &str) -> Option<&'r str> {
    says_taken(&r.1, name, &r.0).then_some(r.1.as_str())
}

/// The items with a value of the unique field `name`, by their row, and that value.
pub fn values_of<'a>(idx: &'a Index, m: &Value, name: &str) -> Vec<(usize, &'a str)> {
    let nth = other_names(m).iter().position(|n| *n == name);
    let value = |r: &'a crate::state::Row| match nth {
        Some(k) => r.names.get(k).filter(|v| !v.is_empty()),
        // The index gives another unique value for the key where there is none.
        None => r.key.as_ref().filter(|k| !r.names.contains(k)),
    };
    (idx.rows.iter().enumerate())
        .filter_map(|(i, r)| Some((i, value(r)?.as_str())))
        .collect()
}

/// The next free value of the unique field `f` of a new item of type `ty` that goes `at`
/// (empty: none to offer); after a refused one, the next with its prefix.
pub fn offered(idx: &Index, m: &Value, ty: &str, f: &Asked, at: At, refused: &Refused) -> String {
    let def = (m["items"].as_array().into_iter().flatten()).find(|t| t["name"] == ty);
    let at_tests = def.is_some_and(|t| t["test_function"] == true);
    if names_code(at_tests, f.kind == "pattern") {
        return String::new();
    }
    let below = (at.upstream.and_then(|u| idx.by_id.get(u))).map(|u| &idx.children()[*u]);
    // Not in the index yet, or it would not have been offered.
    let refused = why_refused(refused, &f.name).map(|_| Keyed {
        item_type: ty,
        file: at.file,
        line: 0,
        value: refused.0.as_str().into(),
        beside: true,
        sibling: false,
    });
    let items = values_of(idx, m, &f.name).into_iter().map(|(i, value)| {
        let r = &idx.rows[i];
        Keyed {
            item_type: &r.ty,
            file: &r.file,
            line: r.line,
            value: value.into(),
            beside: at.beside == Some(r.id.as_str()),
            sibling: below.is_some_and(|b| b.contains(&i)),
        }
    });
    let items: Vec<Keyed> = refused.into_iter().chain(items).collect();
    let fixed = pattern_prefix(&f.hint);
    next_key(&items, ty, Some(at.file), at.line, fixed.as_deref()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Selected, index_select};
    use serde_json::json;
    use tyr_core::api::create::{KeyAt, suggest_key};
    use tyr_core::api::{Access, Workspace, ops};

    /// <tyr-item id="1e1b3423-dcab-42cd-ba0d-167e3b84bedd" type="unittest">
    /// A new item is asked for the fields its type requires, with their values (a bool's
    /// true and false) or the pattern to type, and for its key also where that is optional
    /// or has another name; its other fields are offered as optional, those of several
    /// lines and of several values as such; never a derived field, though it is the first
    /// unique one. A value from before that the model has no longer is not taken for an
    /// answer: another one is missing, also where the field is optional.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_item_is_asked_for_its_key_and_what_its_type_requires() {
        let m = json!({"items": [{"name": "sw_req", "fields": [
            {"name": "full", "type": "string", "unique": true, "derive": "{ref}!"},
            {"name": "ref", "type": "pattern", "regex": "SW-[A-Z]+-\\d+", "required": false, "unique": true},
            {"name": "asil", "type": "enum", "values": ["QM", "A"], "required": true},
            {"name": "status", "type": "enum", "values": ["draft"]},
            {"name": "safe", "type": "bool", "required": true},
            {"name": "serial", "type": "string", "unique": true},
            {"name": "markets", "type": "enum", "values": ["eu", "us"], "multiple": true},
            {"name": "why", "type": "markdown"}
        ]}, {"name": "note", "fields": [
            {"name": "slot", "type": "enum", "values": ["a"], "unique": true}
        ]}]});
        let (more, f): (Vec<Asked>, Vec<Asked>) =
            asked(&m, "sw_req").into_iter().partition(|f| f.optional);
        let names = |f: &[Asked]| f.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&f), ["ref", "asil", "safe"]);
        assert_eq!(names(&more), ["status", "serial", "markets", "why"]);
        // Typed, though unique: no value of it is offered, as a key's is.
        assert!(more[1].typed() && !f[0].typed() && !more[0].typed());
        assert!(more[2].multiple && more[2].takes("eu,us") && !more[2].takes("eu,cn"));
        assert!(!more[0].takes("") && more[0].takes("draft"));
        let missing = |f: &Asked, x: &str| f.missing(x, "F".to_string());
        assert_eq!(missing(&f[1], "").as_deref(), Some("F"));
        assert_eq!(missing(&f[1], "B").as_deref(), Some("another F"));
        assert_eq!(missing(&f[1], "A"), None);
        assert_eq!(
            (missing(&more[0], ""), missing(&f[0], "SW-A-1")),
            (None, None)
        );
        assert_eq!(missing(&more[0], "final").as_deref(), Some("another F"));
        assert_eq!(more[2].lost("eu,cn,us"), ["cn"]);
        assert_eq!(missing(&more[2], "eu,cn").as_deref(), Some("another F"));
        assert_eq!(more[3].kind, "markdown");
        assert!(f[0].unique && !f[0].required && f[0].values.is_empty());
        assert_eq!(f[0].hint, "SW-[A-Z]+-\\d+");
        assert_eq!(f[1].values, ["QM", "A"]);
        assert_eq!(f[2].values, ["true", "false"]);
        assert!(asked(&m, "note").iter().all(|f| f.optional));
        assert!(asked(&m, "other").is_empty());
        // tyr names the items of sw_req by the derived field: none to change.
        assert_eq!(key_field(&m, "sw_req"), None);
        assert_eq!(key_field(&m, "note"), None);
    }

    /// <tyr-item id="ceac7045-af18-440b-bf3b-bdd3604e4662" type="unittest">
    /// The form for a document's text asks every required field a type has, a required key
    /// that must be given and a string for each item, derived ones left out.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn required_fields_are_asked() {
        let m = json!({"items": [{"name": "req", "fields": [
            {"name": "key", "type": "pattern", "regex": "R-\\d+", "required": true, "unique": true},
            {"name": "clause", "type": "string", "required": true},
            {"name": "full", "type": "string", "derive": "{key}"},
            {"name": "note", "type": "string"}
        ]}]});
        let mut f = asked(&m, "req");
        f.retain(|f| !f.optional);
        let names: Vec<&str> = f.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["key", "clause"]);
        assert!(f[0].unique && f[0].required);
        assert!(!f[1].unique && f[1].values.is_empty());
    }

    /// <tyr-item id="97c0efc5-fe9e-45b9-944a-b2d9f635c87b" type="unittest">
    /// The browser offers, from its index, the key the core suggests from the project (the
    /// terminal UI's and the command line's): next to each item, downstream of each, and
    /// at places in each file; for a key that is optional, named otherwise, beside a
    /// derived and another unique field, with several prefixes in use and items without
    /// one, and links written from either end; none for a type of test functions whose key has no
    /// pattern, and may be a function's name. A key refused as taken gives the next one with its prefix.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_browser_offers_the_key_the_core_suggests() {
        let dir = std::env::temp_dir().join(format!("tyr-web-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        write(
            "tyr-model.yaml",
            concat!(
                "items:\n",
                "  - name: req\n    fields:\n",
                "      - {name: full, type: string, unique: true, derive: '{ref}@{part}'}\n",
                "      - {name: ref, type: {type: pattern, regex: '[A-Z]+-\\d+'}, unique: true}\n",
                "      - {name: serial, type: string, unique: true}\n",
                "      - {name: part, type: string}\n",
                "  - name: need\n    fields:\n",
                "      - {name: serial, type: string, unique: true}\n",
                "      - {name: key, type: {type: pattern, regex: 'NEED-\\d+'}, unique: true}\n",
                "  - name: unit\n    test_function: true\n    fields:\n",
                "      - {name: function, type: string, unique: true}\n",
                "  - name: bench\n    test_function: true\n    fields:\n",
                "      - {name: key, type: {type: pattern, regex: 'B-\\d+'}, unique: true}\n",
                "links:\n  - {name: refines, from: [req], to: [need]}\n",
                "  - {name: splits, from: [need], to: [req], direction: down}\n",
            ),
        );
        let id = |n: u32| format!("{n}aaaaaaa-0000-4000-8000-000000000000");
        let item = |n: u32, ty: &str, fields: &str, up: Option<u32>| {
            let link = up.map(|u| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(u)));
            format!(
                "<tyr-item id=\"{}\" type=\"{ty}\" {fields}>\n\n### Item {n}\n\n{}</tyr-item>\n\n",
                id(n),
                link.unwrap_or_default()
            )
        };
        let of = |items: &[String]| items.concat();
        write(
            "need.md",
            &of(&[
                item(1, "need", "serial=\"X-7\"", None),
                item(2, "need", "", None).replace(
                    "</tyr-item>",
                    &format!(
                        "<tyr-link type=\"splits\" target=\"{}\"/>\n</tyr-item>",
                        id(5)
                    ),
                ),
            ]),
        );
        write(
            "a.md",
            &of(&[
                item(3, "req", "ref=\"PED-1\" part=\"p\" serial=\"S-9\"", Some(1)),
                item(4, "req", "part=\"q\"", Some(2)),
                item(5, "req", "ref=\"LMP-07\" serial=\"S-10\"", Some(1)),
            ]),
        );
        write(
            "b.md",
            &of(&[
                item(6, "req", "ref=\"HRN-3\"", Some(2)),
                item(7, "req", "serial=\"S-11\"", Some(1)),
                item(8, "unit", "function=\"test_steps_of_5\"", None),
            ]),
        );
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let mut op = |name: &str, args: Value| {
            let o = ops::find(name).unwrap();
            o.run(&mut ws, args).unwrap().to_json()
        };
        let m = op("model", json!({}));
        let read = op(
            "list",
            json!({"select": index_select(&m), "obsolete": true}),
        );
        let rows = serde_json::from_value::<Selected>(read)
            .unwrap()
            .into_rows();
        assert_eq!(rows.len(), 8);
        let idx = Index::new(rows, ["splits".to_string()].into(), 1);
        let rows = &idx.rows;
        let mut seen = std::collections::BTreeSet::new();
        for (ty, key) in [
            ("req", "ref"),
            ("need", "key"),
            ("unit", "function"),
            ("bench", "key"),
        ] {
            let mut f = asked(&m, ty);
            f.retain(|f| !f.optional);
            assert_eq!(f.len(), 1);
            assert_eq!(f[0].name, key);
            let mut same = |web: At, core: KeyAt| {
                let web = offered(&idx, &m, ty, &f[0], web, &Refused::default());
                let core = suggest_key(&ws, ty, key, &core).unwrap_or_default();
                assert_eq!(web, core, "{ty}");
                seen.insert(core);
            };
            for (i, it) in ws.project().items.iter().enumerate() {
                let row = rows.iter().find(|r| r.id == it.id).unwrap();
                let beside = At {
                    beside: Some(&row.id),
                    file: &row.file,
                    line: Some(row.line),
                    ..Default::default()
                };
                same(
                    beside,
                    KeyAt {
                        beside: Some(i),
                        ..Default::default()
                    },
                );
                for file in ["a.md", "b.md", "new.md"] {
                    for (upstream, line) in [(Some(i), None), (None, Some(it.line)), (None, None)] {
                        let at = At {
                            upstream: upstream.map(|_| row.id.as_str()),
                            file,
                            line,
                            ..Default::default()
                        };
                        let core = KeyAt {
                            upstream,
                            file: Some(file.into()),
                            line,
                            ..Default::default()
                        };
                        same(at, core);
                    }
                }
            }
        }
        let seen: Vec<&str> = seen.iter().map(String::as_str).collect();
        // None for `unit`: a function has a name, not the next number.
        assert_eq!(seen, ["", "B-1", "HRN-4", "LMP-08", "NEED-1", "PED-2"]);
        let all = asked(&m, "req");
        let f = all.iter().find(|f| f.name == "ref").unwrap();
        let at = At {
            file: "a.md",
            ..Default::default()
        };
        let refused = (
            "HRN-4".to_string(),
            "field 'ref' must be unique, but 'HRN-4' is already used by x at y".to_string(),
        );
        assert_eq!(offered(&idx, &m, "req", f, at, &refused), "HRN-5");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
