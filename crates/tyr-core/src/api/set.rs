//! `tyr set`: change the fields, title and text of an item, with the model enforced.
//!
//! Each value is checked against the field's type (enumerated values, patterns, numbers,
//! uniqueness) before anything is written; a required field cannot be removed. The title
//! and the text are changed by replacing a piece of the item's text, so that the rest of it
//! is not sent again. The rest of the file stays byte for byte (see
//! [`crate::edit::set_field`] and [`crate::edit::replace_text`]).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::still_decided::{self, StillDecided};
use super::{ItemSummary, Workspace, split_field_op};

pub(crate) mod many;
use crate::graph::value_text;
use crate::{Result, bail};
mod keys;
mod names;
pub use many::{SetManyResult, ValueChange, look, run as run_many};
pub use names::{KeyNames, KeyPlace, KeyProject};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetArgs {
    /// The items, one or a list, or a document's path for its own fields.
    #[serde(default, alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Instead of `items`: all this CEL query finds (as `list`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// `name=value` or `{name: value}`; empty removes; `name+=v` / `name-=v` for a multiple
    /// field; `key: PREFIX-#` takes the next free number.
    #[serde(default, deserialize_with = "super::pairs_or_object")]
    #[schemars(with = "super::FieldsArg")]
    pub fields: Vec<String>,
    /// Write nothing; say what would change.
    #[serde(default)]
    pub check: bool,
    /// One item's new title (Markdown), replaced where it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A piece of the item's text occurring once, replaced by `with`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<String>,
    /// The new text (empty: remove it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// Several `{replace, with}` applied in order, all or nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<TextEdit>,
    /// The whole new text (a heading kept unless given). Not with `replace`/`edits`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The items' `hash`es (`show`), in order: refused if one changed since.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
}

/// [`SetArgs`] of one item, or of a document.
#[derive(Debug, Clone, Default)]
pub struct SetOne {
    pub item: String,
    pub fields: Vec<String>,
    pub check: bool,
    pub title: Option<String>,
    pub replace: Option<String>,
    pub with: Option<String>,
    pub edits: Vec<TextEdit>,
    pub text: Option<String>,
    pub expected: Option<String>,
    /// Written in memory only, to answer what the write would do: lines are as they are.
    pub trial: bool,
}

impl SetOne {
    /// Whether it changes the title or the text.
    fn words(&self) -> bool {
        self.title.is_some()
            || self.text.is_some()
            || self.replace.is_some()
            || self.with.is_some()
            || !self.edits.is_empty()
    }
}

/// One replacement in the item's text.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextEdit {
    /// A piece of the text, occurring once.
    pub replace: String,
    /// What replaces it (empty: remove it).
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
    /// The item as it is now (with `check` too: `changed` says what would be).
    pub item: ItemSummary,
    /// The fields that changed; a field given its current value is not listed. A changed
    /// title is listed as `title`, a changed text as `text` (without old and new: `lines`
    /// gives them).
    pub changed: Vec<FieldChange>,
    /// Whether `replace`, `edits` or `text` changed the item's text; kept for
    /// compatibility, as `changed` lists `text` then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_changed: bool,
    /// Only looked at, as `check` asked: nothing was written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// How many reviewed links to the item turn suspect by the change.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub suspect: usize,
    /// When its key changes: where the old one is named. Links stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<KeyNames>,
    /// It is decided as before (`done:`), with another content now (`checked`: then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<StillDecided>,
    /// The lines of the text that changed: `- ` before a removed line, `+ ` before an added
    /// one, so that the change can be seen without reading the item again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// What `check --strict` now reports about the item (`code: message`; with `check`, what
    /// it would, told only of a title or text), and the links
    /// to it that are suspect.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

