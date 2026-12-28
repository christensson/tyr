//! `tyr move`: put items elsewhere, in the same file or another, keeping what they are.
//!
//! An item keeps its id, fields, links and text, so that links to it and its review
//! fingerprints stay as they were (ADR 0019). Between Markdown files its bytes move as
//! they are; into or out of a source file it is written again in the destination's style.
//! Several items keep the order they are given in. All or nothing: when one move fails, or
//! an item would read differently where it lands, every file is put back.

use serde::{Deserialize, Serialize};

use super::place::{self, At, Place};
use super::{ItemSummary, Workspace};
use crate::edit::MoveTo;
use crate::formats::clean_block;
use crate::scan::{Link, RawFieldValue};
use crate::{Result, bail};

/// How many of the items a query found the answer lists.
const LISTED: usize = 20;

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveArgs {
    /// The items, kept in that order.
    #[serde(default, alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Instead of `items`: all this CEL query finds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Just before this item (Markdown only).
    #[serde(default)]
    pub before: Option<String>,
    /// Just after this item.
    #[serde(default)]
    pub after: Option<String>,
    /// Under this heading of `to` (default: their own file), as `create` places it.
    #[serde(default)]
    pub under: Option<String>,
    /// With `under`: right below the heading, above its text and items.
    #[serde(default)]
    pub first: bool,
    /// In a source file: above the code on this line. With `under`: the first such heading from here on.
    #[serde(default)]
    pub line: Option<usize>,
    /// Refused unless `line` holds this code, as read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_line: Option<String>,
    /// Into this file (created if missing): at its end, or by `before`/`after`/`under`.
    #[serde(default)]
    pub to: Option<String>,
    /// The items' `hash`es as last read, in order.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
}

/// An item where it is now.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Moved {
    #[serde(flatten)]
    pub item: ItemSummary,
    /// Under which heading, next to which item, above which code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct MoveResult {
    /// The items where they are now, in the order given; of a query's, the first 20.
    pub moved: Vec<Moved>,
    /// How many more a query found and moved.
    #[serde(default, skip_serializing_if = "super::set::is_zero")]
    pub more: usize,
    /// How many obsolete items the query finds that were left out.
    #[serde(default, skip_serializing_if = "super::set::is_zero")]
    pub obsolete: usize,
    /// They stood there already, in that order: nothing was written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    /// What tyr cannot know of the place on `line`: a macro right above the items that may be a
    /// part of the code below them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// Source files that held nothing else: they stay, empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_empty: Vec<String>,
    /// What the move changed in the check, as `create` gives it: such as references to
    /// the items now out of date (`check --fix` rewrites them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// Where a call moves which items, its arguments checked.
struct Asked {
    /// The items, by index, in the order they go there.
    set: Vec<usize>,
    /// How many obsolete ones a query left out.
    obsolete: usize,
    to: std::path::PathBuf,
    /// The item they go next to.
    anchor_id: Option<String>,
    at: At,
}

/// What a move would do ([`look`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveLook {
    pub items: usize,
    /// The files they are in now.
    pub files: Vec<String>,
    /// Those that hold nothing else, which the move removes.
    pub files_removed: Vec<String>,
    /// They stand there already, in that order.
    pub unchanged: bool,
}

