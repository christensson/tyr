//! The items one call changes together (ADR 0052): named one by one or by a query, what
//! stands in the way of changing them, and what the check says after, counted.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::Workspace;
use crate::{Error, ErrorKind, Result, bail};

/// How many items a refusal and an answer name before they only count the others.
const NAMED: usize = 10;

/// The items a call is about, each once.
#[derive(Debug)]
pub(crate) struct Chosen {
    /// Their places in the project, in the order given (a query's: the project's order).
    pub items: Vec<usize>,
    /// How many obsolete items the query finds, left out unless it uses `obsolete`.
    pub obsolete: usize,
    /// The names that are no item to change, each with why.
    pub refused: Vec<(String, Error)>,
}

/// The items `items` names, or those `query` finds as `tyr list -q` does, in this project
/// alone; `what` they are asked for (`change`, `move`). `expected`: the items' hashes, in
/// the order of `items`. With neither or both, and for a query that finds nothing, refused.
pub(crate) fn chosen(
    ws: &Workspace,
    items: &[String],
    query: Option<&str>,
    expected: &[String],
    what: &str,
) -> Result<Chosen> {
    let mut out = Chosen {
        items: Vec::new(),
        obsolete: 0,
        refused: Vec::new(),
    };
    let Some(query) = query else {
        if items.is_empty() {
            bail!(InvalidInput, "name the items to {what}, or give a query");
        }
        if !expected.is_empty() && expected.len() != items.len() {
            bail!(
                InvalidInput,
                "expected has {} hashes for {} items: give one per item, in order",
                expected.len(),
                items.len()
            );
        }
        let mut seen = std::collections::HashSet::new();
        let mut hashed = (Vec::new(), Vec::new());
        for (n, name) in items.iter().enumerate() {
            match ws.resolve_own(name, what) {
                Ok(i) => {
                    if let Some(e) = expected.get(n) {
                        hashed.0.push(i);
                        hashed.1.push(e.clone());
                    }
                    if seen.insert(i) {
                        out.items.push(i);
                    }
                }
                Err(e) => out.refused.push((name.clone(), e)),
            }
        }
        ws.check_expected_all(&hashed.0, &hashed.1)?;
        return Ok(out);
    };
    if !items.is_empty() {
        bail!(InvalidInput, "give the items or a query, not both");
    }
    if !expected.is_empty() {
        bail!(
            InvalidInput,
            "`expected` goes with items named one by one, not with a query"
        );
    }
    if query.trim().is_empty() {
        bail!(InvalidInput, "the query is empty; `true` finds every item");
    }
    let found = |obsolete: bool| -> Result<Vec<usize>> {
        let args = super::list::ListArgs {
            query: Some(query.to_string()),
            obsolete,
            ..Default::default()
        };
        super::list::found(ws, &args)
    };
    let all = found(true)?;
    out.items = match super::list::mentions_obsolete(query) {
        true => all.clone(),
        false => found(false)?,
    };
    out.obsolete = all.len() - out.items.len();
    if out.items.is_empty() {
        match out.obsolete {
            0 => bail!(NotFound, "the query finds no item of this project"),
            n => bail!(
                NotFound,
                "the query finds only obsolete items ({n}); to {what} them, use `obsolete` in it"
            ),
        }
    }
    for &i in &out.items {
        if let Some(e) = ws.graph().shared_id(&ws.project().items, i) {
            out.refused.push((name(ws, i), e));
        }
    }
    Ok(out)
}

/// Item `i` as messages name it.
pub(crate) fn name(ws: &Workspace, i: usize) -> String {
    crate::graph::key_or_short(ws.project(), ws.item(i))
}

