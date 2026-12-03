//! The tyr model: which file types, item types, fields and links a project allows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

/// File names that mark a project root, in order of preference.
pub const MODEL_NAMES: [&str; 2] = ["tyr-model.yaml", ".tyr-model.yaml"];

/// Names that cannot be used for fields because items expose them as built-in properties.
pub const RESERVED_FIELD_NAMES: [&str; 8] = [
    "id", "type", "file", "line", "title", "data", "fields", "links",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Markdown,
    Cpp,
    Py,
    Js,
    Ts,
    Rust,
}

impl Syntax {
    pub fn parse(s: &str) -> Option<Syntax> {
        Some(match s {
            "markdown" | "md" => Syntax::Markdown,
            "cpp" | "c" => Syntax::Cpp,
            "py" | "python" => Syntax::Py,
            "js" | "javascript" => Syntax::Js,
            "ts" | "typescript" => Syntax::Ts,
            "rust" | "rs" => Syntax::Rust,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Syntax::Markdown => "markdown",
            Syntax::Cpp => "cpp",
            Syntax::Py => "py",
            Syntax::Js => "js",
            Syntax::Ts => "ts",
            Syntax::Rust => "rust",
        }
    }

    /// Line comment marker used when tyr writes a new item into a file of this syntax.
    pub fn line_comment(self) -> Option<&'static str> {
        match self {
            Syntax::Markdown => None,
            Syntax::Py => Some("#"),
            Syntax::Cpp | Syntax::Js | Syntax::Ts | Syntax::Rust => Some("//"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileType {
    pub name: String,
    pub syntax: Syntax,
    /// Lower-case, with leading dot.
    pub extensions: Vec<String>,
    /// How tyr writes tags in Markdown files (other syntaxes always use plain tags).
    pub tags: TagStyle,
}

/// How tags are written in Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TagStyle {
    /// Each tag is a code span on its own line, so rendered Markdown (GitLab, GitHub) shows it.
    #[default]
    Visible,
    /// Plain tags, which renderers drop as unknown HTML.
    Hidden,
}

impl TagStyle {
    pub fn name(self) -> &'static str {
        match self {
            TagStyle::Visible => "visible",
            TagStyle::Hidden => "hidden",
        }
    }
}

#[derive(Debug, Clone)]
pub enum FieldKind {
    String,
    Int { min: Option<i64>, max: Option<i64> },
    Float { min: Option<f64>, max: Option<f64> },
    Bool,
    Enum(Vec<String>),
    Pattern(Regex),
}

impl FieldKind {
    /// Validate a raw text value and convert it to a typed JSON value.
    pub fn parse(&self, raw: &str) -> Result<Value, String> {
        let raw = raw.trim();
        match self {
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
                    Err(format!(
                        "'{raw}' is not one of the allowed values: {}",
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
        }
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
        }
    }

    fn to_json(&self) -> Value {
        match self {
            FieldKind::String => json!({"type": "string"}),
            FieldKind::Int { min, max } => json!({"type": "int", "min": min, "max": max}),
            FieldKind::Float { min, max } => json!({"type": "float", "min": min, "max": max}),
            FieldKind::Bool => json!({"type": "bool"}),
            FieldKind::Enum(v) => json!({"type": "enum", "values": v}),
            FieldKind::Pattern(re) => json!({"type": "pattern", "regex": pattern_source(re)}),
        }
    }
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
    pub required: bool,
    pub unique: bool,
    pub show: bool,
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
}

impl ItemType {
    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.name == name)
    }

    pub fn allows_file_type(&self, file_type: &str) -> bool {
        self.files.is_empty() || self.files.iter().any(|f| f == file_type)
    }

    /// `rel` is the path relative to the project root, using `/`.
    pub fn allows_path(&self, rel: &str) -> bool {
        self.path_set.as_ref().is_none_or(|set| set.is_match(rel))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The link target is upstream of the source.
    Up,
    /// The link target is downstream of the source.
    Down,
}

#[derive(Debug, Clone)]
pub struct LinkRule {
    pub name: String,
    /// Allowed source item types. Empty means any.
    pub from: Vec<String>,
    /// Allowed target item types. Empty means any.
    pub to: Vec<String>,
    pub direction: Direction,
    pub require_incoming: bool,
    pub require_outgoing: bool,
}

impl LinkRule {
    pub fn allows_from(&self, t: &str) -> bool {
        self.from.is_empty() || self.from.iter().any(|f| f == t)
    }
    pub fn allows_to(&self, t: &str) -> bool {
        self.to.is_empty() || self.to.iter().any(|f| f == t)
    }
}

#[derive(Debug, Clone)]
pub struct Model {
    pub name: Option<String>,
    /// Directory holding the model file. Everything is relative to this.
    pub root: PathBuf,
    pub model_path: PathBuf,
    pub files: Vec<FileType>,
    pub items: Vec<ItemType>,
    pub links: Vec<LinkRule>,
}

// ---------------------------------------------------------------------------------------------
// Raw (as written) form

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModel {
    name: Option<String>,
    #[allow(dead_code)]
    version: Option<Value>,
    #[allow(dead_code)]
    description: Option<String>,
    #[allow(dead_code)]
    author: Option<String>,
    #[serde(default)]
    files: Vec<RawFileType>,
    #[serde(default)]
    field_types: Vec<RawFieldType>,
    #[serde(default)]
    items: Vec<RawItem>,
    #[serde(default)]
    links: Vec<RawLink>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFileType {
    name: String,
    /// Required for a new file type; inherited when overriding a built-in one.
    syntax: Option<String>,
    extensions: Option<Vec<String>>,
    tags: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawFieldType {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, deserialize_with = "scalar_list")]
    values: Option<Vec<String>>,
    min: Option<f64>,
    max: Option<f64>,
    regex: Option<String>,
}

/// A list of scalars read as strings, so `values: [1, 2, true]` works.
fn scalar_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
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
enum RawTypeRef {
    Name(String),
    Inline(RawFieldType),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawField {
    name: String,
    #[serde(rename = "type")]
    kind: RawTypeRef,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    unique: bool,
    #[serde(default)]
    show: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItem {
    name: String,
    #[serde(default)]
    files: OneOrMany,
    #[serde(default)]
    paths: OneOrMany,
    template: Option<String>,
    #[serde(default)]
    fields: Vec<RawField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLink {
    name: String,
    #[serde(default)]
    from: OneOrMany,
    #[serde(default)]
    to: OneOrMany,
    direction: Option<String>,
    #[serde(default)]
    require_incoming: bool,
    #[serde(default)]
    require_outgoing: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl Default for OneOrMany {
    fn default() -> Self {
        OneOrMany::Many(Vec::new())
    }
}

impl OneOrMany {
    fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        }
    }
}

// ---------------------------------------------------------------------------------------------

fn builtin_files() -> Vec<FileType> {
    let ft = |name: &str, syntax, ext: &[&str]| FileType {
        name: name.to_string(),
        syntax,
        extensions: ext.iter().map(|e| e.to_string()).collect(),
        tags: TagStyle::default(),
    };
    vec![
        ft("markdown", Syntax::Markdown, &[".md"]),
        ft("cpp", Syntax::Cpp, &[".cpp", ".cc", ".cxx", ".h", ".hpp"]),
        ft("py", Syntax::Py, &[".py"]),
        ft("js", Syntax::Js, &[".js", ".mjs"]),
        ft("ts", Syntax::Ts, &[".ts", ".tsx"]),
        ft("rust", Syntax::Rust, &[".rs"]),
    ]
}

fn is_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn build_kind(raw: &RawFieldType, what: &str) -> Result<FieldKind> {
    let no = |present: bool, key: &str| -> Result<()> {
        if present {
            bail!("{what}: '{key}' is not valid for type '{}'", raw.kind);
        }
        Ok(())
    };
    let has_range = raw.min.is_some() || raw.max.is_some();
    let kind = match raw.kind.as_str() {
        "string" | "bool" => {
            no(raw.values.is_some(), "values")?;
            no(has_range, "min/max")?;
            no(raw.regex.is_some(), "regex")?;
            if raw.kind == "string" {
                FieldKind::String
            } else {
                FieldKind::Bool
            }
        }
        "int" | "float" => {
            no(raw.values.is_some(), "values")?;
            no(raw.regex.is_some(), "regex")?;
            if let (Some(a), Some(b)) = (raw.min, raw.max)
                && a > b
            {
                bail!("{what}: min ({a}) is greater than max ({b})");
            }
            if raw.kind == "int" {
                let int = |v: Option<f64>, key: &str| -> Result<Option<i64>> {
                    match v {
                        Some(v) if v.fract() != 0.0 => {
                            bail!("{what}: {key} must be a whole number for type 'int'")
                        }
                        Some(v) => Ok(Some(v as i64)),
                        None => Ok(None),
                    }
                };
                FieldKind::Int {
                    min: int(raw.min, "min")?,
                    max: int(raw.max, "max")?,
                }
            } else {
                FieldKind::Float {
                    min: raw.min,
                    max: raw.max,
                }
            }
        }
        "enum" => {
            no(has_range, "min/max")?;
            no(raw.regex.is_some(), "regex")?;
            let values = raw.values.clone().unwrap_or_default();
            if values.is_empty() {
                bail!("{what}: an enum needs a non-empty 'values' list");
            }
            FieldKind::Enum(values)
        }
        "pattern" => {
            no(raw.values.is_some(), "values")?;
            no(has_range, "min/max")?;
            let src = raw
                .regex
                .as_deref()
                .ok_or_else(|| anyhow!("{what}: a pattern needs a 'regex'"))?;
            let re = Regex::new(&format!("^(?:{src})$"))
                .map_err(|e| anyhow!("{what}: invalid regex: {e}"))?;
            FieldKind::Pattern(re)
        }
        other => bail!(
            "{what}: unknown type '{other}' (expected string, int, float, bool, enum or pattern)"
        ),
    };
    Ok(kind)
}

impl Model {
    /// Walk up from `start` until a model file is found.
    pub fn find(start: &Path) -> Result<PathBuf> {
        let start = std::path::absolute(start)
            .with_context(|| format!("cannot resolve {}", start.display()))?;
        let mut dir = Some(start.as_path());
        while let Some(d) = dir {
            let found: Vec<PathBuf> = MODEL_NAMES
                .iter()
                .map(|n| d.join(n))
                .filter(|p| p.is_file())
                .collect();
            match found.len() {
                0 => dir = d.parent(),
                1 => return Ok(found.into_iter().next().unwrap()),
                _ => bail!(
                    "both {} and {} exist in {}; keep only one",
                    MODEL_NAMES[0],
                    MODEL_NAMES[1],
                    d.display()
                ),
            }
        }
        bail!(
            "no {} found in {} or any parent directory (run `tyr init` to create one)",
            MODEL_NAMES[0],
            start.display()
        )
    }

    pub fn discover(start: &Path) -> Result<Model> {
        Model::load(&Model::find(start)?)
    }

    pub fn load(model_path: &Path) -> Result<Model> {
        let text = std::fs::read_to_string(model_path)
            .with_context(|| format!("cannot read {}", model_path.display()))?;
        let root = model_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Model::from_str(&text, &root, model_path)
            .with_context(|| format!("invalid model {}", model_path.display()))
    }

    pub fn from_str(text: &str, root: &Path, model_path: &Path) -> Result<Model> {
        // YAML 1.2 booleans: `yes`, `no`, `y`, `on` stay strings (enum values often use them).
        let opts = serde_saphyr::options! { strict_booleans: true };
        let raw: RawModel =
            serde_saphyr::from_str_with_options(text, opts).map_err(|e| anyhow!("{e}"))?;

        // File types: built-ins, overridden or extended by the model.
        let mut files = builtin_files();
        let mut seen = BTreeSet::new();
        for f in raw.files {
            if !seen.insert(f.name.clone()) {
                bail!("files: '{}' is defined twice", f.name);
            }
            let builtin = files.iter().find(|x| x.name == f.name).cloned();
            let syntax = match (&f.syntax, &builtin) {
                (Some(name), _) => Syntax::parse(name).ok_or_else(|| {
                    anyhow!(
                        "files '{}': unknown syntax '{name}' (expected markdown, cpp, py, js, ts or rust)",
                        f.name
                    )
                })?,
                (None, Some(b)) => b.syntax,
                (None, None) => bail!("files '{}': 'syntax' is missing", f.name),
            };
            let raw_ext = match (&f.extensions, &builtin) {
                (Some(e), _) => e.clone(),
                // Same syntax as the built-in: keep its extensions.
                (None, Some(b)) if b.syntax == syntax => b.extensions.clone(),
                (None, _) => bail!("files '{}': 'extensions' is missing", f.name),
            };
            if raw_ext.is_empty() {
                bail!("files '{}': 'extensions' is empty", f.name);
            }
            let tags = match f.tags.as_deref() {
                None => TagStyle::default(),
                Some(_) if syntax != Syntax::Markdown => {
                    bail!("files '{}': 'tags' only applies to markdown", f.name)
                }
                Some("visible") => TagStyle::Visible,
                Some("hidden") => TagStyle::Hidden,
                Some(other) => bail!(
                    "files '{}': unknown tags '{other}' (expected visible or hidden)",
                    f.name
                ),
            };
            let extensions = raw_ext
                .iter()
                .map(|e| {
                    let e = e.to_lowercase();
                    if e.starts_with('.') {
                        e
                    } else {
                        format!(".{e}")
                    }
                })
                .collect();
            let ft = FileType {
                name: f.name,
                syntax,
                extensions,
                tags,
            };
            match files.iter_mut().find(|x| x.name == ft.name) {
                Some(existing) => *existing = ft,
                None => files.push(ft),
            }
        }

        // Named field types.
        let mut named: Vec<(String, FieldKind)> = Vec::new();
        for ft in &raw.field_types {
            let name = ft
                .name
                .clone()
                .ok_or_else(|| anyhow!("field_types: an entry has no 'name'"))?;
            if ["string", "int", "float", "bool", "enum", "pattern"].contains(&name.as_str()) {
                bail!("field_types: '{name}' is a built-in type name");
            }
            if named.iter().any(|(n, _)| *n == name) {
                bail!("field_types: '{name}' is defined twice");
            }
            let kind = build_kind(ft, &format!("field_types '{name}'"))?;
            named.push((name, kind));
        }

        // Items.
        let mut items: Vec<ItemType> = Vec::new();
        for it in raw.items {
            let what = format!("items '{}'", it.name);
            if !is_name(&it.name) {
                bail!("{what}: not a valid name (letters, digits, '_', '-', '.')");
            }
            if items.iter().any(|x| x.name == it.name) {
                bail!("{what}: defined twice");
            }
            let item_files = it.files.into_vec();
            for f in &item_files {
                if !files.iter().any(|x| x.name == *f) {
                    bail!("{what}: unknown file type '{f}'");
                }
            }
            let paths = it.paths.into_vec();
            let path_set = if paths.is_empty() {
                None
            } else {
                let mut b = GlobSetBuilder::new();
                for p in &paths {
                    b.add(Glob::new(p).map_err(|e| anyhow!("{what}: invalid path glob: {e}"))?);
                }
                Some(b.build().map_err(|e| anyhow!("{what}: {e}"))?)
            };
            let template = match it.template {
                Some(t) => {
                    let p = root.join(&t);
                    if !p.is_file() {
                        bail!(
                            "{what}: template '{t}' not found (looked for {})",
                            p.display()
                        );
                    }
                    Some(p)
                }
                None => None,
            };
            let mut fields: Vec<FieldDef> = Vec::new();
            for f in it.fields {
                let fwhat = format!("{what} field '{}'", f.name);
                if !is_name(&f.name) {
                    bail!("{fwhat}: not a valid name (letters, digits, '_', '-', '.')");
                }
                if RESERVED_FIELD_NAMES.contains(&f.name.as_str()) {
                    bail!("{fwhat}: the name is reserved");
                }
                if fields.iter().any(|x| x.name == f.name) {
                    bail!("{fwhat}: defined twice");
                }
                let kind = match &f.kind {
                    RawTypeRef::Inline(raw) => build_kind(raw, &fwhat)?,
                    RawTypeRef::Name(n) => match named.iter().find(|(name, _)| name == n) {
                        Some((_, k)) => k.clone(),
                        None => match n.as_str() {
                            "string" => FieldKind::String,
                            "bool" => FieldKind::Bool,
                            "int" => FieldKind::Int {
                                min: None,
                                max: None,
                            },
                            "float" => FieldKind::Float {
                                min: None,
                                max: None,
                            },
                            "enum" | "pattern" => bail!(
                                "{fwhat}: '{n}' needs parameters; define it under field_types or inline"
                            ),
                            _ => bail!("{fwhat}: unknown type '{n}'"),
                        },
                    },
                };
                fields.push(FieldDef {
                    name: f.name,
                    kind,
                    required: f.required,
                    unique: f.unique,
                    show: f.show,
                });
            }
            items.push(ItemType {
                name: it.name,
                files: item_files,
                paths,
                path_set,
                template,
                fields,
            });
        }
        if items.is_empty() {
            bail!("the model defines no items");
        }

        // Links.
        let mut links = Vec::new();
        for l in raw.links {
            let what = format!("links '{}'", l.name);
            if !is_name(&l.name) {
                bail!("{what}: not a valid name (letters, digits, '_', '-', '.')");
            }
            let from = l.from.into_vec();
            let to = l.to.into_vec();
            for t in from.iter().chain(to.iter()) {
                if !items.iter().any(|i| i.name == *t) {
                    bail!("{what}: unknown item type '{t}'");
                }
            }
            let direction = match l.direction.as_deref() {
                None | Some("up") => Direction::Up,
                Some("down") => Direction::Down,
                Some(other) => bail!("{what}: direction must be 'up' or 'down', not '{other}'"),
            };
            links.push(LinkRule {
                name: l.name,
                from,
                to,
                direction,
                require_incoming: l.require_incoming,
                require_outgoing: l.require_outgoing,
            });
        }

        Ok(Model {
            name: raw.name,
            root: root.to_path_buf(),
            model_path: model_path.to_path_buf(),
            files,
            items,
            links,
        })
    }

    pub fn item_type(&self, name: &str) -> Option<&ItemType> {
        self.items.iter().find(|i| i.name == name)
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

    /// Link names the model allows between two item types.
    pub fn links_between(&self, from: &str, to: &str) -> Vec<&str> {
        self.link_names()
            .into_iter()
            .filter(|n| self.link_rule(n, from, to).is_some())
            .collect()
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
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Human-readable summary of the model.
    pub fn describe(&self) -> String {
        let m = self;
        let mut s = String::new();
        s.push_str(&format!("model: {}\n", m.model_path.display()));
        s.push_str("files:\n");
        for f in m.scanned_file_types() {
            let tags = if f.syntax == Syntax::Markdown {
                format!(", tags {}", f.tags.name())
            } else {
                String::new()
            };
            s.push_str(&format!(
                "  {} ({}{tags}): {}\n",
                f.name,
                f.syntax.name(),
                f.extensions.join(" ")
            ));
        }
        s.push_str("items:\n");
        for i in &m.items {
            s.push_str(&format!("  {}", i.name));
            if !i.files.is_empty() {
                s.push_str(&format!("  in {}", i.files.join(", ")));
            }
            if !i.paths.is_empty() {
                s.push_str(&format!("  under {}", i.paths.join(", ")));
            }
            if let Some(t) = &i.template {
                s.push_str(&format!("  template {}", m.rel_path(t)));
            }
            s.push('\n');
            for f in &i.fields {
                let mut flags = Vec::new();
                if f.required {
                    flags.push("required");
                }
                if f.unique {
                    flags.push("unique");
                }
                if f.show {
                    flags.push("shown");
                }
                s.push_str(&format!(
                    "    {}: {}{}\n",
                    f.name,
                    f.kind.describe(),
                    if flags.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", flags.join(", "))
                    }
                ));
            }
        }
        s.push_str("links:\n");
        for l in &m.links {
            let side = |v: &Vec<String>| {
                if v.is_empty() {
                    "any".to_string()
                } else {
                    v.join("|")
                }
            };
            let mut flags = vec![if l.direction == Direction::Up {
                "target upstream"
            } else {
                "target downstream"
            }];
            if l.require_incoming {
                flags.push("incoming required");
            }
            if l.require_outgoing {
                flags.push("outgoing required");
            }
            s.push_str(&format!(
                "  {}: {} → {} ({})\n",
                l.name,
                side(&l.from),
                side(&l.to),
                flags.join(", ")
            ));
        }
        s
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "root": self.root.to_string_lossy(),
            "files": self.files.iter().map(|f| {
                let mut v = json!({
                    "name": f.name, "syntax": f.syntax.name(), "extensions": f.extensions,
                });
                if f.syntax == Syntax::Markdown {
                    v["tags"] = json!(f.tags.name());
                }
                v
            }).collect::<Vec<_>>(),
            "items": self.items.iter().map(|i| json!({
                "name": i.name,
                "files": i.files,
                "paths": i.paths,
                "template": i.template.as_ref().map(|t| self.rel_path(t)),
                "fields": i.fields.iter().map(|f| {
                    let mut v = f.kind.to_json();
                    let o = v.as_object_mut().unwrap();
                    o.retain(|_, v| !v.is_null());
                    o.insert("name".into(), json!(f.name));
                    o.insert("required".into(), json!(f.required));
                    o.insert("unique".into(), json!(f.unique));
                    o.insert("show".into(), json!(f.show));
                    v
                }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "links": self.links.iter().map(|l| json!({
                "name": l.name,
                "from": l.from,
                "to": l.to,
                "direction": if l.direction == Direction::Up { "up" } else { "down" },
                "require_incoming": l.require_incoming,
                "require_outgoing": l.require_outgoing,
            })).collect::<Vec<_>>(),
        })
    }
}

/// Starter model written by `tyr init`.
pub const STARTER_MODEL: &str = r#"# tyr model: defines which items, fields and links this project may contain.
# Everything below this directory is scanned. See `tyr --help`.
name: My project
version: 1

# File types. Built-in defaults exist for markdown (.md), cpp, py, js, ts and rust;
# list an entry here only to change one or to add a new one.
# files:
#   - name: cpp
#     syntax: cpp            # markdown | cpp | py | js | ts | rust
#     extensions: [.cpp, .cc, .h]
#   - name: markdown
#     tags: hidden           # write plain tags instead of `code spans` that GitLab and
#                            # GitHub show when rendering (default: visible)

# Reusable field types: string, int, float, bool, enum, pattern.
field_types:
  - name: status
    type: enum
    values: [draft, approved, obsolete]
  - name: priority
    type: int
    min: 1
    max: 5
  - name: req_key
    type: pattern
    regex: 'REQ-[A-Z]+-\d+'

items:
  - name: sys_req
    files: [markdown]
    # paths: [requirements/system/**]      # optional: where this item type may live
    # template: templates/sys_req.md.j2    # optional: MiniJinja template for `tyr create`
    fields:
      - name: key
        type: req_key
        unique: true         # no two items may share a value; usable wherever an id is
        show: true           # written as a visible <tyr-field> line by `tyr create`
      - name: status
        type: status
  - name: sw_req
    files: [markdown]
    fields:
      - name: key
        type: req_key
        unique: true
        show: true
      - name: status
        type: status
      - name: priority
        type: priority
  - name: test
    files: [cpp, py, js, ts, rust]

links:
  - name: refines
    from: [sw_req]
    to: [sys_req]
    direction: up            # up: the target is upstream of the source (default) | down
  - name: verifies
    from: [test]
    to: [sw_req]
    direction: up
    require_incoming: true   # every sw_req needs at least one incoming `verifies` link
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Result<Model> {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
    }

    /// <tyr-item id="dfaf4cdd-b44c-4628-8802-ba2d24261903" type="unittest">
    /// The starter model written by `tyr init` loads.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
    /// </tyr-item>
    #[test]
    fn starter_model_is_valid() {
        let m = load(STARTER_MODEL).unwrap();
        assert_eq!(m.items.len(), 3);
        assert_eq!(m.links_between("sw_req", "sys_req"), vec!["refines"]);
        assert!(m.links_between("sys_req", "sw_req").is_empty());
        assert!(m.item_type("sw_req").unwrap().field("key").unwrap().unique);
    }

    /// <tyr-item id="dff09428-2880-4a3f-97f8-db6be96bbef8" type="unittest">
    /// Built-in file types exist and a model entry overrides or extends them.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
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
    }

    /// <tyr-item id="0a77d69d-daf8-4794-9d80-1e93f0286c1c" type="unittest">
    /// Field values are parsed and validated per kind: ranges, enums, patterns.
    /// <tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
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
        assert!(p("n2", "2").is_ok());
        assert!(p("n2", "no").is_ok());
    }

    /// <tyr-item id="78b0a5e9-2ebd-469b-9ba6-0191fb0745af" type="unittest">
    /// The `tags` option of file types, and built-in overrides that inherit.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"/>
    /// </tyr-item>
    #[test]
    fn tag_styles() {
        let m = load("items:\n  - name: a\n").unwrap();
        assert_eq!(m.file_type("markdown").unwrap().tags, TagStyle::Visible);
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
    /// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"/>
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

    /// <tyr-item id="7549cb93-0053-4804-9244-c18b099abd8f" type="unittest">
    /// Link rules: allowed types, direction and link type inference.
    /// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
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
}
