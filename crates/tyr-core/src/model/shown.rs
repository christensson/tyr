//! Field names and fixed values as views show them (ADR 0037): the model's `display:`,
//! a field's `label:` and its type's `display:` and `labels:`.

use std::borrow::Cow;

use serde_json::Value;

use super::*;
use crate::display::{Case, Display, styled};

impl FieldDef {
    /// Its name as views show it: its `label`, else the name in `d.names`'s style.
    pub fn shown_name<'a>(&'a self, d: &Display) -> Cow<'a, str> {
        match &self.label {
            Some(l) => Cow::Borrowed(l),
            None if self.as_written => Cow::Borrowed(&self.name),
            None => styled(&self.name, d.names, &d.words),
        }
    }

    /// Whether its values are fixed (enum, bool) and read other than written.
    fn converts_values(&self, d: &Display) -> bool {
        matches!(self.kind, FieldKind::Enum(_) | FieldKind::Bool)
            && (!self.labels.is_empty() || self.value_case.unwrap_or(d.values) != Case::Off)
    }

    /// `v` as views show it: a fixed value by its label or in its style, each of a
    /// multiple field's, joined as [`crate::graph::value_text`] joins them; any other
    /// value as that gives it.
    pub fn shown_value(&self, d: &Display, v: &Value) -> String {
        if !self.converts_values(d) {
            return crate::graph::value_text(v);
        }
        let case = self.value_case.unwrap_or(d.values);
        crate::display::value_shown(v, case, &self.labels, &d.words)
    }
}

impl Model {
    /// The fields of `item_type` (the documents' for [`DOC_TYPE`]).
    fn fields_of(&self, item_type: &str) -> Option<&[FieldDef]> {
        if item_type == DOC_TYPE {
            return Some(&self.documents.fields);
        }
        self.item_type(item_type).map(|t| t.fields.as_slice())
    }

