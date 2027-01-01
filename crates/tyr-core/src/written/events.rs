//! What a run's events say: the open rows in the report's first lines, a section per event
//! type, and the tables of counts.

use super::tree::*;
use super::{count, diagnostics, field_cells, named_as, place, section};
use crate::api::coverage::may_be_in_line;
use crate::api::events::tables::{GroupTable, run_tables, target_table, through_table};
use crate::api::events::words::{
    below, beside_result, beside_words, linking_why, out_of_scope, qualified, rule_counts,
    section_counts, source_counts, target_words,
};
use crate::api::events::{
    EXCUSED, EventRow, EventsResult, Linking, OpenRow, OutcomeRule, RESULTS_ABOVE, ScopeRule,
    SourceRow, StatusRow, TargetRow, Through, TypeSection, Verdict, letter,
};
use crate::api::report::Rows;
use crate::graph::value_text;
use std::collections::HashMap;

/// What an item's status in a run's section stands for, above the tables of the items.
const WHAT_A_PASS_SAYS: &str = "pass: every test linked to it passed. Whether they test all it \
                                says, tyr doesn't know.";

/// What the last column of the items' table says, and what it does not.
const REVIEW_RECORDED: &str = "Of each link from a test, the last column names the commit that recorded its review, as the link stands now. It does not say who judged it, or when before that commit.";

/// The rows of [`crate::api::events::open`] for a report: a line for each item, file and
/// rule, with the targets that keep an item from passing, the first 50 and how many more, but
/// each group with its count; `further`: whether the report lists every item further down.
pub(super) fn open(rows: &[OpenRow], further: bool) -> Vec<Entry> {
    const SHOWN: usize = 50;
    let place = |l: Line| match further {
        true => l.say("below"),
        // tyr's own words, in a list.
        false => l.say("in the section ").code("events"),
    };
    let mut out = Vec::new();
    let mut shown = 0;
    let mut k = 0;
    while let Some(group) = rows.get(k) {
        let held = &rows[k + 1..];
        let held = &held[..held.iter().take_while(|r| r.level > 0).count()];
        k += 1 + held.len();
        // Its items, or its targets where it has none, each with what stands below it.
        let top = held.first().map_or(1, |r| r.level);
        let lines: Vec<&[OpenRow]> = (held.chunk_by(|_, r| r.level > top)).collect();
        // What the model excuses is a rule each, not an item: never left out.
        let n = match group.word == EXCUSED {
            true => lines.len(),
            false => lines.len().min(SHOWN - shown),
        };
        if group.word != EXCUSED {
            shown += n;
        }
        let mut head = status_or_text(&group.word)
            .say(" (")
            .data(&group.text)
            .say(")");
        if !group.title.is_empty() {
            head = head.say(", ").data(&group.title);
        }
        // A target without a result is in no table of the report: each is named here.
        let nowhere = |l: &&[OpenRow]| l[0].level == 2 && l[0].word == Verdict::None.word();
        if n == 0 && !lines.is_empty() && !lines.iter().any(nowhere) {
            head = place(head.say(": "));
        }
        let (first, later) = lines.split_at(n);
        let later: Vec<&[OpenRow]> = later.iter().copied().filter(nowhere).collect();
        let named = n + later.len();
        let mut below: Vec<Line> = first.iter().chain(&later).map(|l| open_line(l)).collect();
        if named > 0 && named < lines.len() {
            below.push(place(say(format!("and {} more, ", lines.len() - named))));
        }
        out.push(Entry {
            line: head,
            below,
            quote: None,
        });
    }
    out
}

