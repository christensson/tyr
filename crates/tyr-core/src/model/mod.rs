//! The tyr model: which file types, item types, fields and links a project allows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::formats::{CommentStyle, Format, Layout};
use crate::{Context, Result, bail};
use globset::GlobSet;
use regex::Regex;
use serde_json::{Value, json};

/// File names that mark a project root, in order of preference.
pub const MODEL_NAMES: [&str; 2] = ["tyr-model.yaml", ".tyr-model.yaml"];

/// Names that cannot be used for fields because items expose them as built-in properties.
pub const RESERVED_FIELD_NAMES: [&str; 12] = [
    "id", "type", "file", "line", "title", "data", "fields", "links", "obsolete", "doc", "parent",
    "children",
];

/// The built-in type of documents: one per file with items, references, lists or a
/// `<tyr-doc>` tag. Names starting with `tyr-` are tyr's own; the model may not use them.
pub const DOC_TYPE: &str = "tyr-doc";

/// The built-in fields of a document, beside its id: its file name, its path (the key)
/// and its directory.
pub const DOC_FIELDS: [&str; 3] = ["name", "key", "dir"];

/// The width a `<tyr-table>` in a source comment is fitted to when its file type has no
/// `line_width`.
pub const TABLE_WIDTH: usize = 100;

/// The built-in properties a layout may name besides the item type's fields: those with one
/// short value. `key` is the item's key, else its short id.
pub const LAYOUT_PROPERTIES: [&str; 5] = ["key", "id", "type", "file", "line"];

#[derive(Debug, Clone)]
pub struct FileType {
    pub name: String,
    /// How files of this type are read and written.
    pub format: Arc<dyn Format>,
    /// Lower-case, with leading dot.
    pub extensions: Vec<String>,
    /// How tyr writes tags in Markdown files (other formats always use plain tags).
    pub tags: TagStyle,
    /// The comment style for new items set in the model. Without it, tyr uses the style of
    /// the items already in the file, then the format's primary style.
    pub comment: Option<CommentStyle>,
    /// Where items in these files take their title from, instead of the format's default.
    pub title: Option<TitleSource>,
    /// The longest line tyr writes (in chars, the whole line including any comment
    /// marker): a longer opening tag is wrapped one attribute per line, and a table in a
    /// source comment that does not fit becomes records. `None`: tags never wrapped,
    /// tables fitted to [`TABLE_WIDTH`].
    pub line_width: Option<usize>,
    /// Whether tyr writes the results of queries and tables in these files; `None`: as the
    /// model's `write_results` says.
    pub write_results: Option<bool>,
    /// Markdown only: how rendered Markdown names heading anchors, for links that
    /// references write to items in these files.
    pub anchors: AnchorStyle,
}

/// How a Markdown renderer turns a heading into its anchor (`anchors:` of a file type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnchorStyle {
    /// GitHub's: lower case, punctuation dropped, each space a `-`.
    #[default]
    Github,
    /// GitLab's: as GitHub's, with runs of `-` made one.
    Gitlab,
}

impl AnchorStyle {
    pub fn name(self) -> &'static str {
        match self {
            AnchorStyle::Github => "github",
            AnchorStyle::Gitlab => "gitlab",
        }
    }
}

/// Where an item's title comes from, when the model says (`title:` of a file or item type).
#[derive(Debug, Clone)]
pub enum TitleSource {
    /// The first match in the item's text (multi-line mode): group `title`, else group 1.
    Regex(Regex),
    /// The value of a field.
    Field(String),
}

impl TitleSource {
    /// `regex '…'` or `field name`, for `tyr model`.
    pub fn describe(&self) -> String {
        match self {
            TitleSource::Regex(re) => format!("regex '{}'", re.as_str()),
            TitleSource::Field(f) => format!("field {f}"),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            TitleSource::Regex(re) => json!({"regex": re.as_str()}),
            TitleSource::Field(f) => json!({"field": f}),
        }
    }

    /// The title by this source, if it finds a non-empty one.
    pub fn title(&self, data: &str, fields: &BTreeMap<String, Value>) -> Option<String> {
        let t = match self {
            TitleSource::Regex(re) => {
                let c = re.captures(data)?;
                c.name("title").or_else(|| c.get(1))?.as_str().to_string()
            }
            TitleSource::Field(f) => match fields.get(f)? {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            },
        };
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        (!t.is_empty()).then_some(t)
    }
}

impl FileType {
    pub fn layout(&self) -> Layout {
        self.format.layout()
    }

    /// Markdown block rules apply, and with them the `tags` style.
    pub fn is_markdown(&self) -> bool {
        self.format.is_markdown()
    }
}

/// How tags are written in Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TagStyle {
    /// Tags in code fences with the info string `xml tyr`, one line each, grouped: rendered
    /// Markdown (GitLab, GitHub) shows an item's tags together as highlighted code.
    #[default]
    Fenced,
    /// Plain tags, which renderers drop as unknown HTML.
    Hidden,
}

/// How an item's tags are actually written in a Markdown file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrittenStyle {
    /// Every tag in a tag block (`xml tyr` fence).
    Fenced,
    /// Every tag a code span alone on its line (the style before fences).
    Spans,
    /// Every tag plain.
    Hidden,
    /// Tags in more than one of these styles.
    Mixed,
}

impl WrittenStyle {
    /// Whether this is how `want` writes tags.
    pub fn is(self, want: TagStyle) -> bool {
        matches!(
            (self, want),
            (WrittenStyle::Fenced, TagStyle::Fenced) | (WrittenStyle::Hidden, TagStyle::Hidden)
        )
    }
}

impl TagStyle {
    pub fn name(self) -> &'static str {
        match self {
            TagStyle::Fenced => "fenced",
            TagStyle::Hidden => "hidden",
        }
    }
}

#[derive(Debug, Clone)]
pub enum FieldKind {
    String,
    Int {
        min: Option<i64>,
        max: Option<i64>,
    },
    Float {
        min: Option<f64>,
        max: Option<f64>,
    },
    Bool,
    Enum(Vec<String>),
    Pattern(Regex),
    /// A link to a web page: `title <https://…>`, `[title](https://…)` or a bare address.
    Url,
    /// Plain text of several lines, kept as written (ADR 0027).
    Text,
    /// Markdown of several lines, rendered where it is shown (ADR 0027).
    Markdown,
}

/// A link to a web page, as a `url` field holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebLink {
    pub title: String,
    /// An absolute `http://` or `https://` address.
    pub url: String,
}

impl WebLink {
    /// Read a link written as `title <address>`, `[title](address)`, `<address>` or a bare
    /// address. Only absolute http and https addresses are links, so that opening one
    /// never runs anything but a web page.
    pub fn parse(raw: &str) -> Result<WebLink, String> {
        let raw = raw.trim();
        let bad = || {
            format!(
                "'{raw}' is not a link: write title <https://…>, [title](https://…) or https://…"
            )
        };
        let (title, url) = if let Some(rest) = raw.strip_prefix('[') {
            // A Markdown link, and nothing else.
            let (title, after) = rest.split_once("](").ok_or_else(bad)?;
            let url = after.strip_suffix(')').ok_or_else(bad)?;
            (title.trim(), url.trim())
        } else if let Some(body) = raw.strip_suffix('>') {
            let open = body.rfind('<').ok_or_else(bad)?;
            (body[..open].trim(), body[open + 1..].trim())
        } else {
            ("", raw)
        };
        if !WebLink::is_web_address(url) {
            return Err(bad());
        }
        Ok(WebLink {
            title: if title.is_empty() { url } else { title }.to_string(),
            url: url.to_string(),
        })
    }

    /// Whether `url` is an absolute http or https address with a host and no blanks.
    pub fn is_web_address(url: &str) -> bool {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"));
        match rest {
            Some(rest) => {
                let host = rest.split(['/', '?', '#']).next().unwrap_or("");
                !host.is_empty()
                    && !url.chars().any(|c| c.is_whitespace() || c.is_control())
                    && !url.contains(['<', '>', '"'])
            }
            None => false,
        }
    }

    /// The typed value: `{"title": …, "url": …}`.
    pub fn to_json(&self) -> Value {
        json!({"title": self.title, "url": self.url})
    }

    /// Read back a typed value made by [`WebLink::to_json`].
    pub fn from_json(v: &Value) -> Option<WebLink> {
        let o = v.as_object()?;
        Some(WebLink {
            title: o.get("title")?.as_str()?.to_string(),
            url: o.get("url")?.as_str()?.to_string(),
        })
    }

    /// The text form: `title <address>`, or the address alone when it is its own title.
    pub fn text(&self) -> String {
        if self.title == self.url {
            self.url.clone()
        } else {
            format!("{} <{}>", self.title, self.url)
        }
    }
}

impl FieldKind {
    /// Validate a raw text value and convert it to a typed JSON value.
    pub fn parse(&self, raw: &str) -> Result<Value, String> {
        if self.is_long() {
            return Ok(Value::String(long_value(raw)));
        }
        let raw = raw.trim();
        match self {
            FieldKind::Text | FieldKind::Markdown => unreachable!("handled above"),
            FieldKind::String => Ok(Value::String(raw.to_string())),
            FieldKind::Int { min, max } => {
                let v: i64 = raw
                    .parse()
                    .map_err(|_| format!("'{raw}' is not an integer"))?;
                if min.is_some_and(|m| v < m) || max.is_some_and(|m| v > m) {
                    return Err(format!("{v} is outside the range {}", range_text(min, max)));
                }
                Ok(json!(v))
            }
            FieldKind::Float { min, max } => {
                let v: f64 = raw
                    .parse()
                    .ok()
                    .filter(|v: &f64| v.is_finite())
                    .ok_or_else(|| format!("'{raw}' is not a number"))?;
                if min.is_some_and(|m| v < m) || max.is_some_and(|m| v > m) {
                    return Err(format!("{v} is outside the range {}", range_text(min, max)));
                }
                Ok(json!(v))
            }
            FieldKind::Bool => match raw {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => Err(format!("'{raw}' is not a bool (expected true or false)")),
            },
            FieldKind::Enum(values) => {
                if values.iter().any(|v| v == raw) {
                    Ok(Value::String(raw.to_string()))
                } else {
                    // Compared exactly; a value in another letter case is the one meant.
                    let names: Vec<&str> = values.iter().map(String::as_str).collect();
                    let hint = match names.iter().find(|v| v.eq_ignore_ascii_case(raw)) {
                        Some(v) => format!("; did you mean '{v}'?"),
                        None => crate::diagnostic::suggestion(raw, &names),
                    };
                    Err(format!(
                        "'{raw}' is not one of the allowed values: {}{hint}",
                        values.join(", ")
                    ))
                }
            }
            FieldKind::Pattern(re) => {
                if re.is_match(raw) {
                    Ok(Value::String(raw.to_string()))
                } else {
                    Err(format!(
                        "'{raw}' does not match the pattern {}",
                        pattern_source(re)
                    ))
                }
            }
            FieldKind::Url => WebLink::parse(raw).map(|l| l.to_json()),
        }
    }

    /// `raw` read as a value of this kind, to look for: a number in any form it can be written
    /// in, also out of its range. A text that a pattern does not allow is a text all the same.
    pub fn read(&self, raw: &str) -> Option<Value> {
        let any = match self {
            FieldKind::Int { .. } => FieldKind::Int {
                min: None,
                max: None,
            },
            FieldKind::Float { .. } => FieldKind::Float {
                min: None,
                max: None,
            },
            FieldKind::Bool | FieldKind::Url | FieldKind::Enum(_) => return self.parse(raw).ok(),
            _ => return Some(Value::String(raw.to_string())),
        };
        any.parse(raw).ok()
    }

    pub fn describe(&self) -> String {
        match self {
            FieldKind::String => "string".into(),
            FieldKind::Int { min, max } if min.is_none() && max.is_none() => "int".into(),
            FieldKind::Int { min, max } => format!("int {}", range_text(min, max)),
            FieldKind::Float { min, max } if min.is_none() && max.is_none() => "float".into(),
            FieldKind::Float { min, max } => format!("float {}", range_text(min, max)),
            FieldKind::Bool => "bool".into(),
            FieldKind::Enum(v) => format!("enum [{}]", v.join(", ")),
            FieldKind::Pattern(re) => format!("pattern {}", pattern_source(re)),
            FieldKind::Url => "url (title <https://…>, [title](https://…) or https://…)".into(),
            FieldKind::Text => "text (several lines)".into(),
            FieldKind::Markdown => "markdown (several lines)".into(),
        }
    }

    /// A value of several lines: `text` or `markdown` (ADR 0027).
    pub fn is_long(&self) -> bool {
        matches!(self, FieldKind::Text | FieldKind::Markdown)
    }

    fn to_json(&self) -> Value {
        match self {
            FieldKind::String => json!({"type": "string"}),
            FieldKind::Int { min, max } => json!({"type": "int", "min": min, "max": max}),
            FieldKind::Float { min, max } => json!({"type": "float", "min": min, "max": max}),
            FieldKind::Bool => json!({"type": "bool"}),
            FieldKind::Enum(v) => json!({"type": "enum", "values": v}),
            FieldKind::Pattern(re) => json!({"type": "pattern", "regex": pattern_source(re)}),
            FieldKind::Url => json!({"type": "url"}),
            FieldKind::Text => json!({"type": "text"}),
            FieldKind::Markdown => json!({"type": "markdown"}),
        }
    }
}

/// A value of several lines as tyr keeps it: line endings as `\n`, no space at the end of
/// a line, no blank lines at either end or two in a row, and no indentation all lines
/// share; what a `<tyr-field>` reads back as.
pub fn long_value(v: &str) -> String {
    crate::formats::clean_block(&v.replace("\r\n", "\n"))
}

fn range_text<T: std::fmt::Display>(min: &Option<T>, max: &Option<T>) -> String {
    let side = |v: &Option<T>| v.as_ref().map(|v| v.to_string()).unwrap_or_default();
    format!("{}..{}", side(min), side(max))
}

/// The user's regex, without the anchoring tyr wraps around it.
fn pattern_source(re: &Regex) -> &str {
    let s = re.as_str();
    s.strip_prefix("^(?:")
        .and_then(|s| s.strip_suffix(")$"))
        .unwrap_or(s)
}

