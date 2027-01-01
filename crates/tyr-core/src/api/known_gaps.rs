//! The gaps the project knows and accepts for now, for every front end: how many `check` left
//! out of its findings, by entry of the list, with the words for them. The list itself is
//! [`crate::known_gaps`] (ADR 0065).

use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::diagnostic::Code;
use crate::graph::ItemRef;
use crate::known_gaps::{Accepted, Added, Entry, FILE, Known, Listed, Missing};
use crate::{Result, bail};

/// How many gaps an entry of the list accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct KnownGapCount {
    /// What the items lack, as the list says it: `incoming verifies from test`,
    /// `field acceptance`.
    pub missing: String,
    /// Why that is accepted.
    pub reason: String,
    pub count: usize,
}

impl KnownGapCount {
    /// `2 without 'incoming verifies from test': The tests follow.`
    pub fn line(&self) -> String {
        format!("{} {}", self.count, without(&self.missing, &self.reason))
    }
}

/// The gaps an entry of the list accepts, with their items.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct KnownGaps {
    pub missing: String,
    pub reason: String,
    pub count: usize,
    /// In the order of the project.
    pub items: Vec<ItemSummary>,
}

/// The gaps of a coverage rule that an entry of the list accepts.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RuleKnownGaps {
    pub reason: String,
    pub count: usize,
    /// The items, which are among the rule's `uncovered` too; left out with `summary`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemSummary>,
}

/// `without 'incoming verifies from test': The tests follow.`: what an entry accepts and why.
pub fn without(missing: &str, reason: &str) -> String {
    format!("without '{missing}': {reason}")
}

/// `known gaps, 2 items: REASON`: the heading of the items an entry accepts, in every front end.
pub fn heading(count: usize, reason: &str) -> String {
    format!(
        "known gaps, {count} item{}: {reason}",
        if count == 1 { "" } else { "s" }
    )
}

/// `2 known gaps`.
pub fn counted(count: usize) -> String {
    format!("{count} known gap{}", if count == 1 { "" } else { "s" })
}

/// How many of `missing` missing links are known, as the last line of `coverage` and of a
/// report says it after their number; nothing when none is.
pub fn of_missing(missing: usize, known: usize) -> String {
    match known {
        0 => String::new(),
        n if n < missing => format!(", {n} of them known"),
        1 => ", known".into(),
        _ => ", all known".into(),
    }
}

/// The known gaps in `scope`: all of them, or those of the items in its files.
pub(super) fn known<'a>(
    ws: &'a Workspace,
    scope: &'a Scope,
) -> impl Iterator<Item = (Known, &'a Entry)> {
    let snap = ws.snapshot();
    let entries = &ws.project().model.known_gaps.entries;
    (snap.checked().known.iter())
        .filter(|k| match k.item.is_local() {
            true => scope.contains(&ws.item(k.item.item).file),
            false => scope.is_all(),
        })
        .map(|&k| (k, &entries[k.entry]))
}

/// How many gaps each entry accepts in `scope`, in the order of the list; none for an entry
/// that accepts none there.
pub fn counts(ws: &Workspace, scope: &Scope) -> Vec<KnownGapCount> {
    (entries(ws, scope).into_iter())
        .map(|(e, items)| KnownGapCount {
            missing: e.missing.words(),
            reason: e.reason.clone(),
            count: items.len(),
        })
        .collect()
}

/// [`counts`], with the items.
pub fn by_entry(ws: &Workspace, scope: &Scope) -> Vec<KnownGaps> {
    (entries(ws, scope).into_iter())
        .map(|(e, items)| KnownGaps {
            missing: e.missing.words(),
            reason: e.reason.clone(),
            count: items.len(),
            items: items.into_iter().map(|r| ws.summary_ref(r)).collect(),
        })
        .collect()
}

