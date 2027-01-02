//! `tyr report --base`: what a change introduced and closed (ADR 0041). The base version
//! comes from [`crate::api::version::at`]; findings are matched without places, coverage gaps
//! per rule, reviews by the fingerprints a change wrote, and external projects whose
//! version moved are listed with what here must answer their changes.

use std::collections::HashMap;

use super::closed::{Fates, Gone, fates, key, not_repaired, same_rule};
use super::decided::{Found, decided_then};
use super::why::{Reviews, reviews};
use super::*;
use crate::api::diff::{LinkChange, Selection, doc_field_diffs};
use crate::api::history::{Given, pair};
use crate::api::version;

/// How many of the reviews that stand though their item changed the verdict names.
const FIRST_KEPT: usize = 3;

/// A finding's identity across two versions: its code, its item (by id, else its name as
/// given) or its file, and its message without places (`FILE:LINE` and `line N`). Of a
/// missing incoming link, not what the message adds of other projects (a link there that does
/// not count, a project not available): the link is missing in both versions.
fn finding_key(ws: &Workspace, d: &Diagnostic) -> (String, String, String) {
    let item = match &d.item {
        Some(name) => match ws.graph().first_with_id(&ws.project().items, name) {
            Some(i) => ws.item(i).id.clone(),
            None => name.clone(),
        },
        None => format!("file {}", d.file),
    };
    let message = match d.code {
        // An item here: that of another project's starts with its key.
        crate::diagnostic::Code::MissingIncomingLink if d.message.starts_with("needs ") => {
            d.message.split("; ").next().unwrap_or_default()
        }
        crate::diagnostic::Code::BrokenLink => crate::check::without_the_advice(&d.message),
        _ => crate::check::without_the_copy(&d.message),
    };
    (d.code.as_str().to_string(), item, without_places(message))
}

/// `message` with its places taken out: `FILE:LINE[:COL]`, `line N` and a link's line
/// anchor (`#L4`, `#L4-L9`).
pub fn without_places(message: &str) -> String {
    type Patterns = (regex::Regex, regex::Regex, regex::Regex);
    static PLACE: std::sync::OnceLock<Patterns> = std::sync::OnceLock::new();
    let (file_line, line, anchor) = PLACE.get_or_init(|| {
        (
            regex::Regex::new(r"[^\s'`()\[\]]+:\d+(:\d+)?\b").expect("a valid pattern"),
            regex::Regex::new(r"\blines? \d+(-\d+)?").expect("a valid pattern"),
            regex::Regex::new(r"#L\d+(-L?\d+)?\b").expect("a valid pattern"),
        )
    });
    let m = file_line.replace_all(message, "FILE:LINE");
    let m = anchor.replace_all(&m, "#LN");
    line.replace_all(&m, "line N").into_owned()
}

/// The findings of `head` not in `base` and those of `base` not in `head`, and how many
/// both have, each matched by [`finding_key`] as often as it occurs.
fn findings_delta(
    head_ws: &Workspace,
    head: &[Diagnostic],
    base_ws: &Workspace,
    base: &[Diagnostic],
) -> (Vec<Diagnostic>, Vec<Diagnostic>, usize) {
    let mut left: HashMap<(String, String, String), usize> = HashMap::new();
    for d in base {
        *left.entry(finding_key(base_ws, d)).or_default() += 1;
    }
    let mut introduced = Vec::new();
    let mut unchanged = 0;
    let mut matched: HashMap<(String, String, String), usize> = HashMap::new();
    for d in head {
        let k = finding_key(head_ws, d);
        match left.get_mut(&k) {
            Some(n) if *n > 0 => {
                *n -= 1;
                unchanged += 1;
                *matched.entry(k).or_default() += 1;
            }
            _ => introduced.push(d.clone()),
        }
    }
    let mut closed = Vec::new();
    for d in base {
        let k = finding_key(base_ws, d);
        match matched.get_mut(&k) {
            Some(n) if *n > 0 => *n -= 1,
            _ => closed.push(d.clone()),
        }
    }
    (introduced, closed, unchanged)
}

/// Take out of `closed`, the findings of the base that the head does not have, those whose gap
/// the head accepts (ADR 0065): the link or field is still missing. A gap whose rule the change
/// worded anew is found by its item and code.
fn accepted_now(
    head_ws: &Workspace,
    base_ws: &Workspace,
    closed: &mut Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    use crate::api::check::known_as_findings;
    type Key = (String, String, String);
    let keys = |ws: &Workspace| -> Vec<Key> {
        (known_as_findings(ws).iter())
            .map(|d| finding_key(ws, d))
            .collect()
    };
    let mut known = keys(head_ws);
    if known.is_empty() || closed.is_empty() {
        return Vec::new();
    }
    let before: std::collections::HashSet<Key> = keys(base_ws).into_iter().collect();
    known.retain(|k| !before.contains(k));
    let mut exact: std::collections::HashSet<Key> = known.into_iter().collect();
    let mut rest: Vec<(usize, (String, String))> = Vec::new();
    let mut taken = vec![false; closed.len()];
    for (n, d) in closed.iter().enumerate() {
        let k = finding_key(base_ws, d);
        match exact.remove(&k) {
            true => taken[n] = true,
            false => rest.push((n, (k.0, k.1))),
        }
    }
    let mut like: HashMap<(String, String), usize> = HashMap::new();
    for (code, item, _) in exact {
        *like.entry((code, item)).or_default() += 1;
    }
    for (n, k) in rest {
        if let Some(left) = like.get_mut(&k).filter(|left| **left > 0) {
            *left -= 1;
            taken[n] = true;
        }
    }
    let mut accepted = Vec::new();
    let mut at = 0;
    closed.retain(|d| {
        at += 1;
        if taken[at - 1] {
            accepted.push(d.clone());
        }
        !taken[at - 1]
    });
    accepted
}

