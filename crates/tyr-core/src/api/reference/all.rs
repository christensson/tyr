//! `tyr ref FROM --all`: every key typed as plain text in an item, or in a file and its items,
//! becomes a reference (ADR 0018).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use super::{RefArgs, RefResult, findings_of, place_of};
use crate::api::{ItemSummary, Workspace, command_word, new_findings};
use crate::edit::PlainKey;
use crate::graph::item_key;
use crate::{Result, bail};

/// What `ref` with `all` wrote.
#[derive(Debug, Clone, Default, Serialize, schemars::JsonSchema)]
pub struct AllWritten {
    /// How many keys became references.
    pub refs: usize,
    /// In the texts of how many items.
    pub items: usize,
    /// Whether the file's text outside items got some.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub document: bool,
    /// How many links to these items stay reviewed: recorded again, since the text means the
    /// same.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reviewed: usize,
    /// The keys that stand there and were left, each with the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// `ref` with `all`: all of it or nothing, and with `check` only in memory.
pub(super) fn run(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    refuse_others(args)?;
    if args.check {
        let mut out = ws.tried(|ws| write(ws, args))?;
        out.checked = true;
        return Ok(out);
    }
    ws.require_write("write references")?;
    ws.together(|ws| write(ws, args))
}

/// Refuse what has no meaning beside `all`.
fn refuse_others(args: &RefArgs) -> Result<()> {
    let others = [
        ("to", !args.to.is_empty()),
        ("show", args.show.is_some()),
        ("mention", args.mention.is_some()),
        ("list", args.list),
        ("query", args.query.is_some()),
        ("sort", args.sort.is_some()),
        ("limit", args.limit.is_some()),
        ("query_project", args.query_project.is_some()),
        ("table", args.table),
        ("columns", !args.columns.is_empty()),
        ("before", args.before.is_some()),
        ("after", args.after.is_some()),
        ("remove", args.remove),
        ("line", args.line.is_some()),
    ];
    match others.iter().find(|(_, given)| *given) {
        None => Ok(()),
        Some((name, _)) => bail!(
            InvalidInput,
            "`all` turns every key in the text of `from` into a reference; leave out `{name}`"
        ),
    }
}

/// The keys that a text may mean: those that become references, each to its item's id, and
/// those that are left, each with the reason.
struct Keys {
    write: HashMap<String, String>,
    leave: HashMap<String, String>,
}

fn keys_of(ws: &Workspace, from: &str) -> Keys {
    let project = ws.project();
    let mut write = crate::check::key_index(project, ws.graph());
    let mut leave = HashMap::new();
    for it in project.items.iter().filter(|it| !it.obsolete) {
        let Some(k) = item_key(project, it) else {
            continue;
        };
        if !write.contains_key(&k) {
            let why = "two items have this key, or its item's id (`tyr check` names them)";
            leave.insert(k, why.to_string());
        }
    }
    write.retain(|k, id| {
        if id.is_empty() {
            let why = "its item has no id yet; `tyr check --fix` gives it one";
            leave.insert(k.clone(), why.to_string());
        }
        !id.is_empty()
    });
    // A key that a listed project has too: which of the two the text means is not known.
    let snap = ws.snapshot();
    let w = snap.world();
    for &k in &crate::users::Listed::new(&w).loaded {
        let (Some(m), Some(id)) = (w.member(k), w.ids[k]) else {
            continue;
        };
        for it in &m.project.items {
            let Some(key) = item_key(m.project, it) else {
                continue;
            };
            if write.remove(&key).is_some() {
                let why = format!(
                    "project {id} has an item with this key too; `tyr ref {from} {key}` refers to this project's, `tyr ref {from} {id}:{key}` to the other"
                );
                leave.insert(key, why);
            }
        }
    }
    Keys { write, leave }
}

/// `keys` as [`crate::edit::plain_keys`] takes them.
fn borrowed(keys: &HashMap<String, String>) -> HashMap<&str, &str> {
    (keys.iter())
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

fn write(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    let (path, rel, host) = place_of(ws, args)?;
    let only = match host {
        None => None,
        Some(i) => {
            let it = ws.item(i);
            let name = crate::graph::key_or_short(ws.project(), it);
            if it.obsolete {
                bail!(
                    InvalidInput,
                    "{name} is obsolete: the keys in its text are left as they are"
                );
            }
            if it.id.is_empty() {
                bail!(
                    InvalidInput,
                    "{name} has no id yet; run `tyr check --fix` first"
                );
            }
            Some(it.id.clone())
        }
    };
    let model = ws.project().model.clone();
    if model.file_type_for(&path).is_none() {
        bail!(
            InvalidInput,
            "{rel} is of no file type that the model reads (`file_types`)"
        );
    }
    let keys = keys_of(ws, &command_word(&args.from));
    let here = |p: &PlainKey| only.is_none() || p.host == only;
    let mut left = BTreeMap::new();
    for p in crate::edit::plain_keys(&model, &path, &borrowed(&keys.leave))? {
        // `leave` gives the reason in place of an id, so an item's own key is found here too.
        let own = p.host.as_deref().is_some_and(|id| {
            let it = ws.project().items.iter().find(|it| it.id == id);
            it.and_then(|it| item_key(ws.project(), it)).as_ref() == Some(&p.key)
        });
        if here(&p) && !own {
            left.insert(p.key.clone(), format!("{}: {}", p.key, keys.leave[&p.key]));
        }
    }
    let mut out = RefResult {
        file: rel.clone(),
        line: host.map_or(0, |i| ws.item(i).line),
        from: host.map(|i| ws.summary(i)),
        to: Vec::new(),
        list: false,
        table: false,
        query: None,
        changed: false,
        checked: false,
        all: Some(AllWritten {
            left: left.into_values().collect(),
            ..AllWritten::default()
        }),
        removed: None,
        still: None,
        findings: Vec::new(),
    };
    let ids = borrowed(&keys.write);
    let mut found = crate::edit::plain_keys(&model, &path, &ids)?;
    found.retain(here);
    let Some(first) = found.first() else {
        return Ok(out);
    };
    out.line = first.line;
    out.to = named(ws, &found, &ids);
    let hosts: HashSet<String> = found.iter().filter_map(|p| p.host.clone()).collect();
    let document = found.iter().any(|p| p.host.is_none());

    let before = all_findings(ws, &hosts, document, &rel)?;
    let reviews = crate::api::check::Reviews::of(ws);
    let written = crate::edit::fix_plain_keys(&model, &path, &ids, only.as_deref())?;
    ws.refresh_written()?;
    complete(ws, &path, &rel, &written)?;
    let kept = reviews.keep(ws, &hosts, &keys.write)?;
    crate::edit::written();
    out.changed = true;
    out.findings = new_findings(&before, all_findings(ws, &hosts, document, &rel)?);
    let all = out.all.get_or_insert_default();
    all.refs = written.len();
    all.items = hosts.len();
    all.document = document;
    all.reviewed = kept;
    Ok(out)
}

/// The items whose keys were `found`, each once, in the order of the text.
fn named(ws: &Workspace, found: &[PlainKey], ids: &HashMap<&str, &str>) -> Vec<ItemSummary> {
    let mut seen = HashSet::new();
    (found.iter())
        .filter(|p| seen.insert(p.key.as_str()))
        .filter_map(|p| ws.summary_of(ids.get(p.key.as_str())?))
        .collect()
}

/// What the check says of the items `hosts` and, with `document`, of the text of the file
/// `rel` outside them.
fn all_findings(
    ws: &Workspace,
    hosts: &HashSet<String>,
    document: bool,
    rel: &str,
) -> Result<Vec<String>> {
    let mut ids: Vec<&str> = hosts.iter().map(String::as_str).collect();
    ids.sort_unstable();
    let mut out = match ids.is_empty() {
        true => Vec::new(),
        false => ws.findings(&ids, true, true)?,
    };
    if document {
        for line in findings_of(ws, None, rel)? {
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    Ok(out)
}

/// Write the ids and texts of the references `written` by key in the file `rel`, as
/// `tyr check --fix` does; others in the file, also those out of date, stay as they are.
fn complete(
    ws: &mut Workspace,
    path: &std::path::Path,
    rel: &str,
    written: &[PlainKey],
) -> Result<()> {
    let model = ws.project().model.clone();
    let text = crate::scan::read_text(path)?.unwrap_or_default();
    let scan = crate::scan::scan_text(&model, path, rel, &text);
    let at: HashSet<usize> = written.iter().map(|p| p.span.start).collect();
    // By their place in the file's order, which is that of `RefFix::nth`.
    let nth: HashSet<usize> = (scan.iter().flat_map(|s| s.raw_refs.iter().enumerate()))
        .filter(|(_, r)| at.contains(&r.open.start))
        .map(|(n, _)| n)
        .collect();
    let mut fixes = crate::refs::fixes(&ws.snapshot().world());
    let mut mine = fixes.remove(rel).unwrap_or_default();
    mine.retain(|f| nth.contains(&f.nth));
    if mine.len() != written.len() {
        bail!(
            NotAllowed,
            "tyr would not read the references in {rel}: an ignore file (`.gitignore`, `.tyrignore`), a hidden folder or one with its own model leaves it out; nothing was written"
        );
    }
    crate::edit::update_refs(&model, path, &mine)?;
    ws.refresh_written()
}

#[cfg(test)]
mod tests;