#[derive(Debug, Clone)]
pub struct FieldDef {
    pub name: String,
    pub kind: FieldKind,
    /// The project that defines its named type, when the model takes that type from another
    /// one (ADR 0048).
    pub type_from: Option<String>,
    pub required: bool,
    pub unique: bool,
    pub show: bool,
    /// Part of the fingerprint a reviewed link records of its target (`suspect: false`
    /// leaves it out, so that changing it does not make links suspect).
    pub suspect: bool,
    /// Holds several values of its kind (ADR 0014), written separated by commas.
    pub multiple: bool,
    /// Computed from other fields, never written (ADR 0026).
    pub derive: Option<std::sync::Arc<crate::derive::Derive>>,
    /// The autolinks the field names (indices into the model's, in order of precedence;
    /// ADR 0031); `None` when it names none: see [`FieldDef::autolinks_here`].
    pub autolinks: Option<Vec<usize>>,
    /// The text views show for its name (`label:`), instead of the converted name
    /// (ADR 0037).
    pub label: Option<String>,
    /// How its values read when they are fixed (enum, bool): its type's `display:`;
    /// `None`: the model's `display.values`.
    pub value_case: Option<crate::display::Case>,
    /// Its type's `labels:`: the text views show for some values, by value.
    pub labels: BTreeMap<String, String>,
    /// Its enum type's `done:`: the values that mean an item is decided (ADR 0063); empty
    /// when the type names none. [`Model::counted_fields`] says which fields are counted.
    pub done: Vec<String>,
    /// The place of its enum type in the model file, as [`DoneType::path`] has it.
    pub enum_type: Option<String>,
    /// Views show its name as written: converted, it would read as another field's name
    /// in a model that leaves `display.names` at its default (ADR 0037).
    pub as_written: bool,
    /// What this model says itself of the field, of an item type taken from another project.
    pub here: Option<Here>,
}

impl FieldDef {
    /// Every value it can have, where the model fixes them: of an `enum` or a `bool`.
    pub fn fixed_values(&self) -> Option<Vec<serde_json::Value>> {
        match &self.kind {
            FieldKind::Enum(v) => Some(v.iter().map(|x| x.as_str().into()).collect()),
            FieldKind::Bool => Some(vec![false.into(), true.into()]),
            _ => None,
        }
    }
}

/// How a `fields` entry changes a field: `name=value` sets it, `name+=value` adds values to a
/// multiple field, `name-=value` removes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOp {
    Set,
    Add,
    Remove,
}

/// What a model says itself of a field of an item type it takes from another project
/// (ADR 0048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Here {
    /// The field is added here.
    Added,
    /// Its type is given here: the item type's key.
    Type,
}

impl FieldDef {
    /// What a message that refuses a value ends in, when another project defines the type:
    /// the copy of it here may be older than the value.
    pub fn whose_type(&self) -> String {
        let what = match self.kind {
            FieldKind::Enum(_) => "values",
            _ => "type",
        };
        (self.type_from.as_ref()).map_or(String::new(), |p| {
            format!(" ({what} from {p} as found here)")
        })
    }

    /// The autolinks that apply to the field's value: those it names, else every rule on a
    /// `markdown` field and none on others.
    pub fn autolinks_here(&self) -> crate::autolink::Which<'_> {
        use crate::autolink::Which;
        match (&self.autolinks, &self.kind) {
            (Some(l), _) => Which::Only(l),
            (None, FieldKind::Markdown) => Which::All,
            _ => Which::NONE,
        }
    }

    /// Validate a value as written and convert it to a typed JSON value: for a multiple
    /// field, the list of its values (see [`FieldDef::values`]).
    pub fn parse(&self, raw: &str) -> Result<Value, String> {
        if !self.multiple {
            return self.kind.parse(raw);
        }
        Ok(Value::Array(
            self.values(raw)?.into_iter().map(Value::String).collect(),
        ))
    }

    /// The values of a multiple field as written (separated by commas), each checked
    /// against the kind, without duplicates, in a fixed order: the model's for an enum,
    /// otherwise sorted. Empty for an empty value.
    pub fn values(&self, raw: &str) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let v = match self.kind.parse(part)? {
                Value::String(s) => s,
                other => crate::graph::value_text(&other),
            };
            if !out.contains(&v) {
                out.push(v);
            }
        }
        match &self.kind {
            FieldKind::Enum(order) => out.sort_by_key(|v| order.iter().position(|o| o == v)),
            _ => out.sort(),
        }
        Ok(out)
    }

    /// [`FieldDef::values`] of another version of the item, or of one with a mistake: a value
    /// the field does not take (any longer) is kept as it is written, after those of an enum,
    /// never left out.
    pub fn values_as_written(&self, raw: &str) -> Vec<String> {
        if let Ok(all) = self.values(raw) {
            return all;
        }
        let mut out: Vec<String> = Vec::new();
        for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let one = (self.values(part).ok()).and_then(|v| v.into_iter().next());
            let v = one.unwrap_or_else(|| part.to_string());
            if !out.contains(&v) {
                out.push(v);
            }
        }
        out.sort();
        if let FieldKind::Enum(order) = &self.kind {
            out.sort_by_key(|v| order.iter().position(|o| o == v).unwrap_or(order.len()));
        }
        out
    }

    /// How many values a multiple field's raw value repeats.
    pub fn repeated(&self, raw: &str) -> Vec<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut twice = Vec::new();
        for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            if seen.contains(&part) {
                twice.push(part.to_string());
            } else {
                seen.push(part);
            }
        }
        twice
    }

    /// A multiple field's values as tyr writes them: in their fixed order, `, ` between.
    pub fn write(&self, values: &[String]) -> Result<String, String> {
        Ok(self.values(&values.join(","))?.join(", "))
    }

    /// The value written after `op` with `given` on the field's current raw value
    /// (`None`: not set); `None` when the field is left without a value.
    pub fn apply(
        &self,
        op: FieldOp,
        current: Option<&str>,
        given: &str,
    ) -> Result<Option<String>, String> {
        if op != FieldOp::Set && !self.multiple {
            return Err(format!(
                "it holds one value: give {}=VALUE (+= and -= are for multiple fields)",
                self.name
            ));
        }
        if self.kind.is_long() {
            let v = long_value(given);
            return Ok((!v.is_empty()).then_some(v));
        }
        if !self.multiple {
            let v = given.trim();
            if v.is_empty() {
                return Ok(None);
            }
            self.kind.parse(v)?;
            return Ok(Some(v.to_string()));
        }
        // `=` does not read the current value and `-=` reads it as written, so that either
        // can replace or drop a value the model does not allow.
        let parts = |raw: &str| -> Vec<String> {
            raw.split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect()
        };
        let after: Vec<String> = match op {
            FieldOp::Set => self.values(given)?,
            FieldOp::Add => self
                .values(current.unwrap_or(""))?
                .into_iter()
                .chain(self.values(given)?)
                .collect(),
            FieldOp::Remove => {
                let given = parts(given);
                parts(current.unwrap_or(""))
                    .into_iter()
                    .filter(|v| !given.contains(v))
                    .collect()
            }
        };
        let text = self.write(&after)?;
        Ok((!text.is_empty()).then_some(text))
    }
}

#[derive(Debug, Clone)]
pub struct ItemType {
    pub name: String,
    /// Names of the file types this item may live in. Empty means any.
    pub files: Vec<String>,
    pub paths: Vec<String>,
    path_set: Option<GlobSet>,
    /// Absolute path of the template, if one is configured.
    pub template: Option<PathBuf>,
    pub fields: Vec<FieldDef>,
    /// Where items of this type take their title from; wins over the file type's.
    pub title: Option<TitleSource>,
    /// Words of which `tyr check --strict` requires one in the item's text (lower case),
    /// such as `shall`, `should`, `must`. Empty: no requirement.
    pub required_words: Vec<String>,
    /// Words and phrases `tyr check --strict` refuses in the text, as the model writes them
    /// (compared word by word, in any case).
    pub forbidden_words: Vec<String>,
    /// Starts of which `tyr check --strict` requires each to start a paragraph or list item.
    pub required_paragraphs: Vec<String>,
    /// `tyr check --strict` refuses more than one sentence holding a required word.
    pub one_requirement: bool,
    /// Its items select others: the items their lists and tables name (ADR 0047).
    pub selection: bool,
    /// Its items in source code stand at a test function, else `check` warns.
    pub test_function: bool,
    /// Its derived fields (indices into `fields`), in the order they are computed.
    pub derived: Vec<usize>,
    /// The autolinks its `autolinks:` names for the item's text (indices into the model's,
    /// in order of precedence); `None`: every rule (ADR 0031).
    pub autolinks: Option<Vec<usize>>,
}

impl Model {
    /// The item types marked `selection: true`, in the model's order (ADR 0047).
    pub fn selection_types(&self) -> Vec<&str> {
        (self.items.iter())
            .filter(|t| t.selection)
            .map(|t| t.name.as_str())
            .collect()
    }

    /// Whether any item type or the documents have a derived field (ADR 0026).
    pub fn derives(&self) -> bool {
        !self.documents.derived.is_empty() || self.items.iter().any(|t| !t.derived.is_empty())
    }
}

impl ItemType {
    /// The autolinks that apply to an item's text.
    pub fn autolinks_here(&self) -> crate::autolink::Which<'_> {
        match &self.autolinks {
            Some(l) => crate::autolink::Which::Only(l),
            None => crate::autolink::Which::All,
        }
    }

    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The field that holds the type's key, for every front end that asks for one or
    /// writes one: the field named `key`, else the first unique field, leaving out those
    /// nobody types ([`key_of`]).
    pub fn key_field(&self) -> Option<&FieldDef> {
        let typed = |f: &FieldDef| {
            f.unique
                && f.derive.is_none()
                && !matches!(f.kind, FieldKind::Enum(_) | FieldKind::Bool)
        };
        key_of(self.fields.iter().map(|f| (f.name.as_str(), typed(f)))).map(|i| &self.fields[i])
    }

    /// The fields a front end asks for when it makes an item, in the model's order: the
    /// required ones, and the key even where it is optional.
    pub fn asked_fields(&self) -> Vec<&FieldDef> {
        let key = self.key_field().map(|f| &f.name);
        (self.fields.iter())
            .filter(|f| f.required || Some(&f.name) == key)
            .collect()
    }

    pub fn allows_file_type(&self, file_type: &str) -> bool {
        self.files.is_empty() || self.files.iter().any(|f| f == file_type)
    }

    /// `rel` is the path relative to the project root, using `/`.
    pub fn allows_path(&self, rel: &str) -> bool {
        self.path_set.as_ref().is_none_or(|set| set.is_match(rel))
    }
}

/// Which of a type's fields, given by name and whether it can hold a typed key (unique, not
/// derived, no list of values), is its key: the one named `key`, else the first.
pub fn key_of<'f>(fields: impl Iterator<Item = (&'f str, bool)>) -> Option<usize> {
    let can: Vec<(usize, &str)> = (fields.enumerate())
        .filter(|(_, (_, typed))| *typed)
        .map(|(i, (name, _))| (i, name))
        .collect();
    (can.iter().find(|(_, n)| *n == "key"))
        .or(can.first())
        .map(|(i, _)| *i)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The link target is upstream of the source.
    Up,
    /// The link target is downstream of the source.
    Down,
}

/// An exception from a required link (ADR 0049), checked when the model is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    /// A query over the items the rule applies to.
    pub items: String,
    /// Why, in one line.
    pub reason: String,
}

impl Exception {
    /// As every front end shows the `k`th under its rule: "(a) not needed by `QUERY`: why".
    pub fn line(&self, k: usize) -> String {
        format!(
            "({}) not needed by `{}`: {}",
            crate::api::events::letter(k),
            query_line(&self.items),
            self.reason
        )
    }
}

/// A query of the model as text shows it, between backticks: on one line, without its own.
pub fn query_line(items: &str) -> String {
    let words: Vec<&str> = items.split_whitespace().collect();
    words.join(" ").replace('`', "'")
}

#[derive(Debug, Clone)]
pub struct LinkRule {
    pub name: String,
    /// Allowed source item types. Empty means any.
    pub from: Vec<String>,
    /// Allowed target item types. Empty means any.
    pub to: Vec<String>,
    pub direction: Direction,
    /// Each item of the `to` types needs such a link; missing ones are reported with this
    /// severity (`require_incoming: true` or `warn`).
    pub require_incoming: Option<crate::diagnostic::Severity>,
    /// Each item of the `from` types needs such a link (`require_outgoing`).
    pub require_outgoing: Option<crate::diagnostic::Severity>,
    /// Other link names that meet `require_incoming` (its `any_of`, less this rule's name).
    pub incoming_any_of: Vec<String>,
    /// Other link names that meet `require_outgoing`.
    pub outgoing_any_of: Vec<String>,
    /// The items `require_incoming` does not ask for the link (its `except`; ADR 0049).
    /// With `require_incoming` `None`, the rule was written `severity: off`: no link is
    /// asked for, and only `tyr events` reads them.
    pub incoming_except: Vec<Exception>,
    /// The items `require_outgoing` does not ask for the link.
    pub outgoing_except: Vec<Exception>,
    /// Links of this type are reviewed: they record a fingerprint of their target and are
    /// suspect when it changes (`review: true`).
    pub review: bool,
    /// Taken from another project with the link type (`uses: {links: […]}`; ADR 0048), not
    /// written in this model.
    pub taken: bool,
}

impl LinkRule {
    /// The exceptions of `require_incoming` (`incoming`), else of `require_outgoing`.
    pub fn exceptions(&self, incoming: bool) -> &[Exception] {
        match incoming {
            true => &self.incoming_except,
            false => &self.outgoing_except,
        }
    }
    pub fn allows_from(&self, t: &str) -> bool {
        self.from.is_empty() || self.from.iter().any(|f| f == t)
    }
    /// Whether the rule allows a target of type `t`: a type of this project, or a type of
    /// another one written `<project id>:<type>` (see [`qualified`]), which a rule must
    /// name itself or as `<project id>:*`. A rule without `to` allows any type of this
    /// project only.
    pub fn allows_to(&self, t: &str) -> bool {
        match split_qualified(t) {
            None => self.to.is_empty() || self.to.iter().any(|f| f == t),
            Some((project, _)) => self.to.iter().any(|f| {
                f == t || split_qualified(f).is_some_and(|(p, ty)| p == project && ty == "*")
            }),
        }
    }
    /// The projects whose types the rule names as targets.
    pub fn external_projects(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for (p, _) in self.to.iter().filter_map(|t| split_qualified(t)) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }
}