fn version_info(rev: &str, commit: Option<String>, at: &version::At) -> VersionInfo {
    VersionInfo {
        rev: rev.to_string(),
        commit,
        model: at.model.as_ref().ok().cloned(),
        externals: (at.externals.iter().filter(|e| e.rests))
            .map(|e| ExternalVersion {
                id: e.id.clone(),
                commit: e.commit.clone(),
                version: e.version.clone(),
            })
            .collect(),
    }
}

/// The version a change report is of, where it is not the working tree, read as the base is.
pub(super) struct Head {
    /// The workspace, its snapshot that version.
    pub(super) ws: Workspace,
    info: VersionInfo,
    externals: Vec<version::ExternalAt>,
    notes: Vec<String>,
}

impl Head {
    pub(super) fn read(ws: &Workspace, rev: &str) -> Result<Head> {
        let vcs = ws.vcs()?;
        let commit = vcs.show(rev)?.commit.id;
        let mut at = version::at(ws, &*vcs, rev, false)?;
        let mut notes = std::mem::take(&mut at.notes);
        let info = version_info(rev, Some(commit.clone()), &at);
        let externals = std::mem::take(&mut at.externals);
        let ws = at.workspace(ws, &*vcs, rev)?;
        notes.extend(version::templates_since(
            &ws.project().model,
            &*vcs,
            &commit,
            rev,
        ));
        Ok(Head {
            ws,
            info,
            externals,
            notes,
        })
    }

    /// The stamp of a checkout of it: nothing of the working tree is in the report.
    pub(super) fn stamp(&self) -> Result<crate::api::stamp::Stamp> {
        let of = |id: &str| {
            let e = self.externals.iter().find(|e| e.id == id)?;
            Some((e.commit.as_deref(), e.unknown.as_deref()))
        };
        let commit = self.info.commit.as_deref().unwrap_or_default();
        version::stamp_there(&self.ws, &BTreeSet::new(), (&self.info.rev, commit), &of)
    }
}

/// An item's text change as the report gives it: the word diff, or above `limit` changed
/// words only their counts and the `tyr diff` command that shows it.
fn text_change(
    old: &str,
    new: &str,
    item: &ItemSummary,
    base_rev: &str,
    args: &ReportArgs,
    limit: usize,
) -> TextChange {
    let words = crate::diff::words(old, new);
    let count = |op| {
        (words.iter())
            .filter(|w| w.op == op)
            .map(|w| w.text.split_whitespace().count())
            .sum::<usize>()
    };
    let (removed, added) = (
        count(crate::diff::Op::Delete),
        count(crate::diff::Op::Insert),
    );
    // By its id up to a version: its key there may be another item's now.
    let own = match &args.head {
        Some(_) => item.id.clone(),
        None => item.name(),
    };
    let name = match &item.project {
        Some(p) => format!("{p}:{own}"),
        None => own,
    };
    let word = crate::api::name_word;
    let mut command = crate::words!("tyr diff {} --base {}", word(&name), word(base_rev));
    if let Some(h) = &args.head {
        command = crate::words!("{} --head {}", command, word(h));
    }
    let whole = removed + added <= limit;
    TextChange {
        removed,
        added,
        words: match whole {
            true => (words.into_iter())
                .map(|w| Words {
                    op: w.op,
                    text: w.text,
                    within: w.within,
                })
                .collect(),
            false => Vec::new(),
        },
        command: (!whole).then_some(command),
        texts: (whole
            && [old, new]
                .iter()
                .any(|t| t.contains("```") || t.contains("~~~")))
        .then(|| (old.to_string(), new.to_string())),
    }
}

