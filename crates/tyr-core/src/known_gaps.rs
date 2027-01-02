//! The gaps a project knows and accepts for now, each with a reason (ADR 0065): a link a rule
//! asks for, or a required field, that an item still lacks. They stand in a file of their own
//! beside the model, [`FILE`]. The only place that reads it and decides what it accepts:
//! `check`, `coverage`, `info`, `report` and `tyr known-gaps` ask here.
//!
//! A known gap is a gap: it stays in the rule's total and is never covered. An entry accepts
//! exactly the item it names by its full id, for exactly the rule or field its `missing:`
//! names. A file with any mistake in it accepts nothing.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_saphyr::Spanned;

use crate::Result;
use crate::check::Coverage;
use crate::diagnostic::{Code, Diagnostic, Severity, suggestion};
use crate::graph::{ItemRef, World};
use crate::model::Model;

mod conflict;
#[cfg(test)]
mod tests;
mod write;
pub(crate) use write::{Added, add};

/// The file's name, in the model's directory.
pub const FILE: &str = "tyr-known-gaps.yaml";

/// What lacks: what an entry's `missing:` says, in the words of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// `incoming verifies or reviews from test`: the link names of the rule (its own and its
    /// `any_of`) and the types at the other end, none for any.
    Link {
        incoming: bool,
        links: Vec<String>,
        others: Vec<String>,
    },
    /// `field NAME`.
    Field(String),
}

/// Names joined by ` or `, from `words`; what follows them stays there.
fn names<'a>(
    words: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
) -> Option<Vec<String>> {
    let mut out = Vec::new();
    loop {
        out.push(words.next()?.to_string());
        if words.next_if_eq(&"or").is_none() {
            return Some(out);
        }
    }
}

impl Missing {
    /// What `text` says, or `None` when it is none of the forms.
    pub fn parse(text: &str) -> Option<Missing> {
        let mut words = text.split_whitespace().peekable();
        let missing = match words.next()? {
            "field" => Missing::Field(words.next()?.to_string()),
            side @ ("incoming" | "outgoing") => {
                let incoming = side == "incoming";
                let links = names(&mut words)?;
                let others = match words.next_if_eq(if incoming { &"from" } else { &"to" }) {
                    Some(_) => names(&mut words)?,
                    None => Vec::new(),
                };
                Missing::Link {
                    incoming,
                    links,
                    others,
                }
            }
            _ => return None,
        };
        words.next().is_none().then_some(missing)
    }

    /// What an item of the rule of `c` lacks.
    pub fn of(c: &Coverage) -> Missing {
        Missing::Link {
            incoming: c.incoming,
            links: std::iter::once(&c.link).chain(&c.any_of).cloned().collect(),
            others: c.other_types.clone(),
        }
    }

    /// As it is written in the file.
    pub fn words(&self) -> String {
        match self {
            Missing::Field(name) => format!("field {name}"),
            Missing::Link {
                incoming,
                links,
                others,
            } => {
                let (side, end) = match incoming {
                    true => ("incoming", "from"),
                    false => ("outgoing", "to"),
                };
                let links = links.join(" or ");
                match others.is_empty() {
                    true => format!("{side} {links}"),
                    false => format!("{side} {links} {end} {}", others.join(" or ")),
                }
            }
        }
    }

    /// Whether both say the same thing lacks: names joined by `or` in any order.
    pub fn same(&self, other: &Missing) -> bool {
        fn set(v: &[String]) -> BTreeSet<&str> {
            v.iter().map(String::as_str).collect()
        }
        match (self, other) {
            (Missing::Field(a), Missing::Field(b)) => a == b,
            (
                Missing::Link {
                    incoming: a,
                    links: al,
                    others: ao,
                },
                Missing::Link {
                    incoming: b,
                    links: bl,
                    others: bo,
                },
            ) => a == b && set(al) == set(bl) && set(ao) == set(bo),
            _ => false,
        }
    }
}

/// An item an entry names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Another project's.
    pub project: Option<String>,
    pub id: String,
    /// 1-based.
    pub line: usize,
}

