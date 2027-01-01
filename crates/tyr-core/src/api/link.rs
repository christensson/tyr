//! `tyr link` and `tyr unlink`.

use crate::{Result, bail};
use serde::{Deserialize, Serialize};

use super::still_decided::{self, StillDecided};
use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::model::Model;

pub mod asking;
pub(super) mod many;
mod pointing;
mod removing;
pub use many::{LinkChange, LinkManyResult};
pub(in crate::api) use removing::leads_to;

/// What `link` takes: every item of `from` is linked to every item of `to`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkArgs {
    /// Items holding the links.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub from: Vec<String>,
    /// Instead of `from`: all this CEL query finds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Default: the only one allowed; with `instead_of`: any.
    #[serde(default)]
    pub link_type: Option<String>,
    /// The targets.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub to: Vec<String>,
    /// Point their links to this item at `to` instead, to be reviewed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead_of: Option<String>,
    /// No fingerprint: the link then needs a review, as several links always do.
    #[serde(default)]
    pub unreviewed: bool,
    /// Their `hash`es: refused if one changed since.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
    /// Items of `from` without such a link are left as they are and counted, as those a query
    /// finds: for a UI that has shown how many there are, so in no schema (ADR 0064).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[schemars(skip)]
    pub count_without: bool,
    /// The `hash` of the one item in `to`: refused if that changed since. For a UI that has
    /// shown it, so in no schema either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub expected_to: Option<String>,
    /// The `hash` that item had when it was chosen: a link to another text of it waits for a
    /// review, and nothing is refused. From a form, in no schema either; one that leaves it out
    /// gets a link to review ([`Workspace::from_a_form`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub to_read: Option<String>,
}

impl LinkArgs {
    /// The hash of what was read of the one item in `to`.
    fn read(&self) -> Option<&str> {
        self.to_read.as_deref().or(self.expected_to.as_deref())
    }
}

/// What `unlink` takes: the links' ends, and their type when only links of that type go.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnlinkArgs {
    /// Items holding the links.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub from: Vec<String>,
    /// Instead of `from`: all this CEL query finds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Default: links of any type.
    #[serde(default)]
    pub link_type: Option<String>,
    /// The targets.
    #[serde(deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub to: Vec<String>,
    /// Their `hash`es: refused if one changed since.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
    /// See [`LinkArgs::count_without`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[schemars(skip)]
    pub count_without: bool,
}

/// One link, to write or to remove.
#[derive(Debug, Clone, Default)]
pub struct LinkOne {
    pub from: String,
    pub link_type: Option<String>,
    pub to: String,
    pub unreviewed: bool,
    pub expected: Option<String>,
    /// The hash of `to` as it was read ([`LinkArgs::to_read`]).
    pub read: Option<String>,
    /// Leave out `findings` (the check after the write): for a front end that loads the
    /// project again anyway (the TUI).
    pub quiet: bool,
}

/// The sources, the link type and the targets that the words of a command name.
pub type Words = (Vec<String>, Option<String>, Vec<String>);

