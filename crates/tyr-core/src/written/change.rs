//! The sections of a change report: the items with what changed in each, the decisions, the
//! impact, the findings, the gaps, the reviews, the model and the inputs.

use super::manifest::external_at;
use super::tree::*;
use super::verdict::{accepted, excepted, not_asked};
use super::{
    affected, also_changed, at_base, change_word, count, diagnostics, kept_line, links, model,
    more, more_inline, more_line, named, names, names_or_count, place, section, texts,
};
use crate::api::coverage::may_be_in_line;
use crate::api::diff::LinkChange;
use crate::api::events::words::qualified;
use crate::api::known_gaps;
use crate::api::report::{
    Change, ChangedItem, DecidedChanged, DecidedNow, Findings, GapChange, Impact, ModelChanges,
    Named, ReportResult, ReviewDone, ReviewKept, Rows, VersionInfo,
};
use crate::api::stamp::ExternalStamp;
use crate::diagnostic::Diagnostic;
use std::collections::HashMap;

/// The items changed, each with its text compared.
pub(super) fn changed(r: &ReportResult, items: &Rows<ChangedItem>) -> Block {
    let mut body = Vec::new();
    for c in &items.rows {
        changed_item(&mut body, c);
    }
    body.extend(more(items));
    body.extend(super::test_code(r.test_code_changed.as_ref()));
    body.extend(super::outside(r.outside.as_ref()));
    let reviewed = match r.only_reviewed {
        0 => String::new(),
        n => format!(", and {n} with only a review"),
    };
    let count = say(format!("{}{reviewed}", items.count));
    section(say("Changed items"), count, body)
}

fn changed_item(body: &mut Vec<Block>, c: &ChangedItem) {
    let it = &c.item;
    let word = change_word(c.change, c.became);
    let head = home(&qualified(it)).say(" ").title(&it.title);
    // A document is named by its path: its place says no more.
    let head = if it.item_type == crate::model::DOC_TYPE {
        head.say(" ").aside(say(format!("document, {word}")))
    } else {
        let mut about = say(format!("{word}, "));
        if let Some(p) = &it.project {
            about = about.say("[").data(p).say("] ");
        }
        head.say(" ").aside(about.and(place(&it.file, it.line)))
    };
    body.push(Block::Heading(4, head));

    let mut list: Vec<Entry> = Vec::new();
    if let Some(m) = &c.moved {
        list.push(say("moved from ").code(&m.from).into());
    }
    if c.formatting_only {
        list.push(say("only the way it is written changed").into());
    }
    if let Some(p) = &c.prose {
        list.push(say(p.describe(c.change == Change::Added)).into());
    }
    list.extend(c.fields.iter().map(texts::field));
    if let Some(d) = &c.derived {
        let fields = Line::join(d.fields.iter().map(code), ", ");
        let of = format!(" of {}", count(d.items, "item"));
        list.push(say("changes ").and(fields).say(of).into());
    }
    for l in &c.links {
        let sign = match l.change {
            LinkChange::Added => "link added: ",
            LinkChange::Removed => "link removed: ",
            LinkChange::Reviewed => "link reviewed: ",
            LinkChange::Unreviewed => "review removed: ",
        };
        let target = match &l.item {
            Some(i) => item(&i.full_name()),
            None => {
                let id = crate::scan::short_id(&l.target);
                match &l.project {
                    Some(p) => item(&format!("{p}:{id}")),
                    None => item(id),
                }
            }
        };
        list.push(say(sign).code(&l.link_type).say(" → ").and(target).into());
    }
    let mut quote = None;
    if let Some(tc) = &c.text {
        match &tc.command {
            Some(cmd) => {
                let (gone, new) = (count(tc.removed, "word"), count(tc.added, "word"));
                let said = format!("text changed: {gone} removed, {new} added");
                list.push(match cmd.text() {
                    Some(cmd) => say(said + "; see ").code(cmd).into(),
                    None => say(said + ". " + crate::shell::NO_COMMAND).into(),
                });
            }
            None => {
                quote = Some(match &tc.texts {
                    Some((old, new)) => texts::compared(old, new, true),
                    None => texts::of_words(&tc.words),
                })
            }
        }
    }
    if !list.is_empty() {
        body.push(Block::List(list));
    }
    body.extend(quote.map(Block::Quote));
}

