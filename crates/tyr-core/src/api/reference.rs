//! `tyr ref`: write a `<tyr-ref>` into an item's text or a document's text.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::{RefHost, RefPlace};
use crate::graph::ItemRef;
use crate::refs::Show;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct RefArgs {
    /// Where the reference is written: an item (id, unique id prefix or key), or a Markdown
    /// document's file for its text outside items.
    pub from: String,
    /// The items referred to, by id, key or unique id prefix; an item of an external
    /// project as `PROJECT:ITEM`. Several only with `list`.
    pub to: Vec<String>,
    /// How each reference shows its target: `key` (its key, else its short id; the
    /// default) or `key-title` (also its title).
    #[serde(default)]
    pub show: Option<String>,
    /// The text that becomes the reference: it must stand once in the text, outside tags
    /// and code, as a word of its own. Default: the target's key.
    #[serde(default)]
    pub mention: Option<String>,
    /// Add the items to the last `<tyr-list>` in `from` (a new one at the end of its text
    /// when there is none), shown there as blocks, instead of turning a mention into a
    /// reference.
    #[serde(default)]
    pub list: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefResult {
    /// The file written, project-relative, and the line of the first reference written.
    pub file: String,
    pub line: usize,
    /// The item the references are written in; left out for a document's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ItemSummary>,
    /// The items referred to, in order; those a list already named are left out, unless it
    /// named them all (`changed` false).
    pub to: Vec<ItemSummary>,
    /// Whether they were added to a list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
    /// False when every item was in the list already.
    pub changed: bool,
}

pub fn run(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    ws.require_write("write references")?;
    let show = match args.show.as_deref() {
        None => Show::Key,
        Some(s) => Show::parse(s).ok_or_else(|| {
            crate::err!(
                InvalidInput,
                "unknown show '{s}' (use one of: {})",
                Show::NAMES.join(", ")
            )
        })?,
    };
    if args.to.is_empty() {
        bail!(InvalidInput, "give the item to refer to");
    }
    if args.list && args.mention.is_some() {
        bail!(
            InvalidInput,
            "give `mention` to turn a mention into a reference, or `list` to add to a list, not both"
        );
    }
    if !args.list && args.to.len() > 1 {
        bail!(
            InvalidInput,
            "a mention becomes one reference; give one item, or `list` to list several"
        );
    }
    // Where: an existing file is a document, else an item of this project.
    let as_file = ws.locate(&args.from);
    let (path, rel, host_item) = if as_file.is_file() {
        let (path, rel) = super::document::rel_file(ws, &args.from)?;
        (path, rel, None)
    } else {
        let looks_like_a_file = args.from.contains('/') || args.from.ends_with(".md");
        let i = match ws.resolve_own(&args.from, "write references in") {
            Err(e) if e.kind == crate::ErrorKind::NotFound && looks_like_a_file => bail!(
                NotFound,
                "no item and no file '{}'; start a document with `tyr doc {} --add TITLE`",
                args.from,
                args.from
            ),
            r => r?,
        };
        let it = ws.item(i);
        (it.path.clone(), it.file.clone(), Some(i))
    };
    let snap = ws.snapshot();
    let w = snap.world();
    let mut targets: Vec<ItemRef> = Vec::new();
    for t in &args.to {
        let r = ws.resolve_any(t)?;
        if !targets.contains(&r) {
            targets.push(r);
        }
    }
    let given: Vec<ItemSummary> = targets.iter().map(|&t| ws.summary_ref(t)).collect();
    // A list keeps each item once.
    if args.list {
        let p = ws.project();
        let listed: Vec<ItemRef> = p
            .refs
            .iter()
            .filter(|r| r.file == rel && r.list.is_some() && r.item == host_item)
            .filter_map(|r| match crate::refs::target(&w, r) {
                crate::refs::Target::Found { item, .. } => Some(item),
                _ => None,
            })
            .collect();
        targets.retain(|t| !listed.contains(t));
    }
    let summaries: Vec<ItemSummary> = targets.iter().map(|&t| ws.summary_ref(t)).collect();
    let from = host_item.map(|i| ws.summary(i));
    if targets.is_empty() {
        return Ok(RefResult {
            file: rel,
            line: 0,
            from,
            to: given,
            list: true,
            changed: false,
        });
    }
    let tags: Vec<String> = targets
        .iter()
        .map(|&t| {
            let it = w.item(t);
            let project = (t.project != 0)
                .then(|| w.member(t.project).and_then(|m| m.project.model.id.clone()))
                .flatten();
            let mut tag = format!("<tyr-ref target=\"{}\"", it.id);
            if let Some(p) = project {
                tag.push_str(&format!(" project=\"{p}\""));
            }
            if show == Show::KeyTitle {
                tag.push_str(" show=\"key-title\"");
            }
            tag.push_str("/>");
            tag
        })
        .collect();
    let mention = match (&args.mention, args.list) {
        (_, true) => None,
        (Some(m), false) => Some(m.clone()),
        (None, false) => {
            let t = targets[0];
            let m = w.member(t.project).expect("a resolved item");
            match crate::graph::item_key(m.project, w.item(t)) {
                Some(k) => Some(k),
                None => bail!(
                    InvalidInput,
                    "{name} has no key to find in the text; give the text that names it, `tyr ref {from} {name} --mention TEXT`, or list it: `tyr ref {from} {name} --list`",
                    name = w.item(t).short_id(),
                    from = args.from
                ),
            }
        }
    };
    let host_id = host_item.map(|i| ws.item(i).id.clone());
    let host = match &host_id {
        Some(id) => RefHost::Item(id),
        None => RefHost::Document,
    };
    let place = match &mention {
        Some(m) => RefPlace::Mention(m),
        None => RefPlace::List,
    };
    let model = ws.project().model.clone();
    let at = crate::edit::add_refs(&model, &path, host, &tags, place).map_err(|e| {
        if e.kind == crate::ErrorKind::NotFound && mention.is_some() {
            crate::err!(
                NotFound,
                "{}; give the text that names it, `tyr ref {from} {to} --mention TEXT`, or list the item: `tyr ref {from} {to} --list`",
                e.message,
                from = args.from,
                to = args.to[0]
            )
        } else {
            e
        }
    })?;
    ws.refresh()?;
    // The references just written: they stand together from `at` on, so they are the first
    // ones there in the file's order, the order of `RefFix::nth` and of `Project::refs`.
    let written: Vec<usize> = {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let scan = crate::scan::scan_text(&model, &path, &rel, &text);
        scan.map(|s| {
            s.raw_refs
                .iter()
                .enumerate()
                .filter(|(_, r)| r.open.start >= at)
                .map(|(k, _)| k)
                .take(tags.len())
                .collect()
        })
        .unwrap_or_default()
    };
    let line = ws
        .project()
        .refs
        .iter()
        .filter(|r| r.file == rel)
        .nth(written.first().copied().unwrap_or(usize::MAX))
        .map_or(0, |r| r.line);
    // Their text, as `tyr check --fix` writes it; other references are left as they are.
    let fixes = crate::refs::fixes(&ws.snapshot().world());
    if let Some(list) = fixes.get(&rel) {
        let mine: Vec<crate::refs::RefFix> = list
            .iter()
            .filter(|f| written.contains(&f.nth))
            .cloned()
            .collect();
        if !mine.is_empty() {
            crate::edit::update_refs(&model, &path, &mine)?;
            ws.refresh()?;
        }
    }
    Ok(RefResult {
        file: rel,
        line,
        from,
        to: summaries,
        list: args.list,
        changed: true,
    })
}