/// The name of an item type of another project, as link rules write it.
pub fn qualified(project: &str, item_type: &str) -> String {
    format!("{project}:{item_type}")
}

/// `<project id>:<type>` split; `None` for a type of this project.
pub fn split_qualified(t: &str) -> Option<(&str, &str)> {
    t.rsplit_once(':')
}

/// A type of event source (`event_sources:`; ADR 0044): the kind of run events come
/// from, with the fields that identify the run.
#[derive(Debug, Clone)]
pub struct EventSourceType {
    pub name: String,
    /// The event type of an event under such a source that names none.
    pub default_event: Option<String>,
    pub fields: Vec<FieldDef>,
    /// The field marked `role: commit`: the version the events were made on.
    pub commit: Option<String>,
    /// The fields that make runs different (`expect_each`; ADR 0055): a result is expected in
    /// the run of each combination of their values. Empty: in one run, whichever.
    pub expect_each: Vec<String>,
}

/// An event type (`events:`; ADR 0044): records of a run that annotate an item.
#[derive(Debug, Clone)]
pub struct EventType {
    pub name: String,
    /// How reports and messages name these events: `label:`, else the name in the
    /// model's display style.
    pub label: String,
    /// The source types its events may come from; empty: any.
    pub sources: Vec<String>,
    /// The item types its events may annotate, `<project>:<type>` for an external one.
    pub targets: Vec<String>,
    pub fields: Vec<FieldDef>,
    /// How its events judge their targets; `None`: listed and counted only.
    pub outcome: Option<Outcome>,
    /// What a run is not meant to judge (ADR 0046); only with an `outcome`.
    pub out_of_scope: Vec<ScopeRule>,
}

/// An `out_of_scope` rule of an event type (ADR 0046), checked when the model is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeRule {
    /// A query over items, as `tyr list --query` takes.
    pub items: String,
    /// A CEL expression over one source's fields and `type`; `None`: every source.
    pub sources: Option<String>,
    /// Why, in one line.
    pub reason: String,
}

/// How an event type's events judge their targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The event's field that judges it.
    pub field: String,
    pub pass: Vec<String>,
    pub fail: Vec<String>,
    /// Link names the judgement follows one step, from a target to what it links to.
    pub through: Vec<String>,
}

impl EventSourceType {
    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The runs a result is expected in: each combination of the values of its `expect_each`
    /// fields, in the model's order; none without the key.
    pub fn expected_runs(&self) -> Vec<BTreeMap<String, serde_json::Value>> {
        if self.expect_each.is_empty() {
            return Vec::new();
        }
        let values = (self.expect_each.iter())
            .filter_map(|n| Some((n.clone(), self.field(n)?.fixed_values()?.into())))
            .collect();
        crate::api::list::combinations(&self.expect_each, &values)
    }
}

impl EventType {
    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// Whether events of this type may come from a source of type `source`.
    pub fn from_source(&self, source: &str) -> bool {
        self.sources.is_empty() || self.sources.iter().any(|s| s == source)
    }

    /// The other projects whose items its events judge: those of its targets, of its
    /// `through` links and of what the project's own `links` of those names reach.
    pub fn other_projects<'a>(&'a self, links: &'a [LinkRule]) -> BTreeSet<&'a str> {
        let through = || self.outcome.iter().flat_map(|o| o.through.iter());
        let reach = (links.iter())
            .filter(|l| through().any(|t| *t == l.name))
            .flat_map(|l| l.to.iter());
        (self.targets.iter().chain(through()).chain(reach))
            .filter_map(|t| Some(split_qualified(t)?.0))
            .collect()
    }

    /// Whether an item of `item_type` (qualified with its project when external) may be
    /// a target.
    pub fn targets_type(&self, item_type: &str) -> bool {
        self.targets.iter().any(|t| {
            t == item_type
                || split_qualified(t).is_some_and(|(p, ty)| {
                    ty == "*" && split_qualified(item_type).is_some_and(|(q, _)| q == p)
                })
        })
    }
}

/// Another tyr project this one may link into, as declared in the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalDecl {
    pub id: String,
    /// Its directory relative to this model's, when the model gives one.
    pub path: Option<String>,
    /// Where to get a copy of it, for people: tyr never opens it.
    pub url: Option<String>,
    /// The tag or commit of its own repository this project needs, when the model names one.
    pub version: Option<String>,
    /// `readonly: true`: not changed from this project, only in its own directory.
    pub readonly: bool,
}

impl Model {
    /// The definition of `kind` named `name` when the model takes it from another project
    /// (ADR 0048).
    pub fn taken(&self, kind: shared::Kind, name: &str) -> Option<&shared::Taken> {
        self.taken.iter().find(|t| t.kind == kind && t.name == name)
    }

    /// What the model takes from the external `id`, by kind, in the model's order of kinds.
    pub fn takes(&self, id: &str) -> Vec<(shared::Kind, Vec<&str>)> {
        shared::Kind::ALL
            .into_iter()
            .filter_map(|k| {
                let names: Vec<&str> = (self.taken.iter())
                    .filter(|t| t.kind == k && t.through().contains(&id))
                    .map(|t| t.name.as_str())
                    .collect();
                (!names.is_empty()).then_some((k, names))
            })
            .collect()
    }

    /// [`Model::takes`] in words: `field types verdict, feature; event sources rig-run`.
    pub fn takes_words(&self, id: &str) -> String {
        (self.takes(id).into_iter())
            .map(|(k, n)| format!("{} {}", k.words(), n.join(", ")))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The projects the definition is taken from, in words: `taken from acme/pump`.
    pub fn taken_words(&self, kind: shared::Kind, name: &str) -> Option<String> {
        self.taken(kind, name)
            .map(|t| format!("taken from {}", t.through().join(", ")))
    }

    /// What of the link types taken from the external `id` does not hold here, since rules
    /// start at item types this model does not take, one line each:
    /// `left out of verifies: hw_test → hw_req (it is not taken)`.
    pub fn left_out(&self, id: &str) -> Vec<String> {
        (self.taken.iter())
            .filter(|t| t.through().contains(&id))
            .flat_map(|t| (t.left_out.iter()).map(|l| format!("left out of {}: {l}", t.name)))
            .collect()
    }

    /// Whether this model's `externals` entry for `id` says `readonly: true`: tyr does not
    /// change that project from this one (only this model's entries count).
    pub fn readonly_external(&self, id: &str) -> bool {
        self.externals.iter().any(|e| e.id == id && e.readonly)
    }
}

/// Whether `s` is a project id: segments of lower-case letters, digits, `.`, `_` and `-`
/// (starting with a letter or digit), joined by `/`.
pub fn is_project_id(s: &str) -> bool {
    !s.is_empty()
        && s.split('/').all(|seg| {
            let mut c = seg.chars();
            c.next()
                .is_some_and(|f| f.is_ascii_lowercase() || f.is_ascii_digit())
                && c.all(|ch| {
                    ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')
                })
        })
}

/// A project id made from free text (a directory name): lower case, other characters as
/// `-`. `None` when nothing usable is left.
pub fn project_id_from(text: &str) -> Option<String> {
    let mut id = String::new();
    for ch in text.trim().chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_') {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_matches(['-', '.', '_']).to_string();
    is_project_id(&id).then_some(id)
}

#[derive(Debug, Clone)]
pub struct Model {
    /// The project's id (`id:`), by which other projects refer to it.
    pub id: Option<String>,
    /// The projects this one may link into (`externals:`).
    pub externals: Vec<ExternalDecl>,
    pub name: Option<String>,
    /// Directory holding the model file. Everything is relative to this.
    pub root: PathBuf,
    pub model_path: PathBuf,
    /// The `tyr-index.yaml` through which the project was opened, if any (ADR 0029).
    pub index: Option<PathBuf>,
    pub files: Vec<FileType>,
    pub items: Vec<ItemType>,
    pub links: Vec<LinkRule>,
    /// The version control `impact` and `log` use; `None` without one (see [`crate::vcs`]).
    pub vcs: Option<crate::vcs::VcsKind>,
    /// How the document view shows items (`layouts:`), in model order.
    pub layouts: Vec<DocLayout>,
    /// The built-in document type, [`DOC_TYPE`], with the fields `documents:` declares;
    /// its `paths` limit where required fields are checked. Not among `items`.
    pub documents: ItemType,
    /// The event source types (`event_sources:`; ADR 0044).
    pub event_sources: Vec<EventSourceType>,
    /// The event types (`events:`; ADR 0044).
    pub events: Vec<EventType>,
    /// Whether the items a `<tyr-query>` finds are written between its tags
    /// (`write_results:`, default `true`).
    pub write_results: bool,
    /// Whether each link carries its target's key between its tags (`link_text:`, default
    /// `false`; ADR 0016).
    pub link_text: bool,
    /// What `check` does with keys written as plain text (`plain_keys:`; ADR 0018); `None`:
    /// they are not looked for.
    pub plain_keys: Option<PlainKeys>,
    /// What `check` does with links between documents that lead nowhere (`broken_links:`;
    /// ADR 0067); `None`: they are not looked for.
    pub broken_links: Option<BrokenLinks>,
    /// Mentions of other tools' items shown as links (`autolinks:`; ADR 0031).
    pub autolinks: crate::autolink::Autolinks,
    /// How views show field names and fixed values (`display:`; ADR 0037).
    pub display: crate::display::Display,
    /// Whether the model sets `display.names` or `display.words`: without either,
    /// `<tyr-table>` headings stay as tyr wrote them before `display:`, and fields whose
    /// names would read alike keep them as written (ADR 0037).
    pub names_set: bool,
    /// The SHA-256 of the model file's bytes as read, in hex: which model a report used
    /// (`--stamp`).
    pub sha256: String,
    /// The definitions taken from other projects (ADR 0048), by kind and name.
    pub taken: Vec<shared::Taken>,
    /// Its enum types, named or written on an item type's field, with their `done:`.
    pub done_types: Vec<DoneType>,
    /// What the reader of the projects they come from said about them (an old version
    /// read with a project as it is now).
    pub taken_notes: Vec<String>,
    /// The model file of each project read for these definitions, with the SHA-256 of its
    /// bytes ([`Model::reads_as`]).
    pub sources: Vec<(PathBuf, String)>,
    /// The time and length its file had before it was read; `None` for one not read from
    /// its file.
    pub read_at: crate::disk::Stamp,
    /// The gaps the project knows, from the file beside its model (ADR 0065); none for a
    /// model read from a text.
    pub known_gaps: crate::known_gaps::Shared,
}

/// The SHA-256 of `bytes` in lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The model's `plain_keys:` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainKeys {
    /// `check` warns about each.
    Warn,
    /// `check` warns, and `check --fix` writes each as a reference.
    Fix,
}

/// The model's `broken_links:` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenLinks {
    /// `check` warns about each.
    Warn,
}

/// Where the document view shows an item's fields: in the left margin and at the right
/// edge of its first line, and on a line before and after its text. Each name is a field of
/// the item type or one of [`LAYOUT_PROPERTIES`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemLayout {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

impl ItemLayout {
    /// Whether any place names `n`.
    pub fn names(&self, n: &str) -> bool {
        [&self.left, &self.right, &self.before, &self.after]
            .iter()
            .any(|v| v.iter().any(|x| x == n))
    }
}

/// A named set of [`ItemLayout`]s by item type (`layouts:` in the model). A document picks
/// one with `<tyr-doc tyr-layout="…"/>`; otherwise the first whose `paths` match it applies.
#[derive(Debug, Clone)]
pub struct DocLayout {
    pub name: String,
    pub paths: Vec<String>,
    path_set: Option<GlobSet>,
    /// By item type; `"*"` for any type not listed.
    pub items: BTreeMap<String, ItemLayout>,
}

impl DocLayout {
    /// Whether this layout is the default for the project-relative `file`.
    pub fn applies_to(&self, file: &str) -> bool {
        self.path_set.as_ref().is_some_and(|set| set.is_match(file))
    }

    /// The rules for an item type: its own, else those for `"*"`.
    pub fn for_type(&self, item_type: &str) -> Option<&ItemLayout> {
        self.items.get(item_type).or_else(|| self.items.get("*"))
    }
}

/// Which layout a document uses, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutChoice {
    /// Named by the document's `<tyr-doc tyr-layout="…"/>`.
    Tag(String),
    /// The first layout whose `paths` match the document.
    Paths(String),
    /// None applies: the built-in one.
    Builtin,
}

impl LayoutChoice {
    /// The layout's name and where it comes from, for display: `sw-spec (tyr-doc)`.
    pub fn describe(&self) -> String {
        match self {
            LayoutChoice::Tag(n) => format!("{n} (tyr-doc)"),
            LayoutChoice::Paths(n) => format!("{n} (paths)"),
            LayoutChoice::Builtin => "default layout".into(),
        }
    }
}

mod changes;
pub mod describe;
pub mod done;
pub mod index;
pub mod lines;
mod raw;
pub mod shared;
mod shown;
mod starter;
pub mod trace;
mod validate;

pub use changes::model_changes;
pub use done::DoneType;
pub use starter::{STARTER_MODEL, starter_model};

/// The JSON Schema of `tyr-model.yaml`: every key with its meaning, from the doc comments of
/// the types it is read into.
pub fn file_schema() -> Value {
    let s = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<raw::RawModel>();
    serde_json::to_value(s).unwrap_or(Value::Null)
}

impl Model {
    pub fn layout(&self, name: &str) -> Option<&DocLayout> {
        self.layouts.iter().find(|l| l.name == name)
    }

    /// The layout of a document: the one its tag names (if the model has it), else the
    /// first whose paths match the file, else the built-in one.
    pub fn layout_choice(&self, file: &str, tag: Option<&str>) -> LayoutChoice {
        if let Some(t) = tag
            && self.layout(t).is_some()
        {
            return LayoutChoice::Tag(t.to_string());
        }
        match self.layouts.iter().find(|l| l.applies_to(file)) {
            Some(l) => LayoutChoice::Paths(l.name.clone()),
            None => LayoutChoice::Builtin,
        }
    }

