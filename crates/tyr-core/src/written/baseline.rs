//! The sections of a baseline: the items, the trace, what is open, the reviews that stand and
//! what changed since a version.

use super::tree::*;
use super::{
    affected, also_changed, change_word, count, diagnostics, field_cells, field_table, links,
    model, more, more_inline, named, names, names_or_count, outside, place, section, test_code,
};
use crate::api::became::Became;
use crate::api::coverage::{may_be_in_line, other_version_line, test_gone_line};
use crate::api::events::letter;
use crate::api::events::words::qualified;
use crate::api::known_gaps;
use crate::api::report::{
    InventoryItem, Open, Reviewed, Rows, RuleTrace, Since, TraceRow, VersionInfo,
};
use crate::diagnostic::Severity;
use std::collections::BTreeSet;

/// The items, below how many of them are decided.
pub(super) fn items(items: &Rows<InventoryItem>, decided: &[String]) -> Block {
    let mut body = Vec::new();
    if !decided.is_empty() {
        let row = |d: &String| strong(say("Decided:")).say(" ").data(d).into();
        body.push(Block::List(decided.iter().map(row).collect()));
    }
    if !items.rows.is_empty() {
        let fields = items.rows.iter().flat_map(|i| i.fields.keys().cloned());
        let cols: Vec<String> = fields.collect::<BTreeSet<_>>().into_iter().collect();
        let heads = (["Item", "Type", "Title"].into_iter())
            .chain(cols.iter().map(String::as_str))
            .chain(["Place", "Hash"]);
        let rows = (items.rows.iter())
            .map(|i| {
                let name = home(&i.name).say(if i.obsolete { " (obsolete)" } else { "" });
                let mut row = vec![name, data(&i.item_type), Line::default().title(&i.title)];
                row.extend(field_cells(&cols, &i.fields));
                row.extend([place(&i.file, i.line), code(&i.hash)]);
                row
            })
            .collect();
        body.push(Block::Table(Table::new(heads, rows)));
        body.extend(more(items));
    }
    section(say("Items"), say(items.count.to_string()), body)
}

/// Each link rule, with the items that have the link and those that lack it. `columns` are
/// the fields chosen for the items named.
pub(super) fn trace(rules: &[RuleTrace], columns: &[String]) -> Block {
    let gaps: usize = rules.iter().map(|r| r.gaps.count).sum();
    let mut body = Vec::new();
    for r in rules {
        rule(&mut body, r, columns);
    }
    section(
        say("Trace"),
        say(format!(
            "{}, {}",
            count(rules.len(), "rule"),
            count(gaps, "gap")
        )),
        body,
    )
}

fn rule(body: &mut Vec<Block>, r: &RuleTrace, columns: &[String]) {
    body.push(Block::Heading(3, data(&r.sentence)));
    let severity = match r.severity {
        Severity::Warning => " (a warning rule)",
        Severity::Error => "",
    };
    body.push(Block::Para(say(format!(
        "{} of {} linked{severity}",
        r.covered, r.total
    ))));
    if !r.gaps.rows.is_empty() {
        let missing = strong(say(format!("Missing ({}):", r.gaps.count)));
        if columns.is_empty() {
            let mut l = missing.say(" ").and(names(&r.gaps.rows));
            if let Some(m) = super::more_line(&r.gaps) {
                l = l.soft().and(m);
            }
            body.push(Block::Para(l));
        } else {
            body.push(Block::Para(missing));
            body.extend(field_table(columns, &r.gaps));
        }
    }
    for k in &r.known_gaps {
        let said = known_gaps::counted(k.items.count);
        let l = strong(say(said).say(":")).say(" ").data(&k.reason);
        match (k.items.rows.is_empty(), columns.is_empty()) {
            (true, _) => body.push(Block::Para(l)),
            (false, true) => {
                let named = names(&k.items.rows).say(more_inline(&k.items));
                body.push(Block::Para(l.line_break().and(named)));
            }
            (false, false) => {
                body.push(Block::Para(l));
                body.extend(field_table(columns, &k.items));
            }
        }
    }
    if let Some(line) = test_gone_line(r.test_gone.count, &[]) {
        let mut l = strong(data(&line));
        if !r.test_gone.rows.is_empty() {
            l = l.say(": ").and(names_or_count(&r.test_gone));
        }
        body.push(Block::Para(l));
    }
    if r.copies.count > 0 {
        let n = r.copies.count;
        let what = format!("Not counted, with the id of another item ({n}):");
        let l = strong(say(what)).say(" ").and(names(&r.copies.rows));
        body.push(Block::Para(l.say(more_inline(&r.copies))));
    }
    let other_version = other_version_line(&r.other_version);
    for line in may_be_in_line(&r.may_be_in)
        .into_iter()
        .chain(other_version)
    {
        body.push(Block::Para(data(&line)));
    }
    if r.unchecked.count > 0 {
        let what = format!("Not checked ({}):", r.unchecked.count);
        let l = strong(say(what)).say(" ").and(names(&r.unchecked.rows));
        body.push(Block::Para(l));
    }
    for (k, x) in r.not_needed.iter().enumerate() {
        let what = format!(
            "Not needed ({}) by {}",
            letter(k),
            count(x.excepted.count, "item")
        );
        let mut l = (strong(say(what)).say(", items "))
            .code(crate::model::query_line(&x.items))
            .say(": ")
            .data(&x.reason);
        if !x.excepted.rows.is_empty() {
            l = l.line_break().and(names_or_count(&x.excepted));
        }
        if x.linked.count > 0 {
            l = l.line_break().say("With the link all the same: ");
            l += names_or_count(&x.linked);
        }
        body.push(Block::Para(l));
    }
    // An outgoing rule's subjects link to the items they need.
    let (subjects, others) = match r.rule.contains('→') {
        true => ("Links to", "Linked from"),
        false => ("Linked from", "Links to"),
    };
    body.extend(trace_rows(subjects, &r.subjects));
    body.extend(trace_rows(others, &r.others));
}