/// An entry of the file: one thing that lacks, for one reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub missing: Missing,
    pub reason: String,
    pub items: Vec<Listed>,
    /// The line of its `missing:`, 1-based.
    pub line: usize,
    /// The line it begins on: that of its first key.
    pub start: usize,
}

/// A mistake in the file, where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

/// The file as read with the model ([`Model::known_gaps`]). Without the file, or with a
/// mistake in it, no entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownGaps {
    pub entries: Vec<Entry>,
    pub problems: Vec<Problem>,
    /// The text read; `None` without the file (or when it holds none).
    pub text: Option<String>,
    /// The SHA-256 of its bytes; `None` without the file.
    pub sha256: Option<String>,
    /// The time and length the file had before it was read.
    pub read_at: crate::disk::Stamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    gaps: Option<Vec<Spanned<RawEntry>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    missing: Spanned<String>,
    reason: Spanned<Option<String>>,
    items: Spanned<Option<Vec<Spanned<String>>>>,
}

/// The entries of `text`, or every mistake in it.
fn parse(text: &str, own: Option<&str>) -> std::result::Result<Vec<Entry>, Vec<Problem>> {
    let at = |line: usize, col: usize, message: String| Problem { line, col, message };
    if let Some(open) = conflict::told(text, own) {
        return Err(open);
    }
    // Nothing but comments: a list with nothing on it.
    let blank = |l: &str| l.trim().is_empty() || l.trim_start().starts_with('#');
    if text.trim_start_matches('\u{feff}').lines().all(blank) {
        return Ok(Vec::new());
    }
    let opts = serde_saphyr::options! { strict_booleans: true };
    let raw: RawFile = match serde_saphyr::from_str_with_options(text, opts) {
        Ok(r) => r,
        Err(e) => {
            let (line, col) = (e.location()).map_or((1, 1), |l| {
                (l.line().max(1) as usize, l.column().max(1) as usize)
            });
            let said = e.without_snippet().to_string();
            // The place is told beside it.
            let said = said.lines().next().unwrap_or_default();
            let said = said.split(" at line ").next().unwrap_or(said).to_string();
            return Err(vec![at(line, col, said)]);
        }
    };
    let mut problems = Vec::new();
    let mut out: Vec<Entry> = Vec::new();
    // Which gaps are listed already, each with its line.
    type Lines = HashMap<(Option<String>, String), usize>;
    let mut seen: Vec<(Missing, Lines)> = Vec::new();
    for entry in raw.gaps.unwrap_or_default() {
        let start = entry.referenced.line().max(1) as usize;
        let r = entry.value;
        let place =
            |l: serde_saphyr::Location| (l.line().max(1) as usize, l.column().max(1) as usize);
        let (line, col) = place(r.missing.referenced);
        let missing = Missing::parse(&r.missing.value);
        if missing.is_none() {
            problems.push(at(
                line,
                col,
                format!(
                    "missing: '{}' is not 'incoming LINK from TYPE', 'outgoing LINK to TYPE' or \
                     'field NAME' (`tyr known-gaps --add` writes it)",
                    r.missing.value
                ),
            ));
        }
        let reason = (r.reason.value.as_deref().unwrap_or_default().trim()).to_string();
        let (rl, rc) = place(r.reason.referenced);
        if reason.is_empty() {
            problems.push(at(rl, rc, "reason: say why the gap is accepted".into()));
        } else if reason.chars().any(char::is_control) {
            problems.push(at(rl, rc, "reason: one line of text".into()));
        }
        let (il, ic) = place(r.items.referenced);
        let listed = r.items.value.unwrap_or_default();
        if listed.is_empty() {
            problems.push(at(
                il,
                ic,
                "items: name at least one item by its full id".into(),
            ));
        }
        let mut items = Vec::new();
        for i in listed {
            let (line, col) = place(i.referenced);
            let written = i.value.trim();
            let (project, id) = match written.rsplit_once(':') {
                Some((p, id)) => (Some(p.to_string()), id),
                None => (None, written),
            };
            let full = (id.len() == 36)
                .then(|| uuid::Uuid::parse_str(id).ok())
                .flatten();
            let Some(id) = full.map(|u| u.hyphenated().to_string()) else {
                problems.push(at(
                    line,
                    col,
                    format!(
                        "items: '{written}' is not an item's full id (`tyr show ITEM` gives it)"
                    ),
                ));
                continue;
            };
            if project.is_some() && matches!(missing, Some(Missing::Field(_))) {
                let what = "items: a required field is checked in this project's items only";
                problems.push(at(line, col, what.into()));
            }
            if project.is_some() && project.as_deref() == own {
                let what = format!("items: write '{id}' alone: the item is this project's own");
                problems.push(at(line, col, what));
            }
            if let Some(m) = &missing {
                let k = match seen.iter().position(|(s, _)| s.same(m)) {
                    Some(k) => k,
                    None => {
                        seen.push((m.clone(), HashMap::new()));
                        seen.len() - 1
                    }
                };
                match seen[k].1.entry((project.clone(), id.clone())) {
                    std::collections::hash_map::Entry::Occupied(first) => problems.push(at(
                        line,
                        col,
                        format!(
                            "items: '{written}' is listed twice for '{}' (first on line {})",
                            m.words(),
                            first.get()
                        ),
                    )),
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(line);
                    }
                }
            }
            items.push(Listed { project, id, line });
        }
        if let Some(missing) = missing {
            out.push(Entry {
                missing,
                reason,
                items,
                line,
                start,
            });
        }
    }
    match problems.is_empty() {
        true => Ok(out),
        false => Err(problems),
    }
}