    /// The name of `item_type`'s field (or of a built-in property such as `key`) as views
    /// show it.
    pub fn field_name<'a>(&self, item_type: &str, name: &'a str) -> Cow<'a, str> {
        match (self.fields_of(item_type).into_iter().flatten()).find(|f| f.name == name) {
            Some(f) => match &f.label {
                Some(l) => Cow::Owned(l.clone()),
                None if f.as_written => Cow::Borrowed(name),
                None => styled(name, self.display.names, &self.display.words),
            },
            None => styled(name, self.display.names, &self.display.words),
        }
    }

    /// The value `v` of `item_type`'s field `name` as views show it; as
    /// [`crate::graph::value_text`] gives it unless the field's values are fixed and the
    /// model converts them.
    pub fn value_shown(&self, item_type: &str, name: &str, v: &Value) -> String {
        match (self.fields_of(item_type).into_iter().flatten()).find(|f| f.name == name) {
            Some(f) => f.shown_value(&self.display, v),
            None => crate::graph::value_text(v),
        }
    }

    /// A table column's heading: the `label` of the first item type's field of that name
    /// (documents' last), else the name in the `display.names` style.
    pub fn column_name<'a>(&self, column: &'a str) -> Cow<'a, str> {
        match self.column_label(column) {
            Some(l) => Cow::Owned(l.to_string()),
            None => styled(column, self.display.names, &self.display.words),
        }
    }

    /// The `label` of the first field named `column`, of the item types then documents.
    pub fn column_label(&self, column: &str) -> Option<&str> {
        (self.items.iter())
            .chain(std::iter::once(&self.documents))
            .flat_map(|t| &t.fields)
            .find(|f| f.name == column)
            .and_then(|f| f.label.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load(text: &str) -> crate::Result<Model> {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
    }

    const MODEL: &str = concat!(
        "display: {values: sentence, words: [ASIL, EU]}\n",
        "field_types:\n",
        "  - name: status\n    type: enum\n    values: [draft, in_review, approved]\n",
        "    labels: {in_review: Under review}\n",
        "  - {name: yes_no, type: bool, labels: {true: \"Yes\", false: \"No\"}}\n",
        "  - {name: market, type: enum, values: [eu, uk, global], display: title}\n",
        "  - {name: grade, type: enum, values: [QM, asil_b], display: off}\n",
        "items:\n  - name: sw_req\n    fields:\n",
        "      - {name: status, type: status}\n",
        "      - {name: latencyMs, type: float, label: \"Latency (ms)\"}\n",
        "      - {name: safety_relevant, type: yes_no}\n",
        "      - {name: markets, type: market, multiple: true}\n",
        "      - {name: grade, type: grade}\n",
        "      - {name: asil_level, type: string}\n",
    );

    /// <tyr-item id="3e7a9c15-8b2d-4f6e-a1c4-6d9b3e8f2a57" type="unittest">
    /// The model's `display:` sets the styles of names and values and its words; a field's
    /// `label` and its type's `display` and `labels` win; values of other kinds stay as
    /// written; `tyr model` says them in text and JSON.
    /// <tyr-link type="verifies" target="72be5814-008c-410d-bce5-68c6f35706cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn display_settings_in_the_model() {
        let m = load(MODEL).unwrap();
        let name = |n: &str| m.field_name("sw_req", n).into_owned();
        assert_eq!(name("latencyMs"), "Latency (ms)");
        assert_eq!(name("safety_relevant"), "Safety relevant");
        assert_eq!(name("asil_level"), "ASIL level");
        assert_eq!(name("key"), "Key");
        assert_eq!(name("id"), "ID");
        assert_eq!(m.column_name("latencyMs"), "Latency (ms)");
        let value = |n: &str, v: serde_json::Value| m.value_shown("sw_req", n, &v);
        assert_eq!(value("status", json!("in_review")), "Under review");
        assert_eq!(value("status", json!("draft")), "Draft");
        assert_eq!(value("safety_relevant", json!(true)), "Yes");
        assert_eq!(value("markets", json!(["eu", "global"])), "EU, Global");
        assert_eq!(value("grade", json!("asil_b")), "asil_b");
        assert_eq!(value("asil_level", json!("some_text")), "some_text");
        assert_eq!(value("latencyMs", json!(2.5)), "2.5");

        // The web UI's reading of the model's JSON agrees with the model.
        let md = crate::display::ModelDisplay::from_model_json(&m.to_json());
        for n in ["latencyMs", "safety_relevant", "asil_level", "key", "id"] {
            assert_eq!(md.name("sw_req", n), m.field_name("sw_req", n), "{n}");
        }
        assert_eq!(md.column("latencyMs"), "Latency (ms)");
        for (n, v) in [
            ("status", json!("in_review")),
            ("safety_relevant", json!(false)),
            ("markets", json!(["eu", "uk"])),
            ("grade", json!("asil_b")),
            ("asil_level", json!("x_y")),
        ] {
            let want = m.value_shown("sw_req", n, &v);
            let got = md
                .value("sw_req", n, &v)
                .unwrap_or_else(|| crate::graph::value_text(&v));
            assert_eq!(got, want, "{n}");
        }
        assert_eq!(md.value("sw_req", "grade", &json!("asil_b")), None);

        let text = m.describe();
        assert!(
            text.contains("display: names sentence, values sentence, words ASIL, EU\n"),
            "{text}"
        );
        assert!(
            text.contains("    latencyMs: float (label \"Latency (ms)\")\n"),
            "{text}"
        );
        assert!(text.contains("labels false \"No\", true \"Yes\""), "{text}");
        assert!(text.contains("(multiple, values title)"), "{text}");
        let j = m.to_json();
        assert_eq!(
            j["display"],
            json!({"names": "sentence", "values": "sentence", "words": ["ASIL", "EU"]})
        );
        let f = &j["items"][0]["fields"];
        assert_eq!(f[0]["labels"], json!({"in_review": "Under review"}));
        assert_eq!(f[1]["label"], "Latency (ms)");
        assert_eq!(f[3]["display"], "title");

        // Without `display:`, names read in sentence case and values as written; the JSON
        // leaves the block out.
        let plain =
            load("items:\n  - name: a\n    fields:\n      - {name: in_review, type: bool}\n")
                .unwrap();
        assert_eq!(plain.field_name("a", "in_review"), "In review");
        assert_eq!(plain.value_shown("a", "in_review", &json!(true)), "true");
        assert!(plain.to_json().get("display").is_none());
        assert!(!plain.describe().contains("display:"));
        // The starter model's commented block, uncommented, loads.
        let starter: Vec<&str> = (crate::model::STARTER_MODEL.lines())
            .skip_while(|l| !l.starts_with("# display:"))
            .take_while(|l| l.starts_with("# "))
            .map(|l| &l[2..])
            .collect();
        let m = load(&format!("{}\nitems:\n  - name: a\n", starter.join("\n"))).unwrap();
        assert_eq!(m.display.words, ["ASIL", "EU"]);
    }

    /// <tyr-item id="032ae9ac-36cf-40d5-b354-33cd92a936c7" type="unittest">
    /// The model refuses an enum value that is empty or has a space at its start or end,
    /// which no field can have, and one listed twice, saying what to write; spaces within a
    /// value and values that differ in letter case stay.
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
    /// </tyr-item>
    #[test]
    fn enum_values_no_field_can_have() {
        let err = |text: &str| load(text).unwrap_err().to_string();
        for (values, why) in [
            (
                "a, \" b\"",
                "values: ' b' has a space at its start or end, which a field's value is read without; write 'b'",
            ),
            ("\"a\\t\"", "write 'a'"),
            (
                "a, \"\"",
                "values: '' is empty, which counts as no value; leave it out",
            ),
            ("\"  \"", "values: '  ' is empty"),
            ("a, b, a", "values: 'a' is listed twice"),
        ] {
            let e = err(&format!(
                "field_types:\n  - {{name: s, type: enum, values: [{values}]}}\nitems:\n  - name: a\n"
            ));
            assert!(e.contains("field_types 's': ") && e.contains(why), "{e}");
        }
        // Spaces within one and other letters are values of their own.
        assert!(
            load("field_types:\n  - {name: s, type: enum, values: [a b, a, A]}\nitems:\n  - name: a\n").is_ok()
        );
    }

    /// <tyr-item id="7f2b4d8e-1c6a-4e9b-b3d5-8a1e6c4f9b22" type="unittest">
    /// The model refuses an unknown style, a word with a separator, `display` or `labels`
    /// on a type without fixed values, a label for no value, one word spelled twice, and
    /// two values or two fields of one item type that read the same, naming the fix; a
    /// model without `display:` keeps such fields' names as written instead, and its
    /// table headings as tyr wrote them before.
    /// <tyr-link type="verifies" target="72be5814-008c-410d-bce5-68c6f35706cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn display_settings_refused() {
        let err = |text: &str| load(text).unwrap_err().to_string();
        let item = "items:\n  - name: a\n    fields:\n      - {name: x, type: string}\n";
        let e = err(&format!("display: {{names: upper}}\n{item}"));
        assert!(
            e.contains(
                "display.names: 'upper' is not a style (expected sentence, title, lower, off)"
            ),
            "{e}"
        );
        let e = err(&format!("display: {{words: [ASIL_B]}}\n{item}"));
        assert!(e.contains("display.words: 'ASIL_B' is not one word"), "{e}");
        let e = err(&format!("display: {{words: [ASIL, Asil]}}\n{item}"));
        assert!(
            e.contains("display.words: 'Asil' and 'ASIL' are one word"),
            "{e}"
        );
        let e = err(
            "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: string, display: title}}\n",
        );
        assert!(
            e.contains("items 'a' field 'x': 'display' is only for the fixed values of enum and bool types, not type 'string'"),
            "{e}"
        );
        let e = err(concat!(
            "field_types:\n  - {name: s, type: enum, values: [a, b], labels: {c: C}}\n",
            "items:\n  - name: a\n"
        ));
        assert!(
            e.contains("field_types 's': labels: 'c' is not one of its values (a, b)"),
            "{e}"
        );
        let e = err(concat!(
            "display: {values: sentence}\n",
            "field_types:\n  - {name: s, type: enum, values: [in_review, inReview]}\n",
            "items:\n  - name: a\n"
        ));
        assert!(
            e.contains("field_types 's': the values 'in_review' and 'inReview' both read 'In review'; give one a label (`labels: {inReview: …}`)"),
            "{e}"
        );
        // Off, they read as written: no tie.
        assert!(
            load(concat!(
                "field_types:\n  - {name: s, type: enum, values: [in_review, inReview]}\n",
                "items:\n  - name: a\n"
            ))
            .is_ok()
        );
        let two = "items:\n  - name: a\n    fields:\n      - {name: latency_ms, type: int}\n      - {name: latencyMs, type: int}\n      - {name: short_id, type: int}\n";
        let e = err(&format!("display: {{names: sentence}}\n{two}"));
        assert!(
            e.contains("items 'a': the fields 'latency_ms' and 'latencyMs' both read 'Latency ms'; give one a `label`"),
            "{e}"
        );
        // A model written before `display:` still loads: those fields read as written,
        // and table headings are what they were.
        let m = load(two).unwrap();
        assert_eq!(m.field_name("a", "latency_ms"), "latency_ms");
        assert_eq!(m.field_name("a", "latencyMs"), "latencyMs");
        assert_eq!(m.field_name("a", "short_id"), "Short ID");
        assert_eq!(crate::refs::heading_in(&m, "short_id"), "Short id");
        assert_eq!(crate::refs::heading_in(&m, "doc.x"), "Doc.x");
        let json = m.to_json();
        let d = crate::display::ModelDisplay::from_model_json(&json);
        assert_eq!(d.name("a", "latencyMs"), "latencyMs");
        assert_eq!(d.name("a", "short_id"), "Short ID");
        let m = load(&format!("display: {{words: [EU]}}\n{item}")).unwrap();
        assert_eq!(crate::refs::heading_in(&m, "short_id"), "Short ID");
    }
}