/// The refusal of a change of `total` items for those in its way, each named with why,
/// the ones with the same reason together.
pub(crate) fn in_the_way(total: usize, refused: Vec<(String, Error)>) -> Error {
    let n = refused.len();
    let kinds: Vec<ErrorKind> = refused.iter().map(|(_, e)| e.kind).collect();
    let kind = match kinds.iter().all(|k| *k == kinds[0]) {
        true => kinds[0],
        false => ErrorKind::InvalidInput,
    };
    let mut whys: Vec<(String, Vec<String>)> = Vec::new();
    for (name, e) in refused.into_iter().take(NAMED) {
        match whys.iter_mut().find(|(why, _)| *why == e.message) {
            Some((_, names)) => names.push(name),
            None => whys.push((e.message, vec![name])),
        }
    }
    let whys: Vec<String> = (whys.into_iter())
        .map(|(why, names)| format!("{}: {why}", names.join(", ")))
        .collect();
    let more = match n.saturating_sub(NAMED) {
        0 => String::new(),
        m => format!("; and {m} more"),
    };
    Error::new(
        kind,
        format!(
            "nothing was changed: {n} of {total} items cannot be: {}{more}",
            whys.join("; ")
        ),
    )
}

/// What `check --strict` reports of one code that it did not before a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeCount {
    /// `error` or `warning`.
    pub severity: String,
    pub code: String,
    pub count: usize,
    /// The item the first of them is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// What the first of them says.
    pub message: String,
}

impl CodeCount {
    /// What the first of them says, with the item it is about before it: `SW-1: has no test`.
    pub fn said(&self) -> String {
        named(self.item.as_deref(), &self.message)
    }
}

/// What a finding says, with the item it is about before it, where that is known.
pub fn named(item: Option<&str>, message: &str) -> String {
    match item {
        Some(i) => format!("{i}: {message}"),
        None => message.to_string(),
    }
}

/// What the check of the whole project says, each finding with the id of its item.
pub(crate) struct Findings(Vec<(crate::diagnostic::Diagnostic, Option<String>)>);

impl Findings {
    pub(crate) fn now(ws: &Workspace) -> Result<Findings> {
        let scope = super::scope::Scope::resolve(ws, &[])?;
        let ids: HashMap<String, &str> = (0..ws.project().items.len())
            .map(|i| (name(ws, i), ws.item(i).id.as_str()))
            .collect();
        let found = super::check::diagnostics(ws, &scope, true, false);
        Ok(Findings(
            (found.into_iter())
                .map(|d| {
                    let id = d.item.as_ref().and_then(|n| ids.get(n));
                    let id = id.map(|id| id.to_string());
                    (d, id)
                })
                .collect(),
        ))
    }

    /// Those that were not there `before`, counted by code, errors first. A finding whose
    /// words alone changed, since they name an item by its key, is the same one.
    pub(crate) fn new_since(&self, before: &Findings) -> Vec<CodeCount> {
        let mut had: HashMap<_, usize> = HashMap::new();
        for (d, id) in &before.0 {
            *had.entry((d.code, &d.file, &d.message, id)).or_default() += 1;
        }
        let mut new = Vec::new();
        for (d, id) in &self.0 {
            match had.get_mut(&(d.code, &d.file, &d.message, id)) {
                Some(n) if *n > 0 => *n -= 1,
                _ => new.push((d, id)),
            }
        }
        // Those gone, by code and item.
        let mut gone: HashMap<_, usize> = HashMap::new();
        for (d, id) in &before.0 {
            if let Some(n) = (had.get_mut(&(d.code, &d.file, &d.message, id))).filter(|n| **n > 0) {
                *n -= 1;
                *gone.entry((d.code, id)).or_default() += 1;
            }
        }
        let mut out: Vec<CodeCount> = Vec::new();
        for (d, id) in new {
            if let Some(n) = gone.get_mut(&(d.code, id)).filter(|n| **n > 0) {
                *n -= 1;
                continue;
            }
            let (severity, message) = crate::diagnostic::after_write(d);
            let severity = match severity {
                crate::diagnostic::Severity::Error => "error",
                crate::diagnostic::Severity::Warning => "warning",
            };
            let code = d.code.as_str();
            match (out.iter_mut()).find(|c| c.code == code && c.severity == severity) {
                Some(c) => c.count += 1,
                None => out.push(CodeCount {
                    severity: severity.to_string(),
                    code: code.to_string(),
                    count: 1,
                    item: d.item.clone(),
                    message,
                }),
            }
        }
        out.sort_by(|a, b| a.severity.cmp(&b.severity));
        out
    }
}
