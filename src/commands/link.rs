//! `tyr link` and `tyr unlink`.

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Session, Styles};
use crate::model::Model;

#[derive(Debug, Clone, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct LinkArgs {
    /// Source item: the link is written into this item.
    pub from: String,
    /// Link type. May be left out when the model allows exactly one link type between the
    /// two items' types.
    #[serde(default)]
    pub link_type: Option<String>,
    /// Target item.
    pub to: String,
}

impl LinkArgs {
    /// From the command line form `FROM [LINKTYPE] TO`.
    pub fn from_positional(args: &[String]) -> Result<LinkArgs> {
        match args {
            [from, to] => Ok(LinkArgs {
                from: from.clone(),
                link_type: None,
                to: to.clone(),
            }),
            [from, lt, to] => Ok(LinkArgs {
                from: from.clone(),
                link_type: Some(lt.clone()),
                to: to.clone(),
            }),
            _ => bail!("expected FROM [LINKTYPE] TO"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkResult {
    pub from: ItemSummary,
    pub link_types: Vec<String>,
    pub to: ItemSummary,
    /// False when nothing changed (the link already existed, or there was none to remove).
    pub changed: bool,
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
                    "unknown link type '{t}' (the model defines: {})",
                    model.link_names().join(", ")
                );
            }
            if !allowed.contains(&t) {
                bail!(
                    "'{t}' links from {from} to {to} are not allowed{}",
                    if allowed.is_empty() {
                        format!("; no link type is allowed from {from} to {to}")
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
                bail!("no link type is allowed from {from} to {to}")
            }
            Err(many) => bail!(
                "several link types are allowed from {from} to {to}; give one of: {}",
                many.join(", ")
            ),
        },
    }
}

pub fn link(session: &Session, args: &LinkArgs) -> Result<LinkResult> {
    let f = session.resolve(&args.from)?;
    let t = session.resolve(&args.to)?;
    let (from, to) = (session.item(f), session.item(t));
    if from.id.is_empty() || to.id.is_empty() {
        bail!("both items need an id (run `tyr check --fix`)");
    }
    let model = &session.project.model;
    let lt = choose_link_type(
        model,
        &from.item_type,
        &to.item_type,
        args.link_type.as_deref(),
    )?;
    let exists = from
        .links
        .iter()
        .any(|l| l.link_type == lt && l.target == to.id);
    if !exists {
        crate::edit::add_link(model, &from.path, &from.id, &lt, &to.id)?;
    }
    Ok(LinkResult {
        from: session.summary(f),
        link_types: vec![lt],
        to: session.summary(t),
        changed: !exists,
    })
}

pub fn unlink(session: &Session, args: &LinkArgs) -> Result<LinkResult> {
    let f = session.resolve(&args.from)?;
    let from = session.item(f);
    // The target may no longer exist (a dangling link): accept a raw id then.
    let (to_id, to_summary) = match session.resolve(&args.to) {
        Ok(t) => (session.item(t).id.clone(), session.summary(t)),
        Err(e) => {
            let canon = crate::scan::canonical_id(&args.to);
            if from.links.iter().any(|l| l.target == canon) {
                (
                    canon.clone(),
                    ItemSummary {
                        id: canon.clone(),
                        short_id: crate::scan::short_id(&canon).to_string(),
                        key: None,
                        item_type: String::new(),
                        title: "(missing item)".into(),
                        file: String::new(),
                        line: 0,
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
        return Err(anyhow!(
            "{} has no link to {}",
            from.short_id(),
            to_summary.short_id
        ));
    }
    if let Some(t) = &args.link_type
        && !have.contains(&t.as_str())
    {
        bail!(
            "{} has no '{t}' link to {} (it has: {})",
            from.short_id(),
            to_summary.short_id,
            have.join(", ")
        );
    }
    let removed = crate::edit::remove_link(
        &session.project.model,
        &from.path,
        &from.id,
        args.link_type.as_deref(),
        &to_id,
    )?;
    Ok(LinkResult {
        from: session.summary(f),
        changed: !removed.is_empty(),
        link_types: removed,
        to: to_summary,
    })
}

impl LinkResult {
    /// `removing` selects the wording for `tyr unlink`.
    pub fn text(&self, s: &Styles, removing: bool) -> String {
        let what = match (removing, self.changed) {
            (false, true) => "linked",
            (false, false) => "already linked",
            (true, _) => "unlinked",
        };
        format!(
            "{what}: {}\n  {} → {}\n",
            self.from.one_line(s),
            s.link(&self.link_types.join(",")),
            self.to.one_line(s)
        )
    }
}