pub(crate) fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// What `set` returns: of one item named, or of several (`items` with more than one, or a
/// query, also when it finds one).
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(transform = super::create::object_root)]
pub enum SetOutput {
    One(SetResult),
    Many(SetManyResult),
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
    if e.message.ends_with(crate::edit::ONLY_SPLIT) {
        return crate::err!(
            NotFound,
            "the text to replace is split by tags of {name} (visible fields or links); give \
             the parts between them, each as a replacement in `edits`"
        );
    }
    let old = old.trim();
    let field = (it.raw_fields.iter()).find(|f| !old.is_empty() && f.value.contains(old));
    match field {
        Some(f) => crate::err!(
            NotFound,
            "{}",
            crate::hint!(
                "the text to replace is not in the text of {name}; it is in field '{}', which \
             `replace` does not change (`tyr set {} --field {}`)",
                f.name,
                super::name_word(&name),
                // As written in the file, where a name can hold anything.
                super::name_word(&format!("{}=VALUE", f.name))
            )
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

pub fn run(ws: &mut Workspace, args: &SetArgs) -> Result<SetOutput> {
    let args = args.clone();
    match (args.items.as_slice(), &args.query, args.expected.len()) {
        ([item], None, 0 | 1) => {
            let one = SetOne {
                item: item.clone(),
                fields: args.fields,
                check: args.check,
                title: args.title,
                replace: args.replace,
                with: args.with,
                edits: args.edits,
                text: args.text,
                expected: args.expected.into_iter().next(),
                trial: false,
            };
            Ok(SetOutput::One(run_one(ws, &one)?))
        }
        _ => Ok(SetOutput::Many(many::run(ws, &args)?)),
    }
}

/// [`run`] of one item, or of a document.
pub fn run_one(ws: &mut Workspace, args: &SetOne) -> Result<SetResult> {
    if !args.check {
        ws.require_write("change fields")?;
    }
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
    if args.check {
        if !args.words() {
            return apply(ws, args);
        }
        // Made in memory: how a text reads as an item is known only once it stands.
        let one = SetOne {
            check: false,
            trial: true,
            ..args.clone()
        };
        let r = ws.tried(|ws| write_one(ws, &one, i))?;
        return Ok(SetResult {
            item: ws.summary(i),
            checked: true,
            ..r
        });
    }
    // A plan refused is refused below, after what is refused before it.
    let plan = plan_fields(ws, i, &args.fields, &mut Batch::default()).unwrap_or_default();
    if keys::changed(ws, std::iter::once((i, plan.as_slice()))).is_empty() {
        return write_one(ws, args, i);
    }
    // With the references that show the key: every file or none.
    ws.all_or_nothing(|ws| write_one(ws, args, i))
}

/// [`run_one`] of item `i`, writing it.
fn write_one(ws: &mut Workspace, args: &SetOne, i: usize) -> Result<SetResult> {
    let id = ws.item(i).id.clone();
    let checked = ws.findings(&[id.as_str()], true, true)?;
    let (before, was) = (args.words().then(|| ws.clone()), ws.item(i).clone());
    let mut r = match (&args.title, &args.text) {
        (Some(title), Some(text)) => title_then_text(ws, args, &id, Some(title), text)?,
        (None, Some(text)) if keeps_title(ws, &id, text)? => {
            title_then_text(ws, args, &id, None, text)?
        }
        _ => apply(ws, args)?,
    };
    if !r.changed.is_empty() || r.text_changed {
        r.findings = super::new_findings(&checked, ws.findings(&[id.as_str()], true, true)?);
        if let Some(before) = before {
            let now = ws.item(ws.resolve(&id)?);
            r.suspect = many::suspect_when(&before, i, || now.clone());
        }
        let given: Vec<String> = (args.fields.iter())
            .filter_map(|pair| {
                Some(
                    pair.split_once('=')?
                        .0
                        .trim_end_matches(['+', '-'])
                        .trim()
                        .into(),
                )
            })
            .collect();
        r.still = still_decided::of(ws, [&was], &given);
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
    args: &SetOne,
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
    ws.together(|ws| title_and_text(ws, args, id, title, text))
}

/// The two writes of [`title_then_text`], the second reading what the first wrote.
fn title_and_text(
    ws: &mut Workspace,
    args: &SetOne,
    id: &str,
    title: Option<&str>,
    text: &str,
) -> Result<SetResult> {
    use crate::edit::nothing_changed;
    let first = match title {
        Some(title) => Some(
            apply(
                ws,
                &SetOne {
                    item: id.to_string(),
                    title: Some(title.to_string()),
                    ..Default::default()
                },
            )
            .map_err(|e| nothing_changed("", e))?,
        ),
        None => None,
    };
    let it = ws.item(ws.resolve(id)?);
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
        &SetOne {
            title: None,
            text: Some(format!("{head}\n\n{body}")),
            ..args.clone()
        },
    )
    .map_err(|e| nothing_changed("", e))?;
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
        checked: false,
        suspect: second.suspect,
        names: second.names,
        still: None,
        lines,
        findings: Vec::new(),
    })
}

/// `set` of a document's own fields (written in its `<tyr-doc>` tag); a document has no
/// title or text of its own to change.
fn set_document(ws: &mut Workspace, key: &str, args: &SetOne) -> Result<SetResult> {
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
    ws.expected_of_document(key, args.expected.as_deref())?;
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
        let from = match name.as_str() {
            "id" => Some("its `<tyr-doc>` tag gives it, else its path is its id"),
            "type" => Some("it is always `tyr-doc`"),
            n if crate::model::DOC_FIELDS.contains(&n) => {
                Some("it comes from its file, which tyr does not rename")
            }
            _ => None,
        };
        if let Some(from) = from {
            bail!(InvalidInput, "'{name}' of a document is not set: {from}");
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
    if args.check {
        // Not a document yet: what its tag will make of it.
        let d = ws.doc_index(key).ok_or_else(|| {
            crate::err!(
                InvalidInput,
                "{key} is no document yet, and `check` writes nothing; set its fields without it"
            )
        })?;
        let path = model.root.join(key);
        for (name, value) in &plan {
            crate::edit::doc_field(model, &path, name, value.as_deref(), true)?;
        }
        let changed = (plan.into_iter())
            .map(|(name, new)| {
                let old = (raw_fields.iter())
                    .find(|f| f.name == name)
                    .map(|f| f.value.trim().to_string());
                (name, old, new)
            })
            .filter(|(_, old, new)| old != new)
            .map(|(name, old, new)| FieldChange {
                name,
                old,
                new,
                added: Vec::new(),
                removed: Vec::new(),
            })
            .collect();
        let w = ws.snapshot().world();
        return Ok(SetResult {
            item: super::list::doc_summary(&w, 0, &ws.project().docs[d]),
            changed,
            text_changed: false,
            checked: true,
            suspect: 0,
            names: None,
            still: None,
            lines: Vec::new(),
            findings: Vec::new(),
        });
    }
    let path = model.root.join(key);
    let changed = ws.together(|ws| {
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
                        crate::edit::nothing_changed(what, e)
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
        crate::edit::written();
        if !changed.is_empty() {
            ws.refresh_written()?;
        }
        Ok(changed)
    })?;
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
        checked: false,
        suspect: 0,
        names: None,
        still: None,
        lines: Vec::new(),
        findings,
    })
}

