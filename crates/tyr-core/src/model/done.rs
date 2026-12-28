//! `done:` of an enum type: the values that mean an item is decided (ADR 0063), and the
//! fields items are counted by. `api::how_far` says what the counts come to.

use super::*;

/// An enum type of the model as its file names it, with the values that mean an item is
/// decided (`done:`, ADR 0063): one of `field_types`, or one written on an item type's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneType {
    /// Its place in the model file: `field_types[status]`, `items[req].fields[status].type`.
    pub path: String,
    /// The same as changed lines write it, with the project it is taken from:
    /// `items[req] (from demo/base).fields[status].type`.
    pub shown: String,
    pub values: Vec<String>,
    /// Empty when it names none.
    pub done: Vec<String>,
}

impl Model {
    /// The fields the project's items are counted by to say how many are decided, each with
    /// its item type, in the model's order: those that hold one value of an enum type with
    /// `done:` (ADR 0063). The one place that decides it.
    pub fn counted_fields(&self) -> impl Iterator<Item = (&ItemType, &FieldDef)> {
        (self.items.iter()).flat_map(|t| {
            (t.fields.iter())
                .filter(|f| !f.done.is_empty() && not_counted(f, true).is_none())
                .map(move |f| (t, f))
        })
    }
}

/// Why the items are not counted by a field whose type names with `done` which values mean
/// that one is decided (ADR 0063); `None` for one that is counted, as
/// [`Model::counted_fields`] has it. `of_items`: a field of an item type.
pub fn not_counted(f: &FieldDef, of_items: bool) -> Option<&'static str> {
    if f.done.is_empty() {
        None
    } else if !of_items {
        Some("not a field of items")
    } else if f.multiple {
        Some("it holds several values")
    } else {
        None
    }
}

/// What every front end shows of a field's `done`: `done approved, implemented`, and why no
/// item is counted by it (`not counted: it holds several values`).
pub fn done_marks(f: &FieldDef, of_items: bool) -> Vec<String> {
    done_words(&f.done, not_counted(f, of_items))
}

