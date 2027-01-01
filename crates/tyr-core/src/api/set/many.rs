//! `set` of many items at once (ADR 0052): every value is checked for every item before a
//! file is written, each file is written once, and it is all or nothing. With `check` it
//! says what it would do and writes nothing.

use std::collections::HashMap;

use serde::Serialize;

use super::keys::{Changed, Outcome};
use super::names::KeyNames;
use super::{Batch, Planned, SetArgs, plan_fields};
use crate::api::Workspace;
use crate::api::chosen::{self, CodeCount, Findings};
use crate::api::still_decided::{self, StillDecided};
use crate::edit::FilesPlan;
use crate::graph::ItemRef;
use crate::{Result, bail, err};

/// How many different changes the answer lists, and how many items each names.
const GROUPS: usize = 50;
const NAMED: usize = 20;

/// The items whose field goes from one value to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ValueChange {
    /// The field.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    /// None: the field is removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
    /// How many items.
    pub count: usize,
    /// The first 20 of them, by key or short id as they were before the change.
    pub items: Vec<String>,
}

/// What `set` of several items, or of a query, changed or with `check` would change.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SetManyResult {
    /// How many items changed (with `checked`: would change).
    pub items: usize,
    /// How many files they are in.
    pub files: usize,
    /// How many items had the values already.
    pub unchanged: usize,
    /// How many obsolete items the query finds that were left out.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub obsolete: usize,
    /// Only looked at, as `check` asked: nothing was written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// The changes, those from and to the same values together, at most 50.
    pub changed: Vec<ValueChange>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub more: usize,
    /// How many reviewed links to the items turn suspect, those of the projects this
    /// model lists included.
    pub suspect: usize,
    /// When keys change: where the old ones are named. Links stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<KeyNames>,
    /// Items decided as before (`done:`), with another content now (`checked`: then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<StillDecided>,
    /// What `check --strict` now reports of the project that it did not before, counted by
    /// code; not known before the write (with `checked`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<CodeCount>,
    /// What the write before this one left when it was cut off (tyr killed, the computer off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What `set` with `args` would change, with `checked` set; the project stays as it is.
/// For a front end that shows a change of several items before it is made.
pub fn look(ws: &Workspace, args: &SetArgs) -> Result<SetManyResult> {
    let (mut out, change) = planned(ws, args)?;
    out.checked = true;
    if !change.rekeyed.is_empty() {
        let rewritten = ws.tried(|ws| change.write_keys(ws))?;
        out.names = Some(super::names::of(ws, &change.rekeyed).after(&rewritten, true));
    }
    Ok(out)
}

/// [`super::run`] of the items named, however many, or of a query.
pub fn run(ws: &mut Workspace, args: &SetArgs) -> Result<SetManyResult> {
    if args.check {
        return look(ws, args);
    }
    ws.require_write("change fields")?;
    let (mut out, change) = planned(ws, args)?;
    if out.items == 0 {
        return Ok(out);
    }
    if change.rekeyed.is_empty() {
        out.findings = write_all(ws, change.files)?;
        return Ok(out);
    }
    let before = Findings::now(ws)?;
    let names = super::names::of(ws, &change.rekeyed);
    let (rewritten, now) = ws.all_or_nothing(|ws| {
        let done = change.write_keys(ws).and_then(|rewritten| {
            change.write_rest(ws)?;
            Ok((rewritten, Findings::now(ws)?))
        });
        done.map_err(|e| crate::edit::nothing_changed("", e))
    })?;
    out.names = Some(names.after(&rewritten, false));
    out.findings = now.new_since(&before);
    Ok(out)
}

/// The changes a call makes.
struct Change {
    /// The files with all of them made, in memory.
    files: FilesPlan,
    plans: Vec<(usize, Vec<Planned>)>,
    /// The items whose key changes.
    rekeyed: Vec<Changed>,
}

impl Change {
    /// Write the keys, and with them what shows them.
    fn write_keys(&self, ws: &mut Workspace) -> Result<Outcome> {
        super::keys::write(ws, &self.rekeyed, |ws| self.write_fields(ws, true))
    }

    /// Write what [`Change::write_keys`] left.
    fn write_rest(&self, ws: &mut Workspace) -> Result<()> {
        self.write_fields(ws, false)?;
        ws.refresh_written()
    }

