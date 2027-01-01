//! The model as written in `tyr-model.yaml`, before validation.
//!
//! The doc comments are also the reference of the file: [`super::file_schema`] turns these
//! types into a JSON Schema with them as descriptions (`tyr model --schema`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "tyr-model.yaml",
    description = "The model of a tyr project: which item types, fields and links it may contain. Everything below the model's directory is scanned, except directories with a model of their own."
)]
pub(super) struct RawModel {
    /// The project's id, by which other projects refer to it: lower-case parts joined by
    /// `/`, such as `acme/brake`. Required when the model has `externals`.
    pub(super) id: Option<String>,
    /// Other projects whose items this one may link to. A link rule names an item type of
    /// one as `<project id>:<type>` (or `<project id>:*`) in `to`.
    #[serde(default)]
    pub(super) externals: Vec<RawExternal>,
    /// A name for people.
    pub(super) name: Option<String>,
    /// Free version of the model, for people.
    #[allow(dead_code)]
    pub(super) version: Option<Value>,
    /// Free text, for people.
    #[allow(dead_code)]
    pub(super) description: Option<String>,
    /// Free text, for people.
    #[allow(dead_code)]
    pub(super) author: Option<String>,
    /// The version control holding the project: `git` (for log, diff and impact) or `none`.
    pub(super) vcs: Option<String>,
    /// File types: override a built-in one by its name (`markdown`, `rust`, `python`, …) or
    /// declare a new one.
    #[serde(default)]
    pub(super) files: Vec<RawFileType>,
    /// Named field types that fields refer to by name.
    #[serde(default)]
    pub(super) field_types: Vec<RawFieldType>,
    /// The item types.
    #[serde(default)]
    pub(super) items: Vec<RawItem>,
    /// The link types, with the item types they may connect. Several rules may share a name,
    /// for different item types or to add a coverage requirement.
    #[serde(default)]
    pub(super) links: Vec<RawLink>,
    /// How the document view (`tyr doc`) shows items: which fields, where.
    #[serde(default)]
    pub(super) layouts: Vec<RawLayout>,
    /// The documents (built-in type `tyr-doc`): the fields a document may have beside the
    /// built-in `name`, `key` and `dir`, written as attributes of its `<tyr-doc …/>` tag.
    pub(super) documents: Option<RawDocuments>,
    /// Where events come from (ADR 0044): a type for each kind of run, such as a CI test
    /// run or a review meeting, with the fields that identify the run (commit,
    /// environment, tool), written once per file as `<tyr-event-source type="…" …>`.
    #[serde(default)]
    pub(super) event_sources: Vec<RawEventSource>,
    /// The event types (ADR 0044): records of a run that annotate an item, written as
    /// `<tyr-event target="ITEM ID" …/>` in the files `tyr events` is given (logs, XML),
    /// never in the project. Each names the item types it may annotate, its fields and,
    /// with `outcome`, which values pass or fail.
    #[serde(default)]
    pub(super) events: Vec<RawEvent>,
    /// Whether `tyr check --fix` writes the items a `<tyr-query>` finds and the rows of a
    /// `<tyr-table>` between their tags, so that the code host shows them and a change
    /// shows in the diff (default `true`). With `false` the text stays empty and tyr shows
    /// them only in its own views. A file type's `write_results` overrides it.
    pub(super) write_results: Option<bool>,
    /// The longest line tyr writes, in characters, for every file type that sets no
    /// `line_width` of its own: longer opening tags are wrapped, and a `<tyr-table>` in a
    /// source comment that does not fit is written as one record per row. 0 or absent: no
    /// wrapping, and tables are fitted to 100.
    pub(super) line_width: Option<usize>,
    /// Whether each link carries its target's key between its tags,
    /// `<tyr-link …>STK-1</tyr-link>`, so that files and diffs show what it points to
    /// (default `false`). tyr writes and checks the text (`stale-link-text`); the id alone
    /// decides the target.
    pub(super) link_text: Option<bool>,
    /// Keys of this project's items written as plain text in item texts and documents:
    /// `warn` reports them (`plain-key`), `fix` also has `tyr check --fix` write each as a
    /// `<tyr-ref>`. Absent: not looked for (ADR 0018).
    #[schemars(regex(pattern = "^(warn|fix)$"))]
    pub(super) plain_keys: Option<String>,
    /// Links and pictures in the project's documents whose file or heading is not there: `warn`
    /// reports them (`broken-link`), in Markdown files that hold items and in no other. Absent:
    /// not looked for (ADR 0067).
    #[schemars(regex(pattern = "^warn$"))]
    pub(super) broken_links: Option<String>,
    /// Mentions of another tool's items shown as links to them where tyr renders text
    /// (ADR 0031), such as `BUG-42` to the issue tracker. Each rule's matches in an item's
    /// text, its `markdown` fields and a document's prose become links; the files keep the
    /// text as written. An item type's or a field's `autolinks:` picks the rules there.
    #[serde(default)]
    pub(super) autolinks: Vec<crate::autolink::Spec>,
    /// How tyr's views show field names and the values of enum and bool fields (ADR 0037):
    /// `latency_ms`, `latencyMs` and `latency-ms` read "Latency ms". Only what is shown
    /// changes: files, JSON, queries and what `tyr set` takes keep them as written.
    pub(super) display: Option<RawDisplay>,
}