/// What `check --strict` reports about the document `key` (`code: message`), and the lines
/// about text out of date anywhere (a written tag moves the lines below it), but for a code
/// whose every problem is in the document and so listed.
pub(crate) fn doc_findings(ws: &Workspace, key: &str) -> Result<Vec<String>> {
    let scope = super::scope::Scope::resolve(ws, &[])?;
    let diags = super::check::diagnostics(ws, &scope, true, false);
    let mut out: Vec<String> = Vec::new();
    // A selection that changed is named below, in this document too.
    let selection =
        |d: &crate::diagnostic::Diagnostic| crate::refs::says_selection_changed(&d.message);
    for d in (diags.iter()).filter(|d| d.file == key && !selection(d)) {
        let line = crate::diagnostic::line_after_write(d);
        if !out.contains(&line) {
            out.push(line);
        }
    }
    let elsewhere = (diags.iter())
        .filter(|d| selection(d) || diags.iter().any(|o| o.code == d.code && o.file != key));
    out.extend(super::stale_lines(elsewhere));
    Ok(out)
}

/// Refuse what writing `p` to item `it` refuses, and write nothing.
fn try_field(ws: &Workspace, it: &crate::scan::Item, p: &Planned) -> Result<()> {
    let model = &ws.project().model;
    if let Some(markdown) = p.long {
        let value = p.value.as_deref();
        crate::edit::long_field(model, &it.path, &it.id, &p.name, value, markdown, true)?;
        return Ok(());
    }
    let one = crate::edit::ItemChanges {
        id: it.id.clone(),
        changes: vec![p.edit()],
    };
    let tried = crate::edit::plan_files(model, vec![(it.path.clone(), one)]);
    match tried.refused.into_iter().next() {
        Some((_, e)) => Err(e),
        None => Ok(()),
    }
}

/// Change one item: its key with what shows it, title, text and fields, all or nothing.
fn apply(ws: &mut Workspace, args: &SetOne) -> Result<SetResult> {
    ws.together(|ws| apply_each(ws, args))
}