/// The entries of the list that accept a gap in `scope`, in its order, each with those items in
/// the order of the project.
pub fn entries<'a>(ws: &'a Workspace, scope: &'a Scope) -> Vec<(&'a Entry, Vec<ItemRef>)> {
    let mut out: Vec<(&Entry, Vec<ItemRef>)> = Vec::new();
    let mut last = None;
    for (k, e) in known(ws, scope) {
        if last != Some(k.entry) {
            last = Some(k.entry);
            out.push((e, Vec::new()));
        }
        out.last_mut().expect("pushed").1.push(k.item);
    }
    out
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnownGapsArgs {
    /// Only gaps of these items, and of the items in these files, directories or globs.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Only missing links that the coverage rules of these link names ask for.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub rules: Vec<String>,
    /// Only missing values of these required fields.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub fields: Vec<String>,
    /// Accept today's gaps of `rules` and `fields`: a person's decision.
    #[serde(default)]
    pub add: bool,
    /// With `add`: why they are accepted, one line.
    #[serde(default)]
    pub reason: Option<String>,
    /// With `add`: write nothing, tell what would be added.
    #[serde(default)]
    pub check: bool,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct KnownGapsResult {
    /// The list, `tyr-known-gaps.yaml` beside the model.
    pub file: String,
    /// The gaps it accepts, of those asked for; with `add`, those added.
    pub count: usize,
    /// By entry of the list, or as they are added.
    pub known_gaps: Vec<KnownGaps>,
    /// Lines of the list, of those asked for, whose item has no open gap here: closed, or
    /// open only as another project sees it.
    #[serde(skip_serializing_if = "is_zero")]
    pub not_open: usize,
    /// With `add`: the gaps that were on the list already.
    #[serde(skip_serializing_if = "is_zero")]
    pub already: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
    /// With `check`: nothing was written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check: bool,
    /// What the write before this one left when it was cut off.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl KnownGapsResult {
    /// Whether the list holds nothing of what was asked for, as `tyr known-gaps --strict`
    /// judges: also no line that is no open gap here, since it may be one elsewhere.
    pub fn none(&self) -> bool {
        self.count + self.not_open == 0
    }
}

/// The items asked for.
enum Chosen {
    All,
    These(HashSet<ItemRef>),
}

impl Chosen {
    fn of(ws: &Workspace, args: &[String]) -> Result<Chosen> {
        if args.is_empty() {
            return Ok(Chosen::All);
        }
        let mut these = HashSet::new();
        for a in args {
            if a.contains(['*', '?', '[', '{']) || crate::store::exists(&ws.locate(a)) {
                let scope = Scope::resolve(ws, std::slice::from_ref(a))?;
                these.extend(
                    (ws.project().items.iter().enumerate())
                        .filter(|(_, it)| scope.contains(&it.file))
                        .map(|(i, _)| ItemRef::local(i)),
                );
            } else {
                these.insert(ws.resolve_any(a)?);
            }
        }
        Ok(Chosen::These(these))
    }

    fn has(&self, r: ItemRef) -> bool {
        match self {
            Chosen::All => true,
            Chosen::These(these) => these.contains(&r),
        }
    }
}

/// The gaps of rules and fields asked for.
struct Asked<'a>(&'a KnownGapsArgs);

impl Asked<'_> {
    fn new<'a>(ws: &Workspace, args: &'a KnownGapsArgs) -> Result<Asked<'a>> {
        let model = &ws.project().model;
        if let Some(r) = args.rules.iter().find(|r| !model.has_link(r)) {
            bail!(
                InvalidInput,
                "unknown link type '{r}' (the model defines: {})",
                model.link_names().join(", ")
            );
        }
        let mut required: Vec<&str> = Vec::new();
        for f in model.items.iter().flat_map(|t| &t.fields) {
            if f.required && !required.contains(&f.name.as_str()) {
                required.push(&f.name);
            }
        }
        if let Some(f) = args.fields.iter().find(|f| !required.contains(&f.as_str())) {
            bail!(
                InvalidInput,
                "no item type requires a field '{f}' ({})",
                match required.is_empty() {
                    true => "the model requires none".to_string(),
                    false => format!("the model requires: {}", required.join(", ")),
                }
            );
        }
        Ok(Asked(args))
    }

    fn has(&self, missing: &Missing) -> bool {
        let Asked(a) = self;
        (a.rules.is_empty() && a.fields.is_empty())
            || match missing {
                Missing::Link { links, .. } => links.iter().any(|l| a.rules.contains(l)),
                Missing::Field(f) => a.fields.contains(f),
            }
    }
}