/// Where the list of the project of `model` stands, whether it is there or not.
pub fn path(model: &Model) -> PathBuf {
    model.root.join(FILE)
}

impl KnownGaps {
    /// From the bytes of the file, of the project with the id `own`.
    pub(crate) fn from_bytes(bytes: &[u8], own: Option<&str>) -> KnownGaps {
        let mut out = KnownGaps {
            sha256: Some(crate::model::sha256_hex(bytes)),
            ..Default::default()
        };
        match std::str::from_utf8(bytes) {
            Err(e) => {
                let line = bytes[..e.valid_up_to()]
                    .iter()
                    .filter(|b| **b == b'\n')
                    .count()
                    + 1;
                out.problems.push(Problem {
                    line,
                    col: 1,
                    message: "not valid UTF-8".into(),
                });
            }
            Ok(text) => {
                match parse(text, own) {
                    Ok(e) => out.entries = e,
                    Err(p) => out.problems = p,
                }
                out.text = Some(text.to_string());
            }
        }
        out
    }

    /// One that is there and cannot be read: it accepts nothing.
    fn unreadable(why: String) -> KnownGaps {
        KnownGaps {
            problems: vec![Problem {
                line: 1,
                col: 1,
                message: why,
            }],
            // Not that of any file: another reading is never taken for the same.
            sha256: Some(String::new()),
            ..Default::default()
        }
    }

    /// The file of the project in `root`, as it is on disk now.
    pub(crate) fn load(root: &Path, own: Option<&str>) -> KnownGaps {
        let file = root.join(FILE);
        // Before it is read: a change meanwhile is then seen at the next look.
        let read_at = crate::store::stamp(&file);
        let mut out = match crate::store::read(&file) {
            Ok(bytes) => KnownGaps::from_bytes(&bytes, own),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => KnownGaps::default(),
            Err(e) => KnownGaps::unreadable(format!("cannot be read: {e}")),
        };
        out.read_at = read_at;
        out
    }

    /// The file of `model`'s project as version `rev` has it.
    pub(crate) fn at(model: &Model, vcs: &dyn crate::vcs::Vcs, rev: &str) -> Result<KnownGaps> {
        Ok(match vcs.read_at(Some(rev), FILE)? {
            Some(text) => KnownGaps::from_bytes(text.as_bytes(), model.id.as_deref()),
            None if vcs.files_at(rev)?.is_some_and(|f| f.contains(FILE)) => {
                KnownGaps::unreadable(format!("cannot be read at {rev}"))
            }
            None => KnownGaps::default(),
        })
    }