fn apply_each(ws: &mut Workspace, args: &SetOne) -> Result<SetResult> {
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
    let mut it = ws.item(i).clone();
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    }
    // Check every value before writing any.
    let plan = plan_fields(ws, i, &args.fields, &mut Batch::default())?;
    let suspect = many::turning_suspect(ws, i, &plan);
    let rekeyed = keys::changed(ws, std::iter::once((i, plan.as_slice())));
    // The key first, with what shows it, so that the rest is written as any other set.
    let write_key = |ws: &mut Workspace| {
        keys::write(ws, &rekeyed, |ws| {
            for &n in rekeyed.iter().flat_map(|c| &c.fields) {
                write_field(ws, &it, &plan[n])?;
            }
            Ok(())
        })
    };
    if args.check {
        for p in &plan {
            try_field(ws, &it, p).map_err(|e| {
                let what = format!("field '{}'", p.name);
                match e.message.contains(&what) {
                    true => e,
                    false => crate::Error::new(e.kind, format!("{what}: {}", e.message)),
                }
            })?;
        }
        let named = match rekeyed.is_empty() {
            true => None,
            false => Some(names::of(ws, &rekeyed).after(&ws.tried(write_key)?, true)),
        };
        let given: Vec<_> = plan.iter().map(Planned::edit).collect();
        let still = still_decided::by_changes(ws, [(i, given.as_slice())]);
        return Ok(SetResult {
            item: ws.summary(i),
            changed: (plan.into_iter())
                .filter(Planned::changes)
                .map(Planned::change)
                .collect(),
            text_changed: false,
            checked: true,
            suspect,
            names: named,
            still,
            lines: Vec::new(),
            findings: Vec::new(),
        });
    }
    title_can_change(ws, &it, args)?;
    let mut named = None;
    let mut written = Vec::new();
    if !rekeyed.is_empty() {
        let names = names::of(ws, &rekeyed);
        let rewritten = write_key(ws).map_err(|e| crate::edit::nothing_changed("", e))?;
        named = Some(names.after(&rewritten, args.trial));
        written = rekeyed.into_iter().flat_map(|c| c.fields).collect();
        // Its own text may have shown the key.
        it = ws.item(ws.resolve(&it.id)?).clone();
    }
    let model = &ws.project().model;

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
    // With a title and text edits, the title and the first edit are tried before anything
    // is written, so that the title's failure is told before the edit's and the edit is
    // tried on the text as it is. Otherwise the first write is tried by making it: it
    // fails before writing as a trial would. Later edits are tried as they come, and a
    // failure puts the file back.
    let tried = args.title.is_some() && !edits.is_empty();
    // The title given as it is written changes nothing, not even where its lines break; nor
    // as it is shown, when that would read as another (`*all*`, written `\*all\*`).
    let written_title = it.title_as_written(model);
    let ft = model.file_type(&it.file_type);
    let reads = |t: &str| ft.map(|ft| ft.format.plain_title(t));
    let title = args.title.as_deref().map(str::trim).filter(|t| {
        *t != written_title && (*t != it.title || reads(t).as_ref() == Some(&it.title))
    });
    if tried {
        if let Some(title) = title {
            crate::edit::replace_text(model, &path, &it.id, &it.title, title, true, true)?;
        }
        let (old, new) = &edits[0];
        let tried = || crate::edit::replace_text(model, &path, &it.id, old, new, false, true);
        crate::edit::holding(tried)
            .0
            .map_err(|e| not_in_text(ws, &it, old, e))?;
    }
    let old_text = it.data.clone();
    let mut changed: Vec<FieldChange> = Vec::new();
    let mut titled = None;
    let mut text_changed = false;
    if let Some(title) = title
        && crate::edit::replace_text(model, &path, &it.id, &it.title, title, true, false)?
    {
        titled = Some(changed.len());
        changed.push(FieldChange {
            name: "title".into(),
            old: Some(it.title.clone()),
            new: Some(title.to_string()),
            added: Vec::new(),
            removed: Vec::new(),
        });
    }
    let mut held = Vec::new();
    for (n, (old, new)) in edits.iter().enumerate() {
        let edit = || crate::edit::replace_text(model, &path, &it.id, old, new, false, false);
        let (done, hides) = crate::edit::holding(edit);
        held.extend(hides.into_iter().map(|h| (n, h)));
        match done {
            Ok(done) => text_changed |= done,
            // The first write: nothing was changed, which goes without saying.
            Err(e) if n == 0 && args.title.is_none() => return Err(not_in_text(ws, &it, old, e)),
            Err(e) => {
                let e = not_in_text(ws, &it, old, e);
                return Err(crate::edit::nothing_changed(&names[n], e));
            }
        }
    }
    if let Some((n, h)) = held.into_iter().find(|(_, h)| h.stands()) {
        return Err(crate::edit::nothing_changed(&names[n], h.error));
    }
    for (n, p) in plan.into_iter().enumerate() {
        if written.contains(&n) {
            changed.push(p.change());
            continue;
        }
        // Named by the field, unless its message names it.
        let done = write_field(ws, &it, &p).map_err(|e| {
            let what = format!("field '{}'", p.name);
            let what = if e.message.contains(&what) { "" } else { &what };
            crate::edit::nothing_changed(what, e)
        })?;
        if done {
            changed.push(p.change());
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
    crate::edit::written();
    if !changed.is_empty() || text_changed {
        ws.refresh_written()?;
    }
    let i = ws.resolve(&it.id)?;
    // The title as it reads now; both as written when only the markup changed.
    if let Some(c) = titled.and_then(|k: usize| changed.get_mut(k)) {
        let now = ws.item(i);
        (c.old, c.new) = match now.title == it.title {
            false => (Some(it.title.clone()), Some(now.title.clone())),
            true => (
                Some(written_title),
                Some(now.title_as_written(&ws.project().model)),
            ),
        };
    }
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
        checked: false,
        suspect,
        names: named,
        still: None,
        lines,
        findings: Vec::new(),
    })
}