/// What a move with `args` would do, to show before it is made; the project stays as it is.
/// Refused when an item cannot leave its file, or its type may not be where it goes, with
/// every such item named. What only shows where an item lands, the move itself finds, and
/// then puts every file back.
pub fn look(ws: &Workspace, args: &MoveArgs) -> Result<MoveLook> {
    let asked = asked(ws, args)?;
    let model = &ws.project().model;
    let mut refused: Vec<(usize, crate::Error)> = Vec::new();
    let mut files: Vec<(&std::path::Path, Vec<usize>)> = Vec::new();
    for &i in &asked.set {
        let path = ws.item(i).path.as_path();
        match files.iter_mut().find(|(p, _)| *p == path) {
            Some((_, of)) => of.push(i),
            None => files.push((path, vec![i])),
        }
    }
    let mut removed = Vec::new();
    for (path, of) in &files {
        let ids: Vec<&str> = of.iter().map(|&i| ws.item(i).id.as_str()).collect();
        let (cannot, empty) = crate::edit::not_movable(model, path, &ids)?;
        if empty && *path != asked.to {
            removed.push(model.rel_path(path));
        }
        refused.extend(cannot.into_iter().map(|(n, e)| (of[n], e)));
    }
    if !refused.is_empty() {
        let named = refused.into_iter();
        let named = named
            .map(|(i, e)| (super::chosen::name(ws, i), e))
            .collect();
        return Err(super::chosen::in_the_way(asked.set.len(), named));
    }
    let ids: Vec<String> = asked.set.iter().map(|&i| ws.item(i).id.clone()).collect();
    Ok(MoveLook {
        items: ids.len(),
        files: files.iter().map(|(p, _)| model.rel_path(p)).collect(),
        files_removed: removed,
        unchanged: stand_there(model, &asked, &ids)?,
    })
}

/// Whether the items `ids` stand where they are `asked` to go, in that order.
fn stand_there(model: &crate::model::Model, asked: &Asked, ids: &[String]) -> Result<bool> {
    let to = &asked.to;
    if !crate::store::exists(to)
        || !crate::edit::places::outline(model, to)?.stand_at(ids, &asked.at)
    {
        return Ok(false);
    }
    // Not one that stands among the lines of that code.
    match asked.at {
        At::Line(line) => crate::edit::above_code(model, to, ids, line),
        _ => Ok(true),
    }
}

/// The arguments of a move, checked.
fn asked(ws: &Workspace, args: &MoveArgs) -> Result<Asked> {
    place::check_args(
        args.under.as_deref(),
        args.first,
        &[
            ("before", args.before.is_some()),
            ("after", args.after.is_some()),
        ],
    )?;
    if args.line.is_some() && (args.before.is_some() || args.after.is_some()) {
        bail!(
            InvalidInput,
            "give `line` or an item to go next to, not both"
        );
    }
    let anchor = match (&args.before, &args.after) {
        (Some(_), Some(_)) => bail!(InvalidInput, "give `before` or `after`, not both"),
        (Some(r), None) | (None, Some(r)) => {
            let found = ws.resolve_own(r, "move next to");
            Some(found.map_err(|e| {
                let to = args
                    .to
                    .as_ref()
                    .and_then(|f| super::document::rel_file(ws, f).ok());
                let own = || {
                    let first = ws.resolve_own(args.items.first()?, "move").ok()?;
                    Some(ws.item(first).path.clone())
                };
                let path = to.map(|(p, _)| p).or_else(own);
                place::or_heading(ws, e, r, path.as_deref())
            })?)
        }
        (None, None) => None,
    };
    let chosen = super::chosen::chosen(
        ws,
        &args.items,
        args.query.as_deref(),
        &args.expected,
        "move",
    )?;
    let total = chosen.items.len() + chosen.refused.len();
    let (set, obsolete) = (chosen.items, chosen.obsolete);
    let mut refused = chosen.refused;
    if let ([_], [], None) = (args.items.as_slice(), set.as_slice(), &args.query) {
        // The one item named: its own error, as other operations say it.
        return Err(refused.remove(0).1);
    }
    if !refused.is_empty() {
        return Err(super::chosen::in_the_way(total, refused));
    }
    for &i in &set {
        let name = || super::chosen::name(ws, i);
        if ws.item(i).id.is_empty() {
            bail!(
                InvalidInput,
                "{} has no id; assign ids first (`tyr check --fix`)",
                name()
            );
        }
        if Some(i) == anchor {
            bail!(InvalidInput, "{} cannot be moved next to itself", name());
        }
    }
    let model = &ws.project().model;
    let (to, place_of) = match (&args.to, anchor) {
        (Some(f), a) => {
            let (path, rel) = super::document::rel_file(ws, f)?;
            if let Some(a) = a
                && ws.item(a).path != path
            {
                bail!(
                    InvalidInput,
                    "item {} is in {}, not in {rel}",
                    name(ws.summary(a)),
                    ws.item(a).file
                );
            }
            (path, a)
        }
        (None, Some(a)) => (ws.item(a).path.clone(), Some(a)),
        (None, None) if args.under.is_some() || args.line.is_some() => {
            let path = ws.item(set[0]).path.clone();
            if set.iter().any(|&i| ws.item(i).path != path) {
                bail!(
                    InvalidInput,
                    "the items are in several files: say with `to` which one has the {}",
                    if args.under.is_some() {
                        "heading"
                    } else {
                        "code"
                    }
                );
            }
            (path, None)
        }
        (None, None) => bail!(
            InvalidInput,
            "say where: `before` or `after` an item, `under` a heading, above the code on a `line`, or `to` a file"
        ),
    };
    crate::edit::writable(model, &to)?;
    let mut from: Vec<&std::path::Path> = Vec::new();
    for &i in &set {
        let path = ws.item(i).path.as_path();
        if !from.contains(&path) {
            crate::edit::writable(model, path)?;
            from.push(path);
        }
    }
    let heading = match &args.under {
        Some(under) => Some(place::heading(ws, &to, under, args.line)?),
        None => None,
    };
    let code = args.line.filter(|_| heading.is_none());
    if args.expected_line.is_some() && code.is_none() {
        bail!(
            InvalidInput,
            "`expected_line` is the code on the `line` the items go above: give that `line`, without `under`"
        );
    }
    let code = code
        .map(|line| above_code(model, &to, line, args.expected_line.as_deref()))
        .transpose()?;
    allowed_in(model, set.iter().map(|&i| ws.item(i)), &to)?;
    let anchor_id = place_of.map(|a| ws.item(a).id.clone());
    let at = match (&anchor_id, &heading) {
        (Some(a), _) if args.before.is_some() => At::Before(a.clone()),
        (Some(a), _) => At::After(a.clone()),
        (None, Some(h)) => At::Under {
            line: h.line,
            first: args.first,
        },
        (None, None) => code.map_or(At::End, At::Line),
    };
    Ok(Asked {
        set,
        obsolete,
        to,
        anchor_id,
        at,
    })
}