    /// Where a document of this project shows the fields of an item type under a layout: the
    /// layout's rules for the type (or for `"*"`), else the built-in ones: the type's
    /// key field (`key`, else its first unique field) on the left, `status` on the right if
    /// it has one. `own` is the model of the item's project, which says what fields the type
    /// has: another one for an item of another project that a list shows (ADR 0070).
    pub(crate) fn item_layout(
        &self,
        choice: &LayoutChoice,
        own: &Model,
        item_type: &str,
    ) -> ItemLayout {
        let named = match choice {
            LayoutChoice::Tag(n) | LayoutChoice::Paths(n) => self.layout(n),
            LayoutChoice::Builtin => None,
        };
        if let Some(l) = named.and_then(|l| l.for_type(item_type)) {
            return l.clone();
        }
        let Some(def) = own.item_type(item_type) else {
            return ItemLayout::default();
        };
        ItemLayout {
            left: def
                .field("key")
                .or_else(|| def.fields.iter().find(|f| f.unique))
                .map(|f| vec![f.name.clone()])
                .unwrap_or_default(),
            right: def
                .field("status")
                .map(|f| vec![f.name.clone()])
                .unwrap_or_default(),
            ..ItemLayout::default()
        }
    }

    /// Walk up from `start` to the model file of the project tyr opens there: the first
    /// directory's model file, or the one its `tyr-index.yaml` names ([`index::locate`]).
    pub fn find(start: &Path) -> Result<PathBuf> {
        Ok(index::locate(start)?.model_file)
    }

    /// Walk up from `start` to the first model file, not following an index: the project
    /// a directory belongs to by its place.
    pub fn find_file(start: &Path) -> Result<PathBuf> {
        let mut dir = Some(start);
        while let Some(d) = dir {
            if let Some(m) = index::model_in(d)? {
                return Ok(m);
            }
            dir = d.parent();
        }
        bail!(Model, "no {} above {}", MODEL_NAMES[0], start.display())
    }

    /// Load the project tyr opens from `start` ([`Model::find`]), remembering the index
    /// that named it.
    pub fn discover(start: &Path) -> Result<Model> {
        Model::load_found(index::locate(start)?)
    }

    /// [`Model::find`] for a caller that drops the error: without looking below for
    /// projects to name ([`index::locate_plain`]).
    pub fn find_plain(start: &Path) -> Result<PathBuf> {
        Ok(index::locate_plain(start)?.model_file)
    }

    /// [`Model::discover`] for a caller that drops the error ([`Model::find_plain`]).
    pub fn discover_plain(start: &Path) -> Result<Model> {
        Model::load_found(index::locate_plain(start)?)
    }

    fn load_found(found: index::Found) -> Result<Model> {
        let locations = crate::resolver::default_locations();
        Model::load_found_with(found, &locations, &shared::Texts::default())
    }

    /// The model `found`, with the projects it takes definitions from found through
    /// `locations` instead of this process's (ADR 0048), the model files through `texts`.
    pub(crate) fn load_found_with(
        found: index::Found,
        locations: &crate::resolver::Locations,
        texts: &shared::Texts,
    ) -> Result<Model> {
        let mut model = Model::load_with(&found.model_file, locations, texts)?;
        model.index = found.via_index;
        Ok(model)
    }

    /// The model in `text` as version `rev` of `vcs` has it: the projects it takes
    /// definitions from read at that revision when they are in the same repository, as
    /// they are now otherwise (ADR 0048).
    pub fn from_str_at(
        text: &str,
        root: &Path,
        model_path: &Path,
        vcs: &dyn crate::vcs::Vcs,
        rev: &str,
    ) -> Result<Model> {
        Model::from_str_in(text, root, model_path, &shared::Repositories::new(vcs), rev)
    }

    /// [`Model::from_str_at`], for a caller that reads several versions: the repositories
    /// of the projects taken from are opened once.
    pub fn from_str_in(
        text: &str,
        root: &Path,
        model_path: &Path,
        repositories: &shared::Repositories,
        rev: &str,
    ) -> Result<Model> {
        let sources = shared::AtRevision::new(repositories, rev);
        Model::from_str_with(text, root, model_path, &sources)
    }

    pub fn load(model_path: &Path) -> Result<Model> {
        let locations = crate::resolver::default_locations();
        Model::load_with(model_path, &locations, &shared::Texts::default())
    }

    /// [`Model::load`], with the projects it takes definitions from found through
    /// `locations` (ADR 0048), the model files through `texts`.
    pub fn load_with(
        model_path: &Path,
        locations: &crate::resolver::Locations,
        texts: &shared::Texts,
    ) -> Result<Model> {
        let text = (texts.read(model_path))
            .with_context(|| format!("cannot read {}", model_path.display()))?;
        let root = model_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let sources = shared::Live {
            locations: locations.clone(),
            texts: texts.clone(),
        };
        let mut model = Model::from_str_with(&text, &root, model_path, &sources).map_err(|e| {
            // Named by its path, where it can be opened.
            let path = model_path.display().to_string();
            if let Some(said) = crate::scan::yaml_conflict::told(&path, &text) {
                return crate::err!(Model, "{said}{}", crate::scan::yaml_conflict::AGAIN);
            }
            // Without a project it takes from, the model may well be right.
            match e.missing.is_empty() {
                true => e.context(format!("invalid model {}", model_path.display())),
                false => e,
            }
        })?;
        model.read_at = texts.stamp(model_path);
        model.known_gaps =
            crate::known_gaps::KnownGaps::load(&model.root, model.id.as_deref()).into();
        Ok(model)
    }

    /// Whether its file holds now what it was read from, by its text and not its time.
    pub fn holds_as_read(&self) -> bool {
        crate::store::read_string(&self.model_path)
            .is_ok_and(|t| sha256_hex(t.as_bytes()) == self.sha256)
    }

    /// Whether this model was read from the same files holding the same as `other`: its own
    /// and those of the projects it takes definitions from, and the list of known gaps. It
    /// then says the same.
    pub fn reads_as(&self, other: &Model) -> bool {
        self.model_path == other.model_path
            && self.index == other.index
            && self.sha256 == other.sha256
            && self.sources == other.sources
            && self.known_gaps.sha256 == other.known_gaps.sha256
    }

    pub fn item_type(&self, name: &str) -> Option<&ItemType> {
        self.items.iter().find(|i| i.name == name)
    }

    /// The event type `name` (ADR 0044).
    pub fn event_type(&self, name: &str) -> Option<&EventType> {
        self.events.iter().find(|e| e.name == name)
    }

    /// The event source type `name` (ADR 0044).
    pub fn event_source(&self, name: &str) -> Option<&EventSourceType> {
        self.event_sources.iter().find(|e| e.name == name)
    }

    pub fn file_type(&self, name: &str) -> Option<&FileType> {
        self.files.iter().find(|f| f.name == name)
    }

    /// File types that at least one item type may live in.
    pub fn scanned_file_types(&self) -> Vec<&FileType> {
        let any = self.items.iter().any(|i| i.files.is_empty());
        self.files
            .iter()
            .filter(|f| any || self.items.iter().any(|i| i.files.contains(&f.name)))
            .collect()
    }

    /// The file type for a path, judged by its extension.
    pub fn file_type_for(&self, path: &Path) -> Option<&FileType> {
        let ext = format!(".{}", path.extension()?.to_str()?.to_lowercase());
        // Prefer file types that items actually use, so an override wins over a built-in.
        let scanned = self.scanned_file_types();
        scanned
            .into_iter()
            .chain(self.files.iter())
            .find(|f| f.extensions.contains(&ext))
    }

    /// Whether tyr writes the results of queries and tables in `file` (project-relative):
    /// its file type's `write_results`, else the model's.
    pub fn writes_results(&self, file: &str) -> bool {
        self.file_type_for(Path::new(file))
            .and_then(|f| f.write_results)
            .unwrap_or(self.write_results)
    }

    /// Distinct link names, in model order.
    pub fn link_names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for l in &self.links {
            if !out.contains(&l.name.as_str()) {
                out.push(&l.name);
            }
        }
        out
    }

    pub fn has_link(&self, name: &str) -> bool {
        self.links.iter().any(|l| l.name == name)
    }

    pub fn link_rule(&self, name: &str, from: &str, to: &str) -> Option<&LinkRule> {
        self.links
            .iter()
            .find(|l| l.name == name && l.allows_from(from) && l.allows_to(to))
    }

    /// Whether links named `link_type` are reviewed (`review: true` on a rule of that name).
    pub fn reviewed_type(&self, link_type: &str) -> bool {
        self.links.iter().any(|l| l.review && l.name == link_type)
    }

    /// The names of the reviewed link types, in model order; empty when the project does
    /// not use reviews.
    pub fn reviewed_types(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for l in self.links.iter().filter(|l| l.review) {
            if !out.contains(&l.name.as_str()) {
                out.push(&l.name);
            }
        }
        out
    }

    /// Link names the model allows between two item types.
    pub fn links_between(&self, from: &str, to: &str) -> Vec<&str> {
        self.link_names()
            .into_iter()
            .filter(|n| self.link_rule(n, from, to).is_some())
            .collect()
    }

    /// What an item of type `from` may link to, for a message when nothing fits:
    /// `satisfies → stk_req`, `relates → any type of this project`, one per rule.
    pub fn links_from(&self, from: &str) -> Vec<String> {
        self.links
            .iter()
            .filter(|r| r.allows_from(from))
            .map(|r| {
                let to = if r.to.is_empty() {
                    "any type of this project".to_string()
                } else {
                    r.to.join(" or ")
                };
                format!("{} → {to}", r.name)
            })
            .collect()
    }

    /// What a message adds when no link type fits an item of type `from`:
    /// `; sys_req may link: satisfies → stk_req`.
    pub fn links_from_text(&self, from: &str) -> String {
        match self.links_from(from).as_slice() {
            [] => format!("; {from} may not link to anything"),
            all => format!("; {from} may link: {}", all.join(", ")),
        }
    }

    /// The link type to use between two item types when none is given: the only allowed one,
    /// or else the only one whose rule names one of the two types (a catch-all rule such as
    /// `relates` from anything to anything does not compete with specific rules).
    pub fn default_link(&self, from: &str, to: &str) -> Result<String, Vec<&str>> {
        let allowed = self.links_between(from, to);
        if allowed.len() == 1 {
            return Ok(allowed[0].to_string());
        }
        let specific: Vec<&str> = allowed
            .iter()
            .copied()
            .filter(|n| {
                self.links.iter().any(|l| {
                    l.name == *n
                        && l.allows_from(from)
                        && l.allows_to(to)
                        && (!l.from.is_empty() || !l.to.is_empty())
                })
            })
            .collect();
        if specific.len() == 1 {
            return Ok(specific[0].to_string());
        }
        Err(allowed)
    }

    /// Direction of a link, falling back to the first rule of that name.
    pub fn direction(&self, name: &str, from: &str, to: &str) -> Direction {
        self.link_rule(name, from, to)
            .or_else(|| self.links.iter().find(|l| l.name == name))
            .map(|l| l.direction)
            .unwrap_or(Direction::Up)
    }

    /// Path relative to the root, with `/` separators on every platform.
    pub fn rel_path(&self, path: &Path) -> String {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        slashed(rel)
    }
}

