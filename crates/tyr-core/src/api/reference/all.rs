//! `tyr ref FROM --all`: every key typed as plain text in an item, or in a file and its items,
//! becomes a reference (ADR 0018).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use super::{RefArgs, RefResult, findings_of, place_of};
use crate::api::{ItemSummary, Workspace, command_word, name_word, new_findings};
use crate::edit::PlainKey;
use crate::graph::item_key;
use crate::shell::Word;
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
    leave: HashMap<String, Why>,
}

/// Why a key is left.
enum Why {
    /// Two items have it, or its item's id.
    Shared,
    /// Its item has no id.
    NoId,
    /// The project with this id has an item with it too: which one the text means is not known.
    Elsewhere(String),
}

impl Why {
    /// What to tell of the key `p`, left in the text of `from`, a word of a command.
    fn say(&self, p: &PlainKey, from: &Word) -> String {
        let key = &p.key;
        match self {
            Why::Shared => {
                "two items have this key, or its item's id (`tyr check` names them)".into()
            }
            Why::NoId => "its item has no id yet; `tyr check --fix` gives it one".into(),
            Why::Elsewhere(id) if p.mentions == 1 => crate::hint!(
                "project {id} has an item with this key too; `tyr ref {} {}` refers to this project's, `tyr ref {} {}` to the other",
                from,
                name_word(key),
                from,
                name_word(&format!("{id}:{key}"))
            ),
            Why::Elsewhere(id) => format!(
                "project {id} has an item with this key too, and it stands {} times there; write `<tyr-ref target=\"{key}\"/>` for this project's or `<tyr-ref project=\"{id}\" target=\"{key}\"/>` for the other in its place, and run `tyr check --fix`",
                p.mentions
            ),
        }
    }
}

fn keys_of(ws: &Workspace) -> Keys {
    let project = ws.project();
    let mut write = crate::check::key_index(project, ws.graph());
    let mut leave = HashMap::new();
    for it in project.items.iter().filter(|it| !it.obsolete) {
        if let Some(k) = item_key(project, it).filter(|k| !write.contains_key(k)) {
            leave.insert(k, Why::Shared);
        }
    }
    let snap = ws.snapshot();
    for (key, id) in crate::check::keys_elsewhere(&snap.world()) {
        if write.remove(&key).is_some() {
            leave.insert(key, Why::Elsewhere(id.to_string()));
        }
    }
    write.retain(|k, id| {
        if id.is_empty() {
            leave.insert(k.clone(), Why::NoId);
        }
        !id.is_empty()
    });
    Keys { write, leave }
}

/// Whether item `i` is in a quote, where tyr writes nothing in it.
fn in_quote(ws: &Workspace, i: usize) -> bool {
    let (p, it) = (ws.project(), ws.item(i));
    let quoted = crate::diagnostic::Code::ItemInQuote;
    (p.diagnostics.iter()).any(|d| d.code == quoted && d.file == it.file && d.line == it.line)
}

/// The keys that stand in the file `rel` at `path` (with `only`, in that item's text) and are
/// left, and the items whose whole text is, each with the reason.
fn left(
    ws: &Workspace,
    path: &std::path::Path,
    rel: &str,
    only: Option<&str>,
    from: &Word,
    keys: &Keys,
) -> Result<Vec<String>> {
    let p = ws.project();
    let named = |k: &str| (k.to_string(), String::new());
    let leave: HashMap<String, String> = keys.leave.keys().map(|k| named(k)).collect();
    let mut out = BTreeMap::new();
    for found in crate::edit::plain_keys(&p.model, path, &borrowed(&leave))? {
        let host = (found.host.as_deref()).and_then(|id| p.items.iter().find(|it| it.id == id));
        // With no id to tell it by, an item's own key is found too.
        let own = host.and_then(|it| item_key(p, it)).as_ref() == Some(&found.key);
        if own || only.is_some() && found.host.as_deref() != only {
            continue;
        }
        let name = host.map(|it| crate::graph::key_or_short(p, it));
        let host_word = name.as_deref().map(name_word);
        let place = match &name {
            Some(n) if only.is_none() => format!(" in {n}"),
            _ => String::new(),
        };
        let why = keys.leave[&found.key].say(&found, host_word.as_ref().unwrap_or(from));
        let at = (found.key.clone(), name);
        out.insert(at, format!("{}{place}: {why}", found.key));
    }
    let mut out: Vec<String> = out.into_values().collect();
    if only.is_some() {
        return Ok(out);
    }
    for (i, it) in p.items.iter().enumerate() {
        if it.file != rel || it.obsolete {
            continue;
        }
        let why = match it.id.is_empty() {
            true => "it has no id yet; `tyr check --fix` gives it one",
            false if in_quote(ws, i) => "it is in a quote, where tyr writes nothing",
            false => continue,
        };
        let mut ids = borrowed(&keys.write);
        ids.extend(leave.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        let own = item_key(p, it);
        ids.remove(own.as_deref().unwrap_or_default());
        if crate::edit::holds_a_key(&it.data, &ids) {
            out.push(format!("the text of the item on line {}: {why}", it.line));
        }
    }
    Ok(out)
}

/// Whether tyr reads the file `rel` at `path`, or would with a tag in it.
fn would_read(ws: &Workspace, path: &std::path::Path, rel: &str) -> bool {
    let p = ws.project();
    p.known_files.iter().any(|f| f == rel)
        || (crate::store::walker(&p.model).build())
            .any(|e| e.is_ok_and(|e| p.model.rel_path(e.path()) == p.model.rel_path(path)))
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
            if in_quote(ws, i) {
                bail!(NotAllowed, "{name} is {}", crate::parse::IN_QUOTE);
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
    if !would_read(ws, &path, &rel) {
        return Err(not_read(&rel));
    }
    let keys = keys_of(ws);
    let from = command_word(&args.from);
    let left = left(ws, &path, &rel, only.as_deref(), &from, &keys)?;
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
            left,
            ..AllWritten::default()
        }),
        removed: None,
        still: None,
        findings: Vec::new(),
    };
    let ids = borrowed(&keys.write);
    let mut found = crate::edit::plain_keys(&model, &path, &ids)?;
    found.retain(|p| only.is_none() || p.host == only);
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

/// Write the ids and texts of the references `written` by key in the file `rel`, each with its
/// number there, as `tyr check --fix` does; others in the file, also those out of date, stay as
/// they are.
fn complete(
    ws: &mut Workspace,
    path: &std::path::Path,
    rel: &str,
    written: &[(usize, PlainKey)],
) -> Result<()> {
    let nth: HashSet<usize> = written.iter().map(|(n, _)| *n).collect();
    let mut fixes = crate::refs::fixes(&ws.snapshot().world());
    let mut mine = fixes.remove(rel).unwrap_or_default();
    mine.retain(|f| nth.contains(&f.nth));
    if mine.len() != written.len() {
        return Err(not_read(rel));
    }
    let model = ws.project().model.clone();
    crate::edit::update_refs(&model, path, &mine)?;
    ws.refresh_written()
}

fn not_read(rel: &str) -> crate::Error {
    crate::err!(
        NotAllowed,
        "tyr does not read {rel}: an ignore file (`.gitignore`, `.tyrignore`), a hidden folder or one with its own model leaves it out; nothing was written"
    )
}

#[cfg(test)]
mod tests;
