//! `tyr create`: add a new item, rendered from its type's template.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::{Result, bail, err};
use serde::{Deserialize, Serialize};

use super::chapter::{Change, NowUnder, Step, Texts};
use super::link::choose_link_type;
use super::place::{self, At, Place};
use super::{Workspace, split_field};
use crate::edit::{self, NewItem, Placement};
use crate::graph::value_text;
use crate::model::{FieldKind, FileType, ItemType};
use crate::scan::Project;
use crate::template::{self, TemplateContext};

pub mod key;
pub mod like;
pub mod prose;

pub use key::{KeyAt, suggest_key};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateArgs {
    /// Item type, as in the model.
    #[serde(rename = "type", default)]
    pub item_type: String,
    /// Take type, fields and upstream links from this item, each link to be reviewed.
    #[serde(default)]
    pub like: Option<String>,
    /// File to append to (created if missing), unless `after`/`before`.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// The first line of the text.
    #[serde(default)]
    pub title: Option<String>,
    /// Field values, `{name: value}` or `name=value`; `key: PREFIX-#` takes the next free
    /// number.
    #[serde(default, alias = "field", deserialize_with = "super::pairs_or_object")]
    #[schemars(with = "super::FieldsArg")]
    pub fields: Vec<String>,
    /// After this item (in a source file: in its comment).
    #[serde(default)]
    pub after: Option<String>,
    /// Before this item, likewise.
    #[serde(default)]
    pub before: Option<String>,
    /// Under this heading of Markdown `file` (text or whole line): after its
    /// text, before its first subheading.
    #[serde(default)]
    pub under: Option<String>,
    /// With `under`: right below the heading, above its text.
    #[serde(default)]
    pub first: bool,
    /// In a source `file`: above the code at this line. With `prose`/`under`: the first
    /// match from there on.
    #[serde(default)]
    pub line: Option<usize>,
    /// Links from it: `linktype=item`, or `item` when one link type fits.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub link: Vec<String>,
    /// Text below the title, not the template's; a leading Markdown heading is the title.
    #[serde(default)]
    pub text: Option<String>,
    /// A section heading to put before it (Markdown).
    #[serde(default)]
    pub heading: Option<String>,
    /// A new document's title, no `#`.
    #[serde(default)]
    pub doc_title: Option<String>,
    /// A new document's introduction.
    #[serde(default)]
    pub intro: Option<String>,
    /// Markdown of `file` made the item in place: whole blocks as `doc` gives them, a leading
    /// heading the title. With `like`: a piece to take out of its text.
    #[serde(default)]
    pub prose: Option<String>,
    /// Refused if changed: the `hash` of the `prose`'s part (`doc`) or of the `like` item, or
    /// the code at `line`.
    #[serde(default)]
    pub expected: Option<String>,
    /// The `hash` of the `like` item where `expected` is the code at `line`: refused if that
    /// item changed since. For a UI that has shown it, so in no schema (ADR 0064).
    #[serde(default)]
    #[schemars(skip)]
    pub expected_like: Option<String>,
    /// Its links wait for a review: a form chose them once for several items (ADR 0052). In no
    /// schema either: whoever writes the items of a call gives each its own links.
    #[serde(default)]
    #[schemars(skip)]
    pub unreviewed: bool,
    /// The `hash` of each item in `link` as it was chosen, in their order: a link to another text
    /// of it waits for a review. From a form, in no schema either ([`super::link::LinkArgs`]'s
    /// `to_read`).
    #[serde(default)]
    #[schemars(skip)]
    pub links_read: Vec<String>,
    /// The links it takes of the `like` item, in place of those that `like` gives: a split was
    /// told which part keeps which ([`super::split`]). In no call from outside.
    #[serde(skip)]
    #[schemars(skip)]
    pub like_links: Option<Vec<like::LikeLink>>,
    /// With `prose`: write nothing, say what it makes.
    #[serde(default)]
    pub check: bool,
    /// Items in order, all or none; `type`, `file` and place outside apply to all. A `line`
    /// is as before the call.
    #[serde(default)]
    pub items: Vec<CreateArgs>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CreateResult {
    /// Left out with `check`: it gets one when it is written.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Only looked at, as `check` asked: nothing was written, and `line` is where its text
    /// stands now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// What `check --strict` now reports about the new item (`code: message`), such as a
    /// missing required link or word, or a link to an obsolete item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
    /// The new item's key (its field `key`, else its first unique field), when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// With `prose`: the number its text starts with, where its key is another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// Project-relative file, or `None` when the item was only rendered (no file given).
    pub file: Option<String>,
    pub line: Option<usize>,
    /// The item's last line (its closing tag), once written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<usize>,
    /// In a source file, the code below the item's comment, which it is about
    /// (`fn show_and_trace`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_below: Option<String>,
    /// What tyr cannot know of the place on `line`: a macro right above the item that may be a
    /// part of the code below it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Box<str>>,
    /// In a Markdown document, where it stands: under which heading, next to which item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Box<Place>>,
    /// With `heading`: the items and headings below the new item that stand under it now.
    #[serde(default, skip_serializing_if = "<[NowUnder]>::is_empty")]
    pub now_under: Box<[NowUnder]>,
    /// The item text, when it was rendered without writing a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Field values tyr chose: next free keys (`key=SW-ARCH-#`, or a missing required key).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub assigned: BTreeMap<String, String>,
    /// Written without a key, which its type leaves optional: a note with the command
    /// that adds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_key: Option<Box<str>>,
    /// Which of its new links wait for a review that nobody asked for, and why: `refines SYS-2,
    /// to be reviewed: it changed since you chose it`.
    #[serde(default, skip_serializing_if = "<[String]>::is_empty")]
    pub to_review: Box<[String]>,
    /// With `like`: what was taken of that item, what not and why, and who links to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub like: Option<Box<like::Like>>,
}

/// A new item checked before anything is written: its type, place, fields and links.
pub(crate) struct Prepared<'w> {
    pub def: &'w ItemType,
    pub ft: &'w FileType,
    pub placement: Option<Placement>,
    pub path: Option<PathBuf>,
    pub rel: String,
    pub fields: BTreeMap<String, String>,
    pub assigned: BTreeMap<String, String>,
    pub links: Vec<edit::NewLink>,
    /// See [`CreateResult::to_review`].
    pub to_review: Vec<String>,
    /// The level of its title where the place gives it: one below the heading it goes
    /// under, or that of the item it goes next to (Markdown).
    pub level: Option<u8>,
    /// What it takes of the item it is like.
    pub like: Option<Box<like::Like>>,
}

impl<'w> Prepared<'w> {
    /// The item's key: its field `key`, else its first unique field given (a derived one
    /// names it once it is written: [`settle`]).
    pub fn key(&self) -> Option<String> {
        let unique = self.def.fields.iter().filter(|f| f.unique);
        self.fields
            .get("key")
            .or_else(|| unique.into_iter().find_map(|f| self.fields.get(&f.name)))
            .cloned()
    }

    /// Its links are written unreviewed: it has no text yet that was read with the targets'.
    fn leave_unreviewed(&mut self, ws: &Workspace) {
        let why = crate::review::Unread::NoText.words().unwrap_or_default();
        let world = ws.snapshot().world();
        for l in &mut self.links {
            if l.reviewed.take().is_none() {
                continue;
            }
            let to = match crate::refs::target_in(&world, 0, &l.target, l.project.as_deref()) {
                crate::refs::Target::Found { item, .. } => ws.name_across(item),
                _ => l.target.clone(),
            };
            self.to_review.push(format!("{} {to}, {why}", l.link_type));
        }
    }

