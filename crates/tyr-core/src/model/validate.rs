//! Building a [`Model`] from its written form: defaults, references and value checks.

use std::collections::BTreeSet;
use std::path::Path;

use globset::{Glob, GlobSetBuilder};
use regex::Regex;

use super::raw::*;
use super::shared::{Kind, Took};
use super::*;
use crate::autolink::Autolinks;
use crate::display::{Case, Display};
use crate::formats::{BlockComment, CommentFormat, CommentSpec, LineComment, Registry, StringRule};
use crate::{Result, bail, err};

mod except;
mod out_of_scope;

/// What an error about a query of a taken definition adds: the query names what only the
/// other project has.
const TAKE_IT_TOO: &str = "; take what it names too, or write the definition here";

/// The smallest `line_width`, to catch typos. An opening tag's first line, with a UUID id and
/// the type, is about 60 characters, so useful widths start at 80.
const MIN_LINE_WIDTH: usize = 40;

fn builtin_files(registry: &Registry) -> Vec<FileType> {
    registry
        .all()
        .iter()
        .map(|f| FileType {
            name: f.name().to_string(),
            format: f.clone(),
            extensions: f.default_extensions(),
            tags: TagStyle::default(),
            comment: None,
            title: None,
            line_width: None,
            write_results: None,
            anchors: AnchorStyle::default(),
        })
        .collect()
}