/// What the list of the items that are not as they were decided says, and what it asks.
const DECIDED_CHANGED: &str = "Nothing here was set back by tyr. An item that changed and is still decided carries the yes that another content got: read whether it holds.";

/// The items decided at the base that are not the same now.
pub(super) fn decided_changed(r: &Rows<DecidedChanged>, base: Option<&VersionInfo>) -> Block {
    let mut body = Vec::new();
    if !r.rows.is_empty() {
        body.push(Block::Para(say(DECIDED_CHANGED)));
        let rows = (r.rows.iter())
            .map(|d| {
                vec![
                    item(&d.item.name).say(" ").title(&d.item.title),
                    data(&d.was),
                    data(&decided_now(d)),
                    data(&d.parts.join(", ")),
                ]
            })
            .collect();
        let heads = ["Item", "Was", "Now", "What changed"];
        body.push(Block::Table(Table::new(heads, rows)));
        body.extend(more(r));
    }
    let title = say("Decided at ").and(at_base(base));
    let title = title.say(", and not the same now");
    section(title, say(r.count.to_string()), body)
}

fn decided_now(d: &DecidedChanged) -> String {
    let value = || d.now.clone().unwrap_or_else(|| format!("no {}", d.field));
    match d.became {
        DecidedNow::Changed | DecidedNow::Otherwise => value(),
        DecidedNow::NoLonger if d.now.as_ref() == Some(&d.was) => {
            format!("{}, which does not mean decided there now", d.was)
        }
        DecidedNow::NoLonger => value(),
        DecidedNow::Obsolete => "obsolete".to_string(),
        DecidedNow::Gone => "gone".to_string(),
        DecidedNow::NotCompared => "not known: two items have its id".to_string(),
    }
}

pub(super) fn impact(i: &Impact) -> Block {
    let mut body = affected(&i.affected, i.upstream.as_ref());
    if !i.made_suspect.rows.is_empty() {
        body.push(Block::Para(strong(say("Links made suspect:"))));
        body.extend(links(&i.made_suspect));
    }
    section(
        say("Impact"),
        say(format!(
            "{} affected{}, {} made suspect",
            count(i.affected.count, "item"),
            also_changed(i.also_changed),
            count(i.made_suspect.count, "link")
        )),
        body,
    )
}