    /// The fields set once the item is written (several lines, ADR 0027), and the item
    /// with `body` and the others.
    pub fn split(self, id: &str, body: String) -> (Vec<(String, String)>, NewItem<'w>) {
        let def = self.def;
        let placed = self.placement.is_some();
        let long = |k: &String| def.field(k).is_some_and(|f| f.kind.is_long());
        let (long_fields, fields): (Vec<_>, Vec<_>) = self
            .fields
            .into_iter()
            .partition(|(k, _)| long(k) && placed);
        let (node_fields, attr_fields): (Vec<_>, Vec<_>) = fields
            .into_iter()
            .partition(|(k, _)| def.field(k).is_some_and(|f| f.show || f.kind.is_long()));
        (
            long_fields,
            NewItem {
                id: id.to_string(),
                item_type: &def.name,
                body,
                attr_fields,
                node_fields: (node_fields.into_iter())
                    .map(|(name, value)| edit::NewField::new(name, value))
                    .collect(),
                links: self.links,
            },
        )
    }
}

pub fn run(ws: &Workspace, args: &CreateArgs) -> Result<CreateResult> {
    prose::refuse_check(args)?;
    run_in_list(ws, args, None)
}

/// What an item of a list takes from the heading the whole list goes under, written after
/// the item before it.
struct UnderList {
    /// The title's level, unless its text gives one.
    level: u8,
    /// Right below the heading: only the first item is said to be there.
    first: bool,
}

/// [`run`], for an item of a list that goes under a heading too. It may take several writes
/// (a new document's title, the item, its long fields, its heading): when one fails, the
/// file is as it was before the first, or gone again with the folders made for it.
fn run_in_list(
    ws: &Workspace,
    args: &CreateArgs,
    list: Option<&UnderList>,
) -> Result<CreateResult> {
    let args = &like::placed(ws, args)?;
    if let Some(f) = &args.file
        && let Ok(p) = edit::project_path(&ws.project().model, ws.cwd(), &ws.locate(f))
    {
        edit::writable(&ws.project().model, &p)?;
    }
    edit::together(|| write_one(ws, args, list))
}

/// The writes of [`run_in_list`], which undoes them where one fails.
fn write_one(ws: &Workspace, args: &CreateArgs, list: Option<&UnderList>) -> Result<CreateResult> {
    // With `like` a hash is that item's as it was read, any other text the code on `line`.
    let mut args = std::borrow::Cow::Borrowed(args);
    if let Some(like) = &args.like
        && let Some(hash) = (args.expected.clone()).filter(|e| like::is_hash(e))
    {
        ws.check_expected(ws.resolve_own(like, "make an item like")?, Some(&hash))?;
        args.to_mut().expected = None;
    }
    let args = &*args;
    if let (Some(like), Some(hash)) = (&args.like, &args.expected_like) {
        ws.check_expected(ws.resolve_own(like, "make an item like")?, Some(hash))?;
    }
    if args.expected.is_some() && (args.line.is_none() || args.under.is_some()) {
        bail!(
            InvalidInput,
            "`expected` goes with `prose` (the hash of the document's text the item is made of), with `like` (the hash of that item) or, in a source file, with `line` (the code on that line, as read)"
        );
    }
    let mut p = prepare(ws, args, &[])?;
    let like = p.like.take();
    let (def, ft) = (p.def, p.ft);
    let model = &ws.project().model;
    let id = edit::new_id();
    let (title, text, given) = title_and_text(
        ft.is_markdown(),
        args.title.as_deref(),
        args.text.as_deref(),
    )?;
    let level = given.or(list.map(|l| l.level)).or(p.level);
    // Next to an item, under a heading written with it: one below that.
    let level = match &args.heading {
        Some(h) if p.level.is_some() && given.is_none() => {
            let hashes = h.trim().bytes().take_while(|b| *b == b'#').count();
            Some(if hashes == 0 {
                3
            } else {
                (hashes + 1).min(6) as u8
            })
        }
        _ => level,
    };
    let title = match title {
        // Unless a pattern of the model's takes the title as it is.
        Some(t)
            if ft.is_markdown() && given.is_none() && def.title.is_none() && ft.title.is_none() =>
        {
            crate::formats::title_in_heading(t.trim_end()).into_owned()
        }
        t => t.unwrap_or_else(|| template::TITLE_PLACEHOLDER.to_string()),
    };
    let body = template::render(
        def,
        ft.is_markdown(),
        &TemplateContext {
            id: &id,
            item_type: &def.name,
            title: &title,
            fields: &p.fields,
            file: &p.rel,
            text: text.as_deref().filter(|t| !t.trim().is_empty()),
            level,
        },
    )?;
    if template::is_placeholder(def, ft.is_markdown(), &title, &p.fields, &body) {
        p.leave_unreviewed(ws);
    }
    let key = p.key();
    // Prose that goes with the item: checked before anything is written.
    let new_doc = args.doc_title.is_some() || args.intro.is_some();
    if args.heading.is_some() || new_doc {
        if p.path.is_none() {
            bail!(
                InvalidInput,
                "`heading`, `doc_title` and `intro` need a file to write to"
            );
        }
        if !ft.is_markdown() {
            bail!(
                InvalidInput,
                "`heading`, `doc_title` and `intro` are for Markdown documents"
            );
        }
    }
    if new_doc {
        match &p.placement {
            Some(Placement::Append(p)) if !crate::store::exists(p) => {}
            _ => bail!(
                InvalidInput,
                "`doc_title` and `intro` start a new document; this file exists (change its prose with `tyr doc FILE --add TEXT`)"
            ),
        }
    }
    let placement = p.placement.clone();
    let assigned = p.assigned.clone();
    let to_review = std::mem::take(&mut p.to_review).into_boxed_slice();
    // Fields of several lines are set once the item is written, in their place (ADR 0027);
    // an item only printed holds them as nodes.
    let (long_fields, item) = p.split(&id, body);

    match placement {
        None => {
            let text = edit::render_item(ft, &item);
            Ok(CreateResult {
                id,
                checked: false,
                key,
                number: None,
                findings: Vec::new(),
                file: None,
                line: None,
                end_line: None,
                code_below: None,
                note: None,
                place: None,
                now_under: Default::default(),
                text: Some(text),
                assigned,
                no_key: None,
                to_review,
                like,
            })
        }
        Some(pl) => {
            if let Some(Placement::Append(p)) = new_doc.then_some(&pl) {
                let text: Vec<String> = [
                    args.doc_title
                        .as_ref()
                        .map(|t| format!("# {}", crate::formats::title_in_heading(t.trim()))),
                    args.intro.as_ref().map(|t| t.trim().to_string()),
                ]
                .into_iter()
                .flatten()
                .collect();
                edit::edit_prose(
                    model,
                    p,
                    &edit::ProseEdit::Append {
                        text: text.join("\n\n"),
                    },
                )?;
            }
            let (p, line) = edit::insert_item(model, &pl, &item)?;
            for (k, v) in &long_fields {
                let markdown = def
                    .field(k)
                    .is_some_and(|f| matches!(f.kind, crate::model::FieldKind::Markdown));
                edit::set_long_field(model, &p, &id, k, Some(v), markdown)?;
            }
            let mut now_under = Vec::new();
            if let Some(h) = &args.heading {
                let was = crate::store::read_string(&p).ok();
                let h = h.trim();
                let text = if h.starts_with('#') {
                    h.to_string()
                } else {
                    format!("## {h}")
                };
                edit::edit_prose(
                    model,
                    &p,
                    &edit::ProseEdit::Before {
                        id: id.clone(),
                        text,
                    },
                )?;
                let step = Step {
                    texts: vec![Texts {
                        file: model.rel_path(&p),
                        was,
                        now: crate::store::read_string(&p).ok(),
                    }],
                    change: Change::Edited,
                };
                now_under = super::chapter::now_under(ws, &[step], Some(&id));
            }
            let code_below = edit::code_below(model, &p, &id)?;
            let note = match &pl {
                Placement::AtLine { .. } => {
                    let unsure = edit::unsure_above(model, &p, &id)?;
                    let has = match def.test_function {
                        true => has_an_item(ws, &edit::places::outline(model, &p)?, &def.name, &id),
                        false => None,
                    };
                    let all: Vec<String> = unsure.into_iter().chain(has).collect();
                    (!all.is_empty()).then(|| all.join("; "))
                }
                _ => None,
            };
            let place = if ft.is_markdown() {
                let under = args.heading.is_some() || list.is_some_and(|l| !l.first);
                edit::places::outline(model, &p)?.landed(&id, &asked(&pl, under))
            } else {
                None
            };
            Ok(CreateResult {
                id,
                checked: false,
                key,
                number: None,
                findings: Vec::new(),
                file: Some(model.rel_path(&p)),
                line: Some(line),
                end_line: None,
                code_below,
                note: note.map(Into::into),
                place: place.map(Box::new),
                now_under: now_under.into(),
                text: None,
                assigned,
                no_key: None,
                to_review,
                like,
            })
        }
    }
}