/// An item, a file, a rule or a target left open, the first of `rows`, with the targets of it
/// in the others.
fn open_line(rows: &[OpenRow]) -> Line {
    #[cfg(test)]
    crate::growth::step_by(rows.len());
    let (r, held) = (&rows[0], &rows[1..]);
    let held: Vec<&OpenRow> = held.iter().filter(|r| r.level == 2).collect();
    let mut words: Vec<Line> = (below(&held).iter())
        .map(|b| {
            let names = Line::join(b.names.iter().map(|n| item(n)), ", ");
            let l = outcome(names.say(b.more_words()).say(" "), b.word);
            // Here no result stands above: the section of the event type has them.
            let why = b.text.strip_suffix(RESULTS_ABOVE).unwrap_or(b.text);
            match data(why.strip_suffix("; ").unwrap_or(why)) {
                none if none.is_empty() => l,
                why => l.say(" (").and(why).say(")"),
            }
        })
        .collect();
    let from = !words.is_empty();
    words.extend(Some(data(&r.text)).filter(|t| !t.is_empty()));
    let none = words.is_empty();
    let words = Line::join(words, "; ");

    let in_file = !r.file.is_empty();
    let mut l = strong(match in_file {
        true => place(&r.file, r.line),
        false => item(&r.name),
    });
    // A target says its outcome beside its name, as in the text of `events`.
    if r.level == 2 && !r.word.is_empty() {
        l = outcome(l.say(" "), &r.word);
    }
    l = match in_file {
        true if r.name.is_empty() => l,
        true => l.say(" ").data(&r.name),
        false if r.title.is_empty() => l,
        false => l.say(" ").title(&r.title),
    };
    match (none, in_file, from) {
        (true, ..) => l,
        (_, true, _) => l.say(": ").and(words),
        (_, _, false) => l.say(" (").and(words).say(")"),
        (_, _, true) => l.say(" ← ").and(words),
    }
}

/// `l`, then the outcome of a target by its word.
fn outcome(l: Line, word: &str) -> Line {
    match Verdict::ALL.into_iter().find(|v| v.word() == word) {
        Some(v) => l.status(v),
        None => l.data(word),
    }
}

/// A section per event type, under its label, then the notes on the events and their problems.
pub(super) fn sections(e: &EventsResult, columns: &[String]) -> Vec<Block> {
    let mut out: Vec<Block> = (e.types.iter())
        .map(|t| type_section(t, &e.group_by, columns))
        .collect();
    if !e.notes.is_empty() {
        let notes = e.notes.iter().map(|n| data(n).into()).collect();
        let title = say("Events: notes on the run");
        out.push(section(title, Line::default(), vec![Block::List(notes)]));
    }
    if !e.diagnostics.is_empty() {
        let mut body = diagnostics(&Rows {
            count: e.diagnostics.len(),
            rows: e.diagnostics.clone(),
        });
        body.extend((e.whose_run.iter()).map(|l| Block::Para(Line::default().sentence(l))));
        let (errors, warnings) = (count(e.errors, "error"), count(e.warnings, "warning"));
        let n = say(format!("{errors}, {warnings}"));
        out.push(section(say("Events: problems"), n, body));
    }
    out
}

fn type_section(t: &TypeSection, group_by: &[String], columns: &[String]) -> Block {
    let mut body = Vec::new();
    if let Some(o) = &t.outcome {
        body.push(Block::Para(outcome_by(o)));
    }
    if !t.out_of_scope.is_empty() {
        let said = "Out of scope of this run, by the model's rules (ADR 0046):";
        body.push(Block::Para(say(said)));
        // A list, not a table: a query may hold `|`.
        let rules = (t.out_of_scope.iter().enumerate()).map(|(k, r)| scope_rule(k, r).into());
        body.push(Block::List(rules.collect()));
    }
    if !t.sources.is_empty() {
        let rows = (t.sources.iter().enumerate()).map(|(k, src)| source(k, src));
        let heads = ["Source", "Type", "Fields", "Place", "Holds"];
        body.push(Block::Table(Table::new(heads, rows.collect())));
    }
    for g in run_tables(t) {
        counts(&mut body, g);
    }
    if !group_by.is_empty() && t.through.is_empty() {
        counts(&mut body, target_table(group_by, t));
    }
    if !t.targets.is_empty() {
        let runs = runs_of(t);
        let rows = t.targets.iter().map(|r| target(t, r, &runs)).collect();
        let heads = ["Target", "Outcome", "Events"];
        body.push(Block::Table(Table::new(heads, rows)));
    }
    if !t.through.is_empty() {
        body.push(Block::Para(say(WHAT_A_PASS_SAYS)));
    }
    for x in &t.through {
        through(&mut body, x, group_by, columns);
    }
    section(data(&t.label), data(&section_counts(t)), body)
}