/// Refuse a title in `args` that item `it` has nowhere to put.
fn title_can_change(ws: &Workspace, it: &crate::scan::Item, args: &SetOne) -> Result<()> {
    if args.title.is_none() {
        return Ok(());
    }
    let model = &ws.project().model;
    let ft = model.file_type_for(&it.path);
    let def = model.item_type(&it.item_type);
    // From a field, it is that field's to change.
    if let Some(crate::model::TitleSource::Field(f)) =
        (def.and_then(|d| d.title.as_ref())).or(ft.and_then(|ft| ft.title.as_ref()))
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
    Ok(())
}

/// Write `p` to item `it`; whether its file changed.
fn write_field(ws: &Workspace, it: &crate::scan::Item, p: &Planned) -> Result<bool> {
    let (model, value) = (&ws.project().model, p.value.as_deref());
    match p.long {
        Some(markdown) => {
            crate::edit::set_long_field(model, &it.path, &it.id, &p.name, value, markdown)
        }
        None => crate::edit::set_field(model, &it.path, &it.id, &p.name, value, p.show),
    }
}

/// A field's change, checked and not yet written.
pub(super) struct Planned {
    pub name: String,
    /// Its value now, trimmed.
    pub old: Option<String>,
    /// Its new value; `None` removes the field.
    pub value: Option<String>,
    /// The new value as the scan will read it.
    pub typed: Option<serde_json::Value>,
    /// The model's `show`: a new field is a node.
    pub show: bool,
    /// A field of several lines, and whether it is Markdown.
    pub long: Option<bool>,
    /// Whether it is written as `old` says, without blanks around it.
    exact: bool,
    /// The definition of a multiple field.
    several: Option<crate::model::FieldDef>,
}

impl Planned {
    /// Whether writing it changes the file.
    pub fn changes(&self) -> bool {
        let one = |v: &Option<String>| match self.long {
            Some(_) => (v.as_deref().map(crate::model::long_value)).filter(|v| !v.is_empty()),
            None => v.clone(),
        };
        one(&self.old) != one(&self.value) || !self.exact && self.long.is_none()
    }

    /// The change to the item's tags, for a field of one line.
    pub fn edit(&self) -> crate::edit::Change {
        crate::edit::Change::Field {
            name: self.name.clone(),
            value: self.value.clone(),
            node: self.show,
        }
    }

    /// The change as an answer lists it.
    fn change(self) -> FieldChange {
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        if let Some(fd) = &self.several {
            let list = |v: &Option<String>| fd.values_as_written(v.as_deref().unwrap_or(""));
            let (was, now) = (list(&self.old), list(&self.value));
            added = now.iter().filter(|v| !was.contains(v)).cloned().collect();
            removed = was.iter().filter(|v| !now.contains(v)).cloned().collect();
        }
        FieldChange {
            name: self.name,
            old: self.old,
            new: self.value,
            added,
            removed,
        }
    }
}