/// `display: {names: sentence, values: off, words: [ASIL, EU]}`.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Display")]
pub(super) struct RawDisplay {
    /// How field names read: `sentence` ("Latency ms", the default), `title` ("Latency
    /// Ms"), `lower` ("latency ms") or `off` (as written). A field's `label` wins.
    #[schemars(regex(pattern = "^(sentence|title|lower|off)$"))]
    pub(super) names: Option<String>,
    /// How the values of enum and bool fields read: `off` (as written, the default),
    /// `sentence`, `title` or `lower`. A field type's `display` and `labels` win.
    #[schemars(regex(pattern = "^(sentence|title|lower|off)$"))]
    pub(super) values: Option<String>,
    /// Words spelled as given wherever they appear in a name or value, matched in any case
    /// (`[ASIL, EU]`: `asil_b` reads "ASIL B"). `ID` and `URL` are built in.
    #[serde(default)]
    pub(super) words: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Layout")]
pub(super) struct RawLayout {
    /// The layout's name, by which a document picks it: `<tyr-doc tyr-layout="name"/>`.
    pub(super) name: String,
    /// The documents this layout is the default for, unless they name another.
    #[serde(default)]
    pub(super) paths: OneOrMany,
    /// By item type, or `"*"` for any other type.
    #[serde(default)]
    pub(super) items: std::collections::BTreeMap<String, RawItemLayout>,
}

#[derive(Deserialize, Default, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ItemLayout")]
pub(super) struct RawItemLayout {
    /// Fields (or `key`, `id`, `type`, `file`, `line`) shown left of the item's title.
    #[serde(default)]
    pub(super) left: Vec<String>,
    /// Shown right of the title.
    #[serde(default)]
    pub(super) right: Vec<String>,
    /// Shown on lines above the item.
    #[serde(default)]
    pub(super) before: Vec<String>,
    /// Shown on lines below the item.
    #[serde(default)]
    pub(super) after: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "External")]
pub(super) struct RawExternal {
    /// The other project's id, as its own model states it.
    pub(super) id: String,
    /// Where the project is, relative to this model's directory (a mono repo, a submodule).
    pub(super) path: Option<String>,
    /// Where to get a copy of the project, such as the address of its repository: shown when
    /// it is missing. tyr never opens it.
    pub(super) url: Option<String>,
    /// The version of the project this one needs: a tag or a commit of the project's own
    /// repository, such as `v2.0`. `tyr check` warns when the copy found is another one.
    /// Counts only in the opened project's model.
    pub(super) version: Option<String>,
    /// tyr does not change the project from here, in any front end: it is maintained
    /// elsewhere and changed in its own directory (`tyr -C DIR …`). Counts only in the
    /// opened project's model.
    #[serde(default)]
    pub(super) readonly: bool,
    /// Definitions of the project's model this one takes as they are, by kind and name
    /// (ADR 0048): `{items: [test], links: [verifies], events: [testrun]}`.
    /// Field types they use come with them; to add to one, take it with `from:` on its
    /// entry instead. The project must be found: the model is not read without them.
    pub(super) uses: Option<RawUses>,
}