fn outcome_by(o: &OutcomeRule) -> Line {
    let values = |v: &[String]| Line::join(v.iter().map(code), ", ");
    let fail = match o.fail.is_empty() {
        true => say("none"),
        false => values(&o.fail),
    };
    (say("Outcome by ").code(&o.field).say(": pass "))
        .and(values(&o.pass))
        .say("; fail ")
        .and(fail)
        .say("; any other value not concluded.")
}

fn scope_rule(k: usize, r: &ScopeRule) -> Line {
    let l = (say(format!("({}) items ", letter(k))).code(&r.items)).say(" in ");
    let l = match &r.sources {
        Some(x) => l.say("runs where ").code(x),
        None => l.say("every run"),
    };
    (l.say(": ").said(joined(&r.reason)))
        .say(" (")
        .data(&rule_counts(r))
        .say(")")
}

fn source(k: usize, src: &SourceRow) -> Vec<Line> {
    let said = [src.said.listed.clone(), src.said.more_words()];
    let said: Vec<String> = said.into_iter().filter(|t| !t.is_empty()).collect();
    let other = match src.other_commit {
        true => ", another commit",
        false => "",
    };
    vec![
        say((k + 1).to_string()),
        data(&src.source_type),
        data(&said.join(", ")),
        place(&src.file, src.line),
        say(source_counts(src)).say(other),
    ]
}

/// A table of counts under its title, and why its rows add up to more than the last.
fn counts(body: &mut Vec<Block>, g: GroupTable) {
    let capital = |mut t: String| {
        t[..1].make_ascii_uppercase();
        t
    };
    body.push(Block::Para(data(&capital(g.title)).say(":")));
    let mut rows = g.rows.iter().map(|r| r.iter().map(|c| data(c)).collect());
    body.push(Block::Table(Table {
        heads: rows.next().unwrap_or_default(),
        numbers: g.fields,
        rows: rows.collect(),
    }));
    body.extend((g.note).map(|n| Block::Para(data(&capital(n)).say("."))));
}

/// The expected run that each source is of, by name: looked up once, not for every event.
fn runs_of(t: &TypeSection) -> HashMap<usize, &str> {
    let mut out = HashMap::new();
    for r in &t.runs {
        for k in &r.sources {
            out.entry(*k).or_insert(r.name.as_str());
        }
    }
    out
}

fn target(t: &TypeSection, r: &TargetRow, runs: &HashMap<usize, &str>) -> Vec<Line> {
    let outcome = match (r.outcome, target_words(r)) {
        (None, _) => Line::default(),
        (Some(v), None) => Line::default().status(v),
        (Some(v), Some(why)) => Line::default().status(v).say(" ").data(&why),
    };
    let item = named_as(&qualified(&r.item), &r.item.title);
    vec![item, outcome, Line::stacked(result_lines(t, r, runs))]
}

/// The events of a target, a line for each: but two or more that pass and say nothing beside it
/// are counted, with their sources, whose places the table of sources has.
fn result_lines(t: &TypeSection, r: &TargetRow, runs: &HashMap<usize, &str>) -> Vec<Line> {
    let plain = |e: &EventRow| {
        e.outcome == Some(Verdict::Pass) && e.source.is_some() && e.beside.is_empty()
    };
    let passed: Vec<usize> = (r.events.iter())
        .filter(|e| plain(e))
        .filter_map(|e| e.source)
        .collect();
    let counted = passed.len() > 1;
    let mut lines: Vec<Line> = (r.events.iter())
        .filter(|e| !(counted && plain(e)))
        .map(|e| {
            #[cfg(test)]
            crate::growth::step();
            let mut l = result(t, e).say(" (").and(place(&e.file, e.line));
            if let Some(k) = e.source {
                l = l.say(format!(", source {}", k + 1));
                if let Some(run) = runs.get(&k) {
                    l = l.say(", ").data(run);
                }
            }
            l.say(")")
        })
        .collect();
    if counted {
        let n = say(format!("{} ", passed.len())).status(Verdict::Pass);
        lines.push(n.say(format!(": {}", source_numbers(&passed))));
    }
    lines
}