    /// Whether a merge conflict in the file is not resolved.
    pub fn in_conflict(&self) -> bool {
        !self.problems.is_empty()
            && (self.text.as_deref())
                .is_some_and(|t| crate::scan::yaml_conflict::left_over(t).is_some())
    }

    /// Whether the project has the file.
    pub fn is_there(&self) -> bool {
        self.sha256.is_some()
    }
}

/// The entries of the opened project's list, each item found in the world.
pub struct Accepted<'a> {
    entries: &'a [Entry],
    /// By entry and place in its items: the item, when there is exactly one with the id.
    found: Vec<Vec<Option<ItemRef>>>,
}

impl<'a> Accepted<'a> {
    pub fn new(w: &World<'a>) -> Accepted<'a> {
        Accepted::of(w, &w.own().project.model.known_gaps.entries)
    }

    /// Those of `entries`, such as the list of an earlier commit.
    pub fn of(w: &World<'a>, entries: &'a [Entry]) -> Accepted<'a> {
        if entries.is_empty() {
            return Accepted {
                entries,
                found: Vec::new(),
            };
        }
        // An id that two items have names neither.
        let mut twice: HashMap<usize, HashSet<&str>> = HashMap::new();
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            let ids = (m.graph.copies.iter()).map(|&i| m.project.items[i].id.as_str());
            twice.insert(k, ids.collect());
        }
        let find = |l: &Listed| {
            #[cfg(test)]
            crate::growth::step();
            let project = match &l.project {
                None => 0,
                Some(p) => w.index_of(p)?,
            };
            let item = *w.member(project)?.graph.by_id.get(&l.id)?;
            (!twice
                .get(&project)
                .is_some_and(|t| t.contains(l.id.as_str())))
            .then_some(ItemRef { project, item })
        };
        Accepted {
            entries,
            found: (entries.iter())
                .map(|e| e.items.iter().map(find).collect())
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The items accepted without what `missing` says, each with its entry's place.
    pub fn without(&self, missing: &Missing) -> HashMap<ItemRef, usize> {
        let mut out = HashMap::new();
        for (n, (e, found)) in self.entries.iter().zip(&self.found).enumerate() {
            if e.missing.same(missing) {
                out.extend(found.iter().flatten().map(|&r| (r, n)));
            }
        }
        out
    }

    /// By the name of a field: the items accepted without it, each with its entry's place.
    pub fn fields(&self) -> HashMap<&'a str, HashMap<ItemRef, usize>> {
        (self.entries.iter())
            .filter_map(|e| match &e.missing {
                Missing::Field(f) => Some((f.as_str(), self.without(&e.missing))),
                Missing::Link { .. } => None,
            })
            .collect()
    }
}

/// Whether `fields` hold no value of the field `name`.
pub(crate) fn field_is_empty(
    fields: &std::collections::BTreeMap<String, serde_json::Value>,
    name: &str,
) -> bool {
    (fields.get(name)).is_none_or(|v| v.as_array().is_some_and(|a| a.is_empty()))
}

/// A known gap that `check` found: the place of its entry, and the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Known {
    pub entry: usize,
    pub item: ItemRef,
}

/// Something listed that is no gap (any more).
struct Stale {
    line: usize,
    /// The item, when it is there.
    item: Option<ItemRef>,
    /// Its place in the entries and their items, when `check --fix` takes it out.
    closed: Option<(usize, usize)>,
    message: String,
}

/// How a message names an item of the world.
pub(crate) fn name(w: &World, r: ItemRef) -> String {
    let m = w.member(r.project).expect("found there");
    let name = crate::graph::unique_name(m.project, m.graph, w.item(r));
    match (r.project, w.ids[r.project]) {
        (0, _) | (_, None) => name,
        (_, Some(p)) => format!("{p}:{name}"),
    }
}