/// [`done_marks`], from what the model's JSON gives.
pub fn done_words(done: &[String], not_counted: Option<&str>) -> Vec<String> {
    if done.is_empty() {
        return Vec::new();
    }
    std::iter::once(format!("done {}", done.join(", ")))
        .chain(not_counted.map(|why| format!("not counted: {why}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Result<Model> {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
    }

    /// The names of the counted fields, `TYPE.FIELD`.
    fn counted(m: &Model) -> Vec<String> {
        (m.counted_fields())
            .map(|(t, f)| format!("{}.{}", t.name, f.name))
            .collect()
    }

    /// <tyr-item id="8270740a-a32d-43e6-a99d-927f4e1f859e" type="unittest">
    /// `done` is refused on a type that is no enum, as an empty list, with a value the type
    /// lacks and with one twice, each naming the type or the field it is written on, also of a
    /// type written on a field; values that are numbers or `true` are read as `values` reads
    /// them.
    /// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_done_may_not_say() {
        for (of, says) in [
            ("bool, done: [true]", "'done' is not valid for type 'bool'"),
            ("string, done: [a]", "'done' is not valid for type 'string'"),
            ("int, done: [1]", "'done' is not valid for type 'int'"),
            (
                "pattern, regex: a, done: [a]",
                "'done' is not valid for type 'pattern'",
            ),
            (
                "enum, values: [a, b], done: []",
                "done: name the values that mean done, or leave it out",
            ),
            (
                "enum, values: [draft, approved], done: [aproved]",
                "done: 'aproved' is not one of its values (draft, approved)",
            ),
            (
                "enum, values: [a, b], done: [a, b, a]",
                "done: 'a' is given twice",
            ),
        ] {
            let named =
                format!("field_types:\n  - {{name: status, type: {of}}}\nitems:\n  - name: req\n");
            let e = load(&named).unwrap_err().message;
            assert_eq!(e, format!("field_types 'status': {says}"));
            let inline = format!(
                "items:\n  - name: req\n    fields:\n      - {{name: status, type: {{type: {of}}}}}\n"
            );
            let e = load(&inline).unwrap_err().message;
            assert_eq!(e, format!("items 'req' field 'status': {says}"));
        }
        let m = load(concat!(
            "field_types:\n  - {name: level, type: enum, values: [1, 2, true], done: [2, true]}\n",
            "items:\n  - name: req\n    fields: [{name: level, type: level}]\n",
        ));
        assert_eq!(m.unwrap().items[0].fields[0].done, ["2", "true"]);
    }

    const MODEL: &str = concat!(
        "field_types:\n",
        "  - {name: status, type: enum, values: [draft, approved, built], done: [approved, built]}\n",
        "  - {name: unused, type: enum, values: [a], done: [a]}\n",
        "  - {name: plain, type: enum, values: [a, b]}\n",
        "items:\n",
        "  - name: req\n",
        "    fields:\n",
        "      - {name: status, type: status}\n",
        "      - {name: checked, type: {type: enum, values: [no, ok], done: [ok]}}\n",
        "      - {name: per_market, type: status, multiple: true}\n",
        "      - {name: plain, type: plain}\n",
        "  - name: part\n",
        "    fields: [{name: state, type: status, derive: 'draft'}]\n",
        "  - name: note\n",
        "documents:\n",
        "  fields: [{name: status, type: status}]\n",
        "event_sources:\n",
        "  - {name: rig, fields: [{name: state, type: status}]}\n",
    );

    /// <tyr-item id="c4e18e12-165c-47a4-a15f-4c7267de8bb8" type="unittest">
    /// Items are counted by every field of their type that holds one value of a type with
    /// `done`, whatever its name, named or written on the field, two of one item type, and a
    /// derived one; not by one that holds several values, nor by a field of documents or event
    /// sources, of which `tyr model` says so, in text and JSON; a type that no item type uses
    /// is no error.
    /// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
    /// </tyr-item>
    #[test]
    fn which_fields_items_are_counted_by() {
        let m = load(MODEL).unwrap();
        assert_eq!(counted(&m), ["req.status", "req.checked", "part.state"]);
        let text = m.describe();
        for line in [
            "    status: enum [draft, approved, built] (done approved, built)\n",
            "    checked: enum [no, ok] (done ok)\n",
            "    per_market: enum [draft, approved, built] (multiple, done approved, built, not counted: it holds several values)\n",
            "    plain: enum [a, b]\n",
            "    status: enum [draft, approved, built] (done approved, built, not counted: not a field of items)\n",
            "    state: enum [draft, approved, built] (done approved, built, not counted: not a field of items)\n",
        ] {
            assert!(text.contains(line), "{line}{text}");
        }
        let j = m.to_json();
        let fields = &j["items"][0]["fields"];
        assert_eq!(fields[0]["done"], json!(["approved", "built"]));
        assert!(fields[0].get("not_counted").is_none(), "{fields}");
        assert_eq!(fields[2]["not_counted"], "it holds several values");
        assert!(fields[3].get("done").is_none(), "{fields}");
        assert_eq!(
            j["documents"]["fields"][0]["not_counted"],
            "not a field of items"
        );
    }

    /// <tyr-item id="406d22a8-7264-400c-b9b7-bf6fc23b150b" type="unittest">
    /// A field type taken from another project brings its `done`: named in `uses:`, with
    /// `from:`, with an item type that is taken, and written on a field of that item type. An
    /// entry with `from:` that gives a `done` of its own is refused.
    /// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_taken_type_brings_its_done() {
        let d = tempfile::tempdir().unwrap();
        let at = |name: &str, text: &str| {
            let dir = d.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("tyr-model.yaml");
            std::fs::write(&file, text).unwrap();
            Model::load(&file)
        };
        at("base", &format!("id: demo/base\n{MODEL}")).unwrap();
        let using = |uses: &str, rest: &str| {
            at(
                "own",
                &format!(
                    "id: demo/own\nexternals:\n  - {{id: demo/base, path: ../base{uses}}}\n{rest}"
                ),
            )
        };
        let own = "items:\n  - name: need\n    fields: [{name: state, type: status}]\n";
        let m = using(", uses: {field_types: [status]}", own).unwrap();
        assert_eq!(counted(&m), ["need.state"]);
        assert_eq!(
            m.done_types[0].shown,
            "field_types[status] (from demo/base)"
        );
        let from = |more: &str| {
            format!("field_types:\n  - {{name: status, from: demo/base{more}}}\n{own}")
        };
        let m = using("", &from("")).unwrap();
        assert_eq!(m.items[0].fields[0].done, ["approved", "built"]);
        let e = using("", &from(", done: [draft]")).unwrap_err().message;
        assert!(
            e.ends_with("field_types 'status': taken from demo/base: give only name and from (a field type is taken as it is)"),
            "{e}"
        );
        let m = using("", "items:\n  - {name: req, from: demo/base}\n").unwrap();
        assert_eq!(counted(&m), ["req.status", "req.checked"]);
        assert!(
            (m.done_types.iter()).any(|t| {
                t.path == "items[req].fields[checked].type"
                    && t.shown == "items[req] (from demo/base).fields[checked].type"
            }),
            "{:?}",
            m.done_types
        );
    }
}