/// "sources 1, 3 to 8": the sources at the places `of`, as the table numbers them.
fn source_numbers(of: &[usize]) -> String {
    let mut of: Vec<usize> = of.iter().map(|k| k + 1).collect();
    of.sort_unstable();
    of.dedup();
    let parts: Vec<String> = (of.chunk_by(|a, b| a + 1 == *b))
        .map(|run| match run {
            [one] => one.to_string(),
            [a, b] => format!("{a}, {b}"),
            _ => format!("{} to {}", run[0], run[run.len() - 1]),
        })
        .collect();
    let word = if of.len() == 1 { "source" } else { "sources" };
    format!("{word} {}", parts.join(", "))
}

/// An event's outcome with the value that gave it, and what stands beside it: "fail (failed):
/// 2026-12-20, sheet 27".
fn result(t: &TypeSection, e: &EventRow) -> Line {
    let by = t.outcome.as_ref().and_then(|o| e.fields.get(&o.field));
    let said = match (e.outcome, by) {
        (Some(v), Some(by)) => (Line::default().status(v).say(" ("))
            .data(&value_text(by))
            .say(")"),
        (Some(v), None) => Line::default().status(v),
        (None, _) => say("event"),
    };
    match beside_result(t, e) {
        beside if beside.is_empty() => said,
        beside => said.say(": ").data(&beside),
    }
}

/// The items that events come to through the link `x`.
fn through(body: &mut Vec<Block>, x: &Through, group_by: &[String], columns: &[String]) {
    body.push(Block::Para(say("Through ").code(&x.link).say(":")));
    let mut list: Vec<Entry> = (x.exceptions.iter().enumerate())
        .map(|(k, e)| {
            let (by, n) = (letter(k), count(e.count, "item"));
            (say(format!("No link needed ({by}) by {n}, items ")))
                .code(crate::model::query_line(&e.items))
                .say(": ")
                .data(&e.reason)
                .into()
        })
        .collect();
    list.extend(may_be_in_line(&x.may_be_in).map(|l| data(&l).into()));
    if !list.is_empty() {
        body.push(Block::List(list));
    }
    if !group_by.is_empty() {
        counts(body, through_table(group_by, x));
    }
    // Its rows are left out with `--summary`.
    if x.items.is_empty() && x.left_out > 0 {
        return;
    }
    // Where the model reviews this link: when each was judged.
    let reviews = (x.items.iter()).any(|i| i.targets.iter().any(|l| l.review.is_some()));
    if reviews {
        body.push(Block::Para(say(REVIEW_RECORDED)));
    }
    let heads = (std::iter::once("Item"))
        .chain(columns.iter().map(String::as_str))
        .chain(["Status", "Targets"])
        .chain(reviews.then_some("Review recorded in"));
    let rows = (x.items.iter())
        .map(|i| {
            let status = Line::default().status(i.status);
            let status = match i.excused_by() {
                Some(r) => status.say(format!(" ({})", letter(r))),
                None => status,
            };
            let mut row = vec![named_as(&qualified(&i.item), &i.item.title)];
            row.extend(field_cells(columns, &i.fields));
            row.extend([status, targets(i)]);
            row.extend(reviews.then(|| review_cell(&i.targets)));
            row
        })
        .collect();
    body.push(Block::Table(Table::new(heads, rows)));
}

/// The targets of an item, and what stands beside them and is no part of its status.
fn targets(i: &StatusRow) -> Line {
    let from = (i.targets.iter()).map(|l| {
        let name = item(&l.name).say(" ");
        let said = match l.out_of_scope {
            Some(r) => name.say(out_of_scope(r)),
            None => name.status(l.outcome),
        };
        match linking_why(l) {
            why if why.is_empty() => said,
            why => said.say(" ").data(&why),
        }
    });
    let from = Line::join(from, ", ");
    let all = (std::iter::once(from).filter(|f| !f.is_empty()))
        .chain(beside_words(i).into_iter().map(|w| data(&w)));
    Line::join(all, "; ")
}

/// The commit that recorded the review of the link from each of `targets`, or that it waits for
/// one: a line for each, named where there are several.
fn review_cell(targets: &[Linking]) -> Line {
    Line::stacked((targets.iter()).filter_map(|l| {
        let said = match &l.reviewed_in {
            Some(r) => r.cell(),
            None => l.review.clone()?,
        };
        Some(match targets.len() {
            1 => data(&said),
            _ => item(&l.name).say(": ").data(&said),
        })
    }))
}