/// The entries that no gap answers to, over the whole project; `rules` as [`crate::check::coverage`]
/// gives them.
fn stale(w: &World, rules: &[Coverage]) -> Vec<Stale> {
    let own = w.own().project;
    let model = &own.model;
    let mut out = Vec::new();
    // Both sides of a conflict are read, so what an item has now is not known; nor of one of
    // a project the model lists, whose items and links count here.
    let listed = crate::users::Listed::new(w);
    let in_conflict = || {
        (0..w.members.len())
            .filter(|&k| listed.sees(k))
            .filter_map(|k| w.member(k))
            .any(|m| (m.project.diagnostics.iter()).any(|d| d.code == Code::ConflictMarker))
    };
    if model.known_gaps.entries.is_empty() || in_conflict() {
        return out;
    }
    let accepted = Accepted::new(w);
    // For each rule, what it says of an item it is about.
    let closed: Vec<HashMap<ItemRef, &str>> = (rules.iter())
        .map(|c| {
            let unsure: HashSet<usize> = c.unsure.iter().copied().collect();
            let gone: HashSet<&ItemRef> = c.test_gone.iter().collect();
            let mut by: HashMap<ItemRef, &str> = HashMap::new();
            for (r, _) in &c.covering {
                if !(gone.contains(r) || r.is_local() && unsure.contains(&r.item)) {
                    by.insert(*r, "it has the link now");
                }
            }
            for n in &c.not_needed {
                by.extend((n.subjects.iter()).map(|r| (*r, "an exception of the rule excuses it")));
            }
            by
        })
        .collect();
    let mut open: Vec<HashSet<ItemRef>> = Vec::new();
    for c in rules {
        open.push(
            (c.missing.iter().chain(&c.unchecked).chain(&c.unsure))
                .map(|&i| ItemRef::local(i))
                .chain(c.missing_external.iter().copied())
                // A test that isn't there closes no gap.
                .chain(c.test_gone.iter().copied())
                .collect(),
        );
    }
    let mut lost = Lost::default();
    for (n, e) in model.known_gaps.entries.iter().enumerate() {
        let of: Vec<usize> = (rules.iter().enumerate())
            .filter(|(_, c)| e.missing.same(&Missing::of(c)))
            .map(|(k, _)| k)
            .collect();
        let asked = match &e.missing {
            Missing::Link { .. } => !of.is_empty(),
            Missing::Field(f) => {
                (model.items.iter()).any(|t| t.field(f).is_some_and(|d| d.required))
            }
        };
        if !asked {
            out.push(Stale {
                line: e.line,
                item: None,
                closed: None,
                message: format!(
                    "{OF_THE_ENTRY}no rule asks for '{}'{}; correct this line, or delete the entry \
                     and its {}",
                    e.missing.words(),
                    nearest(model, rules, &e.missing),
                    items(e.items.len())
                ),
            });
            continue;
        }
        for (k, l) in e.items.iter().enumerate() {
            let mut say = |item: Option<ItemRef>, closed: bool, why: &str| {
                // An item that is there is named beside the message.
                let gap = match item {
                    Some(_) => "known gap".to_string(),
                    None => of_no_item(&l.id),
                };
                out.push(Stale {
                    line: l.line,
                    item,
                    closed: closed.then_some((n, k)),
                    message: format!(
                        "{gap} '{}': {why}; {}",
                        e.missing.words(),
                        match closed {
                            true => "`tyr check --fix` takes it off the list",
                            false => "take the line out",
                        }
                    ),
                });
            };
            let project = match &l.project {
                None => 0,
                Some(p) => match w.index_of(p) {
                    Some(k) => k,
                    None => {
                        let why = format!("the model lists no project '{p}' under externals");
                        say(None, false, &why);
                        continue;
                    }
                },
            };
            // Not there, or another copy than the one meant: nobody can tell.
            let Some(m) = w.member(project).filter(|_| !w.other_version(project)) else {
                continue;
            };
            let Some(r) = accepted.found[n][k] else {
                // Two items have the id: `duplicate-id` says so.
                if !m.graph.by_id.contains_key(&l.id) && !lost.may_be_there(w, project) {
                    match project {
                        0 => say(None, true, "no item has this id"),
                        // The copy at hand may be an older one than another machine has.
                        _ => say(None, false, "no item of the copy at hand has this id"),
                    }
                }
                continue;
            };
            let it = w.item(r);
            if let Missing::Field(f) = &e.missing {
                let def = model.item_type(&it.item_type).and_then(|t| t.field(f));
                if !def.is_some_and(|d| d.required) {
                    let why = format!("its type '{}' does not require the field", it.item_type);
                    say(Some(r), false, &why);
                } else if !field_is_empty(&it.fields, f) {
                    say(Some(r), true, "the field has a value now");
                }
                continue;
            }
            if of.iter().any(|&k| open[k].contains(&r)) {
                continue;
            }
            match of.iter().find_map(|&k| closed[k].get(&r)) {
                Some(why) => say(Some(r), true, why),
                None if it.obsolete => say(Some(r), true, "it is obsolete"),
                None => {
                    let why = format!("the rule is not about items of type '{}'", it.item_type);
                    say(Some(r), false, &why);
                }
            }
        }
    }
    out
}

