//! `tyr link` and `tyr unlink`.

use crate::{Result, bail, err};
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::model::Model;

pub(super) mod many;
pub use many::{LinkChange, LinkManyResult};

/// What `link` takes: every item of `from` is linked to every item of `to`.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkArgs {
    /// The items the links are written in.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub from: Vec<String>,
    /// Instead of `from`: all this CEL query finds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Optional when the model allows one between the types.
    #[serde(default)]
    pub link_type: Option<String>,
    /// The targets.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub to: Vec<String>,
    /// Write no fingerprint: a link of a reviewed type then needs a review.
    #[serde(default)]
    pub unreviewed: bool,
    /// The `hash`es of `from`: refused if one changed since.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
}

/// What `unlink` takes: the links' ends, and their type when only links of that type go.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnlinkArgs {
    /// The items the links are written in.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub from: Vec<String>,
    /// Without it, links of every type go.
    #[serde(default)]
    pub link_type: Option<String>,
    /// The targets.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub to: Vec<String>,
    /// The `hash`es of `from`: refused if one changed since.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
}

/// One link, to write or to remove.
#[derive(Debug, Clone, Default)]
pub struct LinkOne {
    pub from: String,
    pub link_type: Option<String>,
    pub to: String,
    pub unreviewed: bool,
    pub expected: Option<String>,
    /// Leave out `findings` (the check after the write): for a front end that loads the
    /// project again anyway (the TUI).
    pub quiet: bool,
}