/// `head`: the version that `args` names, `ws` the project as it is now.
pub(super) fn change(
    ws: &Workspace,
    head: Option<Head>,
    args: &ReportArgs,
    scope: &Scope,
    size: Size,
    wants: &dyn Fn(Section) -> bool,
    r: &mut ReportResult,
) -> Result<()> {
    let base_rev = args.base.as_deref().expect("a change report has a base");
    let vcs = ws.vcs()?;
    let base_commit = vcs.show(base_rev)?.commit.id;
    let base_at = match &head {
        Some(h) => version::before(ws, &*vcs, base_rev, &h.ws)?,
        None => version::at(ws, &*vcs, base_rev, true)?,
    };
    r.notes.extend(base_at.notes.iter().cloned());
    if let (Some(_), Some(snap)) = (&head, &base_at.snapshot) {
        let model = &snap.project.model;
        let templates = version::templates_since(model, &*vcs, &base_commit, base_rev);
        r.notes.extend(templates);
    }
    r.base = Some(version_info(base_rev, Some(base_commit), &base_at));
    // The projects read as they are now in place of what they were in one of the versions.
    let taken_as_now = |externals: &[version::ExternalAt]| -> Vec<String> {
        (externals.iter().filter(|e| e.unknown.is_some()))
            .map(|e| e.id.clone())
            .collect()
    };
    let mut unknown: BTreeSet<String> = taken_as_now(&base_at.externals).into_iter().collect();
    // The changed version: the working tree, or a revision read as the base is.
    let mut head_ws = ws.clone();
    match head {
        Some(at) => {
            let h = &at.info.rev;
            for n in &at.notes {
                // What the base's notes say too is said once, of both.
                let of = n.strip_suffix(h.as_str());
                let same =
                    (r.notes.iter_mut()).find(|m| of.is_some() && m.strip_suffix(base_rev) == of);
                match same {
                    Some(m) if h.as_str() != base_rev => m.push_str(&format!(" and {h}")),
                    Some(_) => {}
                    None => r.notes.push(n.clone()),
                }
            }
            unknown.extend(taken_as_now(&at.externals));
            (r.head, head_ws) = (Some(at.info), at.ws);
        }
        None => {
            r.head = Some(VersionInfo {
                rev: "working tree".to_string(),
                commit: r.manifest.vcs.as_ref().and_then(|v| v.commit.clone()),
                model: Some(r.manifest.model.clone()),
                externals: (r.manifest.externals.iter())
                    .map(|e| ExternalVersion {
                        id: e.id.clone(),
                        commit: e.vcs.as_ref().and_then(|v| v.commit.clone()),
                        version: e.version.clone(),
                    })
                    .collect(),
            });
        }
    }
    r.project = project_name(&head_ws);
    let base_ws = base_at.snapshot.map(|snap| {
        // With the head's files, which the paths are of.
        let mut w = head_ws.clone();
        w.snapshot = std::sync::Arc::new(snap);
        w
    });
    if base_ws.is_none() {
        r.notes.push(format!(
            "findings, gaps, suspect links and reviews are not compared: the model at {base_rev} does not load ({})",
            (base_at.model.as_ref().err())
                .map_or(String::new(), |e| crate::model::shared::without_hint(e))
        ));
    }
    let head = state(&head_ws, args)?;
    let base = base_ws.as_ref().map(|w| state(w, args)).transpose()?;
    // What such a project covered at the base can't be told from what it never did.
    let away: BTreeSet<&str> = (base.iter().flat_map(|b| &b.rules))
        .flat_map(|r| r.may_be_in.iter().map(String::as_str))
        .collect();
    for p in away {
        r.notes.push(format!(
            "whether links in project '{p}' covered items at {base_rev} is not known (it is not \
             available): a missing link given as unchanged may be new"
        ));
    }

    // The model.
    let base_model = model_at(&*vcs, &ws.project().model, base_rev)?;
    let model_changes = model_changes(
        &head_ws,
        &*vcs,
        &ws.project().model,
        base_rev,
        args.head.as_deref(),
        &base_model,
    )?;

    // The verdict names some files with `summary` too, as it names reviews kept.
    let names = size.files().max(NAMED);
    // Changed items, as `diff` gives them, with the word diffs.
    let given = Given {
        before: base_ws.as_ref().map(|w| &**w.snapshot()),
        now: Some(&**head_ws.snapshot()),
    };
    let d = crate::api::diff::diff_given(
        ws,
        &DiffArgs {
            base: args.base.clone(),
            head: args.head.clone(),
            paths: args.paths.clone(),
            context: Some(0),
            test_code: test_types(&head_ws),
            outside: Some((names, model_changes.files.clone())),
            ..Default::default()
        },
        &head_ws,
        given,
    )?;
    let versions: Vec<_> = (std::iter::once(&head_ws).chain(&base_ws))
        .map(|w| w.project())
        .collect();
    r.shared_names = shared_names(&versions, &d.items);
    let limit = args.diff_limit.unwrap_or(DIFF_LIMIT);
    let reviewed = d.items.iter().filter(|i| only_reviewed(i)).count();
    let reviews_removed = (d.items.iter().flat_map(|i| &i.links))
        .filter(|l| l.change == crate::api::diff::LinkChange::Unreviewed)
        .count();
    let mut changed: Vec<ChangedItem> = (d.items.iter())
        .filter_map(|i| {
            let change = change_of(i)?;
            if only_reviewed(i) {
                return None;
            }
            let text = (i.text.as_ref())
                .map(|t| text_change(&t.old, &t.new, &i.item, base_rev, args, limit));
            Some(ChangedItem {
                change,
                became: i.became,
                item: i.item.clone(),
                moved: i.moved.clone(),
                formatting_only: i.formatting_only,
                prose: i.prose.clone(),
                fields: i.fields.clone(),
                derived: i.derived.clone(),
                links: (i.links.iter())
                    .filter(|l| l.change != LinkChange::Reviewed)
                    .cloned()
                    .collect(),
                text,
            })
        })
        .collect();
    // Items that entered or left the scan with none of their files changed (an ignore
    // file or the model's file types did): `diff` compares the changed files only.
    if let Some(bw) = &base_ws {
        let listed: std::collections::HashSet<String> =
            changed.iter().map(|c| c.item.id.clone()).collect();
        let ids = |w: &Workspace| -> std::collections::HashSet<String> {
            (w.project().items.iter())
                .filter(|it| !it.id.is_empty() && scope.contains(&it.file))
                .map(|it| it.id.clone())
                .collect()
        };
        let (in_head, in_base) = (ids(&head_ws), ids(bw));
        for (w, change, here, there) in [
            (&head_ws, Change::Added, &in_head, &in_base),
            (bw, Change::Removed, &in_base, &in_head),
        ] {
            for (i, it) in w.project().items.iter().enumerate() {
                if !here.contains(&it.id) || there.contains(&it.id) || listed.contains(&it.id) {
                    continue;
                }
                let item = w.summary(i);
                let (old, new) = match change {
                    Change::Added => ("", it.data.as_str()),
                    _ => (it.data.as_str(), ""),
                };
                let text = (!it.data.trim().is_empty())
                    .then(|| text_change(old, new, &item, base_rev, args, limit));
                changed.push(ChangedItem {
                    change,
                    became: None,
                    item,
                    moved: None,
                    formatting_only: false,
                    prose: None,
                    fields: Vec::new(),
                    derived: None,
                    links: Vec::new(),
                    text,
                });
            }
        }
        // Documents with fields of their own likewise.
        let documents: std::collections::HashSet<String> = (changed.iter())
            .filter(|c| c.item.item_type == crate::model::DOC_TYPE && c.item.project.is_none())
            .flat_map(|c| [Some(&c.item.file), c.moved.as_ref().map(|m| &m.from)])
            .flatten()
            .cloned()
            .collect();
        for (w, other, change) in [
            (&head_ws, bw, Change::Added),
            (bw, &head_ws, Change::Removed),
        ] {
            let there = other.project();
            for d in &w.project().docs {
                if d.raw_fields.is_empty()
                    || head_ws.project().model.documents.fields.is_empty()
                    || !scope.contains(&d.key)
                    || there.doc(&d.key).is_some()
                    || documents.contains(&d.key)
                {
                    continue;
                }
                let (old, new) = match change {
                    Change::Added => (&[][..], d.raw_fields.as_slice()),
                    _ => (d.raw_fields.as_slice(), &[][..]),
                };
                let all = Selection {
                    only: &[],
                    fields: &[],
                };
                changed.push(ChangedItem {
                    change,
                    became: None,
                    item: crate::api::list::summary_of(d, None),
                    moved: None,
                    formatting_only: false,
                    prose: None,
                    fields: doc_field_diffs(&w.project().model.documents, old, new, &all),
                    derived: None,
                    links: Vec::new(),
                    text: None,
                });
            }
        }
    }
    changed.sort_by_key(|c| order(c.change, c.became));
    let impact = crate::api::history::impact_given(
        ws,
        &ImpactArgs {
            base: args.base.clone(),
            head: args.head.clone(),
            paths: args.paths.clone(),
        },
        &head_ws,
    )?;

    // Links suspect at the head and not at the base.
    let open_at = |s: Option<&State>| -> HashMap<LinkId, String> {
        (s.and_then(|s| s.links.as_ref()).into_iter().flatten())
            .map(|(id, l)| (id.clone(), l.state.clone()))
            .collect()
    };
    let base_open = open_at(base.as_ref());
    // Without the base (its model does not load), nothing is compared: no link is called
    // made suspect and no review done.
    let made_suspect: Vec<OpenLink> = (head.links.iter().flatten())
        .filter(|_| base.is_some())
        .filter(|(id, l)| {
            l.state == "suspect" && base_open.get(id).map(String::as_str) != Some("suspect")
        })
        .map(|(_, l)| l.clone())
        .collect();
    let Reviews {
        done: reviews,
        kept: reviews_kept,
    } = match &base_ws {
        Some(b) => reviews(&head_ws, b, &base_open, &unknown, scope),
        None => Reviews::default(),
    };

    let decided = (base_ws.as_ref()).map_or_else(Found::default, |b| {
        decided_then(&head_ws, b, base_rev, scope)
    });
    r.notes.extend(decided.notes);

    // Findings and gaps.
    let (introduced, mut closed, unchanged) = match (&base, &base_ws) {
        (Some(b), Some(bw)) => findings_delta(&head_ws, &head.findings, bw, &b.findings),
        _ => (Vec::new(), Vec::new(), 0),
    };
    let accepted = match &base_ws {
        Some(bw) => accepted_now(&head_ws, bw, &mut closed),
        None => Vec::new(),
    };
    // Closed means repaired: what nobody asks for any longer is told apart.
    let fates = match (&base, &base_ws) {
        (Some(b), Some(bw)) => fates((bw, &b.rules), (&head_ws, &head.rules), scope),
        _ => Vec::new(),
    };
    let not_asked = match (&base, &base_ws) {
        (Some(b), Some(bw)) => not_repaired(
            (bw, &b.rules),
            (&head_ws, &head.findings),
            &fates,
            &mut closed,
        ),
        _ => Vec::new(),
    };
    let mut away: BTreeMap<&str, BTreeSet<&String>> = BTreeMap::new();
    for (k, f) in fates.iter().flatten() {
        if let Gone::Unknown(p) = f {
            away.entry(p).or_default().insert(k);
        }
    }
    for (p, items) in &away {
        r.notes.push(format!(
            "whether items of project '{p}' that lacked a link at {base_rev} ({}) have it now is \
             not known (it is not available): none is given as closed",
            items.len()
        ));
    }
    let excepts = head.rules.iter().any(|r| !r.not_needed.is_empty());
    let (gaps, needed) = match (&base, &base_ws) {
        (Some(b), Some(bw)) => {
            let (then, now) = match excepts {
                true => (asked(bw, &args.paths)?, asked(&head_ws, &args.paths)?),
                false => (Vec::new(), Vec::new()),
            };
            gap_changes(&b.rules, &head.rules, (&then, &now), &fates, size)
        }
        _ => (Vec::new(), HashMap::new()),
    };
    let gaps_count = |f: fn(&GapChange) -> usize| gaps.iter().map(f).sum::<usize>();

    // Inputs: the externals whose version moved.
    let inputs = inputs(&head_ws, base_ws.as_ref(), r, &needed, &made_suspect, size);
    let unknown =
        (base_ws.as_ref()).map_or_else(Vec::new, |b| unknown_inputs(&head_ws, b, r, &inputs, args));

    // Notes of `diff` and `impact` about externals the inputs compare themselves, or whose
    // own note says already that they are taken as they are now.
    let ids = head_ws.snapshot().externals.iter().map(|e| &e.id);
    let moved: Vec<String> = ids
        .map(|id| (id, format!("project '{id}':")))
        .filter(|(id, lead)| {
            inputs.iter().any(|i| i.id == **id) || r.notes.iter().any(|n| n.starts_with(lead))
        })
        .map(|(_, lead)| lead)
        .collect();
    for n in d.notes.iter().chain(&impact.notes) {
        if !moved.iter().any(|m| n.starts_with(m.as_str())) && !r.notes.contains(n) {
            r.notes.push(n.clone());
        }
    }
    crate::model::shared::said_once(&mut r.notes);

    if wants(Section::Verdict) {
        let mut v = verdict(&head);
        v.change = Some(ChangeVerdict {
            compared: base.is_some(),
            findings_introduced: introduced.len(),
            findings_closed: closed.len(),
            findings_accepted: accepted.len(),
            findings_no_longer_asked: not_asked.len(),
            gaps_introduced: gaps_count(|g| g.introduced.count),
            gaps_closed: gaps_count(|g| g.closed.count),
            gaps_accepted: gaps_count(|g| g.now_known.iter().map(|k| k.items.count).sum()),
            gaps_no_longer_asked: gaps_count(|g| g.no_longer_asked.count),
            made_suspect: made_suspect.len(),
            reviews_done: reviews.len(),
            reviews_after: (reviews.iter()).fold(BTreeMap::new(), |mut all, r| {
                *all.entry(r.after).or_default() += 1;
                all
            }),
            reviews_removed,
            reviews_kept: reviews_kept.len(),
            decided: decided.counts,
            first_kept: (reviews_kept.iter().take(FIRST_KEPT))
                .map(ReviewKept::words)
                .collect(),
            only_reviewed: reviewed,
            outside: (d.outside.as_ref()).map(|o| o.cut(NAMED)),
            model_changed: model_changes.changed,
            model_what: model_changes.what,
            inputs_changed: !inputs.is_empty(),
            inputs_unknown: unknown.iter().map(|(id, _)| id.clone()).collect(),
        });
        r.verdict = Some(v);
    }
    if wants(Section::Changed) {
        r.changed = Some(Rows::new(changed, size));
        r.decided_changed = (!decided.changed.is_empty()).then(|| Rows::new(decided.changed, size));
        r.test_code_changed = test_code_changed(&d, size);
        r.only_reviewed = reviewed;
        r.outside = d.outside.as_ref().map(|o| o.cut(size.files()));
    }
    if wants(Section::Impact) {
        r.impact = Some(Impact {
            affected: Rows::new(affected(&impact.affected), size),
            also_changed: impact.also_changed,
            upstream: upstream(&impact, size),
            made_suspect: Rows::new(made_suspect, size),
        });
    }
    if wants(Section::Findings) {
        r.findings = Some(Findings {
            introduced: Rows::new(introduced, size),
            closed: Rows::new(closed, size),
            accepted: Rows::new(accepted, size),
            no_longer_asked: Rows::new(not_asked, size),
            unchanged,
        });
    }
    if wants(Section::Gaps) {
        r.gaps = Some(gaps);
    }
    if wants(Section::Reviews) {
        r.reviews = Some(Rows::new(reviews, size));
        r.reviews_kept = (!reviews_kept.is_empty()).then(|| Rows::new(reviews_kept, size));
    }
    if wants(Section::Model) {
        r.model = Some(model_changes);
    }
    if wants(Section::Inputs) {
        r.inputs = Some(inputs);
        r.inputs_unknown = unknown;
    }
    Ok(())
}

