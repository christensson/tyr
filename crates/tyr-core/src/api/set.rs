//! `tyr set`: change the fields, title and text of an item, with the model enforced.
//!
//! Each value is checked against the field's type (enumerated values, patterns, numbers,
//! uniqueness) before anything is written; a required field cannot be removed. The title
//! and the text are changed by replacing a piece of the item's text, so that the rest of it
//! is not sent again. The rest of the file stays byte for byte (see
//! [`crate::edit::set_field`] and [`crate::edit::replace_text`]).

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace, split_field_op};
use crate::graph::value_text;
use crate::{Context, Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct SetArgs {
    /// Item (id, id prefix or key), or a document's path for its own fields.
    pub item: String,
    /// `name=value` or `{name: value}`; empty removes; `name+=v` / `name-=v` for a multiple
    /// field.
    #[serde(default, deserialize_with = "super::pairs_or_object")]
    #[schemars(with = "super::FieldsArg")]
    pub fields: Vec<String>,
    /// A new title, replaced where it is written (heading, first line or first sentence).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A piece of the item's text occurring once, replaced by `with`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<String>,
    /// What takes the place of `replace` (empty: remove it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// Several `{replace, with}` applied in order, all or nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<TextEdit>,
    /// The whole new text (a heading kept unless given). Not with `replace`/`edits`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The item's `hash` as last read (`show`): refused if it changed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

/// One replacement in the item's text.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct TextEdit {
    /// A piece of the text, occurring once.
    pub replace: String,
    /// What takes its place (empty: remove it).
    pub with: String,
}

/// One field as it was and as it is now; `None` for a field that is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct FieldChange {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
    /// For a multiple field: the values it gained.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    /// For a multiple field: the values it lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SetResult {
    /// The item as it is now.
    pub item: ItemSummary,
    /// The fields that changed; a field given its current value is not listed. A changed
    /// title is listed as `title`, a changed text as `text` (without old and new: `lines`
    /// gives them).
    pub changed: Vec<FieldChange>,
    /// Whether `replace`, `edits` or `text` changed the item's text; kept for
    /// compatibility, as `changed` lists `text` then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_changed: bool,
    /// The lines of the text that changed: `- ` before a removed line, `+ ` before an added
    /// one, so that the change can be seen without reading the item again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// What `check --strict` now reports about the item (`code: message`), and the links
    /// to it that are suspect.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// A `replace` that found nothing in the text of `it`: named by key, and when the words
/// are in one of its fields, that field and how to change it (`replace` changes text only).
fn not_in_text(ws: &Workspace, it: &crate::scan::Item, old: &str, e: crate::Error) -> crate::Error {
    if e.kind != crate::ErrorKind::NotFound
        || !e
            .message
            .starts_with("the text to replace is not in the text of")
    {
        return e;
    }
    let name = crate::graph::unique_name(ws.project(), ws.graph(), it);
    let old = old.trim();
    let field = (it.raw_fields.iter()).find(|f| !old.is_empty() && f.value.contains(old));
    match field {
        Some(f) => crate::err!(
            NotFound,
            "the text to replace is not in the text of {name}; it is in field '{}', which \
             `replace` does not change (`tyr set {name} --field {}=VALUE`)",
            f.name,
            f.name
        ),
        None => crate::err!(NotFound, "the text to replace is not in the text of {name}"),
    }
}

/// Names that are not fields of the model: set by other commands.
const NOT_FIELDS: &[(&str, &str)] = &[
    ("id", "an item's id never changes"),
    (
        "type",
        "an item's type cannot be changed; create an item of the other type",
    ),
    (
        "obsolete",
        "use `tyr obsolete` (or its undo) to retire an item",
    ),
];

pub fn run(ws: &mut Workspace, args: &SetArgs) -> Result<SetResult> {
    ws.require_write("change fields")?;
    // A document, by its path or the id its `<tyr-doc>` gives, where no item matches.
    if ws.resolve(&args.item).is_err() {
        if let Some(d) = ws.doc_index(&args.item) {
            let key = ws.project().docs[d].key.clone();
            return set_document(ws, &key, args);
        }
        // A file of a type the model reads, not a document yet: its tag makes it one.
        if let Some(key) = ws.doc_path(&args.item) {
            return set_document(ws, &key, args);
        }
    }
    let i = ws.resolve_own(&args.item, "change")?;
    ws.check_expected(i, args.expected.as_deref())?;
    let id = ws.item(i).id.clone();
    let checked = ws.findings(&[id.as_str()], true, true)?;
    let mut r = match (&args.title, &args.text) {
        (Some(title), Some(text)) => title_then_text(ws, args, &id, Some(title), text)?,
        (None, Some(text)) if keeps_title(ws, &id, text)? => {
            title_then_text(ws, args, &id, None, text)?
        }
        _ => apply(ws, args)?,
    };
    if !r.changed.is_empty() || r.text_changed {
        r.findings = super::new_findings(&checked, ws.findings(&[id.as_str()], true, true)?);
    }
    Ok(r)
}

/// Whether `text`, given without `title`, is the text below the item's title rather than
/// its whole text: the item is in Markdown with its title as a heading, and `text` does
/// not start with one. Its first line would otherwise become the title, and the title be
/// lost.
fn keeps_title(ws: &Workspace, id: &str, text: &str) -> Result<bool> {
    let it = ws.item(ws.resolve(id)?);
    let model = &ws.project().model;
    let ft = model.file_type_for(&it.path);
    let markdown = ft.is_some_and(|ft| ft.is_markdown());
    // A title taken from a field is not in the text: a heading there is the text's own.
    let source = (model
        .item_type(&it.item_type)
        .and_then(|d| d.title.as_ref()))
    .or(ft.and_then(|ft| ft.title.as_ref()));
    let from_field = matches!(source, Some(crate::model::TitleSource::Field(_)));
    Ok(markdown
        && !from_field
        && !it.title.is_empty()
        && starts_with_heading(&it.data)
        && !starts_with_heading(text))
}

/// Whether Markdown `text` starts with a heading: `## Title`, or a line underlined with
/// `=` or `-`.
fn starts_with_heading(text: &str) -> bool {
    if super::heading_and_rest(text).is_some() {
        return true;
    }
    let mut lines = text.trim_start_matches(['\n', '\r']).lines();
    let (Some(first), Some(under)) = (lines.next(), lines.next()) else {
        return false;
    };
    let u = under.trim();
    !first.trim().is_empty()
        && !u.is_empty()
        && (u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-'))
}

/// `text` as the text below the title, the title's line (and a setext underline) kept
/// above it; with `title`, the title first written where and as it is (`title` alone).
fn title_then_text(
    ws: &mut Workspace,
    args: &SetArgs,
    id: &str,
    title: Option<&str>,
    text: &str,
) -> Result<SetResult> {
    let it = ws.item(ws.resolve(id)?);
    let markdown = ws
        .project()
        .model
        .file_type_for(&it.path)
        .is_some_and(|ft| ft.is_markdown());
    if title.is_some() && markdown && super::heading_and_rest(text).is_some() {
        bail!(
            InvalidInput,
            "the title is given twice: in `title` and as the heading that starts `text`; give one of them"
        );
    }
    if it.data.trim().is_empty() {
        bail!(
            InvalidInput,
            "the item has no text to replace; give `title`, or add text with `tyr doc FILE --add TEXT --after ITEM`"
        );
    }
    // All or nothing: the file as it was, put back when the text cannot be written.
    let path = it.path.clone();
    let saved = std::fs::read(&path)?;
    let first = match title {
        Some(title) => Some(
            apply(
                ws,
                &SetArgs {
                    item: id.to_string(),
                    title: Some(title.to_string()),
                    ..Default::default()
                },
            )
            .map_err(|e| put_back(&path, &saved, "", e))?,
        ),
        None => None,
    };
    let it = ws.item(ws.resolve(id).map_err(|e| put_back(&path, &saved, "", e))?);
    let data = it.data.trim_matches(['\n', '\r']);
    let mut lines = data.lines();
    let mut head = lines.next().unwrap_or_default().to_string();
    if let Some(u) = lines.next()
        && !u.trim().is_empty()
        && (u.trim().chars().all(|c| c == '=') || u.trim().chars().all(|c| c == '-'))
    {
        head = format!("{head}\n{u}");
    }
    let body = text.trim_matches(['\n', '\r']).trim_end();
    let second = apply(
        ws,
        &SetArgs {
            title: None,
            text: Some(format!("{head}\n\n{body}")),
            ..args.clone()
        },
    );
    let second = match second {
        Ok(r) => r,
        Err(e) => {
            // The title, when written, is taken back with the rest.
            let e = put_back(&path, &saved, "", e);
            ws.refresh_written()?;
            return Err(e);
        }
    };
    let Some(first) = first else {
        return Ok(second);
    };
    let mut changed = first.changed;
    changed.extend(second.changed);
    let mut lines = first.lines;
    lines.extend(second.lines);
    Ok(SetResult {
        item: second.item,
        changed,
        text_changed: first.text_changed || second.text_changed,
        lines,
        findings: Vec::new(),
    })
}

/// `set` of a document's own fields (written in its `<tyr-doc>` tag); a document has no
/// title or text of its own to change.
fn set_document(ws: &mut Workspace, key: &str, args: &SetArgs) -> Result<SetResult> {
    if args.title.is_some()
        || args.text.is_some()
        || args.replace.is_some()
        || !args.edits.is_empty()
    {
        bail!(
            InvalidInput,
            "a document's title and text are its file's; change them with `tyr doc FILE --replace OLD --with NEW` (set takes the document's fields)"
        );
    }
    if args.fields.is_empty() {
        bail!(InvalidInput, "give at least one name=value");
    }
    let project = ws.project();
    let model = &project.model;
    let def = &model.documents;
    let raw_fields = project
        .doc(key)
        .map(|d| d.raw_fields.clone())
        .unwrap_or_default();
    let before = doc_findings(ws, key)?;
    let project = ws.project();
    let model = &project.model;
    let mut plan: Vec<(String, Option<String>)> = Vec::new();
    for pair in &args.fields {
        let (name, op, value) = split_field_op(def, pair)?;
        if plan.iter().any(|(n, _)| *n == name) {
            bail!(
                InvalidInput,
                "field '{name}' is given twice; say it once (a multiple field takes {name}=a,b)"
            );
        }
        if crate::model::DOC_FIELDS.contains(&name.as_str()) || name == "id" || name == "type" {
            bail!(
                InvalidInput,
                "'{name}' is a document's own (its file); `tyr move` renames a file"
            );
        }
        if name == "tyr-layout" {
            bail!(
                InvalidInput,
                "the layout is written in the document's <tyr-doc tyr-layout=\"…\"/> tag, not set as a field"
            );
        }
        let Some(fd) = def.field(&name) else {
            let names: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
            if names.is_empty() {
                bail!(
                    InvalidInput,
                    "documents have no field '{name}': the model gives them none (declare them under `documents: fields:`)"
                );
            }
            bail!(
                InvalidInput,
                "documents have no field '{name}'; their fields: {}",
                names.join(", ")
            );
        };
        crate::derive::refuse_doc_write(fd)?;
        let current = (raw_fields.iter())
            .find(|f| f.name == name)
            .map(|f| f.value.trim().to_string());
        let value = fd
            .apply(op, current.as_deref(), &value)
            .map_err(|msg| crate::err!(InvalidInput, "field '{name}': {msg}"))?;
        let Some(value) = value else {
            if fd.required && def.allows_path(key) {
                bail!(
                    InvalidInput,
                    "field '{name}' is required and cannot be removed: give {name}=VALUE"
                );
            }
            plan.push((name, None));
            continue;
        };
        // Checked with the others, before anything is written.
        if fd.kind.is_long()
            && let Some(m) = crate::edit::long_value_problem(
                &crate::model::long_value(&value),
                matches!(fd.kind, crate::model::FieldKind::Markdown),
            )
        {
            crate::bail!(InvalidInput, "field '{name}': {m}");
        }
        let typed = fd
            .parse(&value)
            .map_err(|msg| crate::err!(InvalidInput, "field '{name}': {msg}"))?;
        if fd.unique {
            let text = value_text(&typed);
            if let Some(other) = project.docs.iter().find(|o| {
                o.key != key && o.fields.get(&name).map(value_text).as_deref() == Some(&text)
            }) {
                bail!(
                    InvalidInput,
                    "field '{name}' must be unique, but '{text}' is used by the document {}",
                    other.key
                );
            }
        }
        plan.push((name, Some(value)));
    }
    let path = model.root.join(key);
    let saved = std::fs::read(&path)?;
    let mut changed = Vec::new();
    for (name, value) in plan {
        let old = (raw_fields.iter())
            .find(|f| f.name == name)
            .map(|f| f.value.trim().to_string());
        let written =
            crate::edit::set_doc_field(&ws.project().model, &path, &name, value.as_deref())
                .map_err(|e| {
                    let what = format!("field '{name}'");
                    let what = if e.message.contains(&what) { "" } else { &what };
                    put_back(&path, &saved, what, e)
                })?;
        if written {
            changed.push(FieldChange {
                name,
                old,
                new: value,
                added: Vec::new(),
                removed: Vec::new(),
            });
        }
    }
    if !changed.is_empty() {
        ws.refresh_written()?;
    }
    let d = ws
        .doc_index(key)
        .ok_or_else(|| crate::err!(Internal, "the document {key} is gone"))?;
    let findings = if changed.is_empty() {
        Vec::new()
    } else {
        super::new_findings(&before, doc_findings(ws, key)?)
    };
    let w = ws.snapshot().world();
    Ok(SetResult {
        item: super::list::doc_summary(&w, 0, &ws.project().docs[d]),
        changed,
        text_changed: false,
        lines: Vec::new(),
        findings,
    })
}

/// What `check --strict` reports about the document `key` (`code: message`), and the line
/// about text out of date anywhere (a written tag moves the lines below it).
pub(crate) fn doc_findings(ws: &Workspace, key: &str) -> Result<Vec<String>> {
    let scope = super::scope::Scope::resolve(ws, &[])?;
    let diags = super::check::diagnostics(ws, &scope, true, false);
    let mut out: Vec<String> = Vec::new();
    for d in diags.iter().filter(|d| d.file == key) {
        let sev = match d.severity {
            crate::diagnostic::Severity::Error => "error",
            crate::diagnostic::Severity::Warning => "warning",
        };
        let line = format!("{sev}[{}]: {}", d.code, d.message);
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out.extend(super::stale_line(&diags));
    Ok(out)
}

/// The end of the error of a `set` that put the file back as it was.
const NOTHING: &str = "; nothing was changed";

/// The error of a part of `set` (`what`, prefixed when not empty) that could not be
/// written: the file put back as it was before the first part was written (`before`, byte
/// for byte), so that nothing was changed, or, when even that fails, why.
fn put_back(path: &std::path::Path, before: &[u8], what: &str, e: crate::Error) -> crate::Error {
    let what = if what.is_empty() {
        String::new()
    } else {
        format!("{what}: ")
    };
    // Said once: an inner part may have put the file back already.
    let message = e.message.strip_suffix(NOTHING).unwrap_or(&e.message);
    let restored = if std::fs::read(path).is_ok_and(|now| now == before) {
        Ok(())
    } else {
        crate::edit::write_atomic(path, before)
    };
    match restored {
        Ok(()) => crate::Error::new(e.kind, format!("{what}{message}{NOTHING}")),
        Err(w) => crate::Error::new(
            e.kind,
            format!(
                "{what}{message}; {} could not be put back as it was: {}",
                path.display(),
                w.message
            ),
        ),
    }
}

fn apply(ws: &mut Workspace, args: &SetArgs) -> Result<SetResult> {
    if args.fields.is_empty()
        && args.title.is_none()
        && args.replace.is_none()
        && args.edits.is_empty()
        && args.text.is_none()
    {
        bail!(
            InvalidInput,
            "give at least one name=value, a title, a text to replace, edits, or the whole text"
        );
    }
    if args.text.is_some() && (args.replace.is_some() || !args.edits.is_empty()) {
        bail!(
            InvalidInput,
            "give the whole `text`, or `replace` and `edits`, not both"
        );
    }
    if args.replace.is_some() != args.with.is_some() {
        bail!(
            InvalidInput,
            "give `replace` and `with` together: the text to find and the text to put there"
        );
    }
    if args.title.as_deref().is_some_and(|t| t.trim().is_empty()) {
        bail!(InvalidInput, "a title cannot be empty");
    }
    if args.title.as_deref().is_some_and(|t| t.contains('\n')) {
        bail!(InvalidInput, "a title is one line");
    }
    let i = ws.resolve_own(&args.item, "change")?;
    let it = ws.item(i).clone();
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    }
    let project = ws.project();
    let model = &project.model;
    let Some(def) = model.item_type(&it.item_type) else {
        bail!(
            InvalidInput,
            "the model has no item type '{}'",
            it.item_type
        );
    };

    // Check every value before writing any.
    let mut plan: Vec<(String, Option<String>, bool)> = Vec::new();
    for pair in &args.fields {
        let (name, op, value) = split_field_op(def, pair)?;
        if plan.iter().any(|(n, _, _)| *n == name) {
            bail!(
                InvalidInput,
                "field '{name}' is given twice; say it once (a multiple field takes {name}=a,b)"
            );
        }
        if let Some((_, why)) = NOT_FIELDS.iter().find(|(n, _)| *n == name) {
            bail!(InvalidInput, "'{name}' is not a field: {why}");
        }
        let Some(fd) = def.field(&name) else {
            let names: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
            bail!(
                InvalidInput,
                "{} has no field '{name}'; its fields: {}",
                it.item_type,
                names.join(", ")
            );
        };
        crate::derive::refuse_write(fd)?;
        let current = it
            .raw_fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.trim().to_string());
        let value = fd
            .apply(op, current.as_deref(), &value)
            .map_err(|msg| crate::err!(InvalidInput, "field '{name}': {msg}"))?;
        let Some(value) = value else {
            if fd.required {
                let what = if fd.multiple {
                    "is required and needs at least one value"
                } else {
                    "is required and cannot be removed"
                };
                bail!(InvalidInput, "field '{name}' {what}: give {name}=VALUE");
            }
            plan.push((name, None, fd.show));
            continue;
        };
        // The same values in another order or spacing: nothing to change.
        if fd.multiple
            && current
                .as_deref()
                .is_some_and(|c| fd.values(c).ok() == fd.values(&value).ok())
        {
            continue;
        }
        // Checked with the others, before anything is written.
        if fd.kind.is_long()
            && let Some(m) = crate::edit::long_value_problem(
                &crate::model::long_value(&value),
                matches!(fd.kind, crate::model::FieldKind::Markdown),
            )
        {
            crate::bail!(InvalidInput, "field '{name}': {m}");
        }
        let typed = fd
            .parse(&value)
            .map_err(|msg| crate::err!(InvalidInput, "field '{name}': {msg}"))?;
        if fd.unique {
            let text = value_text(&typed);
            if let Some(other) = project.items.iter().find(|o| {
                o.id != it.id && o.fields.get(&name).map(value_text).as_deref() == Some(&text)
            }) {
                bail!(
                    InvalidInput,
                    "field '{name}' must be unique, but '{text}' is used by {} at {}",
                    other.short_id(),
                    other.location()
                );
            }
        }
        plan.push((name, Some(value), fd.show));
    }

    // The title: from a field, it is that field's to change.
    if args.title.is_some() {
        let ft = model.file_type_for(&it.path);
        if let Some(crate::model::TitleSource::Field(f)) =
            def.title.as_ref().or(ft.and_then(|ft| ft.title.as_ref()))
        {
            bail!(
                InvalidInput,
                "the title of {} items is the field '{f}'; change it with {f}=…",
                it.item_type
            );
        }
        if it.title.is_empty() {
            bail!(InvalidInput, "the item has no title to replace");
        }
    }

    let path = it.path.clone();
    // The text edits in order: `replace`, then `edits`; or the whole text.
    // Each edit with the name it is reported by when it fails.
    let mut edits: Vec<(String, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    if let (Some(old), Some(new)) = (&args.replace, &args.with) {
        edits.push((old.clone(), new.clone()));
        names.push("`replace`".into());
    }
    for (n, e) in args.edits.iter().enumerate() {
        edits.push((e.replace.clone(), e.with.clone()));
        names.push(format!("`edits` entry {} of {}", n + 1, args.edits.len()));
    }
    if let Some(t) = &args.text {
        let old = it.data.trim();
        if old.is_empty() {
            bail!(
                InvalidInput,
                "the item has no text to replace; give `title`, or add text with `tyr doc FILE --add TEXT --after ITEM`"
            );
        }
        edits.push((old.to_string(), t.trim().to_string()));
        names.push("`text`".into());
    }
    // How the first edit's failure is told before anything is written.
    let first_failed = |old: &str, e: crate::Error| {
        let e = not_in_text(ws, &it, old, e);
        if args.text.is_some() {
            crate::Error::new(
                e.kind,
                format!(
                    "{}; the item's text is split by tags (visible fields), so give its parts with `edits`",
                    e.message
                ),
            )
        } else {
            e
        }
    };
    // With a title and text edits, the title and the first edit are tried before anything
    // is written, so that the title's failure is told before the edit's and the edit is
    // tried on the text as it is. Otherwise the first write is tried by making it: it
    // fails before writing as a trial would. Later edits are tried as they come, and a
    // failure puts the file back.
    let tried = args.title.is_some() && !edits.is_empty();
    if let Some(title) = args.title.as_ref().filter(|_| tried) {
        crate::edit::replace_text(model, &path, &it.id, &it.title, title.trim(), true, true)?;
        let (old, new) = &edits[0];
        crate::edit::replace_text(model, &path, &it.id, old, new, false, true)
            .map_err(|e| first_failed(old, e))?;
    }
    // The file as it was, put back when a later part cannot be written: all or nothing.
    let before = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let old_text = it.data.clone();
    let mut changed = Vec::new();
    let mut text_changed = false;
    if let Some(title) = &args.title {
        let title = title.trim();
        if crate::edit::replace_text(model, &path, &it.id, &it.title, title, true, false)? {
            changed.push(FieldChange {
                name: "title".into(),
                old: Some(it.title.clone()),
                new: Some(title.to_string()),
                added: Vec::new(),
                removed: Vec::new(),
            });
        }
    }
    for (n, (old, new)) in edits.iter().enumerate() {
        match crate::edit::replace_text(model, &path, &it.id, old, new, false, false) {
            Ok(done) => text_changed |= done,
            // The first write: nothing to put back.
            Err(e) if n == 0 && args.title.is_none() => return Err(first_failed(old, e)),
            Err(e) => {
                let e = not_in_text(ws, &it, old, e);
                return Err(put_back(&path, &before, &names[n], e));
            }
        }
    }
    for (name, value, show) in plan {
        let old = it
            .raw_fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.trim().to_string());
        let long = def.field(&name).map(|f| &f.kind).filter(|k| k.is_long());
        let written = match long {
            Some(k) => crate::edit::set_long_field(
                &ws.project().model,
                &path,
                &it.id,
                &name,
                value.as_deref(),
                matches!(k, crate::model::FieldKind::Markdown),
            ),
            None => crate::edit::set_field(
                &ws.project().model,
                &path,
                &it.id,
                &name,
                value.as_deref(),
                show,
            ),
        };
        // Named by the field, unless its message names it.
        let done = written.map_err(|e| {
            let what = format!("field '{name}'");
            let what = if e.message.contains(&what) { "" } else { &what };
            put_back(&path, &before, what, e)
        })?;
        if done {
            let (mut added, mut removed) = (Vec::new(), Vec::new());
            if let Some(fd) = def.field(&name).filter(|f| f.multiple) {
                let list =
                    |v: &Option<String>| fd.values(v.as_deref().unwrap_or("")).unwrap_or_default();
                let (was, now) = (list(&old), list(&value));
                added = now.iter().filter(|v| !was.contains(v)).cloned().collect();
                removed = was.iter().filter(|v| !now.contains(v)).cloned().collect();
            }
            changed.push(FieldChange {
                name,
                old,
                new: value,
                added,
                removed,
            });
        }
    }
    if text_changed {
        changed.push(FieldChange {
            name: "text".into(),
            old: None,
            new: None,
            added: Vec::new(),
            removed: Vec::new(),
        });
    }
    if !changed.is_empty() || text_changed {
        ws.refresh_written()?;
    }
    let i = ws.resolve(&it.id)?;
    let lines = if text_changed {
        let opts = crate::diff::Options {
            context: 0,
            ..Default::default()
        };
        crate::diff::hunks(&old_text, &ws.item(i).data, &opts)
            .iter()
            .flat_map(|h| &h.lines)
            .filter_map(|l| match l.op {
                crate::diff::Op::Delete => Some(format!("- {}", l.text)),
                crate::diff::Op::Insert => Some(format!("+ {}", l.text)),
                crate::diff::Op::Equal => None,
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(SetResult {
        item: ws.summary(i),
        changed,
        text_changed,
        lines,
        findings: Vec::new(),
    })
}