/// The relative path `rel` with `/` between its parts, on Windows too.
pub(crate) fn slashed(rel: &Path) -> String {
    (rel.components())
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Result<Model> {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
    }

    /// <tyr-item id="e2b7c4a9-3f1d-4c68-a05e-9d8b6f2e1c47" type="unittest">
    /// `text` and `markdown` fields keep a value's line breaks, without trailing space,
    /// blank lines at the ends or shared indentation; the model refuses one that is unique,
    /// a document's, or placed in a layout's margin.
    /// <tyr-link type="verifies" target="facde0d9-ebe5-428a-b4e6-bf24f666afb5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fields_of_several_lines() {
        let m = load(concat!(
            "items:\n  - name: a\n    fields:\n",
            "      - {name: why, type: markdown}\n",
            "      - {name: notes, type: text}\n",
            "layouts:\n  - name: x\n    items:\n      a: {after: [why, notes]}\n",
        ))
        .unwrap();
        let t = m.item_type("a").unwrap();
        let why = t.field("why").unwrap();
        assert_eq!(why.kind.describe(), "markdown (several lines)");
        assert_eq!(
            why.parse("\r\n\n    first   \r\n\n\n      - indented\n    last\n\n")
                .unwrap(),
            serde_json::json!("first\n\n  - indented\nlast")
        );
        assert_eq!(
            why.apply(FieldOp::Set, None, "  \n \n").unwrap(),
            None,
            "a value of blank lines removes the field"
        );
        assert_eq!(
            t.field("notes").unwrap().kind.describe(),
            "text (several lines)"
        );

        let err = |text: &str| load(text).unwrap_err().to_string();
        let e = err(
            "items:\n  - name: a\n    fields:\n      - {name: why, type: text, unique: true}\n",
        );
        assert!(
            e.contains("a text field holds several lines; it cannot be unique"),
            "{e}"
        );
        let e =
            err("items:\n  - name: a\ndocuments:\n  fields:\n    - {name: why, type: markdown}\n");
        assert!(
            e.contains("documents field 'why': a document's fields are attributes"),
            "{e}"
        );
        let e = err(concat!(
            "items:\n  - name: a\n    fields:\n      - {name: why, type: markdown}\n",
            "layouts:\n  - name: x\n    items:\n      a: {right: [why]}\n",
        ));
        assert!(
            e.contains("right: 'why' holds several lines: place it before or after the text"),
            "{e}"
        );
    }

    /// <tyr-item id="f8bbafdb-c634-4b7b-9a89-b0b729c31f65" type="unittest">
    /// Layouts: an unknown item type, a field no type has for `"*"`, a bad glob and a name
    /// used twice are refused; the built-in id, type, file and line are accepted as fields
    /// are, and found in any place; paths pick the first matching layout.
    /// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
    /// </tyr-item>
    #[test]
    fn layouts() {
        let base = "items:\n  - name: a\n    fields:\n      - {name: k, type: string}\n";
        let err = |l: &str| {
            load(&format!("{base}layouts:\n{l}"))
                .unwrap_err()
                .to_string()
        };
        assert!(
            err("  - name: x\n    items:\n      b: {left: [k]}\n")
                .contains("layouts 'x': unknown item type 'b'")
        );
        assert!(
            err("  - name: x\n    items:\n      \"*\": {after: [z]}\n")
                .contains("'z' is not a field of any item type")
        );
        assert!(err("  - name: x\n    paths: ['a[']\n").contains("invalid path glob"));
        assert!(err("  - name: x\n  - name: x\n").contains("layouts 'x': defined twice"));
        assert!(err("  - name: x\n    items:\n      a: {middle: [k]}\n").contains("middle"));
        assert!(
            err("  - name: x\n    items:\n      a: {left: [nope]}\n")
                .contains("'nope' is not a field of 'a' (nor one of key, id, type, file, line)")
        );
        let m = load(&format!(
            "{base}layouts:\n  - name: x\n    items:\n      a: {{before: [id, type], left: [file, line]}}\n      \"*\": {{after: [id]}}\n"
        ))
        .unwrap();
        let a = m.item_layout(&LayoutChoice::Tag("x".into()), &m, "a");
        assert_eq!(a.before, ["id", "type"]);
        assert!(a.names("id") && a.names("line") && !a.names("k"));
        let m = load(&format!(
            "{base}layouts:\n  - name: x\n    paths: [docs/**]\n  - name: y\n    paths: ['**']\n"
        ))
        .unwrap();
        assert_eq!(
            m.layout_choice("docs/a.md", None),
            LayoutChoice::Paths("x".into())
        );
        assert_eq!(
            m.layout_choice("b.md", None),
            LayoutChoice::Paths("y".into())
        );
        assert_eq!(
            m.layout_choice("b.md", Some("x")),
            LayoutChoice::Tag("x".into())
        );
        assert_eq!(
            m.layout_choice("b.md", Some("nope")),
            LayoutChoice::Paths("y".into())
        );
    }

    /// <tyr-item id="6b0f3e9a-2c5d-4a7e-9f1b-8d4c2e6a0f93" type="unittest">
    /// Link rules of one name that disagree on `review` are refused, naming the link; rules
    /// of one name that agree are accepted.
    /// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rules_of_one_name_agree_on_review() {
        let base = "items:\n  - name: a\n  - name: b\n  - name: c\nlinks:\n";
        let load = |links: &str| {
            Model::from_str(
                &format!("{base}{links}"),
                Path::new("/proj"),
                Path::new("/proj/tyr-model.yaml"),
            )
        };
        let e = load("  - {name: refines, from: a, to: b, review: true}\n  - {name: refines, from: b, to: c}\n")
            .err()
            .unwrap()
            .message;
        assert!(
            e.contains("links 'refines': its rules disagree on `review`"),
            "{e}"
        );
        assert!(load("  - {name: refines, from: a, to: b, review: true}\n  - {name: refines, from: b, to: c, review: true}\n").is_ok());
    }

    /// <tyr-item id="8e2d5c1a-4b7f-4d9e-a3c6-1f0b9e8d7a52" type="unittest">
    /// Model validation reports every problem in one run, and leaves out the errors that
    /// only say a broken item type is unknown.
    /// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_model_problem_at_once() {
        let text = "items:
  - name: a
    files: [nope]
  - name: b
    fields: [{name: k, type: wat}]
links:
  - {name: x, from: a, to: b}
  - {name: y, from: c, to: b}