/// List the known gaps, or accept today's (`tyr known-gaps`).
pub fn run(ws: &mut Workspace, args: &KnownGapsArgs) -> Result<KnownGapsResult> {
    let list = ws.project().model.known_gaps.clone();
    if let Some(p) = list.problems.first() {
        bail!(
            InvalidInput,
            "{FILE}:{}: {}; until it is right, no known gap is accepted (`tyr check` lists what \
             is wrong)",
            p.line,
            p.message
        );
    }
    let asked = Asked::new(ws, args)?;
    if args.add {
        return add(ws, args, &asked);
    }
    if args.reason.is_some() || args.check {
        let given = if args.check { "check" } else { "reason" };
        bail!(InvalidInput, "`{given}` goes with `add`");
    }
    let chosen = Chosen::of(ws, &args.items)?;
    let w = ws.snapshot().world();
    // The items chosen as the list names them.
    let ids: Option<HashSet<(usize, &str)>> = match &chosen {
        Chosen::All => None,
        Chosen::These(these) => Some(
            these
                .iter()
                .map(|&r| (r.project, w.item(r).id.as_str()))
                .collect(),
        ),
    };
    let mut known_gaps: Vec<KnownGaps> = Vec::new();
    let mut listed = 0;
    for (n, e) in list
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| asked.has(&e.missing))
    {
        let items: Vec<ItemRef> = (ws.snapshot().checked().known.iter())
            .filter(|k| k.entry == n && chosen.has(k.item))
            .map(|k| k.item)
            .collect();
        // Every line, whatever became of its item: with items chosen, those lines only.
        listed += match &ids {
            None => e.items.len(),
            Some(ids) => (e.items.iter())
                .filter(|l| {
                    let project = match &l.project {
                        None => Some(0),
                        Some(p) => w.index_of(p),
                    };
                    project.is_some_and(|p| ids.contains(&(p, l.id.as_str())))
                })
                .count(),
        };
        if !items.is_empty() {
            known_gaps.push(KnownGaps {
                missing: e.missing.words(),
                reason: e.reason.clone(),
                count: items.len(),
                items: items.into_iter().map(|r| ws.summary_ref(r)).collect(),
            });
        }
    }
    let count = known_gaps.iter().map(|g| g.count).sum();
    Ok(KnownGapsResult {
        file: FILE.to_string(),
        count,
        known_gaps,
        not_open: listed.saturating_sub(count),
        already: 0,
        added: false,
        check: false,
        notes: Vec::new(),
    })
}

/// The findings that are a gap a person can accept.
pub(super) const GAPS: [Code; 3] = [
    Code::MissingIncomingLink,
    Code::MissingOutgoingLink,
    Code::MissingField,
];

/// [`opened_again`] for a write whose new `findings` are these: of the items with the ids `ids`.
pub(super) fn opened_by_write(ws: &Workspace, findings: &[String], ids: &[&str]) -> Vec<String> {
    let codes = GAPS.map(|c| format!("[{c}]"));
    if !(findings.iter()).any(|f| codes.iter().any(|c| f.contains(c))) {
        return Vec::new();
    }
    opened_again(ws, &|r| {
        r.is_local() && ids.contains(&ws.item(r.item).id.as_str())
    })
}