/// `uses: {field_types: […], event_sources: […], events: […]}` of an external.
#[derive(Deserialize, schemars::JsonSchema, Default, Clone)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Uses")]
pub(super) struct RawUses {
    /// Field types, by name.
    #[serde(default)]
    pub(super) field_types: Vec<String>,
    /// Event source types, by name.
    #[serde(default)]
    pub(super) event_sources: Vec<String>,
    /// Event types, by name.
    #[serde(default)]
    pub(super) events: Vec<String>,
    /// Item types, by name: allowed in any file. To say where their items are, take the
    /// type with `from:` on an entry under `items` instead.
    #[serde(default)]
    pub(super) items: Vec<String>,
    /// Link types, by name: every rule of each. An item type taken too is this project's own
    /// in them, another one the other project's as a target and left out as a source; rules
    /// written here under the same name are added.
    #[serde(default)]
    pub(super) links: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "FileType")]
pub(super) struct RawFileType {
    /// A built-in file type to override, or the name of a new one.
    pub(super) name: String,
    /// The built-in format to read the files with. Required for a new file type; inherited
    /// when overriding a built-in one.
    pub(super) syntax: Option<String>,
    /// File extensions, with or without the dot.
    pub(super) extensions: Option<Vec<String>>,
    /// Markdown only: how tyr writes tags, `fenced` (in ```` ```xml tyr ```` blocks, the
    /// default) or `hidden` (plain tags).
    pub(super) tags: Option<String>,
    /// The longest line tyr writes in these files: longer opening tags are wrapped, and a
    /// `<tyr-table>` in a source comment that does not fit is written one record per row.
    /// 0 means off (tags unwrapped, tables fitted to 100). Default: the model's
    /// `line_width`.
    pub(super) line_width: Option<usize>,
    /// Whether tyr writes the results of queries and tables in these files. Default: the
    /// model's `write_results`.
    pub(super) write_results: Option<bool>,
    /// Markdown only: how rendered Markdown names heading anchors, for the links references
    /// write to items in these files: `github` (the default) or `gitlab`.
    pub(super) anchors: Option<String>,
    /// A comment-based format declared in the model, instead of `syntax`.
    pub(super) comments: Option<RawComments>,
    /// The comment style new items are written in (`//`, `///`, `/*`, `/**`).
    pub(super) comment: Option<String>,
    /// Where items in these files take their title from.
    pub(super) title: Option<RawTitle>,
}

/// `title: {regex: …}` or `title: {field: …}`.
#[derive(Deserialize, Clone, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Title")]
pub(super) struct RawTitle {
    /// The first match in the item's text: group `title`, else group 1.
    pub(super) regex: Option<String>,
    /// The value of this field.
    pub(super) field: Option<String>,
}

#[derive(Deserialize, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Comments")]
pub(super) struct RawComments {
    /// Line comment markers, such as `//` or `#`.
    #[serde(default)]
    pub(super) line: Vec<String>,
    /// `[open, close]` pairs.
    #[serde(default)]
    pub(super) block: Vec<[String; 2]>,
    /// Quote characters (`"`, `'`) or triple quotes (`"""`).
    #[serde(default)]
    pub(super) strings: Vec<String>,
}

#[derive(Deserialize, Clone, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "FieldType")]
pub(super) struct RawFieldType {
    /// The name fields use to refer to it; required under `field_types`, left out inline.
    pub(super) name: Option<String>,
    /// The kind of value: `string`, `int`, `float`, `bool`, `url` (`title <https://…>`),
    /// `text` (several lines), `markdown` (several lines of Markdown), `enum` (with
    /// `values`) or `pattern` (with `regex`). A field holds one value, or
    /// several with `multiple: true` on the field.
    #[serde(rename = "type", default)]
    pub(super) kind: String,
    /// Under `field_types` only: take the type from this external project, as it is
    /// there (ADR 0048); then give only `name` and `from`.
    pub(super) from: Option<String>,
    /// `enum`: the allowed values.
    #[serde(default, deserialize_with = "scalar_list")]
    #[schemars(with = "Option<Vec<Value>>")]
    pub(super) values: Option<Vec<String>>,
    /// `enum`: the values that mean an item is decided; `tyr info` counts the items by them.
    #[serde(default, deserialize_with = "scalar_list")]
    #[schemars(with = "Option<Vec<Value>>")]
    pub(super) done: Option<Vec<String>>,
    /// `int`, `float`: the smallest value allowed.
    pub(super) min: Option<f64>,
    /// `int`, `float`: the largest value allowed.
    pub(super) max: Option<f64>,
    /// `pattern`: a regular expression the whole value must match. A unique required
    /// field whose pattern is a fixed prefix and digits (`STK-\d+`) is numbered by
    /// `create` when left out; any value ending in `#` (`SW-BRK-#`) takes the next number.
    pub(super) regex: Option<String>,
    /// `enum`, `bool`: how its values read in tyr's views, instead of the model's
    /// `display.values`: `sentence`, `title`, `lower` or `off`.
    #[schemars(regex(pattern = "^(sentence|title|lower|off)$"))]
    pub(super) display: Option<String>,
    /// `enum`, `bool`: the exact text tyr's views show for some values, by value
    /// (`{in_review: Under review}`); files and queries keep the value.
    #[serde(default, deserialize_with = "scalar_map")]
    #[schemars(with = "Option<std::collections::BTreeMap<String, String>>")]
    pub(super) labels: Option<Vec<(String, String)>>,
}