/// That the test which the new item `id` of type `ty` stands above has one of the type already:
/// nothing refuses it, but two are more often one test described twice.
fn has_an_item(ws: &Workspace, o: &edit::places::Outline, ty: &str, id: &str) -> Option<String> {
    let (code, others) = o.others_at_test(id)?;
    let of_type =
        |id: &str| (ws.project().items.iter()).any(|it| it.id == id && it.item_type == ty);
    let (_, name) = others.into_iter().find(|(id, _)| of_type(id))?;
    Some(format!("`{}` has the item {name} already", code.label()))
}

/// The place an item was given in Markdown, for the words of the result; with `heading`
/// under one, that written with it or that of its list.
fn asked(pl: &Placement, heading: bool) -> At {
    match pl {
        _ if heading => At::Under {
            line: 0,
            first: false,
        },
        Placement::After { id, .. } => At::After(id.clone()),
        Placement::Before { id, .. } => At::Before(id.clone()),
        Placement::Under { line, first, .. } => At::Under {
            line: *line,
            first: *first,
        },
        Placement::Append(_) | Placement::AtLine { .. } => At::End,
    }
}

/// One field given to a new item, checked: its name, its value (none for a multiple field
/// given no value), and the value tyr chose for `PREFIX#`.
struct Given {
    name: String,
    value: Option<String>,
    assigned: Option<String>,
}