/// The words of the command line, `FROM [LINKTYPE] TO…` or, when a query gives the
/// sources, `[LINKTYPE] TO…`: the source, the link type and the targets. The word before
/// the last ones is the link type when the model has one of that name.
pub fn from_positional(
    ws: &Workspace,
    args: &[String],
    query: bool,
) -> Result<(Vec<String>, Option<String>, Vec<String>)> {
    let (from, rest) = args.split_at(usize::from(!query).min(args.len()));
    let model = &ws.project().model;
    // `unlink` also takes a type the model has dropped, as an item still writes it.
    let known = |t: &str| {
        model.has_link(t)
            || (from.first())
                .and_then(|f| ws.resolve(f).ok())
                .is_some_and(|f| ws.item(f).links.iter().any(|l| l.link_type == t))
    };
    // And a target that is gone, by the id a link is written with.
    let gone = |t: &str| {
        let id = crate::scan::canonical_id(t);
        (from.first())
            .and_then(|f| ws.resolve(f).ok())
            .is_some_and(|f| ws.item(f).links.iter().any(|l| l.target == id))
    };
    let (link_type, to) = match rest {
        [t, to @ ..] if !to.is_empty() && known(t) => (Some(t.clone()), to),
        [t, to @ ..] if !to.is_empty() && !gone(t) && ws.resolve_named(t).is_err() => bail!(
            InvalidInput,
            "'{t}' is neither a link type (the model defines: {}) nor an item",
            model.link_names().join(", ")
        ),
        to => (None, to),
    };
    if to.is_empty() {
        match query {
            true => bail!(InvalidInput, "expected [LINKTYPE] TO… with --query"),
            false => bail!(InvalidInput, "expected FROM [LINKTYPE] TO…"),
        }
    }
    Ok((from.to_vec(), link_type, to.to_vec()))
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkResult {
    pub from: ItemSummary,
    pub link_types: Vec<String>,
    pub to: ItemSummary,
    /// False when nothing changed (the link already existed, or there was none to remove).
    pub changed: bool,
    /// The new link is of a reviewed type and records the target as it is now: it counts as
    /// reviewed until the target changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
    /// The new link is of a reviewed type and was written without a fingerprint, as
    /// `unreviewed` asked or because the target's file holds an unresolved merge conflict:
    /// it needs `tyr review`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unreviewed: bool,
    /// No link type was given and the one chosen links anything to anything, while another
    /// goes the other way between these two: the command that writes that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// What `check --strict` now reports about the item the link is written in
    /// (`code: message`), such as a link to an obsolete item or a missing required link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// What `link` and `unlink` return: of one link named, or of several (more than one item on
/// a side, or a query).
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(transform = super::create::object_root)]
pub enum LinkOutput {
    One(Box<LinkResult>),
    Many(LinkManyResult),
}

/// Pick the link type for a link between two item types: the one given (checked), or the only
/// one the model allows.
pub fn choose_link_type(
    model: &Model,
    from: &str,
    to: &str,
    given: Option<&str>,
) -> Result<String> {
    let allowed = model.links_between(from, to);
    match given {
        Some(t) => {
            if !model.has_link(t) {
                bail!(
                    InvalidInput,
                    "unknown link type '{t}' (the model defines: {})",
                    model.link_names().join(", ")
                );
            }
            if !allowed.contains(&t) {
                bail!(
                    NotAllowed,
                    "'{t}' links from {from} to {to} are not allowed{}",
                    if allowed.is_empty() {
                        format!(
                            "; no link type is allowed from {from} to {to}{}",
                            model.links_from_text(from)
                        )
                    } else {
                        format!(" (allowed: {})", allowed.join(", "))
                    }
                );
            }
            Ok(t.to_string())
        }
        None => match model.default_link(from, to) {
            Ok(t) => Ok(t),
            Err(allowed) if allowed.is_empty() => {
                bail!(
                    NotAllowed,
                    "no link type is allowed from {from} to {to}{}",
                    model.links_from_text(from)
                )
            }
            Err(many) => bail!(
                Ambiguous,
                "several link types are allowed from {from} to {to}; give one of: {}",
                many.join(", ")
            ),
        },
    }
}

/// The target of a new link: its id, its type as this project's model names it, and its
/// project's id when it is an external one, which the model must list under `externals`.
pub struct Target {
    pub item: ItemRef,
    pub id: String,
    pub type_name: String,
    pub project: Option<String>,
}

pub fn resolve_target(ws: &Workspace, reference: &str) -> Result<Target> {
    let r = ws.resolve_named(reference)?;
    let w = ws.snapshot().world();
    let project = (!r.is_local())
        .then(|| w.ids[r.project].map(str::to_string))
        .flatten();
    if let Some(p) = &project
        && !ws.project().model.externals.iter().any(|e| e.id == *p)
    {
        bail!(
            NotAllowed,
            "'{reference}' is in project '{p}', which this project's model does not list \
             under externals"
        );
    }
    Ok(Target {
        item: r,
        id: w.item(r).id.clone(),
        type_name: w.type_name(r, 0),
        project,
    })
}

/// Whether `from` has a link of type `lt` to `to`.
fn has_link(from: &crate::scan::Item, lt: &str, to: &Target) -> bool {
    (from.links.iter()).any(|l| l.link_type == lt && l.target == to.id && l.project == to.project)
}

/// The type of a new link from item `f` to `to`, when there may be one: both have an id,
/// they are two items, and the model allows it. A link the model allows only the other way
/// round is refused with the command that writes that one.
fn check_link(ws: &Workspace, f: usize, to: &Target, given: Option<&str>) -> Result<String> {
    let from = ws.item(f);
    if from.id.is_empty() || to.id.is_empty() {
        bail!(
            InvalidInput,
            "both items need an id (run `tyr check --fix`)"
        );
    }
    if to.item == ItemRef::local(f) {
        bail!(NotAllowed, "an item cannot link to itself");
    }
    let model = &ws.project().model;
    choose_link_type(model, &from.item_type, &to.type_name, given).map_err(|mut e| {
        // The link would be written in the target: only in this project.
        let back = model.links_between(&to.type_name, &from.item_type);
        if e.kind == crate::ErrorKind::NotAllowed
            && to.item.is_local()
            && given.is_none_or(|t| back.contains(&t))
            && !back.is_empty()
        {
            let (a, b) = (ItemRef::local(f), to.item);
            let lt = given.map(|t| format!("{t} ")).unwrap_or_default();
            e.message.push_str(&format!(
                "; the other way round it is: `tyr link {} {lt}{}`",
                ws.name_across(b),
                ws.name_across(a)
            ));
        }
        e
    })
}

/// With no link type given and `lt` chosen: how to write the link the other way round, when
/// `lt` is open to all types and a rule that names these two goes from `to` to item `f`.
/// `SYS-1 TC-1` is then more likely `TC-1 verifies SYS-1` turned round than a `relates`.
fn turned_round(ws: &Workspace, f: usize, to: &Target, lt: &str) -> Option<String> {
    let model = &ws.project().model;
    let from = &ws.item(f).item_type;
    let named = |name: &str, a: &str, b: &str| {
        (model.links.iter()).any(|l| {
            l.name == name
                && (l.allows_from(a) && l.allows_to(b))
                && !(l.from.is_empty() && l.to.is_empty())
        })
    };
    if !to.item.is_local() || named(lt, from, &to.type_name) {
        return None;
    }
    let back = (model.links_between(&to.type_name, from).into_iter())
        .find(|t| named(t, &to.type_name, from))?;
    let word = |r: ItemRef| crate::api::command_word(&ws.name_across(r));
    let (a, b) = (word(ItemRef::local(f)), word(to.item));
    Some(format!(
        "'{back}' goes the other way: `tyr link {b} {back} {a}`; `tyr unlink {a} {lt} {b}` takes \
         this one back"
    ))
}

/// The links `args` would add, to show before they are written; the project stays as it is.
pub fn look(ws: &Workspace, args: &LinkArgs) -> Result<LinkManyResult> {
    let many = many::Many {
        from: &args.from,
        query: args.query.as_deref(),
        link_type: args.link_type.as_deref(),
        to: &args.to,
        unreviewed: args.unreviewed,
        expected: &args.expected,
    };
    Ok(many::linked(ws, &many)?.0)
}

pub fn run_link(ws: &mut Workspace, args: &LinkArgs) -> Result<LinkOutput> {
    match many::one(&args.from, args.query.as_deref(), &args.to, &args.expected) {
        Some(one) => {
            let one = LinkOne {
                link_type: args.link_type.clone(),
                unreviewed: args.unreviewed,
                ..one
            };
            Ok(LinkOutput::One(Box::new(link(ws, &one)?)))
        }
        None => Ok(LinkOutput::Many(many::link(
            ws,
            &many::Many {
                from: &args.from,
                query: args.query.as_deref(),
                link_type: args.link_type.as_deref(),
                to: &args.to,
                unreviewed: args.unreviewed,
                expected: &args.expected,
            },
        )?)),
    }
}

pub fn run_unlink(ws: &mut Workspace, args: &UnlinkArgs) -> Result<LinkOutput> {
    match many::one(&args.from, None, &args.to, &args.expected) {
        Some(one) => {
            let one = LinkOne {
                link_type: args.link_type.clone(),
                ..one
            };
            Ok(LinkOutput::One(Box::new(unlink(ws, &one)?)))
        }
        None => Ok(LinkOutput::Many(many::unlink(
            ws,
            &many::Many {
                from: &args.from,
                query: None,
                link_type: args.link_type.as_deref(),
                to: &args.to,
                unreviewed: false,
                expected: &args.expected,
            },
        )?)),
    }
}

pub fn link(ws: &Workspace, args: &LinkOne) -> Result<LinkResult> {
    ws.require_write("add links")?;
    let f = ws.resolve_own(&args.from, "write a link into")?;
    ws.check_expected(f, args.expected.as_deref())?;
    let to = resolve_target(ws, &args.to)?;
    let from = ws.item(f);
    let model = &ws.project().model;
    let lt = check_link(ws, f, &to, args.link_type.as_deref())?;
    let exists = has_link(from, &lt, &to);
    let hint = (args.link_type.is_none() && !args.quiet)
        .then(|| turned_round(ws, f, &to, &lt))
        .flatten();
    // A link to an obsolete item is not reviewed, as `tyr review` does not review one: it
    // gets no fingerprint, and `check` warns `link-to-obsolete` instead. One to an item whose
    // file holds a conflict waits for its review.
    let w = ws.snapshot().world();
    let reviewed_type = model.reviewed_type(&lt) && !w.item(to.item).obsolete;
    let reviewed = (!exists && reviewed_type && !args.unreviewed)
        .then(|| crate::review::fingerprint_for_link(&w, to.item))
        .flatten();
    let born_reviewed = reviewed.is_some();
    let born_unreviewed = !exists && reviewed_type && !born_reviewed;
    let mut ids = vec![from.id.as_str()];
    if to.project.is_none() {
        ids.push(to.id.as_str());
    }
    let before = if exists || args.quiet {
        Vec::new()
    } else {
        ws.findings(&ids, false, true)?
    };
    if !exists {
        let text = model
            .link_text
            .then(|| crate::linktext::text_for(&ws.snapshot().world(), to.item));
        crate::edit::add_link_to(
            model,
            &from.path,
            &from.id,
            &crate::edit::NewLink {
                link_type: lt.clone(),
                target: to.id.clone(),
                project: to.project.clone(),
                reviewed,
                text,
                unknown: Vec::new(),
            },
        )?;
    }
    // The files as written: lines moved, and what the check finds now.
    let fresh = if exists { None } else { ws.after_write() };
    let findings = match &fresh {
        Some(now) if !args.quiet => {
            super::new_findings(&before, now.findings(&ids, false, true).unwrap_or_default())
        }
        _ => Vec::new(),
    };
    let now = fresh.as_ref().unwrap_or(ws);
    let to_now = (to.item.is_local())
        .then(|| now.summary_of(&to.id))
        .flatten();
    Ok(LinkResult {
        from: now.summary_of(&from.id).unwrap_or_else(|| ws.summary(f)),
        link_types: vec![lt],
        to: to_now.unwrap_or_else(|| ws.summary_ref(to.item)),
        changed: !exists,
        reviewed: born_reviewed,
        unreviewed: born_unreviewed,
        hint,
        findings,
    })
}

pub fn unlink(ws: &Workspace, args: &LinkOne) -> Result<LinkResult> {
    ws.require_write("remove links")?;
    let f = ws.resolve_own(&args.from, "remove a link from")?;
    ws.check_expected(f, args.expected.as_deref())?;
    let from = ws.item(f);
    // The target may no longer exist (a dangling link) or its project may be unavailable:
    // accept a raw id then.
    let (to_id, to_summary) = match ws.resolve_named(&args.to) {
        Ok(t) => {
            let s = ws.summary_ref(t);
            (s.id.clone(), s)
        }
        Err(e) => {
            let canon = crate::scan::canonical_id(&args.to);
            if let Some(l) = from.links.iter().find(|l| l.target == canon) {
                (
                    canon.clone(),
                    ItemSummary::missing(&canon, l.project.clone()),
                )
            } else {
                return Err(e);
            }
        }
    };
    let have: Vec<&str> = from
        .links
        .iter()
        .filter(|l| l.target == to_id)
        .map(|l| l.link_type.as_str())
        .collect();
    if have.is_empty() {
        return Err(err!(
            NotFound,
            "{} has no link to {}",
            from.short_id(),
            to_summary.short_id
        ));
    }
    if let Some(t) = &args.link_type
        && !have.contains(&t.as_str())
    {
        bail!(
            NotFound,
            "{} has no '{t}' link to {} (it has: {})",
            from.short_id(),
            to_summary.short_id,
            have.join(", ")
        );
    }
    // The check before, for the source and a local target, to report only what changed.
    let mut ids = vec![from.id.as_str()];
    if to_summary.project.is_none() && to_summary.line > 0 {
        ids.push(to_id.as_str());
    }
    let before = if args.quiet {
        Vec::new()
    } else {
        ws.findings(&ids, false, true)?
    };
    let removed = crate::edit::remove_link(
        &ws.project().model,
        &from.path,
        &from.id,
        args.link_type.as_deref(),
        &to_id,
    )?;
    let fresh = if removed.is_empty() {
        None
    } else {
        ws.after_write()
    };
    let findings = match &fresh {
        Some(now) if !args.quiet => {
            super::new_findings(&before, now.findings(&ids, false, true).unwrap_or_default())
        }
        _ => Vec::new(),
    };
    let now = fresh.as_ref().unwrap_or(ws);
    let to_summary = (to_summary.project.is_none() && to_summary.line > 0)
        .then(|| now.summary_of(&to_id))
        .flatten()
        .unwrap_or(to_summary);
    Ok(LinkResult {
        from: now.summary_of(&from.id).unwrap_or_else(|| ws.summary(f)),
        changed: !removed.is_empty(),
        link_types: removed,
        to: to_summary,
        reviewed: false,
        unreviewed: false,
        hint: None,
        findings,
    })
}