vcs: svn
";
        let e = Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
            .err()
            .unwrap()
            .message;
        assert!(e.starts_with("4 problems:"), "{e}");
        for want in [
            "unknown file type 'nope'",
            "unknown type 'wat'",
            "unknown item type 'c'",
            "vcs:",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        assert!(!e.contains("unknown item type 'a'"), "{e}");
    }

    /// <tyr-item id="c38d8407-ef56-4b1f-b4f3-e55d45cbca98" type="unittest">
    /// The JSON Schema of the model file describes every key of every object, covers the
    /// keys the loader accepts (a key it lacks is refused by the loader too), and documents
    /// external item types and key numbering.
    /// <tyr-link type="verifies" target="c8780942-eb32-4a32-92d7-b1e92b21a086"></tyr-link>
    /// </tyr-item>
    #[test]
    fn file_schema_describes_every_key() {
        let schema = file_schema();
        let mut objects = vec![("model".to_string(), schema.clone())];
        for (name, def) in schema["$defs"].as_object().unwrap() {
            objects.push((name.clone(), def.clone()));
        }
        let mut keys = 0;
        for (name, obj) in &objects {
            let Some(props) = obj["properties"].as_object() else {
                continue;
            };
            assert_eq!(obj["additionalProperties"], false, "{name}");
            for (key, p) in props {
                let d = p["description"].as_str().unwrap_or_default();
                assert!(!d.is_empty(), "{name}.{key} has no description");
                keys += 1;
            }
        }
        assert!(keys > 50, "{keys}");
        let all = schema.to_string();
        for needle in [
            "<project id>:<type>",
            "SW-BRK-#",
            "require_incoming",
            "review",
        ] {
            assert!(all.contains(needle), "{needle}");
        }
        // Every top-level key of the schema loads, and one it lacks does not.
        for key in schema["properties"].as_object().unwrap().keys() {
            let text = match key.as_str() {
                "id" => "id: a/b\n".to_string(),
                "vcs" => "vcs: none\n".to_string(),
                "name" | "description" | "author" => format!("{key}: x\n"),
                "version" => "version: 1\n".to_string(),
                "write_results" => "write_results: false\n".to_string(),
                "link_text" => "link_text: true\n".to_string(),
                "plain_keys" => "plain_keys: warn\n".to_string(),
                "broken_links" => "broken_links: warn\n".to_string(),
                "line_width" => "line_width: 80\n".to_string(),
                "documents" => "documents: {fields: []}\n".to_string(),
                "display" => "display: {names: title}\n".to_string(),
                "items" => String::new(),
                other => format!("{other}: []\n"),
            };
            let text = format!("{text}items:\n  - name: x\n");
            load(&text).unwrap_or_else(|e| panic!("{key}: {e}"));
        }
        assert!(load("frobnicate: 1\nitems:\n  - name: x\n").is_err());
    }

    /// <tyr-item id="dfaf4cdd-b44c-4628-8802-ba2d24261903" type="unittest">
    /// The starter model written by `tyr init` loads; `required_words` is validated.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
    /// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn starter_model_is_valid() {
        let m = load(STARTER_MODEL).unwrap();
        assert_eq!(m.items.len(), 3);
        assert_eq!(m.links_between("sw_req", "sys_req"), vec!["refines"]);
        assert!(m.links_between("sys_req", "sw_req").is_empty());
        assert!(m.item_type("sw_req").unwrap().field("key").unwrap().unique);
        assert_eq!(
            m.item_type("sw_req").unwrap().required_words,
            ["shall", "should", "must"]
        );
        let e = load("items:\n  - name: a\n    required_words: []\n").unwrap_err();
        assert!(e.to_string().contains("give at least one word"), "{e}");
        let e = load("items:\n  - name: a\n    required_words: [shall not]\n").unwrap_err();
        assert!(e.to_string().contains("not a single word"), "{e}");
    }

    /// <tyr-item id="9c101e15-2688-4bbb-ac05-bbbf35519984" type="unittest">
    /// The wording rules load, forbidden phrases kept as written, and the model refuses empty
    /// lists, an entry without a word,
    /// and `one_requirement` without `required_words`; the starter lists forbidden words.
    /// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wording_rules_load() {
        let m = load(STARTER_MODEL).unwrap();
        assert!(
            m.item_type("sys_req")
                .unwrap()
                .forbidden_words
                .contains(&"easily".into())
        );
        let m = load(concat!(
            "items:\n  - name: a\n    required_words: [shall]\n",
            "    forbidden_words: [Easily, \"as  appropriate\", user-friendly]\n",
            "    required_paragraphs: [\" Acceptance: \"]\n    one_requirement: true\n",
        ))
        .unwrap();
        let a = m.item_type("a").unwrap();
        assert_eq!(
            a.forbidden_words,
            ["Easily", "as  appropriate", "user-friendly"]
        );
        assert_eq!(a.required_paragraphs, ["Acceptance:"]);
        assert!(a.one_requirement);
        for (yaml, says) in [
            ("forbidden_words: []", "give at least one word"),
            ("forbidden_words: [\"...\"]", "has no word in it"),
            ("required_paragraphs: []", "give at least one start"),
            ("required_paragraphs: [\" \"]", "is not the start of a line"),
            (
                "one_requirement: true",
                "one_requirement needs required_words",
            ),
        ] {
            let e = load(&format!("items:\n  - name: a\n    {yaml}\n")).unwrap_err();
            assert!(e.to_string().contains(says), "{yaml}: {e}");
        }
    }

    /// <tyr-item id="dff09428-2880-4a3f-97f8-db6be96bbef8" type="unittest">
    /// Built-in file types exist and a model entry overrides or extends them; an extension
    /// a new file type declares is taken from the built-in that had it.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn builtin_files_and_override() {
        let m = load(
            "files:\n  - name: cpp\n    syntax: cpp\n    extensions: [cu, .CC]\nitems:\n  - name: a\n",
        )
        .unwrap();
        assert_eq!(m.file_type("cpp").unwrap().extensions, vec![".cu", ".cc"]);
        assert_eq!(
            m.file_type_for(Path::new("x/y.MD")).unwrap().name,
            "markdown"
        );
        assert!(m.file_type_for(Path::new("x/y.cpp")).is_none());

        // An extension a new file type declares is taken from the built-in that had it.
        let m = load(
            "files:\n  - name: myinl\n    syntax: py\n    extensions: [.inl]\nitems:\n  - name: a\n",
        )
        .unwrap();
        assert_eq!(m.file_type_for(Path::new("y.inl")).unwrap().name, "myinl");
        assert_eq!(m.file_type_for(Path::new("y.ipp")).unwrap().name, "cpp");
    }

    /// <tyr-item id="bda9e5db-0c83-4b5d-83ce-06d340d42550" type="unittest">
    /// A file type sets the comment style of new items with `comment:`; it must be one of
    /// the format's styles, and documents have none.
    /// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"></tyr-link>
    /// </tyr-item>
    #[test]
    fn comment_style_setting() {
        let m = load("files:\n  - name: rust\n    comment: '///'\nitems:\n  - name: a\n").unwrap();
        let ft = m.file_type("rust").unwrap();
        assert_eq!(ft.comment.as_ref().unwrap().name(), "///");
        assert_eq!(ft.extensions, vec![".rs"]);
        let names: Vec<String> = ft
            .format
            .comment_styles()
            .iter()
            .map(|s| s.name().to_string())
            .collect();
        assert_eq!(names, ["//", "///", "//!", "/*", "/**", "/*!"]);
        assert!(m.file_type("cpp").unwrap().comment.is_none());

        let m = load(
            "files:\n  - name: css\n    extensions: [css]\n    comments: {block: [[\"/*\", \"*/\"]]}\n    comment: '/*'\nitems:\n  - name: a\n",
        )
        .unwrap();
        assert!(matches!(
            m.file_type("css").unwrap().comment,
            Some(CommentStyle::Block { star: true, .. })
        ));

        let e = load("files:\n  - name: py\n    comment: '//'\nitems:\n  - name: a\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("unknown comment style '//' (expected one of: #)"),
            "{e}"
        );
        let e = load("files:\n  - name: markdown\n    comment: '#'\nitems:\n  - name: a\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("only applies to comment formats"), "{e}");
    }

    /// <tyr-item id="0d26772d-bfbd-4494-a486-3951107a04fe" type="unittest">
    /// `title:` takes titles from a regex or a field; the item type's setting wins over the
    /// file type's, a source that finds nothing falls back to the format, and mistakes are
    /// model errors.
    /// <tyr-link type="verifies" target="b9200e18-02dc-49a5-954d-1a727beb29ca"></tyr-link>
    /// </tyr-item>
    #[test]
    fn title_sources() {
        let m = load(
            "files:\n  - name: markdown\n    title: {regex: '^Summary:\\s*(?P<title>.+)$'}\nitems:\n  - name: req\n    fields:\n      - {name: name, type: string}\n  - name: hazard\n    title: {field: name}\n    fields:\n      - {name: name, type: string}\n  - name: t\n    files: [rust]\n    title: {regex: '@brief (.+)'}\n",
        )
        .unwrap();
        let d = tempfile::tempdir().unwrap();
        let titles = |file: &str, text: &str| -> Vec<String> {
            let path = d.path().join(file);
            crate::scan::scan_text(&m, &path, file, text)
                .unwrap()
                .items
                .iter()
                .map(|i| i.title.clone())
                .collect()
        };
        let md = "<tyr-item id=\"a\" type=\"req\" name=\"N\">\n\n# Heading\n\nSummary:  The  summary\n\n</tyr-item>\n\
                  <tyr-item id=\"b\" type=\"req\">\n\n# Heading\n\n</tyr-item>\n\
                  <tyr-item id=\"c\" type=\"hazard\" name=\"Brake fails\">\n\nSummary: s\n\n</tyr-item>\n\
                  <tyr-item id=\"d\" type=\"hazard\">\n\n# Fallback\n\n</tyr-item>\n";
        assert_eq!(
            titles("r.md", md),
            ["The summary", "Heading", "Brake fails", "Fallback"]
        );
        let rs =
            "/// <tyr-item id=\"e\" type=\"t\">\n/// Runs. @brief Brief title\n/// </tyr-item>\n";
        assert_eq!(titles("t.rs", rs), ["Brief title"]);

        let err = |yaml: &str| load(yaml).unwrap_err().to_string();
        let e = err("items:\n  - name: a\n    title: {regex: '('}\n");
        assert!(e.contains("title: invalid regex"), "{e}");
        let e = err("items:\n  - name: a\n    title: {regex: 'no group'}\n");
        assert!(e.contains("needs a group"), "{e}");
        let e = err("items:\n  - name: a\n    title: {field: x}\n");
        assert!(e.contains("unknown field 'x'"), "{e}");
        let e = err("files:\n  - name: rust\n    title: {field: x}\nitems:\n  - name: a\n");
        assert!(e.contains("only allowed on item types"), "{e}");
        let e = err("items:\n  - name: a\n    title: {}\n");
        assert!(e.contains("either 'regex' or 'field'"), "{e}");
    }

    /// <tyr-item id="f7192825-c3a5-4c55-9377-b523c3be7d7e" type="unittest">
    /// A model declares comment formats with `comments:`; mistakes are model errors.
    /// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"></tyr-link>
    /// </tyr-item>
    #[test]
    fn declared_comment_formats() {
        let m = load(
            "files:\n  - name: vhdl\n    extensions: [vhd]\n    comments: {line: [\"--\"], block: [[\"/*\", \"*/\"]], strings: ['\"', '\"\"\"']}\nitems:\n  - name: a\n",
        )
        .unwrap();
        let ft = m.file_type_for(Path::new("a.VHD")).unwrap();
        assert_eq!(ft.format.name(), "vhdl");
        assert_eq!(ft.layout().comment.unwrap().name(), "--");
        let spec = ft.format.comments().unwrap();
        assert_eq!(spec.strings.len(), 2);
        assert!(spec.block[0].star_continuation);
        let v = ft.format.views("x := \"-- <no>\"; -- <yes>\n");
        assert!(v.scan.contains("<yes>") && !v.scan.contains("<no>"));

        let err = |files: &str| {
            load(&format!("files:\n  - {files}\nitems:\n  - name: a\n"))
                .unwrap_err()
                .to_string()
        };
        assert!(
            err("{name: x, extensions: [.x], syntax: py, comments: {line: ['#']}}")
                .contains("not both")
        );
        assert!(err("{name: x, extensions: [.x], comments: {}}").contains("'line' and/or 'block'"));
        assert!(err("{name: x, extensions: [.x], comments: {line: ['']}}").contains("empty"));
        assert!(
            err("{name: x, extensions: [.x], comments: {line: ['#'], strings: [ab]}}")
                .contains("quote")
        );
        assert!(
            err("{name: x, extensions: [.x], comments: {line: ['#'], nope: 1}}").contains("nope")
        );
        let e = err("{name: x, extensions: [.x], syntax: cobol}");
        assert!(
            e.contains("unknown syntax 'cobol'") && e.contains("lua"),
            "{e}"
        );
        // Aliases and the new built-ins resolve.
        let m =
            load("files:\n  - {name: x, extensions: [.x], syntax: python}\nitems:\n  - name: a\n")
                .unwrap();
        assert_eq!(m.file_type("x").unwrap().format.name(), "py");
        assert_eq!(m.file_type("go").unwrap().extensions, vec![".go"]);
    }

    /// <tyr-item id="0a77d69d-daf8-4794-9d80-1e93f0286c1c" type="unittest">
    /// Field values are parsed and validated per kind: ranges, enums (exactly, letter case
    /// included, naming the value meant), patterns, and links written as title <url>,
    /// [title](url) or the address alone, http and https only.
    /// <tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"></tyr-link>
    /// <tyr-link type="verifies" target="d9b4400a-fca1-413a-ac37-9f2eb8d19554"></tyr-link>
    /// </tyr-item>
    #[test]
    fn field_kinds() {
        let m = load(
            r#"
field_types:
  - {name: key, type: pattern, regex: 'REQ-[A-Z]+-\d+'}
items:
  - name: a
    fields:
      - {name: k, type: key}
      - {name: n, type: {type: int, min: 1, max: 5}}
      - {name: f, type: float}
      - {name: b, type: bool}
      - {name: e, type: {type: enum, values: [x, y]}}
      - {name: n2, type: {type: enum, values: [1, 2, no]}}
      - {name: u, type: url}
      - {name: u2, type: {type: url}}
"#,
        )
        .unwrap();
        let it = m.item_type("a").unwrap();
        let p = |f: &str, v: &str| it.field(f).unwrap().kind.parse(v);
        assert!(p("k", "REQ-ABCD-10").is_ok());
        assert!(p("k", "REQ-10").is_err());
        assert!(p("k", "ABCD-10").is_err());
        assert!(p("k", "xREQ-ABCD-10").is_err());
        assert_eq!(p("n", "3").unwrap(), json!(3));
        assert!(p("n", "6").is_err());
        assert!(p("n", "x").is_err());
        assert_eq!(p("f", "1.5").unwrap(), json!(1.5));
        assert_eq!(p("b", "true").unwrap(), json!(true));
        assert!(p("b", "yes").is_err());
        assert!(p("e", "y").is_ok());
        assert!(p("e", "z").is_err());
        // Compared exactly, letter case included; the hint names the value meant.
        assert_eq!(
            p("e", "Y").unwrap_err(),
            "'Y' is not one of the allowed values: x, y; did you mean 'y'?"
        );
        assert!(p("n2", "2").is_ok());
        assert!(p("n2", "no").is_ok());

        // Links: title <url>, a Markdown link, <url> or a bare address; http(s) only.
        let iso = json!({"title": "ISO 26262", "url": "https://en.wikipedia.org/wiki/ISO_26262"});
        assert_eq!(
            p("u", "ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262>").unwrap(),
            iso
        );
        assert_eq!(
            p(
                "u2",
                " [ISO 26262](https://en.wikipedia.org/wiki/ISO_26262) "
            )
            .unwrap(),
            iso
        );
        let bare = json!({"title": "http://x.org/a?b=1#c", "url": "http://x.org/a?b=1#c"});
        assert_eq!(p("u", "http://x.org/a?b=1#c").unwrap(), bare);
        assert_eq!(p("u", "<http://x.org/a?b=1#c>").unwrap(), bare);
        for bad in [
            "see ISO 26262",
            "www.iso.org",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "x <ftp://host/file>",
            "https://",
            "https://exa mple.com",
            "intro [ISO](https://iso.org) more",
            "[ISO](https://iso.org) more",
            "[ISO](not a url)",
        ] {
            let e = p("u", bad).unwrap_err();
            assert!(e.contains("is not a link"), "{bad}: {e}");
        }
        // The text form is the written form; the model describes the type as url.
        let link = WebLink::from_json(&iso).unwrap();
        assert_eq!(
            link.text(),
            "ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262>"
        );
        assert_eq!(crate::graph::value_text(&bare), "http://x.org/a?b=1#c");
        assert_eq!(
            it.field("u").unwrap().kind.to_json(),
            json!({"type": "url"})
        );
        assert!(it.field("u").unwrap().kind.describe().starts_with("url"));
        // A field type of its own cannot be called url.
        let e =
            load("field_types:\n  - {name: url, type: string}\nitems:\n  - name: a\n").unwrap_err();
        assert!(e.to_string().contains("built-in type name"), "{e}");
    }

    /// <tyr-item id="3f59caaf-8a5c-4d4e-927d-f125eef4601b" type="unittest">
    /// A field type named as one of the nine built-in ones is refused, each by name, and all
    /// that a field may name without a definition, or that needs parameters, are among them.
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
    /// </tyr-item>
    #[test]
    fn built_in_field_types_keep_their_names() {
        let names = [
            "string", "int", "float", "bool", "url", "text", "markdown", "enum", "pattern",
        ];
        assert_eq!(shared::BUILT_IN, names);
        for name in names {
            let own = format!(
                "field_types:\n  - {{name: {name}, type: enum, values: [a]}}\nitems:\n  - name: a\n"
            );
            let e = load(&own).unwrap_err().to_string();
            assert!(
                e.contains(&format!("field_types: '{name}' is a built-in type name")),
                "{name}: {e}"
            );
            let used = format!("items:\n  - name: a\n    fields: [{{name: f, type: {name}}}]\n");
            match load(&used) {
                Ok(_) => {}
                Err(e) => assert!(e.to_string().contains("needs parameters"), "{name}: {e}"),
            }
        }
        load("field_types:\n  - {name: texts, type: string}\nitems:\n  - name: a\n").unwrap();
    }

    /// <tyr-item id="e5a9d440-6668-46ab-aa6b-3aa90c827aa6" type="unittest">
    /// Link rules name item types of a listed external project as targets, one type or
    /// any; a rule without targets allows only this project's types; an unlisted project
    /// and an external type as source are rejected.
    /// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_rules_with_external_types() {
        let head =
            "id: a\nexternals: [{id: org/b}, {id: c}]\nitems:\n  - name: req\n  - name: test\n";
        let m = load(&format!(
            "{head}links:\n  - {{name: satisfies, from: req, to: ['org/b:cus_req', req]}}\n  - {{name: uses, to: 'c:*'}}\n  - {{name: relates}}\n"
        ))
        .unwrap();
        assert_eq!(qualified("org/b", "cus_req"), "org/b:cus_req");
        assert_eq!(split_qualified("org/b:cus_req"), Some(("org/b", "cus_req")));
        assert_eq!(split_qualified("req"), None);
        let allowed = |from: &str, to: &str| m.links_between(from, to);
        assert_eq!(allowed("req", "org/b:cus_req"), ["satisfies"]);
        assert_eq!(allowed("req", "req"), ["satisfies", "relates"]);
        assert!(allowed("req", "org/b:other").is_empty());
        assert!(allowed("test", "org/b:cus_req").is_empty());
        assert_eq!(allowed("test", "c:anything"), ["uses"]);
        // `relates` has no targets: any type of this project, none of another.
        assert!(!m.links[2].allows_to("c:x") && m.links[2].allows_to("test"));
        assert_eq!(m.links[0].external_projects(), ["org/b"]);
        assert_eq!(m.default_link("req", "org/b:cus_req").unwrap(), "satisfies");
        assert_eq!(
            m.direction("satisfies", "req", "org/b:cus_req"),
            Direction::Up
        );

        let bad = |links: &str, want: &str| {
            let e = load(&format!("{head}links:\n{links}"))
                .unwrap_err()
                .to_string();
            assert!(e.contains(want), "{e}");
        };
        bad(
            "  - {name: l, to: 'zz:req'}\n",
            "'zz' is not listed under externals",
        );
        bad(
            "  - {name: l, from: 'org/b:cus_req'}\n",
            "takes its own item types only",
        );
        bad(
            "  - {name: l, to: 'org/b:not a name'}\n",
            "is not an item type name",
        );
        bad("  - {name: l, to: nope}\n", "unknown item type 'nope'");
    }

    /// <tyr-item id="b274ea28-7e81-4368-87e3-c3da071f4078" type="unittest">
    /// `id` and `externals`: read and shown, `readonly`, `url` and `version` too; invalid or repeated ids, the
    /// project itself as an external, externals without an own id and a `readonly` that is
    /// no boolean are rejected; the starter model proposes the directory's name.
    /// <tyr-link type="verifies" target="dc40fe3d-50aa-4978-bd26-0b6c7328ad53"></tyr-link>
    /// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn project_id_and_externals() {
        let m = load("items:\n  - name: a\n").unwrap();
        assert_eq!((m.id.as_deref(), m.externals.len()), (None, 0));
        let m = load(
            "id: org/prod\nexternals:\n  - id: org/cust-reqs\n    path: ../cust\n    url: https://example.com/cust.git\n    version: v2.0\n  - {id: other.one, readonly: true}\nitems:\n  - name: a\n",
        )
        .unwrap();
        assert_eq!(m.id.as_deref(), Some("org/prod"));
        assert_eq!(
            m.externals,
            [
                ExternalDecl {
                    id: "org/cust-reqs".into(),
                    path: Some("../cust".into()),
                    url: Some("https://example.com/cust.git".into()),
                    version: Some("v2.0".into()),
                    readonly: false,
                },
                ExternalDecl {
                    id: "other.one".into(),
                    path: None,
                    url: None,
                    version: None,
                    readonly: true,
                },
            ]
        );
        assert_eq!(m.to_json()["id"], "org/prod");
        assert_eq!(m.to_json()["externals"][0]["path"], "../cust");
        assert_eq!(m.to_json()["externals"][0]["readonly"], false);
        assert_eq!(
            m.to_json()["externals"][0]["url"],
            "https://example.com/cust.git"
        );
        assert!(m.to_json()["externals"][1].get("url").is_none());
        assert_eq!(m.to_json()["externals"][0]["version"], "v2.0");
        assert!(m.to_json()["externals"][1].get("version").is_none());
        // As written, also where YAML reads a number; one word that names no more than it says.
        for (given, want) in [
            ("2.0", Some("2.0")),
            ("1234567", Some("1234567")),
            ("12e4567", Some("12e4567")),
            ("rel/2.0-rc1", Some("rel/2.0-rc1")),
            ("''", None),
            ("'-v2'", None),
            ("'v2 0'", None),
            ("'v2~1'", None),
            ("'HEAD@{1}'", None),
            ("'v1..v2'", None),
        ] {
            let r = load(&format!(
                "id: a\nexternals:\n  - {{id: b, version: {given}}}\nitems:\n  - name: a\n"
            ));
            match (r, want) {
                (Ok(m), Some(w)) => assert_eq!(m.externals[0].version.as_deref(), Some(w)),
                (Err(e), None) => assert!(
                    e.message
                        .contains("externals 'b': 'version' must name a tag or a commit"),
                    "{}",
                    e.message
                ),
                (r, _) => panic!("{given}: {:?}", r.map(|m| m.externals)),
            }
        }
        for bad in ["''", "'two\\nlines'", "\"two\\nlines\""] {
            let r = load(&format!(
                "id: a\nexternals:\n  - {{id: b, url: {bad}}}\nitems:\n  - name: a\n"
            ));
            assert_eq!(r.is_err(), bad != "'two\\nlines'", "{bad}");
        }
        assert_eq!(m.to_json()["externals"][1]["readonly"], true);
        assert!(m.readonly_external("other.one") && !m.readonly_external("org/cust-reqs"));
        let d = m.describe();
        assert!(
            d.contains("id: org/prod")
                && d.contains("org/cust-reqs  at ../cust  from https://example.com/cust.git  at version v2.0\n")
                && d.contains("other.one  read-only from here\n"),
            "{d}"
        );
        let e = load("id: a\nexternals:\n  - {id: b, readonly: yes}\nitems:\n  - name: a\n")
            .err()
            .unwrap();
        assert!(e.message.contains("readonly"), "{}", e.message);

        let bad = |text: &str, want: &str| {
            let e = load(text).unwrap_err().to_string();
            assert!(e.contains(want), "{e}");
        };
        let items = "items:\n  - name: a\n";
        for id in ["Org/x", "a//b", "/a", "a b", "-a", ""] {
            bad(&format!("id: '{id}'\n{items}"), "not a valid project id");
        }
        bad(
            &format!("id: a\nexternals: [{{id: 'B'}}]\n{items}"),
            "not a valid project id",
        );
        bad(
            &format!("id: a\nexternals: [{{id: a}}]\n{items}"),
            "is this project itself",
        );
        bad(
            &format!("id: a\nexternals: [{{id: b}}, {{id: b}}]\n{items}"),
            "listed twice",
        );
        bad(
            &format!("externals: [{{id: b}}]\n{items}"),
            "needs an id of its own",
        );
        bad(
            &format!("id: a\nexternals: [{{id: b, path: ''}}]\n{items}"),
            "'path' is empty",
        );

        assert_eq!(
            project_id_from("My Project!").as_deref(),
            Some("my-project")
        );
        assert_eq!(
            project_id_from("tyr_core.v2").as_deref(),
            Some("tyr_core.v2")
        );
        assert_eq!(project_id_from("  ***  "), None);
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Brake System");
        std::fs::create_dir(&dir).unwrap();
        let text = starter_model(&dir, None);
        assert!(text.contains("\nid: brake-system\n"), "{text}");
        assert!(Model::from_str(&text, &dir, &dir.join("tyr-model.yaml")).is_ok());
    }

    /// <tyr-item id="929dd6bd-9784-4357-8f76-1d6d16e60b3c" type="unittest">
    /// `line_width` on any file type: read, 0 for off, too small rejected, and shown.
    /// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_width_setting() {
        let m = load("items:\n  - name: a\n").unwrap();
        assert_eq!(m.file_type("markdown").unwrap().line_width, None);
        let m = load(
            "files:\n  - {name: markdown, line_width: 100}\n  - {name: py, line_width: 0}\nitems:\n  - name: a\n",
        )
        .unwrap();
        assert_eq!(m.file_type("markdown").unwrap().line_width, Some(100));
        assert_eq!(m.file_type("py").unwrap().line_width, None);
        assert_eq!(m.to_json()["files"][0]["line_width"], 100);
        assert!(m.describe().contains("line width 100"), "{}", m.describe());
        let bad = "files:\n  - {name: cpp, line_width: 20}\nitems:\n  - name: a\n";
        assert!(load(bad).unwrap_err().to_string().contains("too small"));
    }

    /// <tyr-item id="384fa3da-044a-446e-9bb0-baf82012a1e4" type="unittest">
    /// `anchors` on a Markdown file type: github by default, gitlab when set, shown, and
    /// refused on other file types or with another value.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_setting() {
        let m = load("items:\n  - name: a\n").unwrap();
        assert_eq!(
            m.file_type("markdown").unwrap().anchors,
            AnchorStyle::Github
        );
        let m =
            load("files:\n  - {name: markdown, anchors: gitlab}\nitems:\n  - name: a\n").unwrap();
        assert_eq!(
            m.file_type("markdown").unwrap().anchors,
            AnchorStyle::Gitlab
        );
        assert_eq!(m.to_json()["files"][0]["anchors"], "gitlab");
        assert!(m.describe().contains("gitlab anchors"), "{}", m.describe());
        let err = |t: &str| load(t).unwrap_err().to_string();
        assert!(
            err("files:\n  - {name: py, anchors: github}\nitems:\n  - name: a\n")
                .contains("only applies to markdown")
        );
        assert!(
            err("files:\n  - {name: markdown, anchors: x}\nitems:\n  - name: a\n")
                .contains("expected github or gitlab")
        );
    }

    /// <tyr-item id="c7e1a9d3-4b6f-4e28-9a05-2d8f3b7c1e94" type="unittest">
    /// The model's JSON leaves out keys at their default (but a link's direction) and names
    /// the built-in file types no item type uses in `other_files` only; what is set stays.
    /// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn model_json_without_defaults() {
        let m = load(
            "items:\n  - name: a\n    files: [markdown]\n    fields:\n      - {name: k, type: string, unique: true}\n      - {name: s, type: string}\nlinks:\n  - {name: l, from: a, to: a, require_incoming: warn}\n",
        )
        .unwrap();
        let j = m.to_json();
        let files: Vec<&str> = j["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(files, ["markdown"]);
        assert!(
            j["other_files"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f == "rust")
        );
        assert_eq!(j["vcs"], "none");
        let k = &j["items"][0]["fields"][0];
        assert_eq!(
            (k["unique"].clone(), k.get("required")),
            (json!(true), None)
        );
        let s = &j["items"][0]["fields"][1];
        assert!(s.get("unique").is_none() && s.get("show").is_none() && s.get("suspect").is_none());
        assert!(j["items"][0].get("paths").is_none() && j["items"][0].get("template").is_none());
        let l = &j["links"][0];
        assert_eq!(l["require_incoming"], "warn");
        assert!(l.get("require_outgoing").is_none() && l.get("review").is_none());
        // A link's direction is always given: its default is not obvious.
        assert!(l["direction"] == "up" && j.get("externals").is_none());
    }

    /// <tyr-item id="78b0a5e9-2ebd-469b-9ba6-0191fb0745af" type="unittest">
    /// The `tags` option of file types, and built-in overrides that inherit.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tag_styles() {
        let m = load("items:\n  - name: a\n").unwrap();
        assert_eq!(m.file_type("markdown").unwrap().tags, TagStyle::Fenced);
        // `visible`, the name before fences, means fenced.
        let m = load("files:\n  - {name: markdown, tags: visible}\nitems:\n  - name: a\n").unwrap();
        assert_eq!(m.file_type("markdown").unwrap().tags, TagStyle::Fenced);
        // Overriding a built-in inherits its syntax and extensions.
        let m = load("files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: a\n").unwrap();
        let md = m.file_type("markdown").unwrap();
        assert_eq!(md.tags, TagStyle::Hidden);
        assert_eq!(md.extensions, vec![".md"]);
        assert_eq!(m.to_json()["files"][0]["tags"], "hidden");
        for bad in [
            "files:\n  - {name: cpp, tags: hidden}\nitems:\n  - name: a\n",
            "files:\n  - {name: markdown, tags: shown}\nitems:\n  - name: a\n",
            "files:\n  - {name: notes, extensions: [.txt]}\nitems:\n  - name: a\n",
            "files:\n  - {name: notes, syntax: markdown}\nitems:\n  - name: a\n",
        ] {
            assert!(load(bad).is_err(), "{bad}");
        }
    }

    /// <tyr-item id="89555746-4495-497a-91bb-9d9bd4242567" type="unittest">
    /// Invalid models are rejected with a message naming the problem.
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rejects_bad_models() {
        let bad = [
            "items: []",
            "items:\n  - name: a\n    files: [nope]",
            "items:\n  - name: a\n    fields:\n      - {name: id, type: string}",
            "items:\n  - name: a\n    fields:\n      - {name: x, type: nope}",
            "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: enum}}",
            "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: int, min: 5, max: 1}}",
            "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: pattern, regex: '('}}",
            "items:\n  - name: a\nlinks:\n  - {name: l, from: b}",
            "items:\n  - name: a\nlinks:\n  - {name: l, direction: sideways}",
            "items:\n  - name: a\n  - name: a",
            "items:\n  - name: a\nbogus: 1",
            "items:\n  - name: a\n    template: missing.j2",
        ];
        for b in bad {
            assert!(load(b).is_err(), "should be rejected: {b}");
        }
    }

    /// <tyr-item id="5b0e33c1-8f8e-4a57-9d55-2f6a3d1c7e40" type="unittest">
    /// An item type named `any` is refused, since coverage says `any` for a rule over every
    /// item type; another project's type of that name, written `project:any`, is not
    /// ambiguous.
    /// <tyr-link type="verifies" target="20770f89-fb25-44a2-94f9-9e8cddede19d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn item_type_any_is_reserved() {
        let e = load("items:\n  - name: any\n").unwrap_err().to_string();
        assert!(
            e.contains("items 'any': the name is reserved: coverage says 'any'"),
            "{e}"
        );
        assert!(load("items:\n  - name: any_req\n").is_ok());
    }

    /// <tyr-item id="7549cb93-0053-4804-9244-c18b099abd8f" type="unittest">
    /// Link rules: allowed types, direction and link type inference.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_rules() {
        let m = load(
            "items:\n  - name: a\n  - name: b\nlinks:\n  - {name: l, from: a, to: [b], direction: down}\n  - {name: any}\n",
        )
        .unwrap();
        assert_eq!(m.links_between("a", "b"), vec!["l", "any"]);
        assert_eq!(m.links_between("b", "a"), vec!["any"]);
        assert_eq!(m.direction("l", "a", "b"), Direction::Down);
        assert_eq!(m.direction("any", "a", "b"), Direction::Up);
        assert_eq!(m.default_link("a", "b"), Ok("l".to_string()));
        assert_eq!(m.default_link("b", "a"), Ok("any".to_string()));
    }

    /// <tyr-item id="7a670fbe-0a76-4cbd-84da-66ce032fa20d" type="unittest">
    /// Multiple fields: only enum, pattern and string, not unique, no comma in an enum
    /// value; values read with any spacing, without duplicates, in the enum's order; `=`,
    /// `+=` and `-=` give the written value, refused on a single field.
    /// <tyr-link type="verifies" target="cc795d23-362b-4ae5-963b-8ad5aa21415e"></tyr-link>
    /// <tyr-link type="verifies" target="7c2584fc-10f7-47f2-9ec7-5fe171caa675"></tyr-link>
    /// </tyr-item>
    #[test]
    fn multiple_fields() {
        let field = |t: &str| {
            load(&format!(
                "items:\n  - name: r\n    fields:\n      - {{name: f, type: {t}, multiple: true}}\n"
            ))
        };
        let e = |t: &str| field(t).unwrap_err().to_string();
        assert!(e("int").contains("only enum, pattern and string fields can be multiple"));
        assert!(e("bool").contains("not bool"));
        assert!(e("url").contains("can be multiple"));
        assert!(e("{type: enum, values: ['a,b', c]}").contains("cannot hold one"));
        let e = load("items:\n  - name: r\n    fields:\n      - {name: k, type: string, unique: true, multiple: true}\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("cannot be multiple"), "{e}");
        let e = load("items:\n  - name: r\n    fields:\n      - {name: a-, type: string}\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("cannot end in '-'"), "{e}");
        assert!(field("string").is_ok() && field("{type: pattern, regex: 'T\\d'}").is_ok());

        let m = field("{type: enum, values: [eu, uk, us]}").unwrap();
        let f = m.item_type("r").unwrap().field("f").unwrap();
        assert!(m.describe().contains("multiple"));
        assert_eq!(f.parse("us,eu ,  eu").unwrap(), json!(["eu", "us"]));
        assert_eq!(f.parse("").unwrap(), json!([]));
        assert!(
            f.parse("eu, xx")
                .unwrap_err()
                .contains("'xx' is not one of")
        );
        assert_eq!(f.repeated("eu, us, eu"), ["eu"]);
        use FieldOp::*;
        assert_eq!(f.apply(Set, Some("eu"), "us,uk"), Ok(Some("uk, us".into())));
        assert_eq!(f.apply(Add, Some("us"), "eu"), Ok(Some("eu, us".into())));
        assert_eq!(f.apply(Add, Some("eu"), "eu"), Ok(Some("eu".into())));
        assert_eq!(
            f.apply(Remove, Some("eu, us"), "us,uk"),
            Ok(Some("eu".into()))
        );
        assert_eq!(f.apply(Remove, Some("eu"), "eu"), Ok(None));
        assert_eq!(f.apply(Add, None, "uk"), Ok(Some("uk".into())));

        let m =
            load("items:\n  - name: r\n    fields:\n      - {name: s, type: string}\n").unwrap();
        let s = m.item_type("r").unwrap().field("s").unwrap();
        assert!(
            s.apply(Add, None, "x")
                .unwrap_err()
                .contains("holds one value")
        );
        assert_eq!(s.parse("a, b").unwrap(), json!("a, b"));
        // Other kinds are sorted, so that the order written never matters.
        let m = field("{type: pattern, regex: 'T\\d'}").unwrap();
        let p = m.item_type("r").unwrap().field("f").unwrap();
        assert_eq!(p.parse("T7, T5").unwrap(), json!(["T5", "T7"]));
        // `=` and `-=` repair a value the model refuses; `+=` names it.
        let f = m.item_type("r").unwrap().field("f").unwrap();
        assert_eq!(f.apply(Set, Some("T1, X"), "T2"), Ok(Some("T2".into())));
        assert_eq!(f.apply(Remove, Some("T1, X"), "X"), Ok(Some("T1".into())));
        assert!(f.apply(Add, Some("T1, X"), "T2").is_err());
        assert!(p.parse("T7, X").is_err());
    }

    /// <tyr-item id="4e6e9297-9975-40ba-9c39-2096ad0ae5e2" type="unittest">
    /// The model describes an item type's wording rules in one line, those set only, and
    /// none for a type without any; its JSON gives them and every link's direction.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wording_rules_described() {
        let m = load(concat!(
            "items:\n  - name: a\n    required_words: [shall]\n    one_requirement: true\n",
            "  - name: b\n    forbidden_words: [easily]\n  - name: c\n",
            "links:\n  - {name: r, from: a, to: c}\n",
        ))
        .unwrap();
        let w = |n: &str| describe::wording(m.item_type(n).unwrap());
        assert_eq!(w("a").as_deref(), Some("one of shall; one requirement"));
        assert_eq!(w("b").as_deref(), Some("not easily"));
        assert_eq!(w("c"), None);
        assert!(
            m.describe()
                .contains("    wording (--strict): not easily\n")
        );
        let j = m.to_json();
        assert_eq!(j["items"][0]["one_requirement"], true);
        assert!(j["items"][0].get("forbidden_words").is_none());
        assert!(j["items"][2].get("required_words").is_none());
        assert_eq!(j["links"][0]["direction"], "up");
    }

    /// <tyr-item id="c4c6265f-eb4f-45d8-a96e-9cab8744d810" type="unittest">
    /// The model says of an item type marked `test_function: true` that its items stand at a
    /// test function, in text and JSON, and nothing of a type without; the starter's line for
    /// it loads.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
    /// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
    /// </tyr-item>
    #[test]
    fn test_function_in_the_model() {
        let m = load("items:\n  - {name: a, test_function: true}\n  - name: b\n").unwrap();
        assert!(m.items[0].test_function && !m.items[1].test_function);
        let text = m.describe();
        let said = "  a  test_function (in source code each stands at a test function)\n";
        assert!(text.contains(said), "{text}");
        assert_eq!(text.matches("test_function").count(), 1);
        let j = m.to_json();
        assert_eq!(j["items"][0]["test_function"], true);
        assert!(j["items"][1].get("test_function").is_none());
        let on = STARTER_MODEL.replace("    # test_function:", "    test_function:");
        let starter = load(&on).unwrap();
        assert!(starter.item_type("test").unwrap().test_function);
    }

    /// <tyr-item id="bacadc35-fffe-4add-8673-01910de2ef1b" type="unittest">
    /// The model's autolinks load and are described in text and JSON; an item type and a
    /// `text` or `markdown` field pick rules by name (`[]`: none; absent: every rule on
    /// texts and `markdown` fields, none on `text`); an unknown or repeated name and a list
    /// on a one-line field are refused, every problem reported; the starter's rule loads.
    /// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn autolinks_in_the_model() {
        use crate::autolink::Which;
        let rules = concat!(
            "autolinks:\n",
            "  - name: tracker\n    match: 'BUG-(\\d+)'\n",
            "    url: https://issues.example.com/browse/BUG-$1\n",
            "  - name: wiki\n    match: 'WIKI:(\\w+)'\n    url: https://wiki.example.com/$1\n",
            "    text: 'wiki $1'\n",
        );
        let m = load(&format!(
            "{rules}{}",
            concat!(
                "items:\n  - name: a\n    autolinks: [wiki]\n    fields:\n",
                "      - {name: why, type: markdown, autolinks: [wiki, tracker]}\n",
                "      - {name: notes, type: markdown, autolinks: []}\n",
                "      - {name: more, type: markdown}\n",
                "      - {name: plain, type: text}\n",
                "      - {name: comment, type: text, autolinks: [tracker]}\n",
                "  - name: b\n",
            )
        ))
        .unwrap();
        let a = m.item_type("a").unwrap();
        assert_eq!(a.autolinks_here(), Which::Only(&[1]));
        assert_eq!(m.item_type("b").unwrap().autolinks_here(), Which::All);
        let f = |n: &str| a.field(n).unwrap().autolinks_here();
        assert_eq!(f("why"), Which::Only(&[1, 0]));
        assert_eq!(f("notes"), Which::NONE);
        assert_eq!(f("more"), Which::All);
        assert_eq!(f("plain"), Which::NONE);
        assert_eq!(f("comment"), Which::Only(&[0]));
        let d = m.describe();
        for line in [
            "autolinks:\n  tracker  BUG-(\\d+) → https://issues.example.com/browse/BUG-$1\n",
            "  wiki  WIKI:(\\w+) → https://wiki.example.com/$1  (text wiki $1)\n",
            "  a  autolinks: wiki\n",
            "    why: markdown (several lines) (autolinks: wiki, tracker)\n",
            "    notes: markdown (several lines) (autolinks: none)\n",
            "    more: markdown (several lines)\n",
        ] {
            assert!(d.contains(line), "{line}\n{d}");
        }
        let j = m.to_json();
        assert_eq!(j["autolinks"][0]["match"], "BUG-(\\d+)");
        assert_eq!(j["autolinks"][1]["text"], "wiki $1");
        assert!(j["autolinks"][0].get("text").is_none());
        assert_eq!(j["items"][0]["autolinks"], serde_json::json!(["wiki"]));
        assert!(j["items"][1].get("autolinks").is_none());
        let fields = &j["items"][0]["fields"];
        assert_eq!(
            fields[0]["autolinks"],
            serde_json::json!(["wiki", "tracker"])
        );
        assert_eq!(fields[1]["autolinks"], serde_json::json!([]));
        assert!(fields[2].get("autolinks").is_none());
        // Without rules, the JSON has no key and the text no section.
        let plain = load("items:\n  - name: a\n").unwrap();
        assert!(plain.to_json().get("autolinks").is_none());
        assert!(!plain.describe().contains("autolinks"));

        let e = load(&format!(
            "{rules}{}",
            concat!(
                "items:\n  - name: a\n    autolinks: [jira]\n",
                "  - name: b\n    fields:\n",
                "      - {name: why, type: markdown, autolinks: [wiki, wiki]}\n",
                "  - name: c\n    fields:\n",
                "      - {name: n, type: int, autolinks: [wiki]}\n",
                "  - name: d\n    fields:\n",
                "      - {name: s, type: string, autolinks: []}\n",
            )
        ))
        .unwrap_err()
        .to_string();
        for says in [
            "4 problems:",
            "- items 'a': autolinks: no autolink named 'jira' (rules: tracker, wiki)",
            "- items 'b' field 'why': autolinks: 'wiki' is listed twice",
            "- items 'c' field 'n': autolinks: only text and markdown fields take autolinks; int values are one line, shown in rows and tables",
            "- items 'd' field 's': autolinks: only text and markdown fields take autolinks; string values are one line, shown in rows and tables",
        ] {
            assert!(e.contains(says), "{says}\n{e}");
        }
        // A broken rule is reported once, not again by every list naming it.
        let e = load(concat!(
            "autolinks:\n  - {name: t, match: 'x*', url: 'https://example.com/'}\n",
            "items:\n  - name: a\n    autolinks: [t]\n",
        ))
        .unwrap_err()
        .to_string();
        assert_eq!(
            e,
            "autolinks 't': match: 'x*' matches empty text; it must match at least one character"
        );
        // The starter's commented rule, uncommented, loads.
        let starter = STARTER_MODEL
            .lines()
            .skip_while(|l| !l.starts_with("# autolinks:"))
            .map(|l| l.strip_prefix("# ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n");
        let m = load(&format!("{starter}\nitems:\n  - name: a\n")).unwrap();
        assert_eq!(m.autolinks.len(), 1);
        // `diff` and `log` name a rule's change by the rule, and a field's list.
        let old = format!(
            "{rules}items:\n  - name: a\n    fields:\n      - {{name: w, type: markdown}}\n"
        );
        let new = old
            .replace(
                "https://wiki.example.com/$1",
                "https://wiki.example.com/page/$1",
            )
            .replace("type: markdown}", "type: markdown, autolinks: [wiki]}");
        assert_eq!(
            model_changes(Some(&old), Some(&new)),
            [
                "autolinks[wiki].url: https://wiki.example.com/$1 → https://wiki.example.com/page/$1",
                "items[a].fields[w].autolinks: (none) → [\"wiki\"]",
            ]
        );
    }

    /// <tyr-item id="9f2c6d1e-4b7a-4e3c-8d5f-1a6b2c9e7d40" type="unittest">
    /// The model's event sources and event types: a type's label is its `label`, else its
    /// name in the display style; its sources (any when left out), its targets (a type of
    /// an external project too), its outcome, the source's default event and commit field;
    /// `tyr model` describes them. A model whose event sections name what it does not
    /// define, a field that cannot be an attribute, an outcome value that is not the
    /// field's, a value both passing and failing, two commit fields, or a role outside an
    /// event source is refused.
    /// <tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"></tyr-link>
    /// </tyr-item>
    #[test]
    fn event_types() {
        let base = concat!(
            "id: a/b
externals: [{id: c/d}]
",
            "items:
  - name: test
  - name: req
",
            "links:
  - {name: verifies, from: test, to: req}
",
            "field_types:
  - {name: verdict, type: enum, values: [passed, failed, skipped]}
",
        );
        let m = load(&format!(
            "{base}{}",
            concat!(
                "event_sources:
  - name: ci-run
    default_event: test_run
    fields:
",
                "      - {name: commit, type: string, required: true, role: commit}
",
                "      - {name: tool, type: string}
",
                "events:
  - name: test_run
    sources: ci-run
    targets: [test, 'c/d:*']
",
                "    fields: [{name: status, type: verdict, required: true}]
",
                "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}
",
                "  - name: review
    label: Reviews
    targets: req
",
            )
        ))
        .unwrap();
        let run = m.event_type("test_run").unwrap();
        assert_eq!(run.label, "Test run");
        assert!(run.from_source("ci-run") && !run.from_source("other"));
        assert!(run.targets_type("test") && run.targets_type("c/d:x") && !run.targets_type("req"));
        let o = run.outcome.as_ref().unwrap();
        assert_eq!(
            (o.pass.clone(), o.fail.clone(), o.through.clone()),
            (
                vec!["passed".to_string()],
                vec!["failed".to_string()],
                vec!["verifies".to_string()]
            )
        );
        let review = m.event_type("review").unwrap();
        assert_eq!(review.label, "Reviews");
        assert!(review.from_source("anything") && review.outcome.is_none());
        let ci = m.event_source("ci-run").unwrap();
        assert_eq!(
            (ci.default_event.as_deref(), ci.commit.as_deref()),
            (Some("test_run"), Some("commit"))
        );
        let text = m.describe();
        assert!(
            text.contains("event sources:\n  ci-run  default event test_run  commit in commit\n"),
            "{text}"
        );
        assert!(
            text.contains("  test_run (Test run): targets test, c/d:*  from ci-run\n"),
            "{text}"
        );
        assert!(
            text.contains("    outcome by status: pass passed; fail failed; through verifies\n"),
            "{text}"
        );
        let json = m.to_json();
        assert_eq!(
            json["events"][1],
            serde_json::json!({
                "name": "review", "label": "Reviews", "targets": ["req"], "fields": [],
            })
        );

        let refused = |extra: &str| load(&format!("{base}{extra}")).unwrap_err().to_string();
        for (extra, want) in [
            (
                "events:\n  - {name: e, targets: [nope]}\n",
                "unknown item type 'nope'",
            ),
            ("events:\n  - {name: e}\n", "targets: give the item types"),
            (
                "events:\n  - {name: e, targets: 'x/y:t'}\n",
                "'x/y' is not listed under externals",
            ),
            (
                "events:\n  - {name: e, targets: test, sources: [s]}\n",
                "'s' is not an event source type",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: target, type: string}]}\n",
                "the name is the tag's own attribute",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: n, type: text}]}\n",
                "fields here are attributes, one line each",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: x, pass: [passed]}}\n",
                "field 'x' is not one of its fields",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [ok]}}\n",
                "'ok' is not a value of field 's'",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [passed], fail: [passed]}}\n",
                "'passed' both passes and fails",
            ),
            (
                "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [passed], through: [refines]}}\n",
                "'refines' is not a link name",
            ),
            (
                "event_sources:\n  - {name: s, default_event: nope}\n",
                "default_event: 'nope' is not an event type",
            ),
            (
                "event_sources:\n  - {name: s, fields: [{name: a, type: string, role: commit}, {name: b, type: string, role: commit}]}\n",
                "one field names the commit",
            ),
            (
                "event_sources:\n  - {name: s, fields: [{name: a, type: string, role: version}]}\n",
                "'version' is not a role",
            ),
            (
                "event_sources:\n  - {name: s, fields: [{name: type, type: string}]}\n",
                "the name is",
            ),
            (
                "documents:\n  fields: [{name: a, type: string, role: commit}]\n",
                "only the fields of an event source",
            ),
        ] {
            let e = refused(extra);
            assert!(e.contains(want), "{extra}: {e}");
        }
    }

    /// <tyr-item id="173b6580-17c8-46bd-8e04-c3aeb5a8244c" type="unittest">
    /// `expect_each` names fields of its event source whose values the model fixes, an enum's
    /// or a bool's, and gives a run for each combination, in the model's order; `tyr model` says
    /// so in text and JSON. A string, a field of several values, a name that is no field (with
    /// the likely one), one given twice and more than 100 runs are refused; 100 are not.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// <tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"></tyr-link>
    /// </tyr-item>
    #[test]
    fn expected_runs_are_checked() {
        let big = |n: usize| {
            (0..n)
                .map(|k| format!("v{k}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let source = |each: &str| {
            format!(
                concat!(
                    "field_types:\n  - {{name: machine, type: enum, values: [b2, b1]}}\n",
                    "  - {{name: ten, type: enum, values: [{}]}}\n  - {{name: eleven, type: enum, values: [{}]}}\n",
                    "items:\n  - name: test\nevent_sources:\n  - name: run\n    expect_each: {}\n    fields:\n",
                    "      - {{name: machine, type: machine}}\n      - {{name: winter, type: bool}}\n",
                    "      - {{name: tool, type: string}}\n      - {{name: rigs, type: machine, multiple: true}}\n",
                    "      - {{name: a, type: ten}}\n      - {{name: b, type: ten}}\n      - {{name: c, type: eleven}}\n",
                ),
                big(10),
                big(11),
                each
            )
        };
        let m = load(&source("[machine, winter]")).unwrap();
        let s = m.event_source("run").unwrap();
        let runs: Vec<String> = (s.expected_runs().iter())
            .map(|r| format!("{} {}", r["machine"], r["winter"]))
            .collect();
        assert_eq!(
            runs,
            ["\"b2\" false", "\"b2\" true", "\"b1\" false", "\"b1\" true"]
        );
        let says = "    a result is expected in each machine, winter (4 runs)";
        assert!(m.describe().contains(says), "{}", m.describe());
        assert_eq!(
            m.to_json()["event_sources"][0]["expect_each"],
            serde_json::json!(["machine", "winter"])
        );
        assert_eq!(
            load(&source("[a, b]")).unwrap().event_sources[0]
                .expected_runs()
                .len(),
            100
        );
        let without = load(&source("[]")).unwrap();
        assert!(without.event_sources[0].expected_runs().is_empty());
        assert!(
            without.to_json()["event_sources"][0]
                .get("expect_each")
                .is_none()
        );
        assert!(!without.describe().contains("a result is expected"));
        for (each, want) in [
            ("tool", "'tool' is of type string: give it an enum type"),
            ("[rigs]", "'rigs' holds several values"),
            ("[machin]", "'machin' is not one of its fields"),
            ("[machin]", "did you mean 'machine'"),
            ("[machine, machine]", "'machine' is given twice"),
            ("[a, c]", "110 runs (a 10 × c 11), 100 at most"),
        ] {
            let e = load(&source(each)).unwrap_err().to_string();
            assert!(
                e.contains("event_sources 'run': expect_each: ") && e.contains(want),
                "{each}: {e}"
            );
        }
    }
}