/// Check one `NAME=VALUE` of a new item of type `def`: a field of the type, a value it
/// takes, and for a unique field one no item has, nor any made in the same write (`taken`).
///
/// `copied`: the value it has of the item it is like, which `+=` and `-=` change.
fn given_field(
    ws: &Workspace,
    def: &ItemType,
    f: &str,
    taken: &[(String, String)],
    copied: Option<&str>,
) -> Result<Given> {
    let mut assigned = None;
    let (k, op, mut v) = super::split_field_op(def, f)?;
    let multiple = def.field(&k).is_some_and(|f| f.multiple);
    if op == crate::model::FieldOp::Remove && multiple && copied.is_none() {
        bail!(
            InvalidInput,
            "a new item has no values to remove from '{k}': give {k}=VALUE"
        );
    }
    // `PREFIX#`: the next free number after PREFIX.
    if let Some(prefix) = v.trim().strip_suffix('#') {
        v = next_free_past(ws.project(), &k, prefix, taken);
        assigned = Some(v.clone());
    }
    let fd = def.field(&k).ok_or_else(|| {
        err!(
            InvalidInput,
            "unknown field '{k}' for {} (known: {})",
            def.name,
            def.fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    crate::derive::refuse_write(fd)?;
    // `+=` on a new item is `=`; a multiple field is written in its fixed order.
    let v = match fd
        .apply(op, copied, &v)
        .map_err(|e| err!(InvalidInput, "field '{k}': {e}"))?
    {
        Some(v) => v,
        None if fd.multiple => {
            return Ok(Given {
                name: k,
                value: None,
                assigned,
            });
        }
        None => v,
    };
    // Checked with the others, before anything is written.
    if fd.kind.is_long()
        && let Some(m) = crate::edit::long_value_problem(
            &crate::model::long_value(&v),
            matches!(fd.kind, crate::model::FieldKind::Markdown),
        )
    {
        crate::bail!(InvalidInput, "field '{k}': {m}");
    }
    let typed = fd
        .parse(&v)
        .map_err(|e| err!(InvalidInput, "field '{k}': {e}"))?;
    if fd.unique {
        let text = value_text(&typed);
        if let Some(other) = ws
            .project()
            .items
            .iter()
            .find(|it| it.fields.get(&k).map(value_text).as_deref() == Some(text.as_str()))
        {
            let next = (!key::may_name_code(def, fd))
                .then(|| key::free_instead(ws.project(), &k, &text, taken))
                .flatten()
                .map(|n| format!("; the next free is {n}"))
                .unwrap_or_default();
            bail!(
                Conflict,
                "{}already used by {} at {}{next}",
                key::must_be_unique(&k, &text),
                other.short_id(),
                other.location()
            );
        }
        if taken.iter().any(|(f, v)| *f == k && *v == text) {
            bail!(
                Conflict,
                "{}given to another item of this call",
                key::must_be_unique(&k, &text)
            );
        }
    }
    Ok(Given {
        name: k,
        value: Some(v),
        assigned,
    })
}

/// Why `create` would refuse `field` (`NAME=VALUE`) of a new item of type `item_type`, if it
/// would: for a front end that asks one field at a time.
pub fn check_field(ws: &Workspace, item_type: &str, field: &str) -> Result<()> {
    let model = &ws.project().model;
    let def = (model.item_type(item_type))
        .ok_or_else(|| err!(InvalidInput, "unknown item type '{item_type}'"))?;
    // Said before what an empty value breaks (a pattern, a number).
    if let Ok((k, _, v)) = super::split_field_op(def, field)
        && v.trim().is_empty()
        && def.field(&k).is_some_and(|f| f.required)
    {
        bail!(InvalidInput, "field '{k}' is required: give it a value");
    }
    let given = given_field(ws, def, field, &[], None)?;
    if given.value.is_none() && def.field(&given.name).is_some_and(|f| f.required) {
        bail!(
            InvalidInput,
            "field '{}' is required: give it a value",
            given.name
        );
    }
    Ok(())
}

/// Check a new item before anything is written: its type, where it goes, its fields (next
/// free keys counting past `taken`, the values of items made in the same write) and links.
pub(crate) fn prepare<'w>(
    ws: &'w Workspace,
    args: &CreateArgs,
    taken: &[(String, String)],
) -> Result<Prepared<'w>> {
    let model = &ws.project().model;
    if args.item_type.is_empty() {
        bail!(
            InvalidInput,
            "give the item type (the model defines: {}), or `like`: an item whose type it has",
            (model.items.iter().map(|i| i.name.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let def = model.item_type(&args.item_type).ok_or_else(|| {
        err!(
            InvalidInput,
            "unknown item type '{}' (the model defines: {})",
            args.item_type,
            model
                .items
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;

    // Where it goes
    if args.after.is_some() || args.before.is_some() || args.file.is_some() {
        ws.require_write("create items")?;
    }
    place::check_args(
        args.under.as_deref(),
        args.first,
        &[
            ("after", args.after.is_some()),
            ("before", args.before.is_some()),
            ("heading", args.heading.is_some()),
            ("doc_title", args.doc_title.is_some()),
            ("intro", args.intro.is_some()),
        ],
    )?;
    if args.after.is_some() && args.before.is_some() {
        bail!(InvalidInput, "give `after` or `before`, not both");
    }
    if args.under.is_some() && args.file.is_none() {
        bail!(
            InvalidInput,
            "`under` needs `file`: the Markdown document with the heading"
        );
    }
    if args.line.is_some() {
        if args.after.is_some() || args.before.is_some() {
            bail!(
                InvalidInput,
                "give `line` or `after`/`before`, not both: `line` places the item above code, `after` and `before` next to an item"
            );
        }
        if args.file.is_none() {
            bail!(
                InvalidInput,
                "`line` needs `file`: the source file whose line the item goes above"
            );
        }
    }
    let anchor_ref = args.after.as_ref().or(args.before.as_ref());
    // The title's level, where the place in a document gives it.
    let mut level = None;
    let placement = match (anchor_ref, &args.file) {
        (Some(r), file) => {
            let a = ws.resolve_own(r, "insert next to").map_err(|e| {
                let path = file
                    .as_ref()
                    .and_then(|f| edit::project_path(model, ws.cwd(), &ws.locate(f)).ok());
                place::or_heading(ws, e, r, path.as_deref())
            })?;
            let anchor = ws.item(a);
            if let Some(f) = file {
                let p = edit::project_path(model, ws.cwd(), &ws.locate(f))?;
                if p != anchor.path {
                    bail!(
                        InvalidInput,
                        "item {} is in {}, not in {}",
                        anchor.short_id(),
                        anchor.file,
                        f.display()
                    );
                }
            }
            let (path, id) = (anchor.path.clone(), anchor.id.clone());
            if (model.file_type_for(&path)).is_some_and(FileType::is_markdown) {
                let outline = edit::places::outline(model, &path)?;
                level = outline.title_level(&id).map(|l| l as u8);
            }
            Some(if args.before.is_some() {
                Placement::Before { path, id }
            } else {
                Placement::After { path, id }
            })
        }
        (None, Some(f)) => {
            let path = edit::project_path(model, ws.cwd(), &ws.locate(f))?;
            Some(match (&args.under, args.line) {
                (Some(under), line) => {
                    let h = place::heading(ws, &path, under, line)?;
                    level = Some(h.item_level());
                    Placement::Under {
                        path,
                        line: h.line,
                        first: args.first,
                    }
                }
                (None, Some(line)) => Placement::AtLine {
                    path,
                    line,
                    code: args.expected.clone(),
                },
                (None, None) => Placement::Append(path),
            })
        }
        (None, None) => None,
    };
    let (path, ft): (Option<PathBuf>, &FileType) = match &placement {
        Some(Placement::Append(p))
        | Some(Placement::After { path: p, .. })
        | Some(Placement::Before { path: p, .. })
        | Some(Placement::AtLine { path: p, .. })
        | Some(Placement::Under { path: p, .. }) => {
            let ft = model.file_type_for(p).ok_or_else(|| {
                err!(
                    NotAllowed,
                    "{} has an extension the model does not know (known: {})",
                    p.display(),
                    model
                        .files
                        .iter()
                        .flat_map(|f| f.extensions.iter().cloned())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            })?;
            (Some(p.clone()), ft)
        }
        None => {
            // Rendering only: use the first file type the item may live in, else markdown.
            let name = def.files.first().map(String::as_str).unwrap_or("markdown");
            (None, model.file_type(name).unwrap_or(&model.files[0]))
        }
    };
    let rel = path.as_ref().map(|p| model.rel_path(p)).unwrap_or_default();
    if path.is_some() {
        if !def.allows_file_type(&ft.name) {
            bail!(
                NotAllowed,
                "{} items may not be in {} files (allowed: {})",
                def.name,
                ft.name,
                def.files.join(", ")
            );
        }
        if !def.allows_path(&rel) {
            bail!(
                NotAllowed,
                "{} items may not be in {rel} (allowed: {})",
                def.name,
                def.paths.join(", ")
            );
        }
    }

    // What the item it is like gives: below what is typed.
    let original = (args.like.as_deref())
        .map(|r| ws.resolve_own(r, "make an item like"))
        .transpose()?;
    let mut copied = original.map(|i| like::taken(ws, i)).unwrap_or_default();
    if let Some(links) = &args.like_links {
        copied.links.clone_from(links);
        let words: Vec<String> = links.iter().map(like::LikeLink::words).collect();
        copied.left_out.retain(|l| !words.contains(&l.name));
    }

    // Fields
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    let mut assigned: BTreeMap<String, String> = BTreeMap::new();
    // Those typed, `NAME=` among them, which leaves out what the original has.
    let mut typed: std::collections::BTreeSet<String> = Default::default();
    // Those changed by `+=` or `-=`: values not taken that they are not added to are named.
    let mut changed: std::collections::BTreeSet<String> = Default::default();
    for f in &args.fields {
        if original.is_some()
            && let Ok((k, crate::model::FieldOp::Set, v)) = super::split_field_op(def, f)
            && v.trim().is_empty()
            && def.field(&k).is_some()
        {
            typed.insert(k);
            continue;
        }
        let of = |k: &str| (copied.fields.iter()).find(|(n, _)| n == k);
        let value = (super::split_field_op(def, f).ok()).and_then(|(k, _, _)| of(&k));
        let g = given_field(ws, def, f, taken, value.map(|(_, v)| v.as_str()))?;
        let k = g.name;
        if !matches!(
            super::split_field_op(def, f),
            Ok((_, crate::model::FieldOp::Set, _))
        ) {
            changed.insert(k.clone());
        }
        typed.insert(k.clone());
        if let Some(a) = g.assigned {
            assigned.insert(k.clone(), a);
        }
        let Some(v) = g.value else { continue };
        if fields.insert(k.clone(), v.trim().to_string()).is_some() {
            bail!(
                InvalidInput,
                "field '{k}' is given twice; say it once (a multiple field takes {k}=a,b)"
            );
        }
    }
    copied.fields.retain(|(k, _)| !typed.contains(k));
    let named = |n: &String| changed.contains(n) || !typed.contains(n);
    copied.left_out.retain(|l| named(&l.name));
    fields.extend(copied.fields.iter().cloned());
    // A required unique key whose pattern is a fixed prefix and a number gets the next one,
    // and so does the key of an item like one whose key ends in a number.
    for fd in &def.fields {
        let numbered = || {
            let it = ws.item(original.filter(|_| !typed.contains(&fd.name))?);
            let key =
                def.key_field().is_some_and(|k| k.name == fd.name) && !key::may_name_code(def, fd);
            let value = it.fields.get(&fd.name).filter(|_| key).map(value_text)?;
            key::number_prefix(&value).map(str::to_string)
        };
        if fd.required
            && fd.unique
            && !fields.contains_key(&fd.name)
            && let Some(prefix) = fixed_prefix(&fd.kind).or_else(numbered)
        {
            let v = next_free_past(ws.project(), &fd.name, &prefix, taken);
            assigned.insert(fd.name.clone(), v.clone());
            fields.insert(fd.name.clone(), v);
        }
    }
    (copied.left_out).retain(|l| changed.contains(&l.name) || !fields.contains_key(&l.name));
    let missing: Vec<String> = def
        .fields
        .iter()
        .filter(|f| f.required && !fields.contains_key(&f.name))
        .map(|f| {
            let several = if f.multiple { ", multiple: a,b" } else { "" };
            let why =
                (copied.left_out.iter().find(|l| l.name == f.name)).map_or(String::new(), |l| {
                    let of = args.like.as_deref().unwrap_or_default();
                    format!("; not taken from {of}: {}", l.why.words())
                });
            format!("{} ({}{several}{why})", f.name, f.kind.describe())
        })
        .collect();
    if !missing.is_empty() {
        let numbered = def
            .fields
            .iter()
            .any(|f| f.required && f.unique && !fields.contains_key(&f.name));
        bail!(
            InvalidInput,
            "missing required field(s): {}; give them as name=value{}",
            missing.join(", "),
            if numbered {
                " (a key written as PREFIX-#, such as KEY-ABC-#, takes the next free number)"
            } else {
                ""
            }
        );
    }

    // Links
    let mut links = Vec::new();
    // The types typed, `LINKTYPE=` among them: their links are not taken.
    let mut typed_links: Vec<String> = Vec::new();
    let mut to_review = Vec::new();
    for (n, l) in args.link.iter().enumerate() {
        let (lt, r) = match split_field(l) {
            Ok((t, r)) if model.has_link(&t) => (Some(t), r),
            _ => (None, l.clone()),
        };
        if let Some(t) = lt
            .as_ref()
            .filter(|_| original.is_some() && r.trim().is_empty())
        {
            typed_links.push(t.clone());
            continue;
        }
        let target = super::link::resolve_target(ws, &r)?;
        let lt = choose_link_type(model, &def.name, &target.type_name, lt.as_deref())?;
        // None on a link to an obsolete item or into a conflict, as for `link`.
        let world = ws.snapshot().world();
        let read = ws.read_of(args.links_read.get(n).map(String::as_str));
        let print = (model.reviewed_type(&lt) && !args.unreviewed)
            .then(|| crate::review::fingerprint_for_link(&world, target.item, read));
        if let Some(why) = print.as_ref().and_then(|p| p.as_ref().err()?.words()) {
            to_review.push(format!("{lt} {}, {why}", ws.name_across(target.item)));
        }
        let text = model
            .link_text
            .then(|| crate::linktext::text_for(&ws.snapshot().world(), target.item));
        typed_links.push(lt.clone());
        links.push(edit::NewLink {
            link_type: lt,
            target: target.id,
            project: target.project,
            reviewed: print.and_then(std::result::Result::ok),
            text,
            unknown: Vec::new(),
        });
    }
    (copied.links).retain(|l| !typed_links.contains(&l.link_type));
    let of_typed = |name: &str| {
        (name.split_once(" → ")).is_some_and(|(t, _)| typed_links.iter().any(|x| x == t))
    };
    copied.left_out.retain(|l| !of_typed(&l.name));
    links.extend(copied.links.iter().map(|l| l.link.clone()));

    // Those into other projects last.
    links.sort_by_key(|l: &edit::NewLink| l.project.is_some());

    Ok(Prepared {
        def,
        ft,
        placement,
        path,
        rel,
        fields,
        assigned,
        links,
        to_review,
        level,
        like: original.map(|i| Box::new(like::Like::new(ws, i, copied))),
    })
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The result of `create` with `items`: each item made, in order.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CreateManyResult {
    pub created: Vec<CreateResult>,
    /// Only looked at, as `check` asked: nothing was written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// With `prose`: the text between the first and the last of them that is in no item (without
    /// headings), the first ones of many.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<prose::LeftText>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out_more: usize,
    /// With `prose`: how many paragraphs, lists and tables of the file above the first and below
    /// the last of them are in no item.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub around: usize,
    /// What the write changed in the check that is about none of them (lists out of date), as
    /// an item's own `findings` tell the rest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// What `create` returns: one item, or with `items` each item made.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(transform = object_root)]
pub enum CreateOutput {
    One(Box<CreateResult>),
    Many(CreateManyResult),
}

/// The title, the text below it, and the title's heading level. In a Markdown file, a
/// `text` whose first line is a heading (`### Title`) carries the title, as `set` takes
/// it, and its level (1 to 6; `None` otherwise); with `title` given as well it is
/// refused, since the title would be written twice.
fn title_and_text(
    markdown: bool,
    title: Option<&str>,
    text: Option<&str>,
) -> Result<(Option<String>, Option<String>, Option<u8>)> {
    let heading = text.filter(|_| markdown).and_then(super::heading_and_rest);
    match (heading, title) {
        (Some(_), Some(_)) => bail!(
            InvalidInput,
            "the title is given twice: in `title` and as the heading that starts `text`; give one of them"
        ),
        (Some((t, rest, level)), None) => Ok((Some(t), Some(rest), Some(level))),
        (None, _) => Ok((title.map(str::to_string), text.map(str::to_string), None)),
    }
}

/// Either form is an object; clients that want an object at the root (MCP) get one.
pub(crate) fn object_root(s: &mut schemars::Schema) {
    s.insert("type".into(), "object".into());
}

/// After writing an item: rescan, wrap its opening tag when longer than the file type's
/// `line_width`, and report what `check --strict` finds in it.
fn settle(ws: &mut Workspace, r: &mut CreateResult) -> Result<()> {
    if r.file.is_none() {
        return Ok(());
    }
    ws.refresh_written()?;
    let find = |ws: &Workspace| ws.project().items.iter().position(|it| it.id == r.id);
    let Some(i) = find(ws) else {
        return Ok(());
    };
    let inside = |ws: &Workspace, i: usize, d: &crate::diagnostic::Diagnostic| {
        let it = ws.item(i);
        d.file == it.file && it.line <= d.line && d.line <= it.end_line
    };
    let long = ws
        .project()
        .diagnostics
        .iter()
        .any(|d| d.code == crate::diagnostic::Code::LongTag && inside(ws, i, d));
    let mut i = i;
    r.line = Some(ws.item(i).line);
    r.end_line = Some(ws.item(i).end_line);
    if long {
        let path = ws.item(i).path.clone();
        crate::edit::wrap_long_tags(&ws.project().model, &path)?;
        ws.refresh_written()?;
        let Some(j) = find(ws) else {
            return Ok(());
        };
        i = j;
        r.line = Some(ws.item(i).line);
        r.end_line = Some(ws.item(i).end_line);
    }
    r.key = crate::graph::item_key(ws.project(), ws.item(i));
    r.no_key = key::how_to_key(ws, i).map(Into::into);
    if let Some(like) = &mut r.like {
        like.settle(ws, i);
        if let Some(place) = r.place.as_mut().filter(|p| p.note.is_none()) {
            place.note = like.over_others(ws, i);
        }
    }
    Ok(())
}

/// `create`, with or without `items`.
pub fn run_any(ws: &mut Workspace, args: &CreateArgs) -> Result<CreateOutput> {
    prose::refuse_check(args)?;
    if like::split::wanted(args) {
        let r = like::split::run(ws, args)?;
        Ok(CreateOutput::One(Box::new(r)))
    } else if prose::wanted(args) {
        match args.check {
            true => prose::look(ws, args),
            false => prose::run(ws, args),
        }
    } else if args.items.is_empty() {
        let before = ws.findings(&[], false, false)?;
        let r = ws.together(|ws| {
            let mut r = run(ws, args)?;
            crate::edit::written();
            settle(ws, &mut r)?;
            if r.file.is_some() {
                let after = ws.findings(&[r.id.as_str()], false, false)?;
                r.findings = super::new_findings(&before, after);
            }
            Ok(r)
        })?;
        Ok(CreateOutput::One(Box::new(r)))
    } else {
        Ok(CreateOutput::Many(run_many(ws, args)?))
    }
}

/// Whether `create` was refused (a refusal of kind `kind`, `message`) because other code
/// stands on the line given: the place is to be chosen again.
pub fn other_code_there(kind: &str, message: &str) -> bool {
    kind == crate::ErrorKind::Conflict.name()
        && message.starts_with("line ")
        && message.contains(super::CHANGED_SINCE_READ)
}

/// `create` with `items`: every item in turn, each seeing the ones before it, so that next
/// free keys count up and links may name them; all of them or none.
pub fn run_many(ws: &mut Workspace, args: &CreateArgs) -> Result<CreateManyResult> {
    if args.items.is_empty() {
        bail!(InvalidInput, "`items` is empty");
    }
    if args.items.iter().any(|i| !i.items.is_empty()) {
        bail!(
            InvalidInput,
            "an item of `items` cannot have `items` itself"
        );
    }
    let own = args.like.is_some() || args.heading.is_some();
    if own || !args.fields.is_empty() || !args.link.is_empty() {
        bail!(
            InvalidInput,
            "with `items`, give fields, links, `like` and headings in each item; only `type`, `file`, `after`, `before`, `under`, `first` and `line` apply to all, and `doc_title` and `intro` to the first"
        );
    }
    place::check_args(
        args.under.as_deref(),
        args.first,
        &[
            ("after", args.after.is_some()),
            ("before", args.before.is_some()),
        ],
    )?;
    for (n, it) in args.items.iter().enumerate() {
        let own = it.file.is_some()
            || it.after.is_some()
            || it.before.is_some()
            || it.under.is_some()
            || it.line.is_some();
        let bad = if args.under.is_some() && it.heading.is_some() && !own {
            Err(err!(
                InvalidInput,
                "the list goes `under` a heading that is there; leave out its `heading`"
            ))
        } else {
            place::check_args(it.under.as_deref(), it.first, &[])
        };
        bad.map_err(|e| {
            edit::nothing_changed(&format!("item {} of {}", n + 1, args.items.len()), e)
        })?;
    }
    check_names(ws, args)?;
    let lines = Lines::read(ws, args)?;
    let before = ws.findings(&[], false, false)?;
    ws.together(|ws| create_each(ws, args, lines, &before))
}

/// The items of [`run_many`], each written once those before it are read; `before`: the
/// findings about the whole project until now.
fn create_each(
    ws: &mut Workspace,
    args: &CreateArgs,
    mut lines: Lines,
    before: &[String],
) -> Result<CreateManyResult> {
    let mut created: Vec<CreateResult> = Vec::new();
    // After `after`, and after the first at `line` or `under` a heading, each item goes
    // after the one before it.
    let mut after = args.after.clone();
    let mut at_line = args.line.is_some();
    let mut under = args.under.clone();
    let mut list: Option<UnderList> = None;
    // The last item that went next to one its own entry names: the next one there follows it.
    let mut beside_last: BTreeMap<(bool, String), String> = BTreeMap::new();
    for (n, it) in args.items.iter().enumerate() {
        let mut one = it.clone();
        if n == 0 {
            one.doc_title = one.doc_title.or(args.doc_title.clone());
            one.intro = one.intro.or(args.intro.clone());
        }
        if one.item_type.is_empty() {
            one.item_type = args.item_type.clone();
        }
        let placed = one.file.is_some()
            || one.after.is_some()
            || one.before.is_some()
            || one.under.is_some()
            || one.line.is_some();
        // Its own heading or line of the file they share.
        let beside = one.after.is_some() || one.before.is_some();
        if (one.under.is_some() || one.line.is_some() && !beside) && one.file.is_none() {
            one.file = args.file.clone();
        }
        if !placed {
            one.file = args.file.clone();
            one.after = after.clone();
            one.before = args.before.clone();
            one.line = args.line.filter(|_| at_line);
            one.expected = one.expected.or(args.expected.clone().filter(|_| at_line));
            one.under = under.clone();
            one.first = args.first && under.is_some();
            if one.after.is_some() || one.before.is_some() {
                one.file = None;
            }
        }
        if let Some(k) = lines.of(n) {
            one.line = Some(lines.at[k].line);
        }
        if !placed && one.under.is_some() {
            list = heading_level(ws, &one).map(|level| UnderList {
                level,
                first: args.first,
            });
        }
        let of = list.as_ref().filter(|_| !placed);
        lines.before(n);
        // Next to an item by its own entry, or by the one it is like.
        let named = |one: &CreateArgs| one.after.is_some() || one.before.is_some();
        let own = placed || !named(&one);
        let anchor = like::placed(ws, &one).map(|with| {
            one = with;
            let next_to = one.after.as_ref().or(one.before.as_ref()).filter(|_| own)?;
            let id = ws.item(ws.resolve(next_to).ok()?).id.clone();
            let anchor = (one.after.is_some(), id);
            if let Some(last) = beside_last.get(&anchor) {
                (one.after, one.before) = (Some(last.clone()), None);
            }
            Some(anchor)
        });
        let made = anchor.and_then(|anchor| Ok((anchor, run_in_list(ws, &one, of)?)));
        let (anchor, mut r) = made.map_err(|e| {
            // The heading of the item's own entry, else of the flags around them.
            let own = it.under.is_some() || it.after.is_some() || it.before.is_some();
            let e = match own {
                true => crate::Error::new(e.kind, super::flags_as_arguments(&e.message)),
                false => e,
            };
            edit::nothing_changed(&format!("item {} of {}", n + 1, args.items.len()), e)
        })?;
        if r.file.is_some() {
            settle(ws, &mut r)?;
            if let Some(anchor) = anchor {
                beside_last.insert(anchor, r.id.clone());
            }
            if !placed && (args.after.is_some() || args.line.is_some() || args.under.is_some()) {
                after = Some(r.id.clone());
                at_line = false;
                under = None;
            }
            lines.written();
        }
        created.push(r);
    }
    crate::edit::written();
    // Where each is now: those after it in the list may have gone above it.
    for c in &mut created {
        let Some(i) = ws.graph().by_id.get(&c.id).copied() else {
            continue;
        };
        let it = ws.item(i);
        (c.line, c.end_line) = (Some(it.line), Some(it.end_line));
        if let Some(place) = c.place.as_mut().filter(|p| p.line.is_some()) {
            let now = edit::places::outline(&ws.project().model, &it.path)?;
            place.line = now.heading_line(&c.id).or(place.line);
        }
    }
    // What the check finds in each, once all are written (later ones may link to earlier).
    let ids: Vec<&str> = created
        .iter()
        .filter(|c| c.file.is_some())
        .map(|c| c.id.as_str())
        .collect();
    let mut findings = Vec::new();
    if !ids.is_empty() {
        let (each, stale) = ws.findings_each(&ids, false, false)?;
        let written = created.iter_mut().filter(|c| c.file.is_some());
        for (c, f) in written.zip(each) {
            c.findings = f;
        }
        findings = super::new_findings(before, stale);
    }
    Ok(CreateManyResult {
        created,
        checked: false,
        left_out: Vec::new(),
        left_out_more: 0,
        around: 0,
        findings,
    })
}

/// Refuse before the first write an item that the call names in vain: one to put another next
/// to that no edit may touch, or one whose name means several. A name no item has yet may be
/// that of an item of the call.
fn check_names(ws: &Workspace, args: &CreateArgs) -> Result<()> {
    let model = &ws.project().model;
    let anchor = |r: &str| match ws.resolve_own(r, "insert next to") {
        Ok(i) => edit::check_anchor(model, &ws.item(i).path, &ws.item(i).id),
        Err(e) if e.kind == crate::ErrorKind::Ambiguous => Err(e),
        Err(_) => Ok(()),
    };
    let target = |l: &str| {
        let name = l.split_once('=').map_or(l, |(_, name)| name);
        match ws.resolve_named(name) {
            Err(e) if e.kind == crate::ErrorKind::Ambiguous => Err(e),
            _ => Ok(()),
        }
    };
    for r in args.after.iter().chain(&args.before) {
        anchor(r).map_err(|e| edit::nothing_changed("", e))?;
    }
    for (n, it) in args.items.iter().enumerate() {
        let anchors = it
            .after
            .iter()
            .chain(&it.before)
            .try_for_each(|r| anchor(r));
        (anchors.and_then(|()| it.link.iter().try_for_each(|l| target(l)))).map_err(|e| {
            edit::nothing_changed(&format!("item {} of {}", n + 1, args.items.len()), e)
        })?;
    }
    Ok(())
}

/// The `line`s of a call for several items. They mean the files as they are before the call:
/// each is moved with what the items written before it add above it.
struct Lines {
    at: Vec<LineOf>,
    /// The files that later items name a line of, as they are before the item being written.
    old: Vec<(PathBuf, String)>,
}

/// The line item `n` goes to, in the file as it is now.
struct LineOf {
    n: usize,
    path: PathBuf,
    line: usize,
}

impl Lines {
    /// Read them, refusing before the first write a line that no item can go to.
    fn read(ws: &Workspace, args: &CreateArgs) -> Result<Lines> {
        let model = &ws.project().model;
        let mut at = Vec::new();
        let mut shared = args.line.is_some();
        for (n, it) in args.items.iter().enumerate() {
            let placed = it.file.is_some()
                || it.after.is_some()
                || it.before.is_some()
                || it.under.is_some()
                || it.line.is_some();
            // The call's own line is the first item's that has no place of its own.
            let (line, under, code) = match placed {
                true => (it.line, &it.under, &it.expected),
                false => (
                    args.line.filter(|_| std::mem::take(&mut shared)),
                    &args.under,
                    if it.expected.is_some() {
                        &it.expected
                    } else {
                        &args.expected
                    },
                ),
            };
            let (Some(line), Some(file)) = (line, it.file.as_ref().or(args.file.as_ref())) else {
                continue;
            };
            if it.after.is_some() || it.before.is_some() {
                // Refused with the place, when its turn comes.
                continue;
            }
            let checked = edit::project_path(model, ws.cwd(), &ws.locate(file)).and_then(|path| {
                match under {
                    Some(under) => place::heading(ws, &path, under, Some(line)).map(drop)?,
                    None => edit::check_code_line(model, &path, line, code.as_deref()).map(drop)?,
                }
                Ok(path)
            });
            let path = checked.map_err(|e| {
                edit::nothing_changed(&format!("item {} of {}", n + 1, args.items.len()), e)
            })?;
            at.push(LineOf { n, path, line });
        }
        // Never taken as read and yet compared with nothing.
        let compared = args.line.is_some() && !shared && args.under.is_none();
        let prose = args.items.iter().any(|it| it.prose.is_some());
        if args.expected.is_some() && !compared && !prose {
            bail!(
                InvalidInput,
                "`expected` beside `items` is the code on the call's own `line`, where its first item goes: give each item its own"
            );
        }
        Ok(Lines {
            at,
            old: Vec::new(),
        })
    }

    /// The entry of item `n`, when it names a line.
    fn of(&self, n: usize) -> Option<usize> {
        self.at.iter().position(|l| l.n == n)
    }

    /// Item `n` is written next: keep the files that later items name a line of.
    fn before(&mut self, n: usize) {
        self.at.retain(|l| l.n > n);
        self.old.clear();
        for l in &self.at {
            if !self.old.iter().any(|(p, _)| *p == l.path)
                && let Ok(text) = crate::store::read_string(&l.path)
            {
                self.old.push((l.path.clone(), text));
            }
        }
    }

    /// The item is written: move the lines below what it added.
    fn written(&mut self) {
        for (path, old) in std::mem::take(&mut self.old) {
            let Ok(new) = crate::store::read_string(&path) else {
                continue;
            };
            if old == new {
                continue;
            }
            for l in self.at.iter_mut().filter(|l| l.path == path) {
                l.line = moved_line(&old, &new, l.line);
            }
        }
    }
}

/// Where line `n` (from 1) of `old` is in `new`, `old` with lines put in one place: below
/// them it is as far from the end as before.
fn moved_line(old: &str, new: &str, n: usize) -> usize {
    let (old_n, new_n) = (old.lines().count(), new.lines().count());
    let same = (old.lines().rev().zip(new.lines().rev()))
        .take_while(|(a, b)| a == b)
        .count();
    match n > old_n - same {
        true => n + new_n - old_n,
        false => n,
    }
}

/// The title's level under the heading `args` names; `None` when there is none such, which
/// the write then says.
fn heading_level(ws: &Workspace, args: &CreateArgs) -> Option<u8> {
    let (path, _) = super::document::rel_file(ws, args.file.as_ref()?.to_str()?).ok()?;
    let h = place::heading(ws, &path, args.under.as_deref()?, args.line).ok()?;
    Some(h.item_level())
}

/// The next free value of `field` after `prefix`: the highest number that follows `prefix`
/// in any item's value, plus one, padded like that value (`REQ-007` → `REQ-008`). Items of
/// every type and state count, so a number is never handed out twice.
pub fn next_free(project: &Project, field: &str, prefix: &str) -> String {
    next_free_past(project, field, prefix, &[])
}

/// [`next_free`], counting the values in `taken` (field, value) too: those of items made in
/// the same write.
pub fn next_free_past(
    project: &Project,
    field: &str,
    prefix: &str,
    taken: &[(String, String)],
) -> String {
    let values: Vec<String> = (project.items.iter())
        .filter_map(|it| it.fields.get(field).map(value_text))
        .collect();
    let taken = (taken.iter())
        .filter(|(f, _)| f == field)
        .map(|(_, v)| v.as_str());
    key::free_after(values.iter().map(String::as_str).chain(taken), prefix)
}

/// The literal prefix of a pattern field of the form `PREFIX\d+` (e.g. `STK-\d+`), whose
/// next value tyr can choose by itself.
pub fn fixed_prefix(kind: &FieldKind) -> Option<String> {
    let FieldKind::Pattern(re) = kind else {
        return None;
    };
    pattern_prefix(re.as_str().strip_prefix("^(?:")?.strip_suffix(")$")?)
}

/// [`fixed_prefix`] of a pattern as the model writes it.
pub fn pattern_prefix(src: &str) -> Option<String> {
    let prefix = src
        .strip_suffix("\\d+")
        .or_else(|| src.strip_suffix("[0-9]+"))?;
    let mut out = String::new();
    let mut chars = prefix.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().filter(|c| !c.is_alphanumeric())?),
            c if c.is_alphanumeric()
                || c == '-'
                || c == '_'
                || c == ' '
                || c == '/'
                || c == ':' =>
            {
                out.push(c)
            }
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="78c09ac4-abf0-4c89-8fa2-bf81c7dc3519" type="unittest">
    /// Only a pattern that is a fixed prefix and a number gives a prefix tyr can number
    /// by itself; escaped punctuation counts as literal.
    /// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fixed_prefixes() {
        let p = |src: &str| {
            let re = regex::Regex::new(&format!("^(?:{src})$")).unwrap();
            fixed_prefix(&FieldKind::Pattern(re))
        };
        assert_eq!(p(r"STK-\d+").as_deref(), Some("STK-"));
        assert_eq!(p(r"REQ\.[0-9]+").as_deref(), Some("REQ."));
        assert_eq!(p(r"SW-[A-Z]+-\d+"), None);
        assert_eq!(p(r"STK-\d"), None);
        assert_eq!(p(r"\d+"), None);
        assert_eq!(fixed_prefix(&FieldKind::String), None);
    }

    const SOURCE: &str = concat!(
        "import x\n\n\n",                                  // 1-3
        "@slow\ndef test_a():\n    pass\n\n\n",            // 4-8
        "# What b is for.\ndef test_b():\n    pass\n\n\n", // 9-13
        "@slow\n@twice\ndef test_c():\n    pass\n",        // 14-17
    );

    fn sources() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = "items:\n  - name: test\n  - name: req\n    files: [markdown]\n";
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(d.path().join("t.py"), SOURCE).unwrap();
        std::fs::write(
            d.path().join("d.md"),
            "# D\n\n## Same\n\nA.\n\n## Same\n\nB.\n",
        )
        .unwrap();
        let ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn call(ws: &mut Workspace, args: serde_json::Value) -> Result<CreateManyResult> {
        run_many(ws, &serde_json::from_value(args).unwrap())
    }

    /// <tyr-item id="a4966153-56eb-4692-ac86-a94993a1fab7" type="unittest">
    /// What several items made at once change in the check beside them, a list out of date, is
    /// in the answer's own findings and in no item's; a list out of date before is not told.
    /// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn findings_about_none_of_the_items() {
        let (d, mut ws) = sources();
        let list = "\n<tyr-list>\n<tyr-query q=\"type == 'req'\"/>\n</tyr-list>\n";
        std::fs::write(d.path().join("l.md"), format!("# L\n{list}")).unwrap();
        ws.refresh().unwrap();
        let args = serde_json::json!({"type": "req", "file": "d.md", "items": [
            {"title": "One", "text": "It is."}, {"title": "Two", "text": "It was."},
        ]});
        let made = call(&mut ws, args.clone()).unwrap();
        for c in &made.created {
            assert!(c.findings.is_empty(), "{:?}", c.findings);
        }
        assert_eq!(
            made.findings,
            ["warning[stale-query]: 1 list is out of date (`tyr check --fix`)"]
        );
        let again = call(&mut ws, args).unwrap();
        assert!(again.findings.is_empty(), "{:?}", again.findings);
    }

    /// <tyr-item id="b60e2f17-9a3d-4c58-8f41-e7c5d2a0b936" type="unittest">
    /// The lines of a call for several items mean the file as it was before it, in any
    /// order and with other items of the file between; items at one line are in one comment
    /// in the order given, and headings that read the same are told apart likewise.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_mean_the_file_before_the_call() {
        let (d, mut ws) = sources();
        let made = call(
            &mut ws,
            serde_json::json!({"type": "test", "file": "t.py", "items": [
                {"title": "Of b.", "line": 10},
                {"title": "Of c.", "file": "t.py", "line": 16},
                {"title": "Of a.", "line": 5},
                {"title": "At the end.", "file": "t.py"},
                {"title": "Of c too.", "line": 14},
            ]}),
        )
        .unwrap();
        let below: Vec<_> = made
            .created
            .iter()
            .map(|c| c.code_below.as_deref())
            .collect();
        let (a, b, c) = (Some("def test_a"), Some("def test_b"), Some("def test_c"));
        assert_eq!(below, [b, c, a, None, c]);
        let text = std::fs::read_to_string(d.path().join("t.py")).unwrap();
        // Only comment lines and blank ones were added.
        let code = |t: &str| -> Vec<String> {
            let code = t.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
            code.map(String::from).collect()
        };
        assert_eq!(code(&text), code(SOURCE));
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
        assert!(at("Of c.") < at("Of c too.") && at("Of c too.") < at("def test_c"));
        assert!(at("What b is for") < at("Of b.") && at("Of b.") < at("def test_b"));

        call(
            &mut ws,
            serde_json::json!({"type": "req", "file": "d.md", "items": [
                {"title": "Under the first", "under": "Same", "line": 3},
                {"title": "Under the second", "under": "Same", "line": 7},
            ]}),
        )
        .unwrap();
        let text = std::fs::read_to_string(d.path().join("d.md")).unwrap();
        let at = |s: &str| text.find(s).unwrap();
        assert!(at("Under the first") < at("B."), "{text}");
        assert!(at("B.") < at("Under the second"), "{text}");
    }

    /// <tyr-item id="0d9a4e6b-73c2-4f85-a1b8-5e2c96f0d714" type="unittest">
    /// A line no item can go to is refused, with the item that names it, before any item
    /// of the call is written.
    /// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_line_refused_before_the_first_write() {
        let (d, mut ws) = sources();
        for (bad, says) in [
            (7, "is blank"),
            (9, "is in a comment"),
            (99, "past the end"),
        ] {
            let args = serde_json::json!({"type": "test", "file": "t.py", "items": [
                {"title": "Good.", "line": 5}, {"title": "Bad.", "line": bad}
            ]});
            let e = call(&mut ws, args).err().unwrap().to_string();
            assert!(e.starts_with("item 2 of 2: line "), "{e}");
            assert!(
                e.contains(says) && e.ends_with("; nothing was changed"),
                "{e}"
            );
            assert_eq!(
                std::fs::read_to_string(d.path().join("t.py")).unwrap(),
                SOURCE
            );
        }
    }
}