/// Of the gaps open now and not accepted, among those `chosen`: which the list accepted at the last
/// commit, a line for each of its entries, with the command by which a person accepts them again.
/// Nothing puts them back by itself: whoever took one off may have meant it. Reads one file of the
/// history: ask only when a finding is a gap ([`GAPS`]).
pub(super) fn opened_again(ws: &Workspace, chosen: &dyn Fn(ItemRef) -> bool) -> Vec<String> {
    let model = &ws.project().model;
    if !model.known_gaps.problems.is_empty() {
        return Vec::new();
    }
    let text = || {
        ws.vcs()
            .ok()
            .and_then(|v| v.read_at(Some(v.head()), FILE).ok()?)
    };
    let Some(text) = text().filter(|t| Some(&**t) != model.known_gaps.text.as_deref()) else {
        return Vec::new();
    };
    let before = crate::known_gaps::KnownGaps::from_bytes(text.as_bytes(), model.id.as_deref());
    let w = ws.snapshot().world();
    let (now, then) = (Accepted::new(&w), Accepted::of(&w, &before.entries));
    let mut again: BTreeMap<usize, (Missing, Vec<ItemRef>)> = BTreeMap::new();
    for (missing, items) in open(ws) {
        let (now, then) = (now.without(&missing), then.without(&missing));
        for r in items
            .into_iter()
            .filter(|r| chosen(*r) && !now.contains_key(r))
        {
            if let Some(&entry) = then.get(&r) {
                let of = again
                    .entry(entry)
                    .or_insert_with(|| (missing.clone(), Vec::new()));
                of.1.push(r);
            }
        }
    }
    (again.into_iter())
        .map(|(entry, (missing, items))| {
            let names: Vec<String> = items
                .iter()
                .map(|&r| crate::known_gaps::name(&w, r))
                .collect();
            let words: Vec<crate::shell::Word> =
                names.iter().map(|n| super::command_word(n)).collect();
            let flag = match &missing {
                Missing::Link { links, .. } => {
                    crate::words!("--rule {}", super::command_word(&links[0]))
                }
                Missing::Field(f) => crate::words!("--field {}", super::command_word(f)),
            };
            let reason = &before.entries[entry].reason;
            crate::hint!(
                "{}: '{}' was accepted as missing until this change: {}. A person can accept \
                 it again: `tyr known-gaps --add {} {} {}`",
                crate::users::some_of(&names, "and"),
                missing.words(),
                reason.trim_end_matches('.'),
                crate::shell::Word::all(&words),
                flag,
                super::flag_word("--reason", reason)
            )
        })
        .collect()
}

/// Every gap there is, known or not: what is missing, and the items in the project's order.
fn open(ws: &Workspace) -> Vec<(Missing, Vec<ItemRef>)> {
    let w = ws.snapshot().world();
    let mut out: Vec<(Missing, Vec<ItemRef>)> = Vec::new();
    let mut put = |missing: Missing, items: Vec<ItemRef>| {
        if items.is_empty() {
            return;
        }
        match out.iter_mut().find(|(m, _)| m.same(&missing)) {
            Some((_, had)) => had.extend(items),
            None => out.push((missing, items)),
        }
    };
    for c in crate::check::coverage(&w) {
        let items = (c.missing.iter().map(|&i| ItemRef::local(i)))
            .chain(c.missing_external.iter().copied())
            .collect();
        put(Missing::of(&c), items);
    }
    let mut fields: BTreeMap<(usize, usize), Vec<ItemRef>> = BTreeMap::new();
    let p = ws.project();
    for (i, it) in p.items.iter().enumerate() {
        let Some(t) = p.model.items.iter().position(|t| t.name == it.item_type) else {
            continue;
        };
        for (k, f) in p.model.items[t].fields.iter().enumerate() {
            if f.required && crate::known_gaps::field_is_empty(&it.fields, &f.name) {
                fields.entry((t, k)).or_default().push(ItemRef::local(i));
            }
        }
    }
    for ((t, k), items) in fields {
        put(
            Missing::Field(p.model.items[t].fields[k].name.clone()),
            items,
        );
    }
    out
}