/// Refused unless `line` of the source file at `to` is code an item can go above, and still
/// `code`, where that is given. Answers the line that names it.
fn above_code(
    model: &crate::model::Model,
    to: &std::path::Path,
    line: usize,
    code: Option<&str>,
) -> Result<usize> {
    if (model.file_type_for(to)).is_some_and(crate::model::FileType::is_markdown) {
        bail!(
            InvalidInput,
            "`line` alone is the code of a source file an item goes above; in a Markdown document it goes with `under`: which of several equal headings"
        );
    }
    if !crate::store::exists(to) {
        bail!(
            NotFound,
            "{} does not exist, so it has no line {line}",
            model.rel_path(to)
        );
    }
    crate::edit::check_code_line(model, to, line, code)
}

pub fn run(ws: &mut Workspace, args: &MoveArgs) -> Result<MoveResult> {
    ws.require_write("move items")?;
    let asked = asked(ws, args)?;
    let model = ws.project().model.clone();
    let ids: Vec<String> = asked.set.iter().map(|&i| ws.item(i).id.clone()).collect();
    let there = stand_there(&model, &asked, &ids)?;
    let Asked {
        set,
        obsolete,
        to,
        anchor_id,
        at,
    } = asked;
    let rel = model.rel_path(&to);
    // Of a query's items the answer lists the first, whoever named the items knows them.
    let listed = match args.query {
        Some(_) => set.len().min(LISTED),
        None => set.len(),
    };
    let more = set.len() - listed;
    if there {
        return Ok(MoveResult {
            moved: moved(ws, &model, &ids, &to, &at, listed)?,
            more,
            obsolete,
            unchanged: true,
            note: None,
            files_removed: Vec::new(),
            files_empty: Vec::new(),
            findings: Vec::new(),
        });
    }

    let checked = {
        let ids: Vec<&str> = set.iter().map(|&i| ws.item(i).id.as_str()).collect();
        ws.findings(&ids, false, false)?
    };
    // What each item is now, to compare where it lands.
    let before: Vec<Shape> = set.iter().map(|&i| shape(ws, i)).collect();
    let paths: Vec<std::path::PathBuf> = set.iter().map(|&i| ws.item(i).path.clone()).collect();
    // All of it or none: also where an item would not read the same.
    let (moved, note, files_removed, files_empty, findings) = ws.together(|ws| {
        // In order: after the anchor or under the heading, each after the one before; before
        // the anchor, each before it.
        let mut prev = anchor_id.clone();
        for (id, from) in ids.iter().zip(&paths) {
            let place = match (&args.before, &prev) {
                (Some(_), _) => MoveTo::Before(anchor_id.clone().expect("an anchor")),
                (None, Some(p)) => MoveTo::After(p.clone()),
                (None, None) => match &at {
                    At::Under { line, first } => MoveTo::Under {
                        line: *line,
                        first: *first,
                    },
                    At::Line(line) => MoveTo::Line(*line),
                    _ => MoveTo::End,
                },
            };
            crate::edit::move_item(&model, from, id, &to, &place)?;
            if args.after.is_some() || args.under.is_some() || args.line.is_some() {
                prev = Some(id.clone());
            }
        }
        crate::edit::written();
        ws.refresh_written()?;
        // Each item reads where it lands as it did: text, fields, links, fingerprint, and
        // the attributes tyr does not know.
        for (id, was) in ids.iter().zip(&before) {
            let now = ws.graph().by_id.get(id).copied();
            let changed = match now {
                Some(i) => was.differs(&shape(ws, i)),
                None => Some("its tags".to_string()),
            };
            if let Some(changed) = changed {
                bail!(
                    NotAllowed,
                    "{} would not read the same in {rel} ({changed} would change); move it by editing the files",
                    was.name
                );
            }
        }
        let moved = moved(ws, &model, &ids, &to, &at, listed)?;
        let mut files_removed: Vec<String> = Vec::new();
        let mut files_empty: Vec<String> = Vec::new();
        for path in &paths {
            let list = match crate::store::exists(path) {
                false => &mut files_removed,
                true if *path != to && crate::edit::is_empty(path) => &mut files_empty,
                true => continue,
            };
            let rel = model.rel_path(path);
            if !list.contains(&rel) {
                list.push(rel);
            }
        }
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let findings = super::new_findings(&checked, ws.findings(&id_refs, false, false)?);
        let note = match (&at, ids.last()) {
            (At::Line(_), Some(id)) => crate::edit::unsure_above(&model, &to, id)?,
            _ => None,
        };
        Ok((moved, note, files_removed, files_empty, findings))
    })?;
    Ok(MoveResult {
        moved,
        more,
        obsolete,
        unchanged: false,
        note,
        files_removed,
        files_empty,
        findings,
    })
}