/// A comment format declared in the model (`comments:` of a file type).
fn comment_spec(name: &str, c: &RawComments) -> Result<CommentSpec> {
    let what = format!("files '{name}': comments");
    if c.line.is_empty() && c.block.is_empty() {
        bail!(Model, "{what}: give 'line' and/or 'block' markers");
    }
    if c.line.iter().any(|m| m.trim().is_empty())
        || c.block.iter().flatten().any(|m| m.trim().is_empty())
    {
        bail!(Model, "{what}: a comment marker is empty");
    }
    let strings = c
        .strings
        .iter()
        .map(|q| {
            let b = q.as_bytes();
            match b {
                [c] if c.is_ascii_punctuation() => Ok(StringRule::quoted(*c)),
                [c, d, e] if c == d && d == e && c.is_ascii_punctuation() => {
                    Ok(StringRule::Triple {
                        quote: *c,
                        escapes: true,
                    })
                }
                _ => Err(err!(
                    Model,
                    "{what}: strings: '{q}' is not a quote character or a triple quote"
                )),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(CommentSpec {
        name: name.to_string(),
        extensions: Vec::new(),
        line: c.line.iter().map(|m| LineComment::new(m.trim())).collect(),
        block: c
            .block
            .iter()
            .map(|[o, cl]| BlockComment::new(o.trim(), cl.trim()))
            .collect(),
        strings,
    })
}

/// A `title:` setting. `fields` are the item type's field names; `None` for a file type,
/// where a field source is not allowed.
fn title_source(raw: &RawTitle, what: &str, fields: Option<&[FieldDef]>) -> Result<TitleSource> {
    match (&raw.regex, &raw.field) {
        (Some(_), Some(_)) | (None, None) => {
            bail!(Model, "{what}: title: give either 'regex' or 'field'")
        }
        (Some(src), None) => {
            let re = regex::RegexBuilder::new(src)
                .multi_line(true)
                .build()
                .map_err(|e| err!(Model, "{what}: title: invalid regex: {e}"))?;
            if re.captures_len() < 2 && !re.capture_names().any(|n| n == Some("title")) {
                bail!(
                    Model,
                    "{what}: title: the regex needs a group for the title: (?P<title>…) or (…)"
                );
            }
            Ok(TitleSource::Regex(re))
        }
        (None, Some(f)) => match fields {
            None => bail!(
                Model,
                "{what}: title: 'field' is only allowed on item types (files have no fields)"
            ),
            Some(defs) if !defs.iter().any(|d| d.name == *f) => bail!(
                Model,
                "{what}: title: unknown field '{f}' (the item type has: {})",
                defs.iter()
                    .map(|d| d.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Some(_) => Ok(TitleSource::Field(f.clone())),
        },
    }
}

fn is_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// The fields of an item type (or of documents), checked: `what` names the owner in
/// messages, `named` holds the model's `field_types`.
fn build_fields(
    raw: Vec<RawField>,
    what: &str,
    named: &[(String, FieldKind, Shown)],
    autolinks: Option<&Autolinks>,
    display: &Display,
    names_set: bool,
) -> Result<Vec<FieldDef>> {
    let mut fields: Vec<FieldDef> = Vec::new();
    for f in raw {
        let fwhat = format!("{what} field '{}'", f.name);
        if !is_name(&f.name) {
            bail!(
                Model,
                "{fwhat}: not a valid name (letters, digits, '_', '-', '.')"
            );
        }
        if RESERVED_FIELD_NAMES.contains(&f.name.as_str()) {
            bail!(Model, "{fwhat}: the name is reserved");
        }
        if f.name.starts_with("tyr-") {
            bail!(Model, "{fwhat}: names starting with 'tyr-' are tyr's own");
        }
        if f.name.ends_with('-') {
            bail!(
                Model,
                "{fwhat}: a field name cannot end in '-' (`NAME-=VALUE` removes a value)"
            );
        }
        if fields.iter().any(|x| x.name == f.name) {
            bail!(Model, "{fwhat}: defined twice");
        }
        if f.role.is_some() {
            bail!(
                Model,
                "{fwhat}: role: only the fields of an event source (`event_sources:`) take a role"
            );
        }
        if f.with_results {
            bail!(
                Model,
                "{fwhat}: with_results: only the fields of an event source or an event (`event_sources:`, `events:`) stand beside results"
            );
        }
        let mut shown = Shown::default();
        let kind = match &f.kind {
            None if f.derive.is_some() => FieldKind::String,
            None => bail!(Model, "{fwhat}: give it a type"),
            Some(RawTypeRef::Inline(raw)) => {
                let kind = build_kind(raw, &fwhat)?;
                shown = value_display(raw, &kind, &fwhat, display)?;
                kind
            }
            Some(RawTypeRef::Name(n)) => match named.iter().find(|(name, ..)| name == n) {
                Some((_, k, s)) => {
                    shown = s.clone();
                    k.clone()
                }
                None => match n.as_str() {
                    "string" => FieldKind::String,
                    "bool" => FieldKind::Bool,
                    "url" => FieldKind::Url,
                    "text" => FieldKind::Text,
                    "markdown" => FieldKind::Markdown,
                    "int" => FieldKind::Int {
                        min: None,
                        max: None,
                    },
                    "float" => FieldKind::Float {
                        min: None,
                        max: None,
                    },
                    "enum" | "pattern" => bail!(
                        Model,
                        "{fwhat}: '{n}' needs parameters; define it under field_types or inline"
                    ),
                    _ => bail!(Model, "{fwhat}: unknown type '{n}'"),
                },
            },
        };
        if f.multiple {
            match &kind {
                FieldKind::Enum(values) => {
                    if let Some(v) = values.iter().find(|v| v.contains(',')) {
                        bail!(
                            Model,
                            "{fwhat}: a multiple field's values are written separated by commas, so the value '{v}' cannot hold one"
                        );
                    }
                }
                FieldKind::Pattern(_) | FieldKind::String => {}
                other => bail!(
                    Model,
                    "{fwhat}: only enum, pattern and string fields can be multiple, not {}",
                    other.describe()
                ),
            }
            if f.unique {
                bail!(
                    Model,
                    "{fwhat}: a unique field holds one value; it cannot be multiple"
                );
            }
        }
        if kind.is_long() && f.unique {
            bail!(
                Model,
                "{fwhat}: a {} field holds several lines; it cannot be unique",
                kind.describe().split(' ').next().unwrap_or("text")
            );
        }
        if f.name == "key" && !f.unique {
            bail!(
                Model,
                "{fwhat}: a field named 'key' is the item's key: add unique: true, or give it another name"
            );
        }
        if f.derive.is_some() {
            for (bad, set) in [
                ("required", f.required),
                ("show", f.show),
                ("multiple", f.multiple),
            ] {
                if set {
                    bail!(
                        Model,
                        "{fwhat}: a derived field is computed, never written: '{bad}' does not apply"
                    );
                }
            }
        }
        let links = match &f.autolinks {
            Some(_) if !kind.is_long() => bail!(
                Model,
                "{fwhat}: autolinks: only text and markdown fields take autolinks; {} values are one line, shown in rows and tables",
                kind.describe().split(' ').next().unwrap_or("string")
            ),
            Some(names) => match autolinks {
                Some(a) => Some(
                    a.resolve(names)
                        .map_err(|e| err!(Model, "{fwhat}: autolinks: {e}"))?,
                ),
                // The rules failed: their own errors say why.
                None => None,
            },
            None => None,
        };
        let typed = f.kind.is_some();
        // One written on the field has its place from the item type.
        let enum_type = match (&f.kind, &kind) {
            (Some(RawTypeRef::Name(n)), FieldKind::Enum(_)) => Some(format!("field_types[{n}]")),
            _ => None,
        };
        let label = match f.label.as_deref().map(str::trim) {
            Some("") => bail!(
                Model,
                "{fwhat}: label: give the text views show, or leave it out"
            ),
            Some(l) if l.contains('\n') => bail!(Model, "{fwhat}: label: one line"),
            l => l.map(str::to_string),
        };
        fields.push(FieldDef {
            name: f.name,
            kind,
            type_from: shown.from,
            required: f.required,
            unique: f.unique,
            show: f.show,
            with_results: false,
            suspect: f.suspect.unwrap_or(true),
            multiple: f.multiple,
            derive: f
                .derive
                .map(|d| std::sync::Arc::new(crate::derive::Derive::unbuilt(d, typed))),
            autolinks: links,
            label,
            value_case: shown.case,
            labels: shown.labels,
            done: shown.done,
            enum_type,
            as_written: false,
            here: None,
        });
    }
    // Two names reading the same could not be told apart in a view: refused where the
    // model chose the names' style or a label; otherwise (a model written before
    // `display:`) such fields keep their names as written.
    let names: Vec<(String, String)> = (fields.iter())
        .map(|f| (f.name.clone(), f.shown_name(display).into_owned()))
        .collect();
    if let Some((a, b, text)) = crate::display::tie(&names) {
        let tied = crate::display::tied(&names);
        if names_set || tied.iter().any(|&i| fields[i].label.is_some()) {
            bail!(
                Model,
                "{what}: the fields '{a}' and '{b}' both read '{text}'; give one a `label`"
            );
        }
        for i in tied {
            fields[i].as_written = true;
        }
    }
    Ok(fields)
}

/// A field type's `display:` and `labels:`, for its fixed values.
#[derive(Debug, Clone, Default)]
struct Shown {
    case: Option<Case>,
    labels: BTreeMap<String, String>,
    /// An enum's `done:`.
    done: Vec<String>,
    /// The project that defines the type, when it is another one.
    from: Option<String>,
}

/// The `display:` and `labels:` of a field type of kind `kind`, checked: only for enum and
/// bool, labels only for its values, and no two values reading the same.
fn value_display(
    raw: &RawFieldType,
    kind: &FieldKind,
    what: &str,
    display: &Display,
) -> Result<Shown> {
    let values: Vec<String> = match kind {
        FieldKind::Enum(v) => v.clone(),
        FieldKind::Bool => vec!["true".into(), "false".into()],
        _ => {
            for (key, present) in [
                ("display", raw.display.is_some()),
                ("labels", raw.labels.is_some()),
            ] {
                if present {
                    bail!(
                        Model,
                        "{what}: '{key}' is only for the fixed values of enum and bool types, not type '{}'",
                        raw.kind
                    );
                }
            }
            return Ok(Shown::default());
        }
    };
    let case = match raw.display.as_deref() {
        None => None,
        Some(c) => Some(Case::parse(c).ok_or_else(|| {
            err!(
                Model,
                "{what}: display: '{c}' is not a style (expected {})",
                Case::NAMES.join(", ")
            )
        })?),
    };
    let mut labels = BTreeMap::new();
    for (value, label) in raw.labels.iter().flatten() {
        if !values.contains(value) {
            bail!(
                Model,
                "{what}: labels: '{value}' is not one of its values ({})",
                values.join(", ")
            );
        }
        let label = label.trim();
        if label.is_empty() || label.contains('\n') {
            bail!(Model, "{what}: labels: '{value}' needs one line of text");
        }
        if labels.insert(value.clone(), label.to_string()).is_some() {
            bail!(Model, "{what}: labels: '{value}' is given twice");
        }
    }
    let shown: Vec<(String, String)> = (values.iter())
        .map(|v| {
            let text = match labels.get(v) {
                Some(l) => l.clone(),
                None => crate::display::styled(v, case.unwrap_or(display.values), &display.words)
                    .into_owned(),
            };
            (v.clone(), text)
        })
        .collect();
    if let Some((a, b, text)) = crate::display::tie(&shown) {
        bail!(
            Model,
            "{what}: the values '{a}' and '{b}' both read '{text}'; give one a label (`labels: {{{b}: …}}`)"
        );
    }
    Ok(Shown {
        case,
        labels,
        done: raw.done.clone().unwrap_or_default(),
        from: None,
    })
}

/// Refuse an enum's value that no field can have, since a value is read without the spaces
/// around it and an empty one is none (SW-MODEL-3), and one listed twice.
fn check_values(values: &[String], what: &str) -> Result<()> {
    for (i, v) in values.iter().enumerate() {
        if v.trim().is_empty() {
            bail!(
                Model,
                "{what}: values: '{v}' is empty, which counts as no value; leave it out"
            );
        }
        if v.trim() != v {
            bail!(
                Model,
                "{what}: values: '{v}' has a space at its start or end, which a field's value is \
                 read without; write '{}'",
                v.trim()
            );
        }
        if values[..i].contains(v) {
            bail!(Model, "{what}: values: '{v}' is listed twice");
        }
    }
    Ok(())
}

/// Refuse an enum's `done:` that names no value, one the type lacks, or one twice.
fn check_done(done: Option<&[String]>, values: &[String], what: &str) -> Result<()> {
    let Some(done) = done else { return Ok(()) };
    if done.is_empty() {
        bail!(
            Model,
            "{what}: done: name the values that mean done, or leave it out"
        );
    }
    for (i, v) in done.iter().enumerate() {
        if !values.contains(v) {
            bail!(
                Model,
                "{what}: done: '{v}' is not one of its values ({})",
                values.join(", ")
            );
        }
        if done[..i].contains(v) {
            bail!(Model, "{what}: done: '{v}' is given twice");
        }
    }
    Ok(())
}

fn build_kind(raw: &RawFieldType, what: &str) -> Result<FieldKind> {
    if raw.from.is_some() {
        bail!(
            Model,
            "{what}: from: only an entry under field_types takes a type from another project; name it here"
        );
    }
    if raw.kind.is_empty() {
        bail!(Model, "{what}: 'type' is missing");
    }
    let no = |present: bool, key: &str| -> Result<()> {
        if present {
            bail!(
                Model,
                "{what}: '{key}' is not valid for type '{}'",
                raw.kind
            );
        }
        Ok(())
    };
    let has_range = raw.min.is_some() || raw.max.is_some();
    let kind = match raw.kind.as_str() {
        "string" | "bool" | "url" | "text" | "markdown" => {
            no(raw.values.is_some(), "values")?;
            no(has_range, "min/max")?;
            no(raw.regex.is_some(), "regex")?;
            no(raw.done.is_some(), "done")?;
            match raw.kind.as_str() {
                "string" => FieldKind::String,
                "url" => FieldKind::Url,
                "text" => FieldKind::Text,
                "markdown" => FieldKind::Markdown,
                _ => FieldKind::Bool,
            }
        }
        "int" | "float" => {
            no(raw.values.is_some(), "values")?;
            no(raw.regex.is_some(), "regex")?;
            no(raw.done.is_some(), "done")?;
            if let (Some(a), Some(b)) = (raw.min, raw.max)
                && a > b
            {
                bail!(Model, "{what}: min ({a}) is greater than max ({b})");
            }
            if raw.kind == "int" {
                let int = |v: Option<f64>, key: &str| -> Result<Option<i64>> {
                    match v {
                        Some(v) if v.fract() != 0.0 => {
                            bail!(Model, "{what}: {key} must be a whole number for type 'int'")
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
                bail!(Model, "{what}: an enum needs a non-empty 'values' list");
            }
            check_values(&values, what)?;
            check_done(raw.done.as_deref(), &values, what)?;
            FieldKind::Enum(values)
        }
        "pattern" => {
            no(raw.values.is_some(), "values")?;
            no(has_range, "min/max")?;
            no(raw.done.is_some(), "done")?;
            let src = raw
                .regex
                .as_deref()
                .ok_or_else(|| err!(Model, "{what}: a pattern needs a 'regex'"))?;
            let re = Regex::new(&format!("^(?:{src})$"))
                .map_err(|e| err!(Model, "{what}: invalid regex: {e}"))?;
            FieldKind::Pattern(re)
        }
        other => bail!(
            Model,
            "{what}: unknown type '{other}' (expected string, int, float, bool, url, text, markdown, enum or pattern)"
        ),
    };
    Ok(kind)
}

impl Model {
    /// The model in `text`, read from `model_path` in `root`, with the definitions it
    /// takes from other projects read as they are now, found with this process's
    /// locations (ADR 0048).
    pub fn from_str(text: &str, root: &Path, model_path: &Path) -> Result<Model> {
        Model::from_str_with(text, root, model_path, &super::shared::Live::process())
    }

    /// [`Model::from_str`], with the projects it takes definitions from read through
    /// `sources` (an old version, other locations).
    pub fn from_str_with(
        text: &str,
        root: &Path,
        model_path: &Path,
        sources: &dyn super::shared::Sources,
    ) -> Result<Model> {
        Model::checked(text, root, model_path, sources).map_err(|e| {
            // Whatever else is wrong of it: what is written between the marker lines is
            // two versions at once.
            let file = model_path.file_name().unwrap_or_default().to_string_lossy();
            match crate::scan::yaml_conflict::told(&file, text) {
                Some(said) => err!(Model, "{said}{}", crate::scan::yaml_conflict::AGAIN),
                None => e,
            }
        })
    }

    fn checked(
        text: &str,
        root: &Path,
        model_path: &Path,
        sources: &dyn super::shared::Sources,
    ) -> Result<Model> {
        // YAML 1.2 booleans: `yes`, `no`, `y`, `on` stay strings (enum values often use them).
        let opts = serde_saphyr::options! { strict_booleans: true };
        let mut raw: RawModel =
            serde_saphyr::from_str_with_options(text, opts).map_err(|e| err!(Model, "{e}"))?;
        // Every problem is collected, so that one run reports them all.
        let mut errors: Vec<crate::Error> = Vec::new();
        // The definitions taken from other projects, put in before anything is checked.
        // Names of field types and item types that failed: errors that only say they are
        // unknown elsewhere would repeat the first one.
        let mut broken: BTreeSet<String> = BTreeSet::new();
        let took = match super::shared::take(&mut raw, root, sources) {
            Ok(t) => t,
            Err((es, names)) => {
                errors.extend(es);
                broken.extend(names);
                super::shared::Took::default()
            }
        };

        let origin = |kind: Kind, name: &str| took.origin(kind, name);

        // File types: built-ins, overridden or extended by the model.
        let registry = Registry::builtin();
        let mut files = builtin_files(&registry);
        let mut seen = BTreeSet::new();
        // The model's `line_width`: the default of every file type that sets none.
        let top_width = match raw.line_width {
            None | Some(0) => None,
            Some(w) if w < MIN_LINE_WIDTH => {
                errors.push(err!(
                    Model,
                    "line_width {w} is too small (at least {MIN_LINE_WIDTH}, or 0 for off)"
                ));
                None
            }
            Some(w) => Some(w),
        };
        for f in raw.files {
            let r: Result<()> = (|| {
                if !seen.insert(f.name.clone()) {
                    bail!(Model, "files: '{}' is defined twice", f.name);
                }
                let builtin = files.iter().find(|x| x.name == f.name).cloned();
                let mut format: Arc<dyn Format> = match (&f.syntax, &f.comments, &builtin) {
                    (Some(_), Some(_), _) => bail!(
                        Model,
                        "files '{}': give 'syntax' or 'comments', not both",
                        f.name
                    ),
                    (Some(name), None, _) => registry.get(name).ok_or_else(|| {
                        err!(
                            Model,
                            "files '{}': unknown syntax '{name}' (expected one of: {}; or declare \
                         a comment syntax with 'comments')",
                            f.name,
                            registry.names().join(", ")
                        )
                    })?,
                    (None, Some(c), _) => Arc::new(CommentFormat::new(comment_spec(&f.name, c)?)),
                    (None, None, Some(b)) => b.format.clone(),
                    (None, None, None) => bail!(
                        Model,
                        "files '{}': 'syntax' (or 'comments') is missing",
                        f.name
                    ),
                };
                let raw_ext = match (&f.extensions, &builtin) {
                    (Some(e), _) => e.clone(),
                    // Same format as the built-in: keep its extensions.
                    (None, Some(b)) if b.format.name() == format.name() => b.extensions.clone(),
                    (None, _) => bail!(Model, "files '{}': 'extensions' is missing", f.name),
                };
                if raw_ext.is_empty() {
                    bail!(Model, "files '{}': 'extensions' is empty", f.name);
                }
                let tags = match f.tags.as_deref() {
                    None => TagStyle::default(),
                    Some(_) if !format.layout().markdown => {
                        bail!(Model, "files '{}': 'tags' only applies to markdown", f.name)
                    }
                    // `visible` is the name from before fenced tags, which replaced code spans.
                    Some("fenced" | "visible") => TagStyle::Fenced,
                    Some("hidden") => TagStyle::Hidden,
                    Some(other) => bail!(
                        Model,
                        "files '{}': unknown tags '{other}' (expected fenced or hidden)",
                        f.name
                    ),
                };
                let anchors = match f.anchors.as_deref() {
                    None => builtin.as_ref().map(|b| b.anchors).unwrap_or_default(),
                    Some(_) if !format.layout().markdown => {
                        bail!(
                            Model,
                            "files '{}': 'anchors' only applies to markdown",
                            f.name
                        )
                    }
                    Some("github") => AnchorStyle::Github,
                    Some("gitlab") => AnchorStyle::Gitlab,
                    Some(other) => bail!(
                        Model,
                        "files '{}': unknown anchors '{other}' (expected github or gitlab)",
                        f.name
                    ),
                };
                let line_width = match f.line_width {
                    None => builtin.as_ref().and_then(|b| b.line_width).or(top_width),
                    Some(0) => None,
                    Some(w) if w < MIN_LINE_WIDTH => bail!(
                        Model,
                        "files '{}': line_width {w} is too small (at least {MIN_LINE_WIDTH}, or 0 for off)",
                        f.name
                    ),
                    Some(w) => Some(w),
                };
                let extensions: Vec<String> = raw_ext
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
                if let Some(c) = &f.comments {
                    // Give the declared format its file type's extensions.
                    let mut spec = comment_spec(&f.name, c)?;
                    spec.extensions = extensions.clone();
                    format = Arc::new(CommentFormat::new(spec));
                }
                let comment = match f.comment.as_deref().map(str::trim) {
                    None => builtin
                        .as_ref()
                        .filter(|b| b.format.name() == format.name())
                        .and_then(|b| b.comment.clone()),
                    Some(c) => {
                        let styles = format.comment_styles();
                        if styles.is_empty() {
                            bail!(
                                Model,
                                "files '{}': 'comment' only applies to comment formats",
                                f.name
                            );
                        }
                        Some(styles.iter().find(|s| s.name() == c).cloned().ok_or_else(|| {
                        err!(
                            Model,
                            "files '{}': unknown comment style '{c}' (expected one of: {})",
                            f.name,
                            styles.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ")
                        )
                    })?)
                    }
                };
                let title = match &f.title {
                    Some(t) => Some(title_source(t, &format!("files '{}'", f.name), None)?),
                    None => builtin.as_ref().and_then(|b| b.title.clone()),
                };
                let ft = FileType {
                    name: f.name,
                    format,
                    extensions,
                    tags,
                    comment,
                    title,
                    line_width,
                    write_results: f
                        .write_results
                        .or_else(|| builtin.as_ref().and_then(|b| b.write_results)),
                    anchors,
                };
                match files.iter_mut().find(|x| x.name == ft.name) {
                    Some(existing) => *existing = ft,
                    None => files.push(ft),
                }
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
            }
        }
        // An extension the model gives a file type is that type's: a built-in file type the
        // model does not list gives it up (`.inl` declared for another language).
        let declared: Vec<String> = (files.iter())
            .filter(|f| seen.contains(&f.name))
            .flat_map(|f| f.extensions.iter().cloned())
            .collect();
        for ft in files.iter_mut().filter(|f| !seen.contains(&f.name)) {
            ft.line_width = top_width;
            ft.extensions.retain(|e| !declared.contains(e));
        }

        // How views show names and values, which field types and fields refine.
        let mut display = Display::default();
        // The model chose how names read: their style or its words.
        let names_set =
            (raw.display.as_ref()).is_some_and(|d| d.names.is_some() || !d.words.is_empty());
        if let Some(d) = raw.display {
            for (key, value, slot) in [
                ("names", d.names, &mut display.names),
                ("values", d.values, &mut display.values),
            ] {
                match value.as_deref().map(|v| (v, Case::parse(v))) {
                    None => {}
                    Some((_, Some(c))) => *slot = c,
                    Some((v, None)) => errors.push(err!(
                        Model,
                        "display.{key}: '{v}' is not a style (expected {})",
                        Case::NAMES.join(", ")
                    )),
                }
            }
            for w in d.words {
                if let Some(o) = (display.words.iter()).find(|o| o.eq_ignore_ascii_case(&w)) {
                    errors.push(err!(
                        Model,
                        "display.words: '{w}' and '{o}' are one word; keep the spelling views show"
                    ));
                } else if crate::display::is_word(&w) {
                    display.words.push(w);
                } else {
                    errors.push(err!(
                        Model,
                        "display.words: '{w}' is not one word (letters and digits, spelled as views show it)"
                    ));
                }
            }
        }

        // Named field types.
        let mut named: Vec<(String, FieldKind, Shown)> = Vec::new();
        let mut done_types: Vec<DoneType> = Vec::new();
        for ft in &raw.field_types {
            let broken_name = ft.name.clone();
            let r: Result<()> = (|| {
                let name = ft
                    .name
                    .clone()
                    .ok_or_else(|| err!(Model, "field_types: an entry has no 'name'"))?;
                if super::shared::BUILT_IN.contains(&name.as_str()) {
                    bail!(Model, "field_types: '{name}' is a built-in type name");
                }
                if named.iter().any(|(n, ..)| *n == name) {
                    bail!(Model, "field_types: '{name}' is defined twice");
                }
                let what = format!("field_types '{name}'{}", origin(Kind::FieldType, &name));
                let kind = build_kind(ft, &what)?;
                let mut shown = value_display(ft, &kind, &what, &display)?;
                shown.from = took.find(Kind::FieldType, &name).map(|t| t.home.clone());
                if let FieldKind::Enum(values) = &kind {
                    let path = format!("field_types[{name}]");
                    done_types.push(DoneType {
                        shown: match &shown.from {
                            Some(home) => format!("{path} (from {home})"),
                            None => path.clone(),
                        },
                        path,
                        values: values.clone(),
                        done: shown.done.clone(),
                    });
                }
                named.push((name, kind, shown));
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
                broken.extend(broken_name);
            }
        }

        // Autolinks, before the item types and fields that name them.
        let autolinks = match Autolinks::compile(raw.autolinks) {
            Ok(a) => Some(a),
            Err(es) => {
                errors.extend(es.into_iter().map(|e| err!(Model, "{e}")));
                None
            }
        };

        // Items.
        let mut items: Vec<ItemType> = Vec::new();
        for it in raw.items {
            let broken_name = Some(it.name.clone());
            let r: Result<()> = (|| {
                let what = format!("items '{}'{}", it.name, origin(Kind::Item, &it.name));
                if !is_name(&it.name) {
                    bail!(
                        Model,
                        "{what}: not a valid name (letters, digits, '_', '-', '.')"
                    );
                }
                if it.name.starts_with("tyr-") {
                    bail!(
                        Model,
                        "{what}: names starting with 'tyr-' are tyr's own (documents are the built-in '{DOC_TYPE}'; give them fields under `documents:`)"
                    );
                }
                if it.name == "any" {
                    // Coverage names a rule over every type `any` (`item_types: [any]`).
                    bail!(
                        Model,
                        "{what}: the name is reserved: coverage says 'any' for a rule over every item type; rename the type"
                    );
                }
                if items.iter().any(|x| x.name == it.name) {
                    bail!(Model, "{what}: defined twice");
                }
                let item_files = it.files.into_vec();
                for f in &item_files {
                    if !files.iter().any(|x| x.name == *f) {
                        bail!(Model, "{what}: unknown file type '{f}'");
                    }
                }
                let paths = it.paths.into_vec();
                let path_set = if paths.is_empty() {
                    None
                } else {
                    let mut b = GlobSetBuilder::new();
                    for p in &paths {
                        b.add(
                            Glob::new(p)
                                .map_err(|e| err!(Model, "{what}: invalid path glob: {e}"))?,
                        );
                    }
                    Some(b.build().map_err(|e| err!(Model, "{what}: {e}"))?)
                };
                let template = match it.template {
                    Some(t) => {
                        let p = root.join(&t);
                        if !crate::store::is_file(&p) {
                            bail!(
                                Model,
                                "{what}: template '{t}' not found (looked for {})",
                                p.display()
                            );
                        }
                        Some(p)
                    }
                    None => None,
                };
                let inline: Vec<String> = (it.fields.iter())
                    .filter(|f| matches!(f.kind, Some(RawTypeRef::Inline(_))))
                    .map(|f| f.name.clone())
                    .collect();
                let mut fields = build_fields(
                    it.fields,
                    &what,
                    &named,
                    autolinks.as_ref(),
                    &display,
                    names_set,
                )?;
                if let Some(t) = took.find(Kind::Item, &it.name) {
                    for f in &mut fields {
                        if t.fields_added.contains(&f.name) {
                            f.here = Some(Here::Added);
                        } else if t.key_type_here.as_ref() == Some(&f.name) {
                            f.here = Some(Here::Type);
                        }
                    }
                }
                let home = took.find(Kind::Item, &it.name).map(|t| &t.home);
                for f in fields.iter_mut().filter(|f| inline.contains(&f.name)) {
                    let FieldKind::Enum(values) = &f.kind else {
                        continue;
                    };
                    let place =
                        |from: &str| format!("items[{}]{from}.fields[{}].type", it.name, f.name);
                    // One this model adds to the type is its own.
                    let from = (home.filter(|_| f.here.is_none()))
                        .map_or(String::new(), |h| format!(" (from {h})"));
                    let one = DoneType {
                        path: place(""),
                        shown: place(&from),
                        values: values.clone(),
                        done: f.done.clone(),
                    };
                    f.enum_type = Some(one.path.clone());
                    done_types.push(one);
                }
                let text_links = match (&it.autolinks, &autolinks) {
                    (Some(names), Some(a)) => Some(
                        a.resolve(names)
                            .map_err(|e| err!(Model, "{what}: autolinks: {e}"))?,
                    ),
                    _ => None,
                };
                let title = it
                    .title
                    .as_ref()
                    .map(|t| title_source(t, &what, Some(&fields)))
                    .transpose()?;
                let required_words = match &it.required_words {
                    None => Vec::new(),
                    Some(w) if w.is_empty() => bail!(
                        Model,
                        "{what}: required_words: give at least one word, or leave it out"
                    ),
                    Some(w) => w
                        .iter()
                        .map(|w| {
                            let w = w.trim();
                            if w.is_empty() || !w.chars().all(char::is_alphanumeric) {
                                Err(err!(
                                    Model,
                                    "{what}: required_words: '{w}' is not a single word"
                                ))
                            } else {
                                Ok(w.to_lowercase())
                            }
                        })
                        .collect::<Result<Vec<_>>>()?,
                };
                let forbidden_words = match &it.forbidden_words {
                    None => Vec::new(),
                    Some(w) if w.is_empty() => bail!(
                        Model,
                        "{what}: forbidden_words: give at least one word, or leave it out"
                    ),
                    Some(w) => w
                        .iter()
                        .map(|w| {
                            // The check compares words: `user-friendly` is `user friendly`,
                            // `e.g.` is `e g`; an entry needs one.
                            let w = w.trim();
                            if w.chars().any(char::is_alphanumeric) && !w.contains('\n') {
                                Ok(w.to_string())
                            } else {
                                Err(err!(
                                    Model,
                                    "{what}: forbidden_words: '{w}' has no word in it"
                                ))
                            }
                        })
                        .collect::<Result<Vec<_>>>()?,
                };
                let required_paragraphs = match &it.required_paragraphs {
                    None => Vec::new(),
                    Some(p) if p.is_empty() => bail!(
                        Model,
                        "{what}: required_paragraphs: give at least one start, or leave it out"
                    ),
                    Some(p) => p
                        .iter()
                        .map(|p| {
                            let t = p.trim();
                            if t.is_empty() || t.contains('\n') {
                                Err(err!(
                                    Model,
                                    "{what}: required_paragraphs: '{p}' is not the start of a line"
                                ))
                            } else {
                                Ok(t.to_string())
                            }
                        })
                        .collect::<Result<Vec<_>>>()?,
                };
                if it.one_requirement && required_words.is_empty() {
                    bail!(
                        Model,
                        "{what}: one_requirement needs required_words, the words that make a sentence a requirement"
                    );
                }
                items.push(ItemType {
                    name: it.name,
                    files: item_files,
                    paths,
                    path_set,
                    template,
                    fields,
                    title,
                    required_words,
                    forbidden_words,
                    required_paragraphs,
                    one_requirement: it.one_requirement,
                    selection: it.selection,
                    test_function: it.test_function,
                    derived: Vec::new(),
                    autolinks: text_links,
                });
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
                broken.extend(broken_name);
            }
        }
        if items.is_empty() && errors.is_empty() {
            errors.push(err!(Model, "the model defines no items"));
        }

        // The project's id and the projects it may link into.
        const ID_FORM: &str =
            "lower-case letters, digits, '.', '_' and '-', in parts joined by '/'";
        let id = raw.id.map(|i| i.trim().to_string());
        if let Some(i) = &id
            && !is_project_id(i)
        {
            errors.push(err!(
                Model,
                "id: '{i}' is not a valid project id ({ID_FORM})"
            ));
        }
        let mut externals: Vec<ExternalDecl> = Vec::new();
        for e in raw.externals {
            let r: Result<()> = (|| {
                let eid = e.id.trim().to_string();
                if !is_project_id(&eid) {
                    bail!(
                        Model,
                        "externals: '{eid}' is not a valid project id ({ID_FORM})"
                    );
                }
                if id.as_deref() == Some(eid.as_str()) {
                    bail!(Model, "externals: '{eid}' is this project itself");
                }
                if externals.iter().any(|x| x.id == eid) {
                    bail!(Model, "externals: '{eid}' is listed twice");
                }
                let path = e.path.map(|p| p.trim().to_string());
                if path.as_deref() == Some("") {
                    bail!(Model, "externals '{eid}': 'path' is empty");
                }
                let url = e.url.map(|u| u.trim().to_string());
                if let Some(u) = &url
                    && (u.is_empty() || u.contains(char::is_control))
                {
                    bail!(
                        Model,
                        "externals '{eid}': 'url' must be one line that says where to get the project"
                    );
                }
                let version = e.version.map(|v| v.trim().to_string());
                if let Some(v) = &version
                    && !super::shared::is_version(v)
                {
                    bail!(
                        Model,
                        "externals '{eid}': 'version' must name a tag or a commit of that project's repository, such as v2.0, not '{}'",
                        v.replace(char::is_control, " ")
                    );
                }
                externals.push(ExternalDecl {
                    id: eid,
                    path,
                    url,
                    version,
                    readonly: e.readonly,
                });
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
            }
        }
        if !externals.is_empty() && id.is_none() {
            errors.push(err!(
                Model,
                "externals: a project that refers to others needs an id of its own; add `id: …`"
            ));
        }

        // Documents.
        let mut documents = ItemType {
            name: DOC_TYPE.to_string(),
            files: Vec::new(),
            paths: Vec::new(),
            path_set: None,
            template: None,
            fields: Vec::new(),
            title: None,
            required_words: Vec::new(),
            forbidden_words: Vec::new(),
            required_paragraphs: Vec::new(),
            one_requirement: false,
            selection: false,
            test_function: false,
            derived: Vec::new(),
            autolinks: None,
        };
        if let Some(d) = raw.documents {
            let r: Result<()> = (|| {
                let what = "documents";
                let fields = build_fields(
                    d.fields,
                    what,
                    &named,
                    autolinks.as_ref(),
                    &display,
                    names_set,
                )?;
                if let Some(f) = fields.iter().find(|f| f.kind.is_long()) {
                    bail!(
                        Model,
                        "{what} field '{}': a document's fields are attributes of its <tyr-doc/>, one line each; text and markdown fields are for items",
                        f.name
                    );
                }
                if let Some(f) = fields
                    .iter()
                    .find(|f| DOC_FIELDS.contains(&f.name.as_str()))
                {
                    bail!(
                        Model,
                        "{what} field '{}': documents have it built in ({})",
                        f.name,
                        DOC_FIELDS.join(", ")
                    );
                }
                let paths = d.paths.into_vec();
                if !paths.is_empty() {
                    let mut b = GlobSetBuilder::new();
                    for p in &paths {
                        b.add(
                            Glob::new(p)
                                .map_err(|e| err!(Model, "{what}: invalid path glob: {e}"))?,
                        );
                    }
                    documents.path_set = Some(b.build().map_err(|e| err!(Model, "{what}: {e}"))?);
                }
                documents.paths = paths;
                documents.fields = fields;
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
            }
        }

        // Derived fields, now that every field is known.
        for e in crate::derive::build(&mut items, &mut documents) {
            // It starts with the item type's name.
            let from = (items.iter())
                .map(|t| (format!("items '{}'", t.name), origin(Kind::Item, &t.name)))
                .find(|(w, from)| !from.is_empty() && e.starts_with(w.as_str()));
            errors.push(match from {
                Some((w, from)) => {
                    let rest = &e[w.len()..];
                    let hint = match rest.contains(", which documents do not have") {
                        true => "; add it here under `documents: fields:`",
                        false => "",
                    };
                    err!(Model, "{w}{from}{rest}{hint}")
                }
                None => err!(Model, "{e}"),
            });
        }

        // Links.
        let mut links = Vec::new();
        let written = raw.links.len();
        for l in raw.links {
            let r: Result<()> = (|| {
                let what = match l.taken {
                    true => format!("links '{}'{}", l.name, origin(Kind::Link, &l.name)),
                    false => format!("links '{}'", l.name),
                };
                if !is_name(&l.name) {
                    bail!(
                        Model,
                        "{what}: not a valid name (letters, digits, '_', '-', '.')"
                    );
                }
                if l.name.starts_with("tyr-") {
                    bail!(Model, "{what}: names starting with 'tyr-' are tyr's own");
                }
                let from = l.from.into_vec();
                let to = l.to.into_vec();
                for t in &from {
                    if split_qualified(t).is_some() {
                        bail!(
                            Model,
                            "{what}: from '{t}': links are written in this project, so 'from' \
                         takes its own item types only"
                        );
                    }
                    if externals.iter().any(|e| e.id == *t) {
                        bail!(
                            Model,
                            "{what}: from: '{t}' is a project, and a link rule's from names item types; take the link type with `uses: {{links: [{}]}}` under externals '{t}'",
                            l.name
                        );
                    }
                    if !items.iter().any(|i| i.name == *t) {
                        bail!(Model, "{what}: unknown item type '{t}'");
                    }
                }
                for t in &to {
                    match split_qualified(t) {
                        // A type of another project: checked against its model when loaded.
                        Some((p, ty)) => {
                            if !externals.iter().any(|e| e.id == p) {
                                bail!(
                                    Model,
                                    "{what}: to '{t}': '{p}' is not listed under externals"
                                );
                            }
                            if ty != "*" && !is_name(ty) {
                                bail!(Model, "{what}: to '{t}': '{ty}' is not an item type name");
                            }
                        }
                        None if !items.iter().any(|i| i.name == *t) => {
                            let of = (!broken.contains(t))
                                .then(|| defined_by(t, &externals, root, sources))
                                .flatten()
                                .map_or(String::new(), |p| {
                                    format!("; project '{p}' has it: write \"{p}:{t}\"")
                                });
                            bail!(Model, "{what}: unknown item type '{t}'{of}");
                        }
                        None => {}
                    }
                }
                let direction = match l.direction.as_deref() {
                    None | Some("up") => Direction::Up,
                    Some("down") => Direction::Down,
                    Some(other) => bail!(
                        Model,
                        "{what}: direction must be 'up' or 'down', not '{other}'"
                    ),
                };
                // A rule taken from another project was read by that project's model.
                if l.outside_selection
                    && !l.taken
                    && !to.iter().any(|t| split_qualified(t).is_some())
                {
                    bail!(
                        Model,
                        "{what}: outside_selection is for links into another project, and `to` names no item type of one; write `to: <project id>:<type>`, or leave it out"
                    );
                }
                // A requirement that is wrong is told on its own: the rule stays, so that
                // what names its link is not reported too.
                let mut required = |key: &str, raw, subjects: &[String]| {
                    let scope = except::Scope::new(subjects, &items, &documents);
                    requirement(&what, &l.name, key, raw, &scope).unwrap_or_else(|mut e| {
                        if l.taken && e.message.contains(": items: ") {
                            e.message.push_str(TAKE_IT_TOO);
                        }
                        errors.push(e);
                        Requirement::default()
                    })
                };
                let incoming = required("require_incoming", l.require_incoming, &to);
                let outgoing = required("require_outgoing", l.require_outgoing, &from);
                links.push(LinkRule {
                    name: l.name,
                    from,
                    to,
                    direction,
                    require_incoming: incoming.severity,
                    require_outgoing: outgoing.severity,
                    incoming_any_of: incoming.any_of,
                    outgoing_any_of: outgoing.any_of,
                    incoming_except: incoming.except,
                    outgoing_except: outgoing.except,
                    review: l.review,
                    outside_selection: l.outside_selection,
                    taken: l.taken,
                });
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
            }
        }

        // A link records a fingerprint by its name, so rules of one name must agree on it.
        let mut disagree: BTreeSet<&str> = BTreeSet::new();
        for l in &links {
            let first = links.iter().find(|o: &&LinkRule| o.name == l.name);
            if first.is_some_and(|f| f.review != l.review) {
                disagree.insert(&l.name);
            }
        }
        for name in disagree {
            let theirs = (links.iter().find(|l| l.name == name && l.taken))
                .zip(took.find(Kind::Link, name))
                .map_or(String::new(), |(l, t)| {
                    format!(" ({}'s says review: {})", t.from, l.review)
                });
            errors.push(err!(
                Model,
                "links '{name}': its rules disagree on `review`{theirs}; a link records its target's fingerprint by its name, so give every '{name}' rule the same `review`"
            ));
        }

        // The links that meet a requirement must exist.
        for l in &links {
            for (key, names) in [
                ("require_incoming", &l.incoming_any_of),
                ("require_outgoing", &l.outgoing_any_of),
            ] {
                for n in names {
                    if !links.iter().any(|o| o.name == *n) {
                        errors.push(err!(
                            Model,
                            "links '{}': {key}: any_of names '{n}', which is not a link name",
                            l.name
                        ));
                    }
                }
            }
        }

        // Event sources and event types (ADR 0044).
        let (event_sources, events) = events(
            raw.event_sources,
            raw.events,
            &FieldContext {
                named: &named,
                autolinks: autolinks.as_ref(),
                display: &display,
                names_set,
            },
            &items,
            &documents,
            (&took, !broken.is_empty() || links.len() < written),
            &externals,
            &links,
            id.as_deref(),
            &mut errors,
        );

        // Layouts of the document view.
        let mut layouts: Vec<DocLayout> = Vec::new();
        for l in raw.layouts {
            let r: Result<()> = (|| {
                let what = format!("layouts '{}'", l.name);
                if !is_name(&l.name) {
                    bail!(
                        Model,
                        "{what}: not a valid name (letters, digits, '_', '-', '.')"
                    );
                }
                if layouts.iter().any(|x| x.name == l.name) {
                    bail!(Model, "{what}: defined twice");
                }
                let paths = l.paths.into_vec();
                let path_set = if paths.is_empty() {
                    None
                } else {
                    let mut b = GlobSetBuilder::new();
                    for p in &paths {
                        b.add(
                            Glob::new(p)
                                .map_err(|e| err!(Model, "{what}: invalid path glob: {e}"))?,
                        );
                    }
                    Some(b.build().map_err(|e| err!(Model, "{what}: {e}"))?)
                };
                let mut by_type = BTreeMap::new();
                for (ty, r) in l.items {
                    let types: Vec<&ItemType> = if ty == "*" {
                        items.iter().collect()
                    } else {
                        match items.iter().find(|i| i.name == ty) {
                            Some(i) => vec![i],
                            None => bail!(Model, "{what}: unknown item type '{ty}'"),
                        }
                    };
                    for (place, names) in [
                        ("left", &r.left),
                        ("right", &r.right),
                        ("before", &r.before),
                        ("after", &r.after),
                    ] {
                        for n in names {
                            if !LAYOUT_PROPERTIES.contains(&n.as_str())
                                && !types.iter().any(|t| t.field(n).is_some())
                            {
                                bail!(
                                    Model,
                                    "{what}: {ty}: {place}: '{n}' is not a field of {} (nor one of {})",
                                    if ty == "*" {
                                        "any item type".to_string()
                                    } else {
                                        format!("'{ty}'")
                                    },
                                    LAYOUT_PROPERTIES.join(", ")
                                );
                            }
                            if matches!(place, "left" | "right")
                                && types
                                    .iter()
                                    .any(|t| t.field(n).is_some_and(|f| f.kind.is_long()))
                            {
                                bail!(
                                    Model,
                                    "{what}: {ty}: {place}: '{n}' holds several lines: place it before or after the text"
                                );
                            }
                        }
                    }
                    by_type.insert(
                        ty,
                        ItemLayout {
                            left: r.left,
                            right: r.right,
                            before: r.before,
                            after: r.after,
                        },
                    );
                }
                layouts.push(DocLayout {
                    name: l.name,
                    paths,
                    path_set,
                    items: by_type,
                });
                Ok(())
            })();
            if let Err(e) = r {
                errors.push(e);
            }
        }

        let plain_keys = match raw.plain_keys.as_deref().map(str::trim) {
            None => None,
            Some("warn") => Some(super::PlainKeys::Warn),
            Some("fix") => Some(super::PlainKeys::Fix),
            Some(other) => {
                errors.push(err!(
                    Model,
                    "plain_keys: '{other}' is not one of warn, fix (leave it out to not look for keys in text)"
                ));
                None
            }
        };
        let broken_links = match raw.broken_links.as_deref().map(str::trim) {
            None => None,
            Some("warn") => Some(super::BrokenLinks::Warn),
            Some(other) => {
                errors.push(err!(
                    Model,
                    "broken_links: '{other}' is not one of warn (leave it out to not look for links that lead nowhere)"
                ));
                None
            }
        };
        let vcs = match raw.vcs.as_deref() {
            None => None,
            Some(v) => match crate::vcs::VcsKind::parse(v.trim()) {
                Ok(k) => k,
                Err(e) => {
                    errors.push(err!(Model, "vcs: {e}"));
                    None
                }
            },
        };
        errors.retain(|e| {
            !broken.iter().any(|b| {
                e.message.ends_with(&format!("unknown item type '{b}'"))
                    || e.message.contains(&format!("unknown item type '{b}' ("))
                    || e.message.ends_with(&format!("unknown type '{b}'"))
                    || e.message
                        .contains(&format!("sources: '{b}' is not an event source type"))
                    || e.message
                        .contains(&format!("default_event: '{b}' is not an event type"))
                    || e.message
                        .ends_with(&format!("through: '{b}' is not a link name"))
                    || e.message
                        .contains(&format!("any_of names '{b}', which is not a link name"))
            })
        });
        // The projects it lacks first, then its own faults.
        let (missing, mut errors): (Vec<_>, Vec<_>) =
            errors.into_iter().partition(|e| !e.missing.is_empty());
        if !missing.is_empty() {
            let missing = missing.into_iter().flat_map(|e| e.missing).collect();
            let e = super::shared::missing_error(missing);
            return Err(match errors.is_empty() {
                true => e,
                false => super::shared::beside_missing(e, model_path, &errors),
            });
        }
        match errors.len() {
            0 => {}
            1 => return Err(errors.remove(0)),
            n => bail!(
                Model,
                "{n} problems:\n{}",
                errors
                    .iter()
                    .map(|e| format!("- {}", e.message))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        }

        Ok(Model {
            id,
            externals,
            vcs,
            name: raw.name,
            root: root.to_path_buf(),
            model_path: model_path.to_path_buf(),
            index: None,
            files,
            items,
            links,
            layouts,
            documents,
            event_sources,
            events,
            write_results: raw.write_results.unwrap_or(true),
            link_text: raw.link_text.unwrap_or(false),
            plain_keys,
            broken_links,
            autolinks: autolinks.unwrap_or_default(),
            display,
            names_set,
            sha256: crate::model::sha256_hex(text.as_bytes()),
            read_at: None,
            known_gaps: Default::default(),
            held_in: None,
            taken: took.taken,
            done_types,
            taken_notes: took.notes,
            sources: took.sources,
        })
    }
}

/// What [`build_fields`] needs besides the fields.
struct FieldContext<'a> {
    named: &'a [(String, FieldKind, Shown)],
    autolinks: Option<&'a Autolinks>,
    display: &'a Display,
    names_set: bool,
}

/// The first of `externals` whose own model defines the item type `name`, for a refusal to
/// name: read only then.
fn defined_by<'a>(
    name: &str,
    externals: &'a [ExternalDecl],
    root: &Path,
    sources: &dyn super::shared::Sources,
) -> Option<&'a str> {
    let opts = serde_saphyr::options! { strict_booleans: true };
    (externals.iter())
        .find(|e| {
            (sources.read(root, e).ok())
                .and_then(|s| {
                    serde_saphyr::from_str_with_options::<RawModel>(&s.text, opts.clone()).ok()
                })
                .is_some_and(|m| m.items.iter().any(|i| i.name == name))
        })
        .map(|e| e.id.as_str())
}

/// The fields of an event source or event type, checked: one line each (they are
/// attributes), and none named as the tag's own attributes (`reserved`).
fn attribute_fields(
    mut raw: Vec<RawField>,
    what: &str,
    cx: &FieldContext,
    reserved: &[&str],
) -> Result<Vec<FieldDef>> {
    if let Some(f) = raw.iter().find(|f| reserved.contains(&f.name.as_str())) {
        bail!(
            Model,
            "{what} field '{}': the name is the tag's own attribute",
            f.name
        );
    }
    let with_results: Vec<bool> = (raw.iter_mut())
        .map(|f| std::mem::take(&mut f.with_results))
        .collect();
    let mut fields = build_fields(raw, what, cx.named, cx.autolinks, cx.display, cx.names_set)?;
    for (f, on) in fields.iter_mut().zip(with_results) {
        f.with_results = on;
    }
    if let Some(f) = fields.iter().find(|f| f.kind.is_long()) {
        bail!(
            Model,
            "{what} field '{}': fields here are attributes, one line each; text and markdown fields are for items",
            f.name
        );
    }
    if let Some(f) = fields.iter().find(|f| f.derive.is_some()) {
        bail!(
            Model,
            "{what} field '{}': fields here are written by the run, not derived",
            f.name
        );
    }
    if let Some(f) = fields.iter().find(|f| f.unique) {
        bail!(
            Model,
            "{what} field '{}': fields here cannot be unique",
            f.name
        );
    }
    Ok(fields)
}

/// The model's `event_sources:` and `events:`, checked (ADR 0044); each problem is added
/// to `errors`, and the type it is about left out (what names it is no problem of its own).
/// `broken`: some item type, field type or link failed, so that the fields its rules may
/// read are not known; `took`: what the model takes, named in messages.
#[allow(clippy::too_many_arguments)]
fn events(
    raw_sources: Vec<RawEventSource>,
    raw_events: Vec<RawEvent>,
    cx: &FieldContext,
    items: &[ItemType],
    documents: &ItemType,
    (took, broken): (&Took, bool),
    externals: &[ExternalDecl],
    links: &[LinkRule],
    id: Option<&str>,
    errors: &mut Vec<crate::Error>,
) -> (Vec<EventSourceType>, Vec<EventType>) {
    let name_ok = |what: &str, name: &str| -> Result<()> {
        if !is_name(name) {
            bail!(
                Model,
                "{what}: not a valid name (letters, digits, '_', '-', '.')"
            );
        }
        if name.starts_with("tyr-") {
            bail!(Model, "{what}: names starting with 'tyr-' are tyr's own");
        }
        Ok(())
    };
    // The names of the types left out: their own problem is told, not also that what names
    // them names nothing.
    let mut dropped_sources: Vec<String> = Vec::new();
    let mut dropped_events: Vec<String> = Vec::new();
    let mut sources: Vec<EventSourceType> = Vec::new();
    for s in raw_sources {
        let name = s.name.clone();
        let r: Result<()> = (|| {
            let what = format!(
                "event_sources '{}'{}",
                s.name,
                took.origin(Kind::EventSource, &s.name)
            );
            name_ok(&what, &s.name)?;
            if sources.iter().any(|x| x.name == s.name) {
                bail!(Model, "{what}: defined twice");
            }
            let mut commit = None;
            let mut fields = Vec::new();
            for mut f in s.fields {
                match f.role.take().as_deref().map(str::trim) {
                    None => {}
                    Some("commit") if commit.is_none() => commit = Some(f.name.clone()),
                    Some("commit") => bail!(
                        Model,
                        "{what} field '{}': role: one field names the commit, and '{}' does",
                        f.name,
                        commit.unwrap_or_default()
                    ),
                    Some(other) => bail!(
                        Model,
                        "{what} field '{}': role: '{other}' is not a role (the one role is commit)",
                        f.name
                    ),
                }
                fields.push(f);
            }
            let fields = attribute_fields(fields, &what, cx, &["type"])?;
            let def = EventSourceType {
                name: s.name,
                default_event: s.default_event.map(|d| d.trim().to_string()),
                fields,
                commit,
                expect_each: s.expect_each.unwrap_or_default().into_vec(),
            };
            expected_runs(&def, &what)?;
            sources.push(def);
            Ok(())
        })();
        if let Err(e) = r {
            errors.push(e);
            dropped_sources.push(name);
        }
    }
    let mut events: Vec<EventType> = Vec::new();
    let selection_types: Vec<&str> = (items.iter())
        .filter(|t| t.selection)
        .map(|t| t.name.as_str())
        .collect();
    let project = id.unwrap_or("this project");
    for e in raw_events {
        let name = e.name.clone();
        let r: Result<()> = (|| {
            let what = format!("events '{}'{}", e.name, took.origin(Kind::Event, &e.name));
            name_ok(&what, &e.name)?;
            if events.iter().any(|x| x.name == e.name) {
                bail!(Model, "{what}: defined twice");
            }
            let label = match e.label.as_deref().map(str::trim) {
                Some("") => bail!(
                    Model,
                    "{what}: label: give the name reports use, or leave it out"
                ),
                Some(l) if l.contains('\n') => bail!(Model, "{what}: label: one line"),
                Some(l) => l.to_string(),
                None => crate::display::styled(&e.name, cx.display.names, &cx.display.words)
                    .into_owned(),
            };
            let sources_named = e.sources.into_vec();
            for s in &sources_named {
                if !sources.iter().any(|x| x.name == *s) && !dropped_sources.contains(s) {
                    bail!(
                        Model,
                        "{what}: sources: '{s}' is not an event source type (under event_sources)"
                    );
                }
            }
            let targets = e.targets.into_vec();
            if targets.is_empty() {
                bail!(
                    Model,
                    "{what}: targets: give the item types its events annotate"
                );
            }
            for t in &targets {
                match split_qualified(t) {
                    Some((p, ty)) => {
                        if !externals.iter().any(|x| x.id == p) {
                            bail!(
                                Model,
                                "{what}: targets '{t}': '{p}' is not listed under externals"
                            );
                        }
                        if ty != "*" && !is_name(ty) {
                            bail!(
                                Model,
                                "{what}: targets '{t}': '{ty}' is not an item type name"
                            );
                        }
                    }
                    None if !items.iter().any(|i| i.name == *t) => {
                        bail!(Model, "{what}: targets: unknown item type '{t}'");
                    }
                    None => {}
                }
            }
            let fields = attribute_fields(e.fields, &what, cx, &["type", "target"])?;
            let outcome = match e.outcome {
                None => None,
                Some(o) => {
                    let Some(fd) = fields.iter().find(|f| f.name == o.field) else {
                        bail!(
                            Model,
                            "{what}: outcome: field '{}' is not one of its fields",
                            o.field
                        );
                    };
                    if fd.multiple {
                        bail!(
                            Model,
                            "{what}: outcome: field '{}' holds several values; the outcome is judged by one",
                            o.field
                        );
                    }
                    let pass = o.pass.unwrap_or_default();
                    let fail = o.fail.unwrap_or_default();
                    if pass.is_empty() {
                        bail!(Model, "{what}: outcome: pass: give the values that pass");
                    }
                    for v in pass.iter().chain(&fail) {
                        if let Err(why) = fd.parse(v) {
                            bail!(
                                Model,
                                "{what}: outcome: '{v}' is not a value of field '{}': {why}",
                                o.field
                            );
                        }
                    }
                    if let Some(v) = pass.iter().find(|v| fail.contains(v)) {
                        bail!(Model, "{what}: outcome: '{v}' both passes and fails");
                    }
                    let through = o.through.into_vec();
                    for l in &through {
                        // `PROJECT:LINK`: a link type of an external whose items it targets.
                        if let Some((p, name)) = split_qualified(l) {
                            if !externals.iter().any(|x| x.id == p) {
                                bail!(
                                    Model,
                                    "{what}: outcome: through '{l}': '{p}' is not listed under externals"
                                );
                            }
                            if !is_name(name) {
                                bail!(
                                    Model,
                                    "{what}: outcome: through '{l}': '{name}' is not a link name"
                                );
                            }
                            if !(targets.iter())
                                .any(|t| split_qualified(t).is_some_and(|(q, _)| q == p))
                            {
                                bail!(
                                    Model,
                                    "{what}: outcome: through '{l}': no target type is of '{p}'; its links start at its own items (targets: {p}:TYPE)"
                                );
                            }
                        } else if !links.iter().any(|x| x.name == *l) {
                            bail!(Model, "{what}: outcome: through: '{l}' is not a link name");
                        }
                    }
                    Some(Outcome {
                        field: o.field,
                        pass,
                        fail,
                        through,
                    })
                }
            };
            // What the fields of a source left out are is not known.
            let sources_read = match sources_named.is_empty() {
                true => dropped_sources.is_empty(),
                false => !sources_named.iter().any(|s| dropped_sources.contains(s)),
            };
            let mut def = EventType {
                name: e.name,
                label,
                sources: sources_named,
                targets,
                fields,
                outcome,
                out_of_scope: Vec::new(),
            };
            let known = !broken && def.other_projects(links).is_empty();
            def.out_of_scope = out_of_scope::rules(
                e.out_of_scope,
                &what,
                &def,
                &except::Scope::every(known, items, documents),
                (&sources, sources_read),
                (project, &selection_types),
            )
            .unwrap_or_else(|mut e| {
                if !took.origin(Kind::Event, &def.name).is_empty()
                    && e.message.contains(": items: ")
                {
                    e.message.push_str(TAKE_IT_TOO);
                }
                // Told on its own: the type stays, so that a `default_event` naming it is
                // not reported too.
                errors.push(e);
                Vec::new()
            });
            events.push(def);
            Ok(())
        })();
        if let Err(e) = r {
            errors.push(e);
            dropped_events.push(name);
        }
    }
    for s in &sources {
        if let Some(d) = &s.default_event {
            match events.iter().find(|e| e.name == *d) {
                None if dropped_events.contains(d) => {}
                None => errors.push(err!(
                    Model,
                    "event_sources '{}': default_event: '{d}' is not an event type (under events)",
                    s.name
                )),
                Some(e) if !e.from_source(&s.name) => errors.push(err!(
                    Model,
                    "event_sources '{}': default_event: events '{d}' do not come from it (its `sources`)",
                    s.name
                )),
                Some(_) => {}
            }
        }
    }
    (sources, events)
}

/// The most runs `expect_each` may name: a table of more is not read.
const MOST_RUNS: usize = 100;

/// Refuse an `expect_each` of `def` (`what` in messages) whose runs cannot be known without a
/// file of each: a name that is no field, a field of several values or one whose values the
/// model does not fix, and more than [`MOST_RUNS`] combinations.
fn expected_runs(def: &EventSourceType, what: &str) -> Result<()> {
    let what = format!("{what}: expect_each");
    let mut runs: usize = 1;
    for (k, name) in def.expect_each.iter().enumerate() {
        if def.expect_each[..k].contains(name) {
            bail!(Model, "{what}: '{name}' is given twice");
        }
        let Some(f) = def.field(name) else {
            let known: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
            bail!(
                Model,
                "{what}: '{name}' is not one of its fields (known: {}){}",
                match known.is_empty() {
                    true => "none".to_string(),
                    false => known.join(", "),
                },
                crate::diagnostic::suggestion(name, &known)
            );
        };
        if f.multiple {
            bail!(
                Model,
                "{what}: '{name}' holds several values; name fields of one value, so that each source is of one run"
            );
        }
        let Some(values) = f.fixed_values() else {
            bail!(
                Model,
                "{what}: '{name}' is of type {}: give it an enum type, so that a run that never came can be named",
                f.kind.describe()
            );
        };
        runs = runs.saturating_mul(values.len());
    }
    if runs > MOST_RUNS {
        let each: Vec<String> = (def.expect_each.iter())
            .filter_map(|n| Some(format!("{n} {}", def.field(n)?.fixed_values()?.len())))
            .collect();
        bail!(
            Model,
            "{what}: {runs} runs ({}), {MOST_RUNS} at most: name fewer fields, or fields of fewer values",
            each.join(" × ")
        );
    }
    Ok(())
}

/// A requirement as written: its severity (`None`: not required), the other link names that
/// meet it and the items excepted from it.
#[derive(Default)]
struct Requirement {
    severity: Option<crate::diagnostic::Severity>,
    any_of: Vec<String>,
    except: Vec<super::Exception>,
}

/// The requirement `key` of the rule `what` of the link `name`; `scope`: what its
/// exceptions may read.
fn requirement(
    what: &str,
    name: &str,
    key: &str,
    raw: super::raw::RawRequire,
    scope: &except::Scope,
) -> Result<Requirement> {
    use super::raw::RawRequire;
    use crate::diagnostic::Severity;
    let severity = |w: &str| match w {
        "warn" => Ok(Severity::Warning),
        "error" => Ok(Severity::Error),
        w => Err(crate::err!(
            Model,
            "{what}: {key} is true, false or warn, not '{w}'"
        )),
    };
    let a = match raw {
        RawRequire::No | RawRequire::Bool(false) => return Ok(Requirement::default()),
        RawRequire::Bool(true) => {
            return Ok(Requirement {
                severity: Some(Severity::Error),
                ..Default::default()
            });
        }
        RawRequire::Word(w) => {
            return Ok(Requirement {
                severity: Some(severity(&w)?),
                ..Default::default()
            });
        }
        RawRequire::Object(a) => a,
    };
    if a.any_of.is_none() && a.except.is_none() {
        bail!(
            Model,
            "{what}: {key}: give any_of (other links that meet it) or except (items that do not need it), or write only `true`, `warn` or `false`"
        );
    }
    if a.any_of.as_ref().is_some_and(Vec::is_empty) {
        bail!(
            Model,
            "{what}: {key}: any_of is empty; give the link names that meet it, or `true`"
        );
    }
    let severity = match a.severity.as_deref() {
        None => Some(Severity::Error),
        Some("off") if a.except.is_some() => None,
        Some("off") => bail!(
            Model,
            "{what}: {key}: severity off is for a rule with `except`, whose exceptions `tyr events` reads; without them write `false`"
        ),
        Some(w) => Some(severity(w).map_err(|_| {
            let off = match a.except {
                Some(_) => "error, warn or off",
                None => "error or warn",
            };
            crate::err!(Model, "{what}: {key}: severity is {off}, not '{w}'")
        })?),
    };
    let mut any_of: Vec<String> = Vec::new();
    for n in a.any_of.unwrap_or_default() {
        if n != name && !any_of.contains(&n) {
            any_of.push(n);
        }
    }
    let except = match a.except {
        None => Vec::new(),
        Some(e) => except::exceptions(e, &format!("{what}: {key}"), scope)?,
    };
    Ok(Requirement {
        severity,
        any_of,
        except,
    })
}
