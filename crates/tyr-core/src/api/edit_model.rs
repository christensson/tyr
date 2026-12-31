//! `tyr model --replace|--content`: change `tyr-model.yaml` through tyr, so that an
//! assistant need not edit it by hand.
//!
//! The file is changed as text, so its comments and layout stay. It is written only when the
//! result is a valid model; otherwise every problem is reported and nothing is written. Like
//! `init`, it runs without a loaded project, so that a broken model can be repaired.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::At;
use crate::edit::Was;
use crate::model::Model;
use crate::resolver::Locations;
use crate::{Context, Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditModelArgs {
    /// A piece of tyr-model.yaml to replace, occurring once.
    #[serde(default)]
    pub replace: Option<String>,
    /// The new text (empty: remove it).
    #[serde(default)]
    pub with: Option<String>,
    /// The whole new tyr-model.yaml, instead of `replace`.
    #[serde(default)]
    pub content: Option<String>,
    /// Several `{replace, with}` applied in order, all or nothing.
    #[serde(default)]
    pub edits: Vec<super::set::TextEdit>,
    /// Only validate the result (or the current file); write nothing.
    #[serde(default)]
    pub check: bool,
    /// The file's `hash` (`model` with `raw`): refused if it changed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct EditModelResult {
    /// The model file, relative to the project root.
    pub path: String,
    /// The change makes the text different from the file's.
    pub changed: bool,
    /// The file was written: it changed, and `check` was not given.
    pub written: bool,
    /// Lines the result has that the file has not; a changed line counts here and as removed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lines_added: usize,
    /// Lines of the file that the result has not.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lines_removed: usize,
    /// Item types and link rules of the valid result.
    pub item_types: usize,
    pub link_rules: usize,
    /// What to do next, as a command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// What the model's links into other projects depend on that is not there yet: a
    /// project without a location or a model, or an item type it lacks. Links into such a
    /// project are checked once it exists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub externals: Vec<String>,
    /// What the write before this one left when it was cut off (tyr killed, the computer off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// `tyr-model.yaml` as written, with its comments.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RawModel {
    /// The model file, relative to the project root.
    pub path: String,
    pub text: String,
    /// The file's hash, for `expected` on `edit_model`.
    pub hash: String,
}

/// The model there.
pub fn model(at: At) -> Result<Model> {
    match at {
        At::From(dir) => Model::discover(dir),
        at => Model::load(&at.model_file()?),
    }
}

/// The model file as text, read even when it is not a valid model.
pub fn raw(at: At) -> Result<RawModel> {
    let path = at.model_file()?;
    let text = crate::store::read_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let path = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hash = crate::scan::text_hash(&text);
    Ok(RawModel { path, text, hash })
}

/// `text` with the one occurrence of `r` replaced by `w`.
fn replace_once(text: &str, r: &str, w: &str) -> Result<String> {
    if r.is_empty() {
        bail!(InvalidInput, "`replace` is empty");
    }
    match text.matches(r).count() {
        1 => Ok(text.replacen(r, w, 1)),
        0 => bail!(
            NotFound,
            "the model does not contain the text to replace; `tyr model --raw` shows it as written"
        ),
        n => bail!(
            InvalidInput,
            "the text to replace occurs {n} times in the model; give more of it"
        ),
    }
}

pub fn run(at: At, locations: &Locations, args: &EditModelArgs) -> Result<EditModelResult> {
    let path = at.model_file()?;
    let old = crate::store::read_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    if let Some(e) = args.expected.as_deref().filter(|e| !e.is_empty()) {
        let now = crate::scan::text_hash(&old);
        if now != e {
            bail!(
                Conflict,
                "the model changed since it was read (its hash is {now}, not {e}); read it again with `tyr model --raw`"
            );
        }
    }
    if !args.edits.is_empty()
        && (args.replace.is_some() || args.with.is_some() || args.content.is_some())
    {
        bail!(
            InvalidInput,
            "give `edits`, or `replace` and `with`, or `content`: one of them"
        );
    }
    let new = match (&args.replace, &args.with, &args.content) {
        (None, None, None) if !args.edits.is_empty() => {
            let mut text = old.clone();
            let n = args.edits.len();
            for (k, e) in args.edits.iter().enumerate() {
                text = replace_once(&text, &e.replace, &e.with)
                    .map_err(|err| err.context(format!("`edits` entry {} of {n}", k + 1)))?;
            }
            text
        }
        (Some(_), _, Some(_)) => bail!(
            InvalidInput,
            "give `replace` and `with` (`tyr model --replace OLD --with NEW`), or `content` (`tyr model --content TEXT`), not both"
        ),
        (Some(r), Some(w), None) => replace_once(&old, r, w)?,
        (Some(_), None, None) => bail!(
            InvalidInput,
            "`replace` needs `with` (`tyr model --replace OLD --with NEW`; empty `with` removes it)"
        ),
        (None, Some(_), _) => bail!(
            InvalidInput,
            "`with` needs `replace` (`tyr model --replace OLD --with NEW`)"
        ),
        (None, None, Some(c)) => c.clone(),
        (None, None, None) if args.check => old.clone(),
        (None, None, None) => bail!(
            InvalidInput,
            "give `replace` and `with` (`tyr model --replace OLD --with NEW`), `edits` (`tyr model --from FILE`), `content` (`tyr model --content TEXT`), or `check` to validate the current model (`tyr model --check`)"
        ),
    };
    let root = path.parent().unwrap_or(Path::new("."));
    let sources = crate::model::shared::Live {
        locations: locations.clone(),
        texts: Default::default(),
    };
    let model = Model::from_str_with(&new, root, &path, &sources)?;
    let changed = new != old;
    let written = !args.check && changed;
    let (lines_added, lines_removed) = crate::diff::added_and_removed(&old, &new);
    let before = match written {
        true => reviewed_before(&old, &model, locations),
        false => Vec::new(),
    };
    // Counted while the model still asks for the reviews.
    let left = no_longer_reviewed(&before, &model, root, locations);
    if written {
        crate::edit::write_atomic(&model, &path, Was::Text(old.as_bytes()), new.as_bytes())?;
    }
    Ok(EditModelResult {
        note: None,
        path: model.rel_path(&path),
        changed,
        written,
        lines_added,
        lines_removed,
        hint: written.then(|| {
            let mut check =
                "items may not fit the new model: `tyr check --summary` shows what to change"
                    .to_string();
            // The whole file, over whatever stood there: somebody else's change too.
            let expected = args.expected.as_deref().is_some_and(|e| !e.is_empty());
            if args.content.is_some() && lines_removed > 0 && !expected {
                check.push_str(
                    "; `tyr model --content TEXT --expected HASH`, with the hash that `tyr model --raw` \
                     gives in JSON, refuses a whole file over somebody else's change",
                );
            }
            if let Some(left) = left {
                check = format!("{left}; {check}");
            }
            match unreviewed(&before, &model, root, locations) {
                Some((n, types)) => {
                    let (links, are, them) = if n == 1 {
                        ("link", "is", "it")
                    } else {
                        ("links", "are", "them all")
                    };
                    format!(
                        "{n} {links} of {types} {are} not reviewed yet (`tyr review --list`); \
                         a person may confirm {them} unread once, when review is turned on \
                         (`tyr review .`); {check}"
                    )
                }
                None => check,
            }
        }),
        item_types: model.items.len(),
        link_rules: model.links.len(),
        externals: externals(&model, locations)?,
    })
}

/// The link types `old`, the text `model` replaces, asks reviews of; none when it is not valid.
fn reviewed_before(old: &str, model: &Model, locations: &Locations) -> Vec<String> {
    let sources = crate::model::shared::Live {
        locations: locations.clone(),
        texts: Default::default(),
    };
    Model::from_str_with(old, &model.root, &model.model_path, &sources)
        .map(|m| m.reviewed_types().iter().map(|t| t.to_string()).collect())
        .unwrap_or_default()
}

/// When `model` takes `review: true` from link types, or the types themselves: how many of their
/// links wait for a review that nothing asks for any more, as a sentence. Asked while the model
/// from before is in the file.
fn no_longer_reviewed(
    before: &[String],
    model: &Model,
    dir: &Path,
    locations: &Locations,
) -> Option<String> {
    let now = model.reviewed_types();
    let gone: Vec<&String> = (before.iter())
        .filter(|t| !now.contains(&t.as_str()))
        .collect();
    if gone.is_empty() {
        return None;
    }
    let ws = super::Workspace::open_with(dir, super::Access::ReadOnly, locations.clone()).ok()?;
    let world = ws.snapshot().world();
    let mut types: Vec<&String> = Vec::new();
    let mut n = 0;
    for i in 0..ws.project().items.len() {
        let from = crate::graph::ItemRef::local(i);
        for e in world.edges(from).iter().filter(|e| e.outgoing) {
            let ty = (gone.iter()).find(|t| ***t == world.link(e).link_type);
            if let Some(ty) = ty.filter(|_| crate::review::edge_word(&world, from, e).is_some()) {
                n += 1;
                if !types.contains(ty) {
                    types.push(ty);
                }
            }
        }
    }
    let types: Vec<String> = types.iter().map(|t| format!("'{t}'")).collect();
    let (links, were) = if n == 1 {
        ("link", "was")
    } else {
        ("links", "were")
    };
    (n > 0).then(|| {
        format!(
            "{n} {links} of {} {were} waiting for a review; nothing asks for it any more",
            types.join(", ")
        )
    })
}

/// When the change turns `review: true` on for link types that have links: how many of
/// those links record no reviewed target yet, and the types, named as `'refines'`.
fn unreviewed(
    before: &[String],
    model: &Model,
    dir: &Path,
    locations: &Locations,
) -> Option<(usize, String)> {
    let new: Vec<&str> = model
        .reviewed_types()
        .into_iter()
        .filter(|t| !before.iter().any(|b| b == t))
        .collect();
    if new.is_empty() {
        return None;
    }
    let ws = super::Workspace::open_with(dir, super::Access::ReadOnly, locations.clone()).ok()?;
    let n = ws
        .project()
        .items
        .iter()
        .flat_map(|it| &it.links)
        .filter(|l| l.reviewed.is_none() && new.contains(&l.link_type.as_str()))
        .count();
    let types = new
        .iter()
        .map(|t| format!("'{t}'"))
        .collect::<Vec<_>>()
        .join(", ");
    (n > 0).then_some((n, types))
}

/// What the model's externals lack, each as a sentence with what to do.
fn externals(model: &Model, locations: &Locations) -> Result<Vec<String>> {
    let mut out = Vec::new();
    if locations.skip {
        return Ok(out);
    }
    for x in &model.externals {
        let Some(at) = crate::resolver::locate(&model.root, &model.root, x, locations)? else {
            out.push(format!(
                "project '{}' has no location yet: give it a `path` under `externals`; links into it are not checked until then",
                x.id
            ));
            continue;
        };
        let has_model = crate::model::MODEL_NAMES
            .iter()
            .any(|n| crate::store::is_file(&at.path.join(n)));
        if !has_model {
            out.push(format!(
                "project '{}' does not exist yet at {}: `tyr --project {} init` starts it; links into it are checked once it does",
                x.id,
                at.path.display(),
                x.id
            ));
            continue;
        }
        let other = match crate::resolver::model_at(&at.path, &x.id) {
            Ok(m) => m,
            Err(e) => {
                out.push(format!("project '{}' cannot be read: {e}", x.id));
                continue;
            }
        };
        for rule in &model.links {
            for t in rule.from.iter().chain(&rule.to) {
                if let Some((p, ty)) = crate::model::split_qualified(t)
                    && p == x.id
                    && ty != "*"
                    && other.item_type(ty).is_none()
                {
                    let note = format!(
                        "links '{}': project '{p}' has no item type '{ty}' (it has {})",
                        rule.name,
                        other
                            .items
                            .iter()
                            .map(|i| i.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    if !out.contains(&note) {
                        out.push(note);
                    }
                }
            }
        }
    }
    Ok(out)
}