/// `rows` by why they are gone, each reason where its first row is.
fn by_reason<T>(rows: &[T], reason: fn(&T) -> &String) -> Vec<(&str, Vec<&T>)> {
    let mut out: Vec<(&str, Vec<&T>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for r in rows {
        let k = *at.entry(reason(r)).or_insert(out.len());
        match out.get_mut(k) {
            Some((_, of)) => of.push(r),
            None => out.push((reason(r), vec![r])),
        }
    }
    out
}

pub(super) fn findings(f: &Findings) -> Block {
    let mut body = Vec::new();
    for (title, rows) in [
        ("Introduced:", &f.introduced),
        ("Closed:", &f.closed),
        ("Accepted as known gaps, still missing:", &f.accepted),
    ] {
        if !rows.rows.is_empty() {
            body.push(Block::Para(strong(say(title))));
            body.extend(diagnostics(rows));
        }
    }
    let mut last = Line::default();
    if !f.no_longer_asked.rows.is_empty() {
        body.push(Block::Para(strong(say("No longer asked for:"))));
        for (reason, of) in by_reason(&f.no_longer_asked.rows, |r| &r.reason) {
            let rows: Vec<Diagnostic> = of.iter().map(|r| r.finding.clone()).collect();
            let count = rows.len();
            body.push(Block::Para(data(reason).say(":")));
            body.extend(diagnostics(&Rows { count, rows }));
        }
        if let Some(more) = more_line(&f.no_longer_asked) {
            last = more.soft();
        }
    }
    let unchanged = format!("{} unchanged", count(f.unchanged, "finding"));
    body.push(Block::Para(last.say(unchanged)));
    section(
        say("Findings"),
        say(format!(
            "{} introduced, {} closed{}{}",
            f.introduced.count,
            f.closed.count,
            not_asked(f.no_longer_asked.count),
            accepted(f.accepted.count)
        )),
        body,
    )
}

/// The link rules whose coverage changed, a line each.
pub(super) fn gaps(g: &[GapChange]) -> Block {
    let sum = |of: fn(&GapChange) -> usize| g.iter().map(of).sum::<usize>();
    let known = |r: &GapChange| r.now_known.iter().map(|k| k.items.count).sum();
    let body = match g.is_empty() {
        true => Block::Para(say("no rule's coverage changed")),
        false => Block::List(g.iter().map(|r| gap(r).into()).collect()),
    };
    section(
        say("Coverage gaps"),
        say(format!(
            "{} introduced, {} closed{}{}{}",
            sum(|r| r.introduced.count),
            sum(|r| r.closed.count),
            not_asked(sum(|r| r.no_longer_asked.count)),
            excepted(sum(|r| r.now_excepted.count)),
            accepted(sum(known))
        )),
        vec![body],
    )
}

fn gap(r: &GapChange) -> Line {
    let n = |v: Option<[usize; 2]>| match v {
        Some([a, b]) => format!("{a} of {b}"),
        None => "(no rule)".to_string(),
    };
    let mut l = data(&r.sentence).say(format!(": {} → {}", n(r.before), n(r.after)));
    if r.introduced.count > 0 {
        l = l.say("; missing now: ").and(names_or_count(&r.introduced));
        if let Some(line) = may_be_in_line(&r.may_be_in) {
            l = l.say(" (").data(&line).say(")");
        }
    }
    if r.closed.count > 0 {
        l = l.say("; covered now: ").and(names_or_count(&r.closed));
    }
    let gone = &r.no_longer_asked;
    if gone.count > 0 {
        if gone.rows.is_empty() {
            l = l.say(format!("; no longer asked for: {}", gone.count));
        }
        for (reason, of) in by_reason(&gone.rows, |r| &r.reason) {
            let of: Vec<Named> = of.iter().map(|r| r.item.clone()).collect();
            l = l.say("; no longer asked for (").data(reason).say("): ");
            l += names(&of);
        }
        l = l.say(more_inline(gone));
    }
    if r.now_excepted.count > 0 {
        l = l.say("; excepted now (the link is no longer needed): ");
        l += names_or_count(&r.now_excepted);
    }
    for k in &r.now_known {
        let known = known_gaps::counted(k.items.count);
        l = l.say(format!("; {known} accepted, still missing: "));
        l = l.and(names_or_count(&k.items)).say(" (");
        l = l.data(&k.reason).say(")");
    }
    match r.known_gaps {
        Some([was, now]) => l.say(format!("; known gaps {was} → {now}")),
        None => l,
    }
}

/// What the last column of the reviews done rests on.
const REVIEW_WHY: &str =
    "Why is told from the base and the head. The item itself may have changed after its review.";

pub(super) fn reviews(r: &Rows<ReviewDone>) -> Block {
    let row = |l: &ReviewDone| {
        let (link, target) = (data(&l.link_type), item(&l.target));
        vec![item(&l.item), link, target, data(&l.why)]
    };
    let rows = r.rows.iter().map(row).collect();
    let body = review_rows(REVIEW_WHY, "Why", rows, more(r));
    section(say("Reviews done"), say(r.count.to_string()), body)
}

/// What the list of the reviews that stand though their item changed says, and what it asks.
const REVIEW_KEPT: &str = "A review stands until the target changes: nothing waits for a review here. Read whether the changed item still fits its target.";

pub(super) fn reviews_kept(r: &Rows<ReviewKept>, base: Option<&VersionInfo>) -> Block {
    let row = |l: &ReviewKept| {
        let (link, target) = (data(&l.link_type), item(&l.target));
        vec![item(&l.item), link, target, data(&l.changed.join(", "))]
    };
    let rows = r.rows.iter().map(row).collect();
    let body = review_rows(REVIEW_KEPT, "Changed in the item", rows, more(r));
    section(kept_line(r.count, base), Line::default(), body)
}

/// A table of reviews below what it says, and how many more there are; nothing without one.
fn review_rows(said: &str, last: &str, rows: Vec<Vec<Line>>, more: Option<Block>) -> Vec<Block> {
    if rows.is_empty() {
        return Vec::new();
    }
    let table = Table::new(["Item", "Link", "Target", last], rows);
    ([Block::Para(say(said)), Block::Table(table)].into_iter())
        .chain(more)
        .collect()
}

pub(super) fn model_section(m: &ModelChanges) -> Block {
    let said = match m.changed {
        true => "changed: for the tool owner",
        false => "unchanged",
    };
    section(say("Model"), say(said), model(m))
}

/// The external projects whose version moved, and those of which it isn't known.
pub(super) fn inputs(r: &ReportResult) -> Option<Block> {
    let inputs = r.inputs.as_ref()?;
    let mut body = Vec::new();
    // The head is the working tree unless `head` named a version.
    let tree = r.head.as_ref().is_none_or(|h| h.rev == "working tree");
    let at = |v: &Option<VersionInfo>, id: &str, now: &[ExternalStamp]| {
        let mut all = v.iter().flat_map(|v| &v.externals);
        external_at(all.find(|e| e.id == id), now)
    };
    let now = match tree {
        true => &r.manifest.externals[..],
        false => &[],
    };
    for i in inputs {
        let head = match (&i.head, tree) {
            (Some(h), true) if i.base.as_ref() == Some(h) => say("its working tree"),
            _ => at(&r.head, &i.id, now),
        };
        let base = at(&r.base, &i.id, &[]);
        let moved = strong(code(&i.id)).say(": ").and(base).say(" → ").and(head);
        body.push(Block::Para(moved));
        let entries: Vec<Entry> = (i.changed.rows.iter())
            .map(|c| {
                let word = change_word(c.change, c.became);
                let l = named(&c.item).say(format!(" ({word})"));
                match c.answer.is_empty() {
                    true => l.into(),
                    false => l.say(": ").data(&c.answer.join("; ")).into(),
                }
            })
            .collect();
        if !entries.is_empty() {
            body.push(Block::List(entries));
        }
        body.extend(more(&i.changed));
    }
    for (id, available) in &r.inputs_unknown {
        body.push(Block::Para(code(id).say(match available {
            true => concat!(
                ": its version at the base is not known (a note says why). It is taken as it is ",
                "now at both versions, so findings it caused are not among those introduced."
            ),
            false => ": it is not available, so what changed in it was not compared.",
        })));
    }
    // Without the base's model there was nothing to compare; a note says so.
    let compared = r.base.as_ref().is_none_or(|b| b.model.is_some());
    if !compared {
        let said = "not compared: the model at the base does not load";
        body.push(Block::Para(say(said)));
    } else if body.is_empty() {
        let said = "no external project's version moved";
        body.push(Block::Para(say(said)));
    }
    let mut counts = match compared {
        true => count(inputs.len(), "project"),
        false => "not compared".to_string(),
    };
    if !r.inputs_unknown.is_empty() {
        counts.push_str(&format!(", {} not known", r.inputs_unknown.len()));
    }
    Some(section(say("Inputs"), say(counts), body))
}