/// A map of scalars read as strings, in the order written, so `labels: {true: Yes}` works.
pub(super) fn scalar_map<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<(String, String)>>, D::Error> {
    struct Pairs;
    impl<'de> serde::de::Visitor<'de> for Pairs {
        type Value = Vec<(String, String)>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of values to labels")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut m: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some((k, v)) = m.next_entry::<Scalar, Scalar>()? {
                out.push((k.text(), v.text()));
            }
            Ok(out)
        }
    }
    struct Opt;
    impl<'de> serde::de::Visitor<'de> for Opt {
        type Value = Option<Vec<(String, String)>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of values to labels")
        }
        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: serde::Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_map(Pairs).map(Some)
        }
    }
    d.deserialize_option(Opt)
}

/// A scalar as the model may write it, read as text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Scalar {
    S(String),
    I(i64),
    F(f64),
    B(bool),
}

impl Scalar {
    fn text(self) -> String {
        match self {
            Scalar::S(s) => s,
            Scalar::I(i) => i.to_string(),
            Scalar::F(f) => f.to_string(),
            Scalar::B(b) => b.to_string(),
        }
    }
}

/// A list of scalars read as strings, so `values: [1, 2, true]` works.
pub(super) fn scalar_list<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<String>>, D::Error> {
    let v: Option<Vec<Scalar>> = Option::deserialize(d)?;
    Ok(v.map(|v| v.into_iter().map(Scalar::text).collect()))
}