/// The first `listed` of the items `ids` in the file at `to`, where they were asked to go
/// `at`; each one's place as if those after it were not there yet.
fn moved(
    ws: &Workspace,
    model: &crate::model::Model,
    ids: &[String],
    to: &std::path::Path,
    at: &At,
    listed: usize,
) -> Result<Vec<Moved>> {
    let outline = crate::edit::places::outline(model, to)?;
    let mut out = Vec::new();
    for (n, id) in ids.iter().enumerate().take(listed) {
        let Some(&i) = ws.graph().by_id.get(id) else {
            continue;
        };
        // Each after the one before it, but for those put before an item.
        let at = match (n, at) {
            (0, _) | (_, At::Before(_) | At::End | At::Under { first: false, .. }) => at.clone(),
            _ => At::After(ids[n - 1].clone()),
        };
        let place = outline.without(&ids[n + 1..]).landed(id, &at);
        out.push(Moved {
            item: ws.summary(i),
            place,
        });
    }
    Ok(out)
}

/// Refused unless the model allows each item's type in the file at `to`: its file types
/// and paths, as `create` checks them.
pub fn allowed_in<'a>(
    model: &crate::model::Model,
    items: impl Iterator<Item = &'a crate::scan::Item>,
    to: &std::path::Path,
) -> Result<()> {
    // Also for no item: a file the model does not know takes none.
    file_type_of(model, to)?;
    for it in items {
        let def = model
            .item_type(&it.item_type)
            .ok_or_else(|| crate::err!(InvalidInput, "{} has an unknown type", it.short))?;
        type_allowed_in(model, def, to)?;
    }
    Ok(())
}