/// Whom a coverage rule asks for its link, each as `PROJECT:ID`.
struct Asked {
    needing: BTreeSet<String>,
    /// The items its exceptions excuse.
    excepted: BTreeMap<String, Named>,
}

/// [`Asked`] for each coverage rule, in the order of the state's `rules`.
fn asked(ws: &Workspace, paths: &[String]) -> Result<Vec<Asked>> {
    let scope = Scope::resolve(ws, paths)?;
    let p = ws.project();
    let keep = |i: usize| scope.contains(&p.items[i].file);
    let world = ws.snapshot().world();
    let key = |r: ItemRef| {
        let s = ws.summary_ref(r);
        format!("{}:{}", s.project.as_deref().unwrap_or(""), s.id)
    };
    Ok(
        (crate::check::coverage_with(&world, &keep, scope.is_all(), true).iter())
            .map(|c| Asked {
                needing: (c.missing.iter().chain(&c.unchecked))
                    .map(|&i| ItemRef::local(i))
                    .chain(c.missing_external.iter().copied())
                    .chain(c.covering.iter().map(|(r, _)| *r))
                    .map(key)
                    .collect(),
                excepted: (c.not_needed.iter())
                    .flat_map(|n| n.subjects.iter())
                    .map(|&r| (key(r), named(ws, r)))
                    .collect(),
            })
            .collect(),
    )
}