/// The name of a field type (built-in or under `field_types`), or one written inline.
#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(untagged)]
#[schemars(rename = "FieldTypeRef")]
pub(super) enum RawTypeRef {
    Name(String),
    Inline(RawFieldType),
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Field")]
pub(super) struct RawField {
    /// The field's name, as written on items. Reserved: id, type, file, line, title, data,
    /// fields, links, obsolete. A field named key must be unique: it is the item's key.
    pub(super) name: String,
    /// Its field type; a derived field without one holds what its template gives.
    #[serde(rename = "type")]
    pub(super) kind: Option<RawTypeRef>,
    /// Every item of the type must have it.
    #[serde(default)]
    pub(super) required: bool,
    /// No two items of the project, of any type, may have the same value; an item can be
    /// referred to by it. The field `key`, else the first unique field, is the item's key.
    #[serde(default)]
    pub(super) unique: bool,
    /// `create` writes it as a visible `<tyr-field>` node instead of an attribute.
    #[serde(default)]
    pub(super) show: bool,
    /// Part of the fingerprint of reviewed links (default: yes).
    pub(super) suspect: Option<bool>,
    /// Holds several values of its type, written separated by commas (`market="eu, uk"`).
    /// Only for `enum`, `pattern` and `string` fields, and not with `unique`.
    #[serde(default)]
    pub(super) multiple: bool,
    /// Computed from the item's other fields and its document's, never written: text with
    /// `{…}` holes, each a CEL expression (`{sequence}`, `{doc.domain}`,
    /// `{pad(sequence, 3)}`, `{weight * 2}`). A template that is one hole keeps the
    /// hole's type. `{{` and `}}` write braces.
    pub(super) derive: Option<String>,
    /// The exact text tyr's views show for the field's name, instead of the name in the
    /// model's `display.names` style (`Latency (ms)`).
    pub(super) label: Option<String>,
    /// `text` and `markdown` fields: the names of the model's `autolinks` that apply to
    /// the value, in order of precedence; `[]` for none. Absent: every rule on a
    /// `markdown` field, none on a `text` field.
    pub(super) autolinks: Option<Vec<String>>,
    /// Fields of an event source only: `commit` marks the field that names the version
    /// the events were made on; with `vcs: git`, `tyr events` warns when it is not the
    /// project's commit (`events-other-commit`).
    pub(super) role: Option<String>,
    /// Fields of an event source or an event only: its value stands beside the results, in
    /// every view and report (the day of a run, the sheet with the measured values). Without it the
    /// value is in the file and in JSON alone. Don't set it on a field that says who tested.
    #[serde(default)]
    pub(super) with_results: bool,
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "EventSource")]
pub(super) struct RawEventSource {
    /// The type's name, as written in `<tyr-event-source type="…">`.
    pub(super) name: String,
    /// Take the type from this external project, as it is there (ADR 0048); then give
    /// only `name`, `from` and, for this project's own runs, `expect_each`.
    pub(super) from: Option<String>,
    /// The fields (each an `enum` or a `bool`, of one value) that make runs different, such as
    /// `[machine, variant]`: a target then needs a result in the run of every combination of
    /// their values, also one no file came from (ADR 0055). An `out_of_scope` rule with
    /// `sources` takes a combination out. Beside `from`: in place of the source's own (`[]`:
    /// none).
    pub(super) expect_each: Option<OneOrMany>,
    /// The event type of an event under this source that names none, so that a typical
    /// line is only `target` and the result.
    pub(super) default_event: Option<String>,
    /// The fields of the run, written as attributes of `<tyr-event-source>`, one line
    /// each; `role: commit` on the one naming the version.
    #[serde(default)]
    pub(super) fields: Vec<RawField>,
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "EventType")]
pub(super) struct RawEvent {
    /// The type's name, as written in `<tyr-event type="…">`.
    pub(super) name: String,
    /// Take the type from this external project (ADR 0048), with its fields, outcome
    /// and rules; this entry may then add `out_of_scope` rules, and gives nothing else.
    pub(super) from: Option<String>,
    /// How reports and messages name these events ("Test results", "Reviews"); default:
    /// the name in the model's display style.
    pub(super) label: Option<String>,
    /// The event source types these events may come from; any when left out.
    #[serde(default)]
    pub(super) sources: OneOrMany,
    /// The item types an event may annotate (its `target`), as a link rule's `to`:
    /// `<project id>:<type>` names a type of an external project.
    #[serde(default)]
    pub(super) targets: OneOrMany,
    /// The fields of an event, written as attributes of `<tyr-event>`, one line each.
    #[serde(default)]
    pub(super) fields: Vec<RawField>,
    /// Makes the events judge their targets: without it they are listed and counted.
    pub(super) outcome: Option<RawOutcome>,
    /// What a run is not meant to judge (ADR 0046): an item is out of scope in a run when,
    /// for every source read, a rule's `items` matches it and its `sources` holds for the
    /// source. Needs an `outcome`.
    #[serde(default)]
    pub(super) out_of_scope: Vec<RawScopeRule>,
}

/// An `out_of_scope` rule: `{items: 'QUERY', sources: 'EXPRESSION', reason: …}`.
#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "OutOfScope")]
pub(super) struct RawScopeRule {
    /// A query, as `tyr list --query` takes, over the items of every loaded project: the
    /// items (tests or requirements) a run is not meant to judge. An item without a value
    /// for a field that decides it (also a field of several values) stays in scope.
    pub(super) items: String,
    /// A CEL expression over one source's fields and `type` (a field it lacks is
    /// `null`): the runs the rule holds for; every run when left out.
    pub(super) sources: Option<String>,
    /// Why, in one line: shown with the rule in every result. Required.
    pub(super) reason: Option<String>,
}