/// What the items of one call share while their fields are planned: the values of unique
/// fields, read once, and those given to the items before.
#[derive(Default)]
pub(super) struct Batch {
    /// By field and value, the items that hold it.
    held: HashMap<String, HashMap<String, Vec<usize>>>,
    /// The last number given after a prefix, by field.
    last: HashMap<(String, String), String>,
    given: std::collections::HashSet<(String, String)>,
}

impl Batch {
    /// The next free value after `prefix`, the ones given before counted.
    fn next_free(&mut self, project: &crate::scan::Project, field: &str, prefix: &str) -> String {
        let at = (field.to_string(), prefix.to_string());
        let next = match self.last.get(&at) {
            Some(last) => super::create::key::free_after(std::iter::once(last.as_str()), prefix),
            None => super::create::next_free(project, field, prefix),
        };
        self.last.insert(at, next.clone());
        next
    }

    /// The item other than `id` that holds `value` in `field`.
    fn holder<'p>(
        &mut self,
        project: &'p crate::scan::Project,
        field: &str,
        value: &str,
        id: &str,
    ) -> Option<&'p crate::scan::Item> {
        let held = self.held.entry(field.to_string()).or_insert_with(|| {
            let mut held: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, it) in project.items.iter().enumerate() {
                if let Some(v) = it.fields.get(field) {
                    held.entry(value_text(v)).or_default().push(i);
                }
            }
            held
        });
        (held.get(value)?.iter())
            .map(|&i| &project.items[i])
            .find(|o| o.id != id)
    }
}

/// The changes `fields` make to item `i`, every value checked against the model; a field
/// that has its values already, in another order or spacing, is left out.
pub(super) fn plan_fields(
    ws: &Workspace,
    i: usize,
    fields: &[String],
    batch: &mut Batch,
) -> Result<Vec<Planned>> {
    let it = ws.item(i);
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

    let mut plan: Vec<Planned> = Vec::new();
    for pair in fields {
        let (name, op, mut value) = split_field_op(def, pair)?;
        if plan.iter().any(|p| p.name == name) {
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
            let have = match names.is_empty() {
                true => "it has none".to_string(),
                false => format!("its fields: {}", names.join(", ")),
            };
            bail!(
                InvalidInput,
                "{} has no field '{name}'; {have}",
                it.item_type
            );
        };
        crate::derive::refuse_write(fd)?;
        // `PREFIX#`: the next free number after PREFIX, as `create` gives it. Only in a
        // unique field: elsewhere a value may end in `#` (`language=C#`).
        if fd.unique
            && let Some(prefix) = value.trim().strip_suffix('#')
        {
            value = batch.next_free(project, &name, prefix);
        }
        let written = it.raw_fields.iter().find(|f| f.name == name);
        let current = written.map(|f| f.value.trim().to_string());
        // An attribute's value counts with the blanks around it, as the edit compares it.
        let exact = written.is_none_or(|f| f.node || f.value.trim() == f.value);
        let long =
            (fd.kind.is_long()).then_some(matches!(fd.kind, crate::model::FieldKind::Markdown));
        let mut planned = Planned {
            name: name.clone(),
            old: current.clone(),
            value: None,
            typed: None,
            show: fd.show,
            long,
            exact,
            several: fd.multiple.then(|| fd.clone()),
        };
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
            plan.push(planned);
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
            let next = |batch: &mut Batch| {
                super::create::key::number_prefix(&text)
                    .map(|p| format!("; the next free is {}", batch.next_free(project, &name, p)))
                    .unwrap_or_default()
            };
            if let Some(other) = batch.holder(project, &name, &text, &it.id) {
                bail!(
                    InvalidInput,
                    "field '{name}' must be unique, but '{text}' is used by {} at {}{}",
                    other.short_id(),
                    other.location(),
                    next(batch)
                );
            }
            if !batch.given.insert((name.clone(), text.clone())) {
                bail!(
                    InvalidInput,
                    "field '{name}' must be unique, and '{text}' is given to several items; a \
                     value ending in `#`, such as {name}={}#, counts up",
                    super::create::key::number_prefix(&text).unwrap_or("PREFIX-")
                );
            }
        }
        planned.value = Some(value);
        planned.typed = Some(typed);
        plan.push(planned);
    }
    Ok(plan)
}
