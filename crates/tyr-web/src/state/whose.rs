//! Whose an item is: of the project shown, whose items alone are edited here, or of another.

use serde_json::Value;

use super::Row;

/// The id of an item of the project shown: what an editor may be opened on. Another project's
/// item gives none, whatever the project shown holds: that may have an item of the same id (a
/// copy), which would be opened and saved in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnId(String);

impl OwnId {
    /// Of the item `v` of an answer, which names the project of another one's.
    pub fn of_item(v: &Value) -> Option<OwnId> {
        let id = v["id"].as_str().filter(|_| v["project"].is_null())?;
        Some(OwnId(id.to_string()))
    }

    /// Of a row of the index, which holds the items of the project shown alone.
    pub fn of_row(row: &Row) -> OwnId {
        OwnId(row.id.clone())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The id of `own`, empty for none.
    pub fn or_empty(own: Option<&OwnId>) -> &str {
        own.map_or("", OwnId::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tyr_core::api::{Access, Workspace, ops};

    /// <tyr-item id="3b1d35d1-6383-4242-84fc-b208454bcbcd" type="unittest">
    /// Of two projects that hold an item of the same id, with a type and a Markdown field of the
    /// same names, only the item of the project shown gives an id to edit, by whichever name it
    /// is read, also when the model lets the other project be written. The editors of a text and
    /// of a Markdown field take nothing but such an id, and the item pane and the perspectives
    /// give it to each Markdown field's Edit.
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_own_items_are_edited() {
        let top = std::env::temp_dir().join(format!("tyr-web-whose-{}", std::process::id()));
        let id = "1aaaaaaa-0000-4000-8000-000000000000";
        for (dir, more) in [
            ("product", ""),
            (
                "vehicle",
                "externals:\n  - {id: demo/product, path: ../product, readonly: false}\n",
            ),
        ] {
            let to = top.join(dir);
            std::fs::create_dir_all(&to).unwrap();
            let model = format!(
                concat!(
                    "id: demo/{}\n{}items:\n  - name: req\n    fields:\n",
                    "      - {{name: key, type: string, unique: true}}\n",
                    "      - {{name: why, type: markdown}}\n",
                ),
                dir, more
            );
            std::fs::write(to.join("tyr-model.yaml"), model).unwrap();
            let item = format!(
                concat!(
                    "<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">\n\n# Lamp of the {}\n\n",
                    "<tyr-field name=\"why\">\n\n**Seen** from afar.\n\n</tyr-field>\n",
                    "</tyr-item>\n",
                ),
                id, dir
            );
            std::fs::write(to.join("a.md"), item).unwrap();
        }
        let mut ws = Workspace::open(&top.join("vehicle"), Access::ReadOnly).unwrap();
        let mut show = |name: &str| {
            (ops::find("show").unwrap())
                .run(&mut ws, json!({"item": name}))
                .unwrap()
                .to_json()
        };
        for name in ["R-1", id] {
            let (own, other) = (show(name), show(&format!("demo/product:{name}")));
            assert_eq!(own["title"], "Lamp of the vehicle");
            assert_eq!(other["title"], "Lamp of the product");
            for of in ["id", "type", "key"] {
                assert_eq!(own[of], other[of], "{of}");
            }
            assert!(own["fields"]["why"].is_string() && other["fields"]["why"].is_string());
            assert_eq!(OwnId::of_item(&own), Some(OwnId(id.into())));
            assert_eq!(OwnId::of_item(&other), None);
        }
        std::fs::remove_dir_all(&top).ok();

        // The compiler holds the callers to it.
        let edit = include_str!("../edit.rs");
        for f in [
            "pub fn open_field_editor(own: &OwnId, ",
            "pub fn open_text_editor(own: &OwnId)",
            "pub fn edit_field_button(own: Option<&OwnId>, ",
            "OwnId::of_item(v).filter(|_| ty != DOC_TYPE)",
            // Nor does the form of an own item of the same id open on another's.
            "move || ours && of.with_value(|(_, of)| form_open(of))",
        ] {
            assert!(edit.contains(f), "{f}");
        }
        assert!(edit.contains(".then(|| edit_field_button(own, name))"));
        let blocks = include_str!("../views.rs");
        assert!(blocks.contains(".then(|| crate::edit::edit_field_button(own, n))"));
        // The pane leaves another's item: a form open on the own one of that id stays.
        let pane = include_str!("../shell/inspector.rs");
        assert!(
            pane.contains("if before.1.is_none() {\n                crate::edit::leave_forms(")
        );
    }
}
