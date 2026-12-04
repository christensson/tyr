//! The model as written in `tyr-model.yaml`, before validation.

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawModel {
    /// The project's id, by which other projects refer to it.
    pub(super) id: Option<String>,
    /// Other projects whose items this one may link to.
    #[serde(default)]
    pub(super) externals: Vec<RawExternal>,
    pub(super) name: Option<String>,
    #[allow(dead_code)]
    pub(super) version: Option<Value>,
    #[allow(dead_code)]
    pub(super) description: Option<String>,
    #[allow(dead_code)]
    pub(super) author: Option<String>,
    /// The version control holding the project: `git` or `none`.
    pub(super) vcs: Option<String>,
    #[serde(default)]
    pub(super) files: Vec<RawFileType>,
    #[serde(default)]
    pub(super) field_types: Vec<RawFieldType>,
    #[serde(default)]
    pub(super) items: Vec<RawItem>,
    #[serde(default)]
    pub(super) links: Vec<RawLink>,
    /// How the document view shows items: which fields, where.
    #[serde(default)]
    pub(super) layouts: Vec<RawLayout>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawLayout {
    pub(super) name: String,
    /// The documents this layout is the default for, unless they name another.
    #[serde(default)]
    pub(super) paths: OneOrMany,
    /// By item type, or `"*"` for any other type.
    #[serde(default)]
    pub(super) items: std::collections::BTreeMap<String, RawItemLayout>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct RawItemLayout {
    #[serde(default)]
    pub(super) left: Vec<String>,
    #[serde(default)]
    pub(super) right: Vec<String>,
    #[serde(default)]
    pub(super) before: Vec<String>,
    #[serde(default)]
    pub(super) after: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawExternal {
    pub(super) id: String,
    /// Where the project is, relative to this model's directory (a mono repo, a submodule).
    pub(super) path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawFileType {
    pub(super) name: String,
    /// Required for a new file type; inherited when overriding a built-in one.
    pub(super) syntax: Option<String>,
    pub(super) extensions: Option<Vec<String>>,
    pub(super) tags: Option<String>,
    /// Longest line for an opening tag tyr writes; longer ones are wrapped. 0 means off.
    pub(super) line_width: Option<usize>,
    /// A comment-based format declared in the model, instead of `syntax`.
    pub(super) comments: Option<RawComments>,
    /// The comment style new items are written in (`//`, `///`, `/*`, `/**`).
    pub(super) comment: Option<String>,
    /// Where items in these files take their title from.
    pub(super) title: Option<RawTitle>,
}

/// `title: {regex: …}` or `title: {field: …}`.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct RawTitle {
    pub(super) regex: Option<String>,
    pub(super) field: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct RawComments {
    #[serde(default)]
    pub(super) line: Vec<String>,
    /// `[open, close]` pairs.
    #[serde(default)]
    pub(super) block: Vec<[String; 2]>,
    /// Quote characters (`"`, `'`) or triple quotes (`"""`).
    #[serde(default)]
    pub(super) strings: Vec<String>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct RawFieldType {
    pub(super) name: Option<String>,
    #[serde(rename = "type")]
    pub(super) kind: String,
    #[serde(default, deserialize_with = "scalar_list")]
    pub(super) values: Option<Vec<String>>,
    pub(super) min: Option<f64>,
    pub(super) max: Option<f64>,
    pub(super) regex: Option<String>,
}

/// A list of scalars read as strings, so `values: [1, 2, true]` works.
pub(super) fn scalar_list<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<String>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Scalar {
        S(String),
        I(i64),
        F(f64),
        B(bool),
    }
    let v: Option<Vec<Scalar>> = Option::deserialize(d)?;
    Ok(v.map(|v| {
        v.into_iter()
            .map(|s| match s {
                Scalar::S(s) => s,
                Scalar::I(i) => i.to_string(),
                Scalar::F(f) => f.to_string(),
                Scalar::B(b) => b.to_string(),
            })
            .collect()
    }))
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum RawTypeRef {
    Name(String),
    Inline(RawFieldType),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawField {
    pub(super) name: String,
    #[serde(rename = "type")]
    pub(super) kind: RawTypeRef,
    #[serde(default)]
    pub(super) required: bool,
    #[serde(default)]
    pub(super) unique: bool,
    #[serde(default)]
    pub(super) show: bool,
    /// Part of the fingerprint of reviewed links (default: yes).
    pub(super) suspect: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawItem {
    pub(super) name: String,
    #[serde(default)]
    pub(super) files: OneOrMany,
    #[serde(default)]
    pub(super) paths: OneOrMany,
    pub(super) template: Option<String>,
    #[serde(default)]
    pub(super) fields: Vec<RawField>,
    pub(super) title: Option<RawTitle>,
    /// `tyr check --strict`: the text must contain one of these words.
    pub(super) required_words: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawLink {
    pub(super) name: String,
    #[serde(default)]
    pub(super) from: OneOrMany,
    #[serde(default)]
    pub(super) to: OneOrMany,
    pub(super) direction: Option<String>,
    #[serde(default)]
    pub(super) require_incoming: bool,
    #[serde(default)]
    pub(super) require_outgoing: bool,
    #[serde(default)]
    pub(super) review: bool,
}

#[derive(Deserialize)]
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

impl OneOrMany {
    pub(super) fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        }
    }
}