/// Per rule (matched by its words), the items uncovered at the head and not at the base,
/// and the reverse, and those the head excepts from it (`asked`: at the base and at the
/// head, empty when the head has no exceptions), and those that are known gaps since, and
/// those nothing asks the link of any longer (`fates`, per rule of the base); only rules
/// whose numbers or items changed. Also, by item id, the
/// sentences of the rules each item introduced is uncovered by.
fn gap_changes(
    base: &[RuleCoverage],
    head: &[RuleCoverage],
    asked: (&[Asked], &[Asked]),
    fates: &Fates,
    size: Size,
) -> (Vec<GapChange>, HashMap<String, Vec<String>>) {
    let ids = |c: &RuleCoverage| -> BTreeMap<String, Named> {
        (c.uncovered.iter())
            .map(|s| (key(s), named_summary(s)))
            .collect()
    };
    let mut out = Vec::new();
    let mut needed: HashMap<String, Vec<String>> = HashMap::new();
    // Of the gaps `gone` from the base's rule `b`, those closed and those not asked for.
    let told = |b: usize, gone: &[(&String, &Named)]| -> (Vec<Named>, Vec<NotAsked>) {
        let (mut closed, mut not_asked) = (Vec::new(), Vec::new());
        for (k, n) in gone {
            match fates[b].get(*k) {
                Some(Gone::Closed) | None => closed.push((*n).clone()),
                Some(Gone::NotAsked(reason)) => not_asked.push(NotAsked {
                    item: (*n).clone(),
                    reason: reason.clone(),
                }),
                Some(Gone::Unknown(_)) => {}
            }
        }
        not_asked.sort_by(|a, b| a.item.cmp(&b.item));
        (sorted(closed), not_asked)
    };
    let mut seen = BTreeSet::new();
    for h in head {
        let nth = same_rule(base, head, h);
        let b = nth.map(|n| &base[n]);
        if let Some(b) = b {
            seen.insert(b.rule.clone());
        }
        let (hi, bi) = (ids(h), b.map(ids).unwrap_or_default());
        let introduced: Vec<Named> = (hi.iter())
            .filter(|(k, _)| !bi.contains_key(*k))
            .map(|(_, n)| n.clone())
            .collect();
        // Items the head no longer asks for the link: not a gap closed by one.
        let at =
            |list: &[RuleCoverage], r: &RuleCoverage| list.iter().position(|x| std::ptr::eq(x, r));
        let excused = at(head, h).and_then(|k| asked.1.get(k));
        let before_that = b.and_then(|b| at(base, b)).and_then(|k| asked.0.get(k));
        let now_excepted: BTreeMap<&String, &Named> = match (excused, before_that) {
            (Some(now), Some(then)) => (now.excepted.iter())
                .filter(|(k, _)| then.needing.contains(*k))
                .collect(),
            _ => BTreeMap::new(),
        };
        // A link from a test that isn't there closes none.
        let gone: BTreeSet<String> = h.test_gone_items.iter().map(key).collect();
        let still = |k: &String| hi.contains_key(k) || gone.contains(k);
        let gone: Vec<(&String, &Named)> = (bi.iter())
            .filter(|(k, _)| !still(k) && !now_excepted.contains_key(*k))
            .collect();
        let (closed, not_asked) = nth.map_or_else(Default::default, |n| told(n, &gone));
        // Accepted since: still without the link.
        let known_then: BTreeSet<String> = (b.into_iter().flat_map(|b| &b.known_gaps))
            .flat_map(|g| g.items.iter().map(key))
            .collect();
        let now_known: Vec<KnownItems> = (h.known_gaps.iter())
            .map(|g| {
                let items = (g.items.iter()).filter(|s| !known_then.contains(&key(s)));
                KnownItems {
                    reason: g.reason.clone(),
                    items: Rows::new(sorted(items.map(named_summary).collect()), size),
                }
            })
            .filter(|k| !k.items.is_empty())
            .collect();
        let known = [b.map_or(0, RuleCoverage::known), h.known()];
        let before = b.map(|b| [b.covered, b.total]);
        let after = Some([h.covered, h.total]);
        if introduced.is_empty()
            && closed.is_empty()
            && not_asked.is_empty()
            && now_excepted.is_empty()
            && now_known.is_empty()
            && known[0] == known[1]
            && before == after
        {
            continue;
        }
        for n in &introduced {
            needed
                .entry(n.id.clone())
                .or_default()
                .push(h.sentence.clone());
        }
        out.push(GapChange {
            rule: h.rule.clone(),
            sentence: h.sentence.clone(),
            before,
            after,
            may_be_in: match introduced.is_empty() {
                true => Vec::new(),
                false => h.may_be_in.clone(),
            },
            introduced: Rows::new(sorted(introduced), size),
            closed: Rows::new(closed, size),
            no_longer_asked: Rows::new(not_asked, size),
            now_excepted: Rows::new(sorted(now_excepted.into_values().cloned().collect()), size),
            now_known,
            known_gaps: (known != [0, 0]).then_some(known),
        });
    }
    for (n, b) in (base.iter().enumerate()).filter(|(_, b)| !seen.contains(&b.rule)) {
        let gone = ids(b);
        let (closed, not_asked) = told(n, &gone.iter().collect::<Vec<_>>());
        out.push(GapChange {
            rule: b.rule.clone(),
            sentence: b.sentence.clone(),
            before: Some([b.covered, b.total]),
            after: None,
            introduced: Rows::new(Vec::new(), size),
            may_be_in: Vec::new(),
            closed: Rows::new(closed, size),
            no_longer_asked: Rows::new(not_asked, size),
            now_excepted: Rows::new(Vec::new(), size),
            now_known: Vec::new(),
            known_gaps: (b.known() > 0).then(|| [b.known(), 0]),
        });
    }
    (out, needed)
}

