//! `tyr link` and `tyr unlink`.

use crate::{Result, bail, err};
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::model::Model;

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct LinkArgs {
    /// Source item: the link is written into this item.
    pub from: String,
    /// Link type. May be left out when the model allows exactly one link type between the
    /// two items' types.
    #[serde(default)]
    pub link_type: Option<String>,
    /// Target item.
    pub to: String,
    /// Write the link without its target's fingerprint, as needing a review: `check` warns
    /// `unreviewed-link` until `tyr review` confirms it. For a link brought in from another
    /// tool where it needed a review. No effect for a link type without `review: true`, nor on
    /// a link that exists already. A link to an obsolete item gets no fingerprint either way.
    #[serde(default)]
    pub unreviewed: bool,
    /// The hash of the item `from` as last read (`show`, `list` with `full`): the write is refused
    /// with a conflict if the item changed since (ADR 0022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Leave out `findings` (the check after the write): for a front end that loads the
    /// project again anyway (the TUI). Not an argument of the operations.
    #[serde(skip)]
    #[schemars(skip)]
    pub quiet: bool,
}

impl LinkArgs {
    /// From the command line form `FROM [LINKTYPE] TO`.
    pub fn from_positional(args: &[String]) -> Result<LinkArgs> {
        match args {
            [from, to] => Ok(LinkArgs {
                from: from.clone(),
                link_type: None,
                to: to.clone(),
                ..Default::default()
            }),
            [from, lt, to] => Ok(LinkArgs {
                from: from.clone(),
                link_type: Some(lt.clone()),
                to: to.clone(),
                ..Default::default()
            }),
            _ => bail!(InvalidInput, "expected FROM [LINKTYPE] TO"),
        }
    }
}

/// What `unlink` takes: the link's ends, and its type when only links of that type go.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct UnlinkArgs {
    /// Source item: the item the link is written in.
    pub from: String,
    /// Link type; without it, every link from `from` to `to` is removed.
    #[serde(default)]
    pub link_type: Option<String>,
    /// Target item.
    pub to: String,
    /// The hash of the item `from` as last read (`show`, `list` with `full`): the write is refused
    /// with a conflict if the item changed since (ADR 0022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

impl From<UnlinkArgs> for LinkArgs {
    fn from(a: UnlinkArgs) -> LinkArgs {
        LinkArgs {
            from: a.from,
            link_type: a.link_type,
            to: a.to,
            expected: a.expected,
            ..Default::default()
        }
    }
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
    /// `unreviewed` asked: it needs `tyr review`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unreviewed: bool,
    /// What `check --strict` now reports about the item the link is written in
    /// (`code: message`), such as a link to an obsolete item or a missing required link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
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
    let r = ws.resolve_any(reference)?;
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

pub fn link(ws: &Workspace, args: &LinkArgs) -> Result<LinkResult> {
    ws.require_write("add links")?;
    let f = ws.resolve_own(&args.from, "write a link into")?;
    ws.check_expected(f, args.expected.as_deref())?;
    let to = resolve_target(ws, &args.to)?;
    let from = ws.item(f);
    if from.id.is_empty() || to.id.is_empty() {
        bail!(
            InvalidInput,
            "both items need an id (run `tyr check --fix`)"
        );
    }
    let model = &ws.project().model;
    let lt = choose_link_type(
        model,
        &from.item_type,
        &to.type_name,
        args.link_type.as_deref(),
    )?;
    let exists = from
        .links
        .iter()
        .any(|l| l.link_type == lt && l.target == to.id && l.project == to.project);
    // A link to an obsolete item is not reviewed, as `tyr review` does not review one: it
    // gets no fingerprint, and `check` warns `link-to-obsolete` instead.
    let obsolete = ws.snapshot().world().item(to.item).obsolete;
    let reviewed_type = model.reviewed_type(&lt) && !obsolete;
    let born_reviewed = !exists && reviewed_type && !args.unreviewed;
    let born_unreviewed = !exists && reviewed_type && args.unreviewed;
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
        // Whoever links an item of a reviewed type has reviewed the target as it is, unless
        // the link is brought in as needing a review.
        let reviewed =
            born_reviewed.then(|| crate::review::fingerprint_in(&ws.snapshot().world(), to.item));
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
        findings,
    })
}

pub fn unlink(ws: &Workspace, args: &LinkArgs) -> Result<LinkResult> {
    ws.require_write("remove links")?;
    let f = ws.resolve_own(&args.from, "remove a link from")?;
    ws.check_expected(f, args.expected.as_deref())?;
    let from = ws.item(f);
    // The target may no longer exist (a dangling link) or its project may be unavailable:
    // accept a raw id then.
    let (to_id, to_summary) = match ws.resolve_any(&args.to) {
        Ok(t) => {
            let s = ws.summary_ref(t);
            (s.id.clone(), s)
        }
        Err(e) => {
            let canon = crate::scan::canonical_id(&args.to);
            if let Some(l) = from.links.iter().find(|l| l.target == canon) {
                (
                    canon.clone(),
                    ItemSummary {
                        id: canon.clone(),
                        // A target written as something other than an id is named as
                        // written, not cut to an id's length.
                        short_id: if uuid::Uuid::parse_str(&canon).is_ok() {
                            crate::scan::short_id(&canon).to_string()
                        } else {
                            canon.clone()
                        },
                        key: None,
                        item_type: String::new(),
                        title: "(missing item)".into(),
                        file: String::new(),
                        line: 0,
                        end_line: 0,
                        obsolete: false,
                        project: l.project.clone(),
                    },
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
        findings,
    })
}