/// Add today's gaps of the rules and fields named, with the reason.
fn add(ws: &mut Workspace, args: &KnownGapsArgs, asked: &Asked) -> Result<KnownGapsResult> {
    let gaps = open(ws);
    let list = ws.project().model.known_gaps.clone();
    let on_list: HashSet<(usize, ItemRef)> = {
        let w = ws.snapshot().world();
        let accepted = crate::known_gaps::Accepted::new(&w);
        (gaps.iter().enumerate())
            .flat_map(|(n, (m, _))| accepted.without(m).into_keys().map(move |r| (n, r)))
            .collect()
    };
    if args.rules.is_empty() && args.fields.is_empty() {
        let mut there: Vec<String> = Vec::new();
        for (n, (m, items)) in gaps.iter().enumerate() {
            let left = items
                .iter()
                .filter(|r| !on_list.contains(&(n, **r)))
                .count();
            let flag = match m {
                Missing::Link { links, .. } => format!("--rule {}", links[0]),
                Missing::Field(f) => format!("--field {f}"),
            };
            if left > 0 {
                there.push(format!("`{flag}`: {left} without '{}'", m.words()));
            }
        }
        bail!(
            InvalidInput,
            "name what is accepted with --rule or --field; {}",
            match there.is_empty() {
                true => "there is no gap that is not known".to_string(),
                false => format!("gaps not known now: {}", there.join("; ")),
            }
        );
    }
    let reason = args.reason.as_deref().unwrap_or_default().trim();
    if reason.is_empty() || reason.contains(char::is_control) {
        bail!(
            InvalidInput,
            "say why these gaps are accepted, in one line: --reason TEXT"
        );
    }
    let chosen = Chosen::of(ws, &args.items)?;
    let w = ws.snapshot().world();
    let twice: HashSet<(usize, &str)> = (w.members.iter().enumerate())
        .filter_map(|(k, m)| Some((k, m.as_ref()?)))
        .flat_map(|(k, m)| {
            (m.graph.copies.iter()).map(move |&i| (k, m.project.items[i].id.as_str()))
        })
        .collect();
    let mut already = 0;
    let mut added: Vec<Added> = Vec::new();
    let mut known_gaps = Vec::new();
    for (n, (missing, items)) in gaps.iter().enumerate() {
        if !asked.has(missing) {
            continue;
        }
        let mut new = Vec::new();
        let mut shown = Vec::new();
        for &r in items.iter().filter(|r| chosen.has(**r)) {
            if on_list.contains(&(n, r)) {
                already += 1;
                continue;
            }
            let it = w.item(r);
            let place = format!("{}:{}", it.file, it.line);
            if it.id.is_empty() {
                bail!(
                    InvalidInput,
                    "the item at {place} has no id to list it by; `tyr check --fix` gives it one"
                );
            }
            if twice.contains(&(r.project, it.id.as_str())) {
                bail!(
                    InvalidInput,
                    "the item at {place} has the id of another item, so a list cannot name it; \
                     `tyr check` lists both"
                );
            }
            let project = (!r.is_local()).then(|| w.ids[r.project]).flatten();
            let listed = Listed {
                project: project.map(str::to_string),
                id: it.id.clone(),
                line: 0,
            };
            let s = ws.summary_ref(r);
            new.push((listed, s.key.clone().unwrap_or_default()));
            shown.push(s);
        }
        if !new.is_empty() {
            known_gaps.push(KnownGaps {
                missing: missing.words(),
                reason: reason.to_string(),
                count: shown.len(),
                items: shown,
            });
            added.push(Added {
                missing: missing.clone(),
                reason: reason.to_string(),
                items: new,
            });
        }
    }
    let model = ws.project().model.clone();
    if !added.is_empty() {
        let now = crate::known_gaps::add(&list, model.id.as_deref(), &added)?;
        if !args.check {
            ws.require_write("accept gaps")?;
            let was = crate::edit::Was::of(list.text.as_deref());
            let _change = crate::edit::change();
            crate::edit::write_known_gaps(&model, was, now.as_bytes())?;
        }
    }
    Ok(KnownGapsResult {
        file: FILE.to_string(),
        count: known_gaps.iter().map(|g| g.count).sum(),
        known_gaps,
        not_open: 0,
        already,
        added: true,
        check: args.check,
        notes: Vec::new(),
    })
}