/// The external projects whose version differs between base and head, with their items
/// added, changed, retired and removed, and what here must answer each.
fn inputs(
    head: &Workspace,
    base: Option<&Workspace>,
    r: &ReportResult,
    needed: &HashMap<String, Vec<String>>,
    made_suspect: &[OpenLink],
    size: Size,
) -> Vec<Input> {
    let Some(base) = base else {
        return Vec::new();
    };
    let commits = |v: &Option<VersionInfo>| -> HashMap<String, Option<String>> {
        (v.iter().flat_map(|v| &v.externals))
            .map(|e| (e.id.clone(), e.commit.clone()))
            .collect()
    };
    let (bc, hc) = (commits(&r.base), commits(&r.head));
    let (hs, bs) = (head.snapshot().world(), base.snapshot().world());
    let mut out = Vec::new();
    for k in 1..hs.ids.len() {
        // Only those that one of the versions rests on are named in it.
        let Some(id) = hs.ids[k].filter(|id| bc.contains_key(*id) || hc.contains_key(*id)) else {
            continue;
        };
        let (Some(hm), Some(kb)) = (hs.member(k), bs.index_of(id)) else {
            continue;
        };
        let Some(bm) = bs.member(kb) else { continue };
        let (b_commit, h_commit) = (bc.get(id).cloned().flatten(), hc.get(id).cloned().flatten());
        let (hi, bi) = (pair::places(hm.project), pair::places(bm.project));
        // Each item of the head with what it was at the base, and those only the base has.
        let (mut here, mut gone) = (Vec::new(), Vec::new());
        for id in (bi.keys().chain(hi.keys())).collect::<BTreeSet<_>>() {
            let of = |all: &BTreeMap<&str, Vec<usize>>| all.get(id).cloned().unwrap_or_default();
            let p = pair::pair_at((bm.project, &of(&bi)), (hm.project, &of(&hi)));
            here.extend(p.both.into_iter().map(|(was, i)| (i, Some(was))));
            here.extend(p.now.into_iter().map(|i| (i, None)));
            gone.extend(p.before);
        }
        let mut changed = Vec::new();
        let answer_for = |n: &Named| -> Vec<String> {
            let mut a: Vec<String> = (needed.get(&n.id).into_iter().flatten())
                .map(|s| format!("needed now: {s}"))
                .collect();
            for l in made_suspect.iter().filter(|l| l.target == n.name) {
                a.push(format!(
                    "suspect now: {} {} {}",
                    l.item, l.link_type, l.target
                ));
            }
            a
        };
        for (i, was) in here {
            let it = &hm.project.items[i];
            let (change, became) = match was.map(|j| &bm.project.items[j]) {
                None => (Change::Added, None),
                Some(was) if was.hash() == it.hash() => continue,
                Some(was) => {
                    let became = Became::of(was, it);
                    (modified(became), became)
                }
            };
            let n = named(
                head,
                ItemRef {
                    project: k,
                    item: i,
                },
            );
            changed.push(InputItem {
                change,
                became,
                answer: answer_for(&n),
                item: n,
            });
        }
        for j in gone {
            let n = named(
                base,
                ItemRef {
                    project: kb,
                    item: j,
                },
            );
            changed.push(InputItem {
                change: Change::Removed,
                became: None,
                answer: Vec::new(),
                item: n,
            });
        }
        // Nothing of it changed: the same items and model, whatever the commits (an
        // external in this repository has the repository's).
        if changed.is_empty() && hm.project.model.sha256 == bm.project.model.sha256 {
            continue;
        }
        changed.sort_by(|a, b| a.item.cmp(&b.item));
        out.push(Input {
            id: id.to_string(),
            base: b_commit,
            head: h_commit,
            changed: Rows::new(changed, size),
        });
    }
    out
}