    /// Write the fields that make the keys, or the others.
    fn write_fields(&self, ws: &Workspace, keys: bool) -> Result<()> {
        let fields: HashMap<usize, &Vec<usize>> =
            (self.rekeyed.iter()).map(|c| (c.item, &c.fields)).collect();
        let of_key = |i: &usize, n: usize| fields.get(i).is_some_and(|f| f.contains(&n));
        let changes = (self.plans.iter())
            .map(|(i, plan)| {
                let these = (plan.iter().enumerate())
                    .filter(|(n, p)| p.changes() && of_key(i, *n) == keys)
                    .map(|(_, p)| p.edit());
                (*i, these.collect::<Vec<_>>())
            })
            .filter(|(_, c)| !c.is_empty())
            .collect();
        plan_all(ws, changes, self.plans.len())?.write(&ws.project().model)?;
        Ok(())
    }
}

/// What a call changes, and the files with the changes made in memory.
fn planned(ws: &Workspace, args: &SetArgs) -> Result<(SetManyResult, Change)> {
    if args.title.is_some()
        || args.text.is_some()
        || args.replace.is_some()
        || args.with.is_some()
        || !args.edits.is_empty()
    {
        bail!(
            InvalidInput,
            "a title or text is changed one item at a time; several items take fields only"
        );
    }
    if args.fields.is_empty() {
        bail!(InvalidInput, "give at least one name=value");
    }
    let chosen = chosen::chosen(
        ws,
        &args.items,
        args.query.as_deref(),
        &args.expected,
        "change",
    )?;
    let total = chosen.items.len() + chosen.refused.len();
    let mut refused = chosen.refused;
    let mut batch = Batch::default();
    let mut plans: Vec<(usize, Vec<Planned>)> = Vec::new();
    for &i in &chosen.items {
        match plan_fields(ws, i, &args.fields, &mut batch).and_then(one_line_only) {
            Ok(plan) => plans.push((i, plan)),
            Err(e) => {
                // Named by its place: a document, or an item without a key.
                refused.push((chosen::name(ws, i), e));
            }
        }
    }
    if !refused.is_empty() {
        return Err(chosen::in_the_way(total, refused));
    }
    plans.retain(|(_, plan)| plan.iter().any(Planned::changes));
    let mut changed: Vec<ValueChange> = Vec::new();
    let mut place: HashMap<(&str, &Option<String>, &Option<String>), usize> = HashMap::new();
    let mut more = 0;
    // Field by field, in the order given.
    let names = plans.iter().flat_map(|(_, p)| p.iter().map(|p| &p.name));
    let mut fields: Vec<&String> = Vec::new();
    for n in names {
        if !fields.contains(&n) {
            fields.push(n);
        }
    }
    for field in fields {
        for (i, plan) in &plans {
            for p in plan.iter().filter(|p| p.name == *field && p.changes()) {
                let at = *place.entry((&p.name, &p.old, &p.value)).or_insert_with(|| {
                    if changed.len() < GROUPS {
                        changed.push(ValueChange {
                            name: p.name.clone(),
                            old: p.old.clone(),
                            new: p.value.clone(),
                            count: 0,
                            items: Vec::new(),
                        });
                        changed.len() - 1
                    } else {
                        more += 1;
                        usize::MAX
                    }
                });
                if let Some(c) = changed.get_mut(at) {
                    c.count += 1;
                    if c.items.len() < NAMED {
                        c.items.push(chosen::name(ws, *i));
                    }
                }
            }
        }
    }
    let files: std::collections::HashSet<_> =
        (plans.iter()).map(|(i, _)| &ws.item(*i).path).collect();
    let out = SetManyResult {
        note: None,
        items: plans.len(),
        files: files.len(),
        unchanged: chosen.items.len() - plans.len(),
        obsolete: chosen.obsolete,
        checked: args.check,
        changed,
        more,
        suspect: plans.iter().map(|(i, p)| turning_suspect(ws, *i, p)).sum(),
        names: None,
        still: None,
        findings: Vec::new(),
    };
    // Every field given, also one that has its value already: it is decided by this call.
    let given: Vec<(usize, Vec<_>)> = (plans.iter())
        .map(|(i, plan)| (*i, plan.iter().map(Planned::edit).collect()))
        .collect();
    let given = given.iter().map(|(i, changes)| (*i, changes.as_slice()));
    let out = SetManyResult {
        still: still_decided::by_changes(ws, given),
        ..out
    };
    // Tried in memory, for `check` too: it refuses what the write would.
    let changes = (plans.iter())
        .map(|(i, plan)| {
            let changes = plan.iter().filter(|p| p.changes()).map(Planned::edit);
            (*i, changes.collect())
        })
        .collect();
    let files = plan_all(ws, changes, total)?;
    let rekeyed = super::keys::changed(ws, plans.iter().map(|(i, p)| (*i, p.as_slice())));
    let change = Change {
        files,
        plans,
        rekeyed,
    };
    Ok((out, change))
}