fn trace_rows(links: &str, rows: &Rows<TraceRow>) -> Vec<Block> {
    if rows.rows.is_empty() {
        return Vec::new();
    }
    let of = (rows.rows.iter())
        .map(|r| {
            let linked = r.linked.iter().map(|l| item(l));
            let mut of = named(&r.item);
            let name = Inline::Item(joined(&r.item.name), At::Trace);
            of.0[0] = Inline::Strong(Line(vec![name]));
            vec![of, Line::join(linked, ", ")]
        })
        .collect();
    let table = Block::Table(Table::new(["Item", links], of));
    std::iter::once(table).chain(more(rows)).collect()
}

/// What waits for somebody: findings, links to review and the known gaps.
pub(super) fn open(o: &Open, columns: &[String]) -> Block {
    let mut body = Vec::new();
    let known: usize = o.known_gaps.iter().map(|g| g.items.count).sum();
    if o.findings.count == 0 && o.links.count == 0 && known == 0 {
        body.push(Block::Para(say("none open")));
    }
    body.extend(diagnostics(&o.findings));
    body.extend(links(&o.links));
    for g in &o.known_gaps {
        let what = say(known_gaps::counted(g.items.count)).say(" without ");
        let l = strong(what.code(&g.missing).say(":"))
            .say(" ")
            .data(&g.reason);
        body.push(Block::Para(l));
        match (g.items.rows.is_empty(), columns.is_empty()) {
            (true, _) => {}
            (false, true) => body.push(Block::Para(names_or_count(&g.items))),
            (false, false) => body.extend(field_table(columns, &g.items)),
        }
    }
    let known = match known {
        0 => String::new(),
        n => format!(", {}", known_gaps::counted(n)),
    };
    section(
        say("Open"),
        say(format!(
            "{}, {} to review{known}",
            count(o.findings.count, "finding"),
            count(o.links.count, "link"),
        )),
        body,
    )
}

/// What stands above the list of the reviewed links.
const ALL_REVIEWED: &str = "Of each link whose target is as it was reviewed, the last column names the commit that recorded the review. It does not say who judged it, or when before that commit.";

/// The links whose review stands, each with the commit that recorded it.
pub(super) fn reviewed(list: &Rows<Reviewed>) -> Block {
    let mut body = Vec::new();
    if list.count == 0 {
        body.push(Block::Para(say("none")));
    }
    if !list.rows.is_empty() {
        body.push(Block::Para(say(ALL_REVIEWED)));
        let rows = (list.rows.iter())
            .map(|l| {
                vec![
                    item(&l.item),
                    data(&l.link_type),
                    item(&l.target),
                    data(&l.reviewed_in.cell()),
                ]
            })
            .collect();
        let heads = ["Item", "Link", "Target", "Review recorded in"];
        body.push(Block::Table(Table::new(heads, rows)));
        body.extend(more(list));
    }
    section(say("Reviewed links"), say(list.count.to_string()), body)
}

/// What stands beside the number of items changed: how many are now obsolete and in force
/// again, and how many have only a review.
fn became(s: &Since) -> String {
    let of = [
        (s.now_obsolete, Became::NowObsolete),
        (s.in_force, Became::InForce),
    ];
    let of: Vec<String> = (of.into_iter().filter(|(n, _)| *n > 0))
        .map(|(n, b)| format!("{n} {}", b.words()))
        .collect();
    let of = match of.is_empty() {
        true => String::new(),
        false => format!(" ({})", of.join(", ")),
    };
    match s.only_reviewed {
        0 => of,
        n => format!("{of} and {n} with only a review"),
    }
}

/// What changed since the version `base`.
pub(super) fn since(s: &Since, base: Option<&VersionInfo>) -> Block {
    let mut body = Vec::new();
    if !s.changed.rows.is_empty() {
        let rows = (s.changed.rows.iter())
            .map(|c| {
                let project = c.item.project.as_ref();
                let project = project.map_or(Line::default(), |p| say("[").data(p).say("] "));
                vec![
                    item(&qualified(&c.item)).say(" ").title(&c.item.title),
                    say(change_word(c.change, c.became)),
                    data(&c.words()),
                    project.and(place(&c.item.file, c.item.line)),
                ]
            })
            .collect();
        let heads = ["Item", "Change", "What", "Place"];
        body.push(Block::Table(Table::new(heads, rows)));
        body.extend(more(&s.changed));
    }
    body.extend(test_code(s.test_code_changed.as_ref()));
    body.extend(outside(s.outside.as_ref()));
    body.extend(affected(&s.affected, s.upstream.as_ref()));
    body.extend(model(&s.model));
    let what = match s.model.changed {
        true => format!(", {}", s.model.what),
        false => String::new(),
    };
    section(
        say("Since ").data(base.map_or("", |b| &b.rev)),
        say(format!(
            "{} changed{}, {} affected{}{what}",
            count(s.changed.count - s.only_reviewed, "item"),
            became(s),
            s.affected.count,
            also_changed(s.also_changed),
        )),
        body,
    )
}