/// The external projects of both versions whose version at the base is not known, each with
/// whether it is available: the base was then read with it as it is now (a note says why),
/// else it was not read. Those `inputs` lists were compared, and one that the base's model
/// does not name is new: what it brings is among what was introduced.
fn unknown_inputs(
    head: &Workspace,
    base: &Workspace,
    r: &ReportResult,
    inputs: &[Input],
    args: &ReportArgs,
) -> Vec<(String, bool)> {
    let loaded =
        |w: &Workspace, id: &str| (w.snapshot().external(id)).is_some_and(|e| e.loaded().is_some());
    let lists = |w: &Workspace, id: &str| (w.project().model.externals.iter()).any(|x| x.id == id);
    (r.base.iter().flat_map(|b| &b.externals))
        // Or a head version could not read it, though the base could.
        .filter(|e| e.commit.is_none() || args.head.is_some() && !loaded(head, &e.id))
        .filter(|e| head.snapshot().external(&e.id).is_some())
        .filter(|e| lists(base, &e.id) || !lists(head, &e.id))
        .filter(|e| inputs.iter().all(|i| i.id != e.id))
        .map(|e| (e.id.clone(), loaded(head, &e.id) && loaded(base, &e.id)))
        .collect()
}

/// Whether all that changed in an item is that links of it were reviewed: a change report has
/// it under the reviews done.
pub(super) fn only_reviewed(i: &ItemDiff) -> bool {
    change_of(i) == Some(Change::Modified)
        && i.fields.is_empty()
        && i.text.is_none()
        && i.moved.is_none()
        && !i.links.is_empty()
        && i.links.iter().all(|l| l.change == LinkChange::Reviewed)
}