/// Whether an item that is not found may be there all the same, asked once per project.
#[derive(Default)]
struct Lost(HashMap<usize, bool>);

impl Lost {
    /// A file could not be read, or not rightly, or the work tree leaves files out (a sparse
    /// checkout, a submodule that is not checked out).
    fn may_be_there(&mut self, w: &World, project: usize) -> bool {
        *self.0.entry(project).or_insert_with(|| {
            let Some(m) = w.member(project) else {
                return true;
            };
            let p = m.project;
            (p.diagnostics.iter()).any(|d| {
                d.severity == Severity::Error
                    || matches!(d.code, Code::Unreadable | Code::NotUtf8 | Code::ItemNotRead)
            }) || p.model.vcs.is_some()
                && crate::vcs::open(&p.model, &p.model.root).is_ok_and(|v| {
                    let reads = crate::vcs::Reads::new(&p.model, &p.known_files);
                    v.revision(&reads).is_ok_and(|r| r.left_out > 0)
                        || v.nested("HEAD").is_ok_and(|all| {
                            (all.iter()).any(|(path, _)| {
                                !crate::store::present(&p.model.root.join(path).join(".git"))
                            })
                        })
                })
        })
    }
}

/// `1 item`, `7 items`.
fn items(n: usize) -> String {
    format!("{n} item{}", if n == 1 { "" } else { "s" })
}

/// The rule or field of the model nearest to `missing`, to end a message; or nothing.
fn nearest(model: &Model, rules: &[Coverage], missing: &Missing) -> String {
    match missing {
        Missing::Field(f) => {
            let mut fields: Vec<&str> = (model.items.iter())
                .flat_map(|t| t.fields.iter().filter(|f| f.required))
                .map(|f| f.name.as_str())
                .collect();
            fields.dedup();
            suggestion(f, &fields)
        }
        Missing::Link {
            incoming,
            links,
            others,
        } => {
            let all: Vec<Missing> = rules.iter().map(Missing::of).collect();
            // Of the same link: its types changed. Else one of a name like it.
            let near = |same_way: bool| {
                all.iter().find(|m| match m {
                    Missing::Link {
                        incoming: i,
                        links: l,
                        ..
                    } => (*i == *incoming || !same_way) && l.iter().any(|n| links.contains(n)),
                    Missing::Field(_) => false,
                })
            };
            let names: Vec<&str> = rules.iter().map(|c| c.link.as_str()).collect();
            let like = || {
                let name =
                    (links.iter()).find_map(|l| crate::diagnostic::did_you_mean(l, &names))?;
                rules.iter().position(|c| c.link == name).map(|k| &all[k])
            };
            // The link has another name now.
            let renamed = || {
                all.iter().find(|m| match m {
                    Missing::Link {
                        incoming: i,
                        others: o,
                        ..
                    } => i == incoming && !o.is_empty() && o == others,
                    Missing::Field(_) => false,
                })
            };
            (near(true)
                .or_else(|| near(false))
                .or_else(like)
                .or_else(renamed))
            .map(|m| format!("; the nearest is '{}'", m.words()))
            .unwrap_or_default()
        }
    }
}