/// `outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}`.
#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Outcome")]
pub(super) struct RawOutcome {
    /// The event's field that judges it.
    pub(super) field: String,
    /// The values that pass.
    #[serde(default, deserialize_with = "scalar_list")]
    #[schemars(with = "Vec<Value>")]
    pub(super) pass: Option<Vec<String>>,
    /// The values that fail; every other value is not concluded.
    #[serde(default, deserialize_with = "scalar_list")]
    #[schemars(with = "Option<Vec<Value>>")]
    pub(super) fail: Option<Vec<String>>,
    /// Link names the judgement follows one step: an item the targets link to with one of
    /// them gets a status from the outcomes of the targets linking to it.
    #[serde(default)]
    pub(super) through: OneOrMany,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Documents")]
pub(super) struct RawDocuments {
    /// The fields documents may have, written as attributes of `<tyr-doc …/>`.
    #[serde(default)]
    pub(super) fields: Vec<RawField>,
    /// Globs, relative to the model, of the documents whose required fields are checked;
    /// every document when left out.
    #[serde(default)]
    pub(super) paths: OneOrMany,
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ItemType")]
pub(super) struct RawItem {
    /// The type's name, as written in `type="…"` on items.
    pub(super) name: String,
    /// Take the type from this external project (ADR 0048), with its fields, title, wording
    /// rules, `selection` and `test_function`. This entry then gives `files`, `paths`, `template` and
    /// `autolinks`, which are never taken, adds `fields` with new names, and may give the
    /// `type` of the type's key field, such as a pattern with this project's prefix.
    pub(super) from: Option<String>,
    /// The file types items of this type may be written in; any when left out.
    #[serde(default)]
    pub(super) files: OneOrMany,
    /// Globs, relative to the model, of the files items of this type may be in; anywhere
    /// when left out.
    #[serde(default)]
    pub(super) paths: OneOrMany,
    /// A MiniJinja file, relative to the model, for the text `create` writes (variables:
    /// id, type, title, text, fields, file, level). Without it: a heading (`###`, or the
    /// level of the heading that started the text) and the text.
    pub(super) template: Option<String>,
    /// The fields items of this type may have.
    #[serde(default)]
    pub(super) fields: Vec<RawField>,
    /// Where the title comes from, instead of the first heading or line of the text.
    pub(super) title: Option<RawTitle>,
    /// `tyr check --strict`: the text must contain one of these words.
    pub(super) required_words: Option<Vec<String>>,
    /// `tyr check --strict`: the text must not contain these words or phrases (whole
    /// words, any case), such as `easily`, `as appropriate`.
    pub(super) forbidden_words: Option<Vec<String>>,
    /// `tyr check --strict`: for each entry, a paragraph or list item of the text must start
    /// with it (any case), such as `Acceptance:`.
    pub(super) required_paragraphs: Option<Vec<String>>,
    /// `tyr check --strict`: at most one sentence of the text may hold one of
    /// `required_words` (which it needs); sentences in the paragraphs `required_paragraphs`
    /// asks for do not count.
    #[serde(default)]
    pub(super) one_requirement: bool,
    /// Its items select others: the items the lists and tables written in them name (their
    /// references, and the items their queries find in any loaded project) are their
    /// selection, which `selected("TYPE")` in a query reads (ADR 0047).
    #[serde(default)]
    pub(super) selection: bool,
    /// In source code its items stand at a test function: above it, or first in its body.
    /// `tyr check` warns of one that does not (`no-test-function`), as when the test was
    /// deleted and its comment stayed. Not looked at in documents, scripts, data files and
    /// languages declared in the model, nor for an obsolete item.
    #[serde(default)]
    pub(super) test_function: bool,
    /// The names of the model's `autolinks` that apply to the item's text, in order of
    /// precedence; `[]` for none. Absent: every rule.
    pub(super) autolinks: Option<Vec<String>>,
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "LinkType")]
pub(super) struct RawLink {
    /// The link type's name, as written in `<tyr-link type="…">`.
    pub(super) name: String,
    /// The item types a link is written in; any type of this project when left out. Not a
    /// project: a link type is taken from another one with `uses: {links: […]}` under
    /// `externals`, and a rule written here under its name adds to it (ADR 0048).
    #[serde(default)]
    pub(super) from: OneOrMany,
    /// The item types it may point to; any when left out. `<project id>:<type>` names a
    /// type of an external project.
    #[serde(default)]
    pub(super) to: OneOrMany,
    /// `up` (the default: the target is upstream, as a requirement is of its test) or
    /// `down`; used by trace, show and impact.
    pub(super) direction: Option<String>,
    /// Every item of the `to` types needs at least one such link from a `from` item:
    /// `true` (an error when missing), or `warn` (a warning: counted by `coverage` and `info`, but check
    /// passes; for a level that is still being written). An object adds other links that
    /// meet it (`any_of`) and items that do not need it (`except`).
    #[serde(default)]
    pub(super) require_incoming: RawRequire,
    /// Every item of the `from` types needs at least one such link: `true` or `warn`,
    /// or an object, as for `require_incoming`.
    #[serde(default)]
    pub(super) require_outgoing: RawRequire,
    /// Links record a fingerprint of their target; when the target changes, `check` reports
    /// the link as suspect until `review` confirms it.
    #[serde(default)]
    pub(super) review: bool,
    /// A link to an item of another project that no selection item selects is meant so, as
    /// from an order to a requirement it replaces: `check` does not warn of it
    /// (`link-outside-selection`), and warns of one to an item still selected
    /// (`link-inside-selection`). `to` names a type of another project.
    #[serde(default)]
    pub(super) outside_selection: bool,
    /// Taken from another project, never written.
    #[serde(skip)]
    pub(super) taken: bool,
}

/// `true`, `false`, `warn`, or `{any_of: [link names], except: [{items, reason}],
/// severity: error|warn|off}`.
#[derive(schemars::JsonSchema, Default, Clone)]
#[schemars(untagged, rename = "Requirement")]
pub(super) enum RawRequire {
    #[default]
    No,
    Bool(bool),
    Word(String),
    Object(RawRequirement),
}

/// Read by hand rather than as an untagged enum, so that a mistake inside the object is
/// named (an untagged enum only says that nothing matched).
impl<'de> Deserialize<'de> for RawRequire {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        Ok(match Value::deserialize(d)? {
            Value::Null => RawRequire::No,
            Value::Bool(b) => RawRequire::Bool(b),
            Value::String(s) => RawRequire::Word(s),
            v @ Value::Object(_) => {
                RawRequire::Object(serde_json::from_value(v).map_err(D::Error::custom)?)
            }
            v => {
                return Err(D::Error::custom(format!(
                    "a requirement is true, false, warn or {{any_of, except, severity}}, not {v}"
                )));
            }
        })
    }
}