fn sorted(mut v: Vec<Named>) -> Vec<Named> {
    v.sort();
    v
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use super::super::{ReportArgs, report};
    use crate::api::{Access, Workspace};
    use crate::disk::tests::brake;

    pub(in crate::api::report) fn git(dir: &Path, args: &[&str]) {
        let ok = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    }

    /// <tyr-item id="c6e9f1f6-a3be-4185-8f38-edc2c854509b" type="unittest">
    /// Matching the findings of two versions with a finding on each of 4,000 items takes
    /// less than 64 times the steps and allocations of 250, for items named by their key and
    /// by a short id: finding each item does not go through all of them (quadratic: 256).
    /// <tyr-link type="verifies" target="396137ba-c69b-4aed-b86a-7c9e4dab008b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn findings_are_matched_in_linear_time() {
        use crate::growth::{LIMIT, growth};
        for key in [true, false] {
            let projects = [250, 4000].map(|n| {
                let d = tempfile::tempdir().unwrap();
                let model = "items:\n  - {name: req, required_words: [shall], fields: [{name: key, type: string, unique: true}]}\n";
                std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
                let items: String = (0..n)
                    .map(|n| {
                        // Ids that differ from their first digits on, as random ones do.
                        let id = (n as u32).wrapping_mul(0x9e37_79b1);
                        let key = match key {
                            true => format!(" key=\"R-{n}\""),
                            false => String::new(),
                        };
                        format!("<tyr-item id=\"{id:08x}-0000-4000-8000-000000000000\" type=\"req\"{key}>\nIt does.\n</tyr-item>\n\n")
                    })
                    .collect();
                std::fs::write(d.path().join("r.md"), items).unwrap();
                let mut ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
                let args = crate::api::check::CheckArgs::default();
                let found = crate::api::check::run(&mut ws, &args).unwrap().diagnostics
                    .unwrap();
                assert_eq!(found.len(), n);
                (d, ws, found)
            });
            let delta = |k: usize| {
                let (_, ws, found) = &projects[k];
                let (new, closed, same) = super::findings_delta(ws, found, ws, found);
                assert_eq!((new.len(), closed.len(), same), (0, 0, found.len()));
            };
            let g = growth(250, || delta(0), || delta(1));
            assert!(
                g.ratio() < LIMIT,
                "250 findings, 4000 findings (key: {key}): {g}"
            );
        }
    }

    fn item(id: &str, title: &str) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"{id}\" type=\"sw_req\" asil=\"B\" status=\"draft\">\n```\n\n### {title}\n\nThe software shall {title}.\n\n```xml tyr\n</tyr-item>\n```\n"
        )
    }

    /// <tyr-item id="1967f954-aa54-4d0b-a094-a5a02b59b359" type="unittest">
    /// Findings match without places: a finding whose line moved and whose message names
    /// its place differently (`FILE:LINE`, `line N`, a link's `#L4`) is the same finding at base and head; a new one is
    /// introduced and a fixed one closed.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn findings_match_without_places() {
        let wp = super::without_places;
        assert_eq!(wp("a.md:12:3 and b.md:4"), "FILE:LINE and FILE:LINE");
        assert_eq!(wp("on line 7, lines 3-9"), "on line N, line N");
        assert_eq!(
            wp("(../t.cpp#L4) and (b.md#L4-L9)"),
            "(../t.cpp#LN) and (b.md#LN)"
        );
        assert_eq!(
            wp("reviewed=\"v2:sha256:32a23fb8\""),
            "reviewed=\"v2:sha256:32a23fb8\""
        );
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let (_tmp, root) = brake();
        let p = root.as_path();
        let file = p.join("requirements/software/loose.md");
        let (a, b, c) = (
            item("1e0a3f6e-1c0b-4f5e-9a1d-000000000001", "start"),
            item("1e0a3f6e-1c0b-4f5e-9a1d-000000000002", "stop"),
            item("1e0a3f6e-1c0b-4f5e-9a1d-000000000003", "pause"),
        );
        std::fs::write(&file, format!("# Loose\n\n{a}\n{b}")).unwrap();
        git(p, &["init", "-q"]);
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "First"]);
        // `start` moves down, `stop` is linked (closed), `pause` is new (introduced).
        let link = "<tyr-link type=\"refines\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n</tyr-item>";
        let b = b.replace("</tyr-item>", link);
        std::fs::write(
            &file,
            format!("# Loose\n\nA paragraph.\n\nAnother.\n\n{a}\n{b}\n{c}"),
        )
        .unwrap();
        let ws = Workspace::open(p, Access::ReadOnly).unwrap();
        let args = ReportArgs {
            base: Some("HEAD".into()),
            ..ReportArgs::default()
        };
        let r = report(&ws, &args).unwrap();
        let f = r.findings.unwrap();
        let keys = |d: &super::super::Rows<crate::diagnostic::Diagnostic>| -> Vec<String> {
            d.rows
                .iter()
                .map(|d| format!("{} {}", d.code.as_str(), d.message))
                .collect()
        };
        let introduced = keys(&f.introduced);
        let closed = keys(&f.closed);
        assert_eq!(
            introduced
                .iter()
                .filter(|m| m.starts_with("missing-outgoing-link"))
                .count(),
            1,
            "{introduced:?}"
        );
        assert_eq!(
            closed
                .iter()
                .filter(|m| m.starts_with("missing-outgoing-link"))
                .count(),
            1,
            "{closed:?}"
        );
        assert!(f.unchanged >= 1);
        let ids = |d: &super::super::Rows<crate::diagnostic::Diagnostic>| -> Vec<String> {
            d.rows.iter().filter_map(|d| d.item.clone()).collect()
        };
        let (new, fixed) = (ids(&f.introduced), ids(&f.closed));
        assert!(new.iter().any(|i| i.ends_with("0003")), "{new:?}");
        assert!(fixed.iter().any(|i| i.ends_with("0002")), "{fixed:?}");
        assert!(
            !new.iter().chain(&fixed).any(|i| i.ends_with("0001")),
            "{new:?} {fixed:?}"
        );
    }

    /// <tyr-item id="699bfca8-53e9-4d65-ad30-c7877e5bc844" type="unittest">
    /// An item that needed its link at the base and is excepted at the head is listed as
    /// excepted, not as a gap closed; one that got its link is closed.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_excepted_is_no_gap_closed() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let model = |except: &str| {
            let text = format!(
                "vcs: git\nitems:\n  - name: req\n    fields: [{{name: by, type: string}}]\n  - name: test\nlinks:\n  - name: verifies\n    from: test\n    to: req\n    require_incoming: {except}\n"
            );
            std::fs::write(p.join("tyr-model.yaml"), text).unwrap();
        };
        model("true");
        let id = |n: u8| format!("0000000{n}-0000-4000-8000-000000000000");
        let req = |n: u8, by: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" by=\"{by}\">\nText.\n</tyr-item>\n\n",
                id(n)
            )
        };
        let reqs = [req(1, "review"), req(2, "test"), req(3, "test")].concat();
        std::fs::write(p.join("r.md"), &reqs).unwrap();
        git(p, &["init", "-q"]);
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "First"]);
        // The first is excepted, the second gets its test.
        model("{except: [{items: 'by == \"review\"', reason: Reviewed.}]}");
        let test = format!(
            "<tyr-item id=\"{}\" type=\"test\">\nText.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
            id(9),
            id(2)
        );
        std::fs::write(p.join("r.md"), reqs + &test).unwrap();
        let ws = Workspace::open(p, Access::ReadOnly).unwrap();
        let args = ReportArgs {
            base: Some("HEAD".into()),
            ..ReportArgs::default()
        };
        let v = serde_json::to_value(report(&ws, &args).unwrap()).unwrap();
        let g = &v["gaps"][0];
        let rows = |k: &str| g[k]["rows"].as_array().cloned().unwrap_or_default();
        assert_eq!(
            (rows("closed").len(), rows("introduced").len()),
            (1, 0),
            "{v:#}"
        );
        assert!(rows("closed")[0].to_string().contains(&id(2)), "{g}");
        assert_eq!(rows("now_excepted").len(), 1, "{g}");
        assert!(rows("now_excepted")[0].to_string().contains(&id(1)), "{g}");
        assert!(
            v["model"]["weakened"]
                .to_string()
                .contains("no longer asks"),
            "{v}"
        );
    }
}