fn file_type_of<'a>(
    model: &'a crate::model::Model,
    to: &std::path::Path,
) -> Result<&'a crate::model::FileType> {
    model.file_type_for(to).ok_or_else(|| {
        let rel = model.rel_path(to);
        crate::err!(NotAllowed, "{rel} has an extension the model does not know")
    })
}

/// [`allowed_in`] for an item of type `def`.
pub fn type_allowed_in(
    model: &crate::model::Model,
    def: &crate::model::ItemType,
    to: &std::path::Path,
) -> Result<()> {
    let ft = file_type_of(model, to)?;
    if !def.allows_file_type(&ft.name) {
        bail!(
            NotAllowed,
            "{} items may not be in {} files (allowed: {})",
            def.name,
            ft.name,
            def.files.join(", ")
        );
    }
    let rel = model.rel_path(to);
    if !def.allows_path(&rel) {
        bail!(
            NotAllowed,
            "{} items may not be in {rel} (allowed: {})",
            def.name,
            def.paths.join(", ")
        );
    }
    Ok(())
}

/// What must not change when an item moves.
struct Shape {
    name: String,
    obsolete: bool,
    fingerprint: String,
    fields: std::collections::BTreeMap<String, serde_json::Value>,
    /// Each field as written, one given twice too.
    raw_fields: Vec<RawFieldValue>,
    links: Vec<Link>,
}

fn shape(ws: &Workspace, i: usize) -> Shape {
    let it = ws.item(i);
    Shape {
        name: name(ws.summary(i)),
        obsolete: it.obsolete,
        fingerprint: crate::review::fingerprint(&ws.project().model, it),
        fields: it.fields.clone(),
        raw_fields: it.raw_fields.clone(),
        links: it.links.clone(),
    }
}

impl Shape {
    /// What of the item reads otherwise in `now`, in words; `None` when nothing does.
    /// Taken apart by name, without `..`: a new part does not compile until it is decided
    /// here whether a move must keep it.
    fn differs(&self, now: &Shape) -> Option<String> {
        let Shape {
            name,
            obsolete,
            fingerprint,
            fields,
            raw_fields,
            links,
        } = self;
        let field = |f: &RawFieldValue| {
            let RawFieldValue {
                name,
                value,
                unknown,
                // A value in an attribute of `<tyr-field>` is written as its text.
                node: _,
                line: _,
                col: _,
            } = f;
            // Text is read without the blanks around it.
            (
                name.clone(),
                clean_block(value).trim().to_string(),
                unknown.clone(),
            )
        };
        let link = |l: &Link| {
            let Link {
                link_type,
                target,
                project,
                reviewed,
                text,
                unknown,
                nth: _,
                line: _,
                col: _,
            } = l;
            let whole = (target, project, reviewed, text, unknown);
            (link_type.clone(), format!("{whole:?}"))
        };
        for (n, f) in raw_fields.iter().enumerate() {
            if now.raw_fields.get(n).map(field) != Some(field(f)) {
                return Some(format!("its field `{}`", f.name));
            }
        }
        for (n, l) in links.iter().enumerate() {
            if now.links.get(n).map(link) != Some(link(l)) {
                let to = crate::scan::short_id(&l.target);
                return Some(format!("its `{}` link to {to}", l.link_type));
            }
        }
        if raw_fields.len() != now.raw_fields.len() || *fields != now.fields {
            return Some("its fields".into());
        }
        if links.len() != now.links.len() {
            return Some("its links".into());
        }
        if *obsolete != now.obsolete {
            return Some("whether it is obsolete".into());
        }
        (*name != now.name || *fingerprint != now.fingerprint).then(|| "its text".into())
    }
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}