impl Serialize for RawRequire {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            RawRequire::No => s.serialize_bool(false),
            RawRequire::Bool(b) => s.serialize_bool(*b),
            RawRequire::Word(w) => s.serialize_str(w),
            RawRequire::Object(o) => o.serialize(s),
        }
    }
}

/// A requirement that links of any of several names meet, or that some items are excepted
/// from.
#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawRequirement {
    /// Names of the links that meet the requirement; this rule's own name always does.
    /// Every link of a name counts, under whichever rule of that name.
    #[serde(default)]
    pub(super) any_of: Option<Vec<String>>,
    /// The items that do not need the link, each with a reason (ADR 0049). They are counted
    /// apart; an item no exception names still needs the link.
    #[serde(default)]
    pub(super) except: Option<Vec<RawException>>,
    /// `error` (the default, as `true`) or `warn`; with `except` also `off`: `check` and
    /// `coverage` do not ask for the link, and only `tyr events` reads the exceptions.
    #[serde(default, deserialize_with = "severity_word")]
    #[schemars(with = "Option<String>")]
    pub(super) severity: Option<String>,
}

/// An exception from a required link: `{items: 'QUERY', reason: …}`.
#[derive(Deserialize, schemars::JsonSchema, Clone, Serialize)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Exception")]
pub(super) struct RawException {
    /// A query, as `tyr list --query` takes it, over the items the rule applies to. An item
    /// without a value for a field it reads (also a field of several values) is not
    /// excepted.
    #[serde(default)]
    pub(super) items: String,
    /// Why these items do not need the link, in one line; shown wherever they are counted.
    pub(super) reason: Option<String>,
    /// Of a taken rule: the link types the query asks for, as `shared/refs.rs` marks them.
    #[serde(skip)]
    pub(super) links: Vec<String>,
}

/// `severity`'s word; an unquoted `off` is `false` in YAML 1.1.
fn severity_word<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<Scalar>::deserialize(d)?.map(|v| match v {
        Scalar::B(false) => "off".to_string(),
        v => v.text(),
    }))
}

/// One name, or a list of names; written as a list, so that the two compare alike.
#[derive(Deserialize, schemars::JsonSchema, Clone)]
#[serde(untagged)]
pub(super) enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl Default for OneOrMany {
    fn default() -> Self {
        OneOrMany::Many(Vec::new())
    }
}

impl Serialize for OneOrMany {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            OneOrMany::One(v) => std::slice::from_ref(v).serialize(s),
            OneOrMany::Many(v) => v.serialize(s),
        }
    }
}

impl OneOrMany {
    pub(super) fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        }
    }
}