/// What `check` says of the list itself, at its lines: the mistakes in the file
/// (`invalid-known-gaps`), or the entries that are no gaps any more (`stale-known-gap`).
/// `rules` as [`crate::check::coverage_with`] gives them with the items covering.
pub(crate) fn problems(w: &World, rules: &[Coverage]) -> Vec<Diagnostic> {
    let list = &w.own().project.model.known_gaps;
    let diag = |line, col, severity, code, item, message| Diagnostic {
        item,
        file: FILE.to_string(),
        line,
        col,
        severity,
        code,
        message,
    };
    if !list.problems.is_empty() {
        return (list.problems.iter())
            .map(|p| {
                let message = format!("{}; until it is right, no known gap is accepted", p.message);
                let code = Code::InvalidKnownGaps;
                diag(p.line, p.col, Severity::Error, code, None, message)
            })
            .collect();
    }
    if list.entries.is_empty() {
        return Vec::new();
    }
    (stale(w, rules).into_iter())
        .map(|s| {
            let item = s.item.map(|r| name(w, r));
            let code = Code::StaleKnownGap;
            diag(s.line, 1, Severity::Warning, code, item, s.message)
        })
        .collect()
}

/// Whether the finding `d` of the list is told where only some files are checked, those `within`
/// says: one about an item only with that item's file, so that no check of a file fails for
/// another one's. One that is gone or another project's is in none of them. What is wrong with an
/// entry itself, or with the model, always.
pub(crate) fn told_within(w: &World, d: &Diagnostic, within: impl Fn(&str) -> bool) -> bool {
    let project = w.own().project;
    let entries = &project.model.known_gaps.entries;
    // Several items may stand on one line, and their entry too: the finding says which it means.
    if d.code != Code::StaleKnownGap || d.message.starts_with(OF_THE_ENTRY) {
        return true;
    }
    let found = Accepted::new(w).found;
    let mut listed = (entries.iter().zip(&found)).flat_map(|(e, f)| e.items.iter().zip(f));
    listed.any(|(l, r)| {
        let meant = l.line == d.line
            && match (&d.item, r) {
                (Some(named), Some(r)) => *named == name(w, *r),
                (None, None) => d.message.starts_with(&of_no_item(&l.id)),
                _ => false,
            };
        meant
            && match (&l.project, r) {
                (Some(p), _) => w.index_of(p).is_none(),
                (None, Some(r)) => within(&project.items[r.item].file),
                (None, None) => false,
            }
    })
}

/// How a finding about an entry itself starts, not about one of its items.
pub(crate) const OF_THE_ENTRY: &str = "known gaps: ";

/// How a finding about an item that is not there starts: one that is there is named beside it.
fn of_no_item(id: &str) -> String {
    format!("known gap of {}", crate::scan::short_id(id))
}

/// What `check --fix` takes out of the list: each item with its reason, `R-4 (bench comes in May)`,
/// and the text without them; `None` for the text where the file is written in a form where that is more than taking
/// out lines.
pub(crate) fn without_closed(w: &World) -> Option<(Vec<String>, Option<String>)> {
    let closed = closed(w);
    let model = &w.own().project.model;
    (!closed.is_empty()).then(|| {
        let now = write::take_out(&model.known_gaps, model.id.as_deref(), &closed);
        let entries = &model.known_gaps.entries;
        let found = Accepted::new(w).found;
        let named = |&(n, k): &(usize, usize)| {
            let item = match found[n][k] {
                Some(r) => name(w, r),
                None => crate::scan::short_id(&entries[n].items[k].id).to_string(),
            };
            format!("{item} ({})", entries[n].reason)
        };
        (closed.iter().map(named).collect(), now)
    })
}

/// The entries that are none any more, each by its place in the list and in its items.
fn closed(w: &World) -> BTreeSet<(usize, usize)> {
    if w.own().project.model.known_gaps.entries.is_empty() {
        return BTreeSet::new();
    }
    let rules = crate::check::coverage_with(w, &|_| true, true, true);
    (stale(w, &rules).into_iter())
        .filter_map(|s| s.closed)
        .collect()
}

/// The list as a model holds it: shared, since models are copied.
pub type Shared = Arc<KnownGaps>;