/// The words of the command line, `FROM [LINKTYPE] TO…` or, when a query gives the
/// sources, `[LINKTYPE] TO…`: the source, the link type and the targets. The word before
/// the last ones is the link type when the model has one of that name.
pub fn from_positional(ws: &Workspace, args: &[String], query: bool) -> Result<Words> {
    let (from, rest) = args.split_at(usize::from(!query).min(args.len()));
    let model = &ws.project().model;
    // The links of the source, or with a query of any item.
    let written = |is: &dyn Fn(&crate::scan::Link) -> bool| match from.first() {
        Some(f) => (ws.resolve(f)).is_ok_and(|f| ws.item(f).links.iter().any(is)),
        None => (ws.project().items.iter()).any(|it| it.links.iter().any(is)),
    };
    // `unlink` also takes a type the model has dropped, as an item still writes it.
    let known = |t: &str| {
        let dropped = || !(query && ws.resolve_named(t).is_ok()) && written(&|l| l.link_type == t);
        model.has_link(t) || dropped()
    };
    // And a target that is gone, by the id a link is written with.
    let gone = |t: &str| written(&|l| removing::written_as(l, t));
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

/// The words of the command line with `--instead-of`, `FROM… [LINKTYPE] TO` or, when a query
/// gives the sources, `[LINKTYPE] TO`: one target, the last word, since a link then leads to
/// one item; the word before it is the link type when the model, or a link, has one of that
/// name, and all others are sources.
pub fn from_positional_instead(ws: &Workspace, args: &[String], query: bool) -> Result<Words> {
    let usage = match query {
        true => "expected [LINKTYPE] TO with --query and --instead-of OLD",
        false => "expected FROM… [LINKTYPE] TO with --instead-of OLD",
    };
    let model = &ws.project().model;
    let unknown =
        |t: &str| (ws.resolve_named(t)).is_err_and(|e| e.kind == crate::ErrorKind::NotFound);
    let dropped = |t: &str| {
        unknown(t)
            && (ws.project().items.iter()).any(|it| it.links.iter().any(|l| l.link_type == t))
    };
    let Some((to, rest)) = args.split_last() else {
        bail!(InvalidInput, "{usage}");
    };
    // A source taken for the link type would be left out unseen.
    if let Some(t) = rest.last().filter(|t| !query && model.has_link(t))
        && let Ok(i) = ws.resolve(t)
    {
        bail!(
            Ambiguous,
            "'{t}' is a link type and an item: name the item by its id ({}), or give the \
             sources with --query to name the link type",
            ws.item(i).short_id()
        );
    }
    let (link_type, from) = match rest.split_last() {
        Some((t, from)) if model.has_link(t) || dropped(t) => (Some(t.clone()), from),
        Some((t, _)) if unknown(t) => bail!(
            InvalidInput,
            "'{t}' is neither a link type (the model defines: {}) nor an item",
            model.link_names().join(", ")
        ),
        _ => (None, rest),
    };
    if let Some(t) = from.iter().find(|t| model.has_link(t) && unknown(t)) {
        bail!(
            InvalidInput,
            "'{t}' is a link type, and stands before the one item the links are to point at: \
             FROM… [LINKTYPE] TO with --instead-of OLD"
        );
    }
    if from.is_empty() != query {
        bail!(InvalidInput, "{usage}");
    }
    Ok((from.to_vec(), link_type, vec![to.clone()]))
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LinkResult {
    pub from: ItemSummary,
    pub link_types: Vec<String>,
    pub to: ItemSummary,
    /// False when nothing changed: the link existed already.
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
    /// Why, where a form linked a text of the target that nobody saw in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_review: Option<String>,
    /// The item that the link pointed at, as `instead_of` named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead_of: Option<ItemSummary>,
    /// How many links to `to` were there already: only the one to `instead_of` went.
    #[serde(default, skip_serializing_if = "super::set::is_zero")]
    pub kept: usize,
    /// What the link to `instead_of` had that the new one has not: attributes tyr does not
    /// know, by name, and `text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<String>,
    /// The types of the links pointed that the model does not review: nothing asks later
    /// whether they hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_reviewed: Vec<String>,
    /// No link type was given and the one chosen links anything to anything, while another
    /// goes the other way between these two: the command that writes that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The item is decided as before, though without a link it had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<StillDecided>,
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
    Many(Box<LinkManyResult>),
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
    let r = ws.resolve_target(reference)?;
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
            e.message.push_str(&crate::hint!(
                "; the other way round it is: `tyr link {} {lt}{}`",
                crate::api::name_word(&ws.name_across(b)),
                crate::api::name_word(&ws.name_across(a))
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
    Some(crate::hint!(
        "'{back}' goes the other way: `tyr link {} {back} {}`; `tyr unlink {} {lt} {}` takes \
         this one back",
        b,
        a,
        a,
        b
    ))
}

/// The links `args` would add or point elsewhere, to show before they are written; the project stays as it is.
pub fn look(ws: &Workspace, args: &LinkArgs) -> Result<LinkManyResult> {
    if let Some(old) = &args.instead_of {
        return pointing::look(ws, args, old);
    }
    let many = many::Many {
        from: &args.from,
        query: args.query.as_deref(),
        link_type: args.link_type.as_deref(),
        to: &args.to,
        unreviewed: args.unreviewed,
        expected: &args.expected,
        read: args.read(),
        count_without: false,
    };
    Ok(many::linked(ws, &many)?.0)
}

/// The links `args` would remove, to show before; the project stays as it is.
pub fn look_unlink(ws: &Workspace, args: &UnlinkArgs) -> Result<LinkManyResult> {
    Ok(many::unlinked(ws, &many_to_remove(args))?.0)
}

fn many_to_remove(args: &UnlinkArgs) -> many::Many<'_> {
    many::Many {
        from: &args.from,
        query: args.query.as_deref(),
        link_type: args.link_type.as_deref(),
        to: &args.to,
        unreviewed: false,
        expected: &args.expected,
        read: None,
        count_without: args.count_without,
    }
}

pub fn run_link(ws: &mut Workspace, args: &LinkArgs) -> Result<LinkOutput> {
    match (&args.expected_to, args.to.as_slice()) {
        (Some(hash), [to]) => ws.check_expected_ref(resolve_target(ws, to)?.item, hash)?,
        (Some(hash), _) if !hash.is_empty() => bail!(
            InvalidInput,
            "`expected_to` is the hash of the one item in `to`: name one"
        ),
        _ => {}
    }
    if let Some(old) = &args.instead_of {
        return pointing::run(ws, args, old);
    }
    match many::one(&args.from, args.query.as_deref(), &args.to, &args.expected) {
        Some(one) => {
            let one = LinkOne {
                link_type: args.link_type.clone(),
                unreviewed: args.unreviewed,
                read: args.read().map(str::to_string),
                ..one
            };
            Ok(LinkOutput::One(Box::new(link(ws, &one)?)))
        }
        None => Ok(LinkOutput::Many(Box::new(many::link(
            ws,
            &many::Many {
                from: &args.from,
                query: args.query.as_deref(),
                link_type: args.link_type.as_deref(),
                to: &args.to,
                unreviewed: args.unreviewed,
                expected: &args.expected,
                read: args.read(),
                count_without: false,
            },
        )?))),
    }
}

pub fn run_unlink(ws: &mut Workspace, args: &UnlinkArgs) -> Result<LinkOutput> {
    let one = many::one(&args.from, args.query.as_deref(), &args.to, &args.expected);
    match one.filter(|_| !args.count_without) {
        Some(one) => {
            let one = LinkOne {
                link_type: args.link_type.clone(),
                ..one
            };
            Ok(LinkOutput::One(Box::new(unlink(ws, &one)?)))
        }
        None => Ok(LinkOutput::Many(Box::new(many::unlink(
            ws,
            &many_to_remove(args),
        )?))),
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
    let read = ws.read_of(args.read.as_deref());
    let print = (!exists && reviewed_type && !args.unreviewed)
        .then(|| crate::review::fingerprint_for_link(&w, to.item, read));
    let to_review = print.as_ref().and_then(|p| p.as_ref().err()?.words());
    let reviewed = print.and_then(std::result::Result::ok);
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
        to_review: to_review.map(str::to_string),
        instead_of: None,
        kept: 0,
        dropped: Vec::new(),
        not_reviewed: Vec::new(),
        hint,
        still: None,
        findings,
    })
}

pub fn unlink(ws: &Workspace, args: &LinkOne) -> Result<LinkResult> {
    ws.require_write("remove links")?;
    let f = ws.resolve_own(&args.from, "remove a link from")?;
    ws.check_expected(f, args.expected.as_deref())?;
    let from = ws.item(f);
    let (link_type, to) = (args.link_type.as_deref(), [args.to.clone()]);
    // The target may no longer exist (a dangling link), or its project be unavailable.
    let to = removing::targets(ws, &[], &to)?;
    let named = removing::Named {
        from: &[f],
        words: std::slice::from_ref(&args.from),
        to: &to,
        link_type,
    };
    named.all_linked(ws)?;
    let to = &to[0];
    let links = to.links(&ws.snapshot().world(), from, link_type);
    let to_id = to.id.clone();
    let to_summary = match to.item {
        Some(r) => ws.summary_ref(r),
        None => ItemSummary::missing(&links[0].target, links[0].project.clone()),
    };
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
    let change = crate::edit::ItemChanges {
        id: from.id.clone(),
        changes: removing::changes(&links),
    };
    let still = still_decided::by_changes(ws, [(f, change.changes.as_slice())]);
    let model = &ws.project().model;
    let files = crate::edit::plan_files(model, vec![(from.path.clone(), change)]);
    if files.refused.is_empty() {
        removing::as_looked_at(&files, links.len())?;
    }
    files.write(model)?;
    let fresh = ws.after_write();
    let findings = match &fresh {
        Some(now) if !args.quiet => {
            let after = now.findings(&ids, false, true).unwrap_or_default();
            let mut new = super::new_findings(&before, after);
            new.extend(super::known_gaps::opened_by_write(now, &new, &ids));
            new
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
        changed: true,
        link_types: links.iter().map(|l| l.link_type.clone()).collect(),
        to: to_summary,
        reviewed: false,
        unreviewed: false,
        to_review: None,
        instead_of: None,
        kept: 0,
        dropped: Vec::new(),
        not_reviewed: Vec::new(),
        hint: None,
        still,
        findings,
    })
}
