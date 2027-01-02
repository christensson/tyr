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
    /// Of an event source or an event: its value stands beside the results (ADR 0073).
    pub with_results: bool,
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
    /// Links under this rule go to items that this project's selections leave out, on purpose
    /// (`outside_selection: true`; ADR 0047).
    pub outside_selection: bool,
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
    /// Set for a project read from a version where its folder need not be there now, or may be
    /// another project's: the top of the work tree whose history has it
    /// ([`crate::vcs::open_in`]).
    pub held_in: Option<PathBuf>,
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
        let mut model = Model::from_str_with(text, root, model_path, &sources)?;
        model.held_in = repositories.vcs.held_in().map(Path::to_path_buf);
        Ok(model)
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

    /// Whether a rule that allows the link says that its target is left out of the selections
    /// on purpose (`outside_selection: true`): a rule written beside a taken one adds to it.
    pub fn leaves_selection(&self, name: &str, from: &str, to: &str) -> bool {
        (self.links.iter()).any(|l| {
            l.outside_selection && l.name == name && l.allows_from(from) && l.allows_to(to)
        })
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
mod tests;