/// The files with the `changes` of each item made in memory; refused when one of the
/// `total` items cannot take its own, with every such item named.
pub(crate) fn plan_all(
    ws: &Workspace,
    changes: Vec<(usize, Vec<crate::edit::Change>)>,
    total: usize,
) -> Result<FilesPlan> {
    let items: Vec<usize> = changes.iter().map(|(i, _)| *i).collect();
    let changes = (changes.into_iter())
        .map(|(i, changes)| {
            let it = ws.item(i);
            let id = it.id.clone();
            (it.path.clone(), crate::edit::ItemChanges { id, changes })
        })
        .collect();
    let mut files = crate::edit::plan_files(&ws.project().model, changes);
    if files.refused.is_empty() {
        return Ok(files);
    }
    let refused = (files.refused.drain(..))
        .map(|(n, e)| (chosen::name(ws, items[n]), e))
        .collect();
    Err(chosen::in_the_way(total, refused))
}

/// Write `files`, all or nothing, read them again, and say what the check reports that it
/// did not before.
pub(crate) fn write_all(ws: &mut Workspace, files: FilesPlan) -> Result<Vec<CodeCount>> {
    let before = Findings::now(ws)?;
    let now = ws.together(|ws| {
        files.write(&ws.project().model)?;
        crate::edit::written();
        ws.refresh_written()?;
        Findings::now(ws)
    })?;
    Ok(now.new_since(&before))
}

fn one_line_only(plan: Vec<Planned>) -> Result<Vec<Planned>> {
    match plan.iter().find(|p| p.long.is_some()) {
        Some(p) => Err(err!(
            InvalidInput,
            "field '{}' may hold several lines, and is changed one item at a time",
            p.name
        )),
        None => Ok(plan),
    }
}

/// How many links to item `i` that are reviewed and current turn suspect once `plan` is
/// written: those of this project and of the others loaded with it.
pub(super) fn turning_suspect(ws: &Workspace, i: usize, plan: &[Planned]) -> usize {
    suspect_when(ws, i, || {
        let mut it = ws.item(i).clone();
        for p in plan {
            it.raw_fields.retain(|f| f.name != p.name);
            match &p.typed {
                Some(v) => it.fields.insert(p.name.clone(), v.clone()),
                None => it.fields.remove(&p.name),
            };
        }
        it
    })
}

/// How many links to item `i` that are reviewed and current are suspect once it is what
/// `after` gives, asked only when there is such a link.
pub(super) fn suspect_when(
    ws: &Workspace,
    i: usize,
    after: impl Fn() -> crate::scan::Item,
) -> usize {
    let w = ws.snapshot().world();
    let me = ItemRef::local(i);
    let mut now: Option<crate::scan::Item> = None;
    let mut seen = std::collections::HashSet::new();
    let mut n = 0;
    for e in w.edges(me).iter().filter(|e| !e.outgoing) {
        if !seen.insert((e.source, e.link)) || w.item(e.source).obsolete {
            continue;
        }
        let Some(source) = w.member(e.source.project) else {
            continue;
        };
        let link = w.link(e);
        let model = &ws.project().model;
        let state = |it: &crate::scan::Item| {
            crate::review::link_review(&source.project.model, link, it, model)
        };
        if state(ws.item(i)) != Some(crate::review::LinkReview::Current)
            || crate::review::not_reviewable(source.project, w.item(e.source), link, ws.item(i))
                .is_some()
        {
            continue;
        }
        let now = now.get_or_insert_with(&after);
        n += usize::from(state(now) == Some(crate::review::LinkReview::Suspect));
    }
    n
}
