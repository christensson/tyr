//! `tyr report` as a document for a reader: [`ReportResult::tree`] says it once as a tree of
//! blocks ([`tree`]), which [`markdown`] writes as Markdown to be posted on a code host or
//! archived, and [`html`] as one page for a browser. The Markdown's first line is the marker
//! `<!-- tyr-report -->` that a pipeline finds its comment by, and it has no colour (ADR 0074).

use crate::api::became::Became;
use crate::api::events::words::count_of;
use crate::api::history::Outside;
use crate::api::history::outside::{NAMED, shown_name};
use crate::api::report::{
    Affected, Change, Mode, ModelChanges, Named, OpenLink, ReportResult, Rows, VersionInfo,
};
use crate::diagnostic::Diagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tree::{Block, Line, Report, Section, Table, code, data, item, link_state, say, strong};

mod baseline;
mod change;
mod code;
mod events;
#[cfg(not(target_arch = "wasm32"))]
pub mod file;
pub mod html;
mod manifest;
pub mod markdown;
pub mod no_tags;
mod texts;
pub mod tree;
mod verdict;

pub use markdown::{cell, field_line, marked, title_and_name};

/// The first line of every report in Markdown, the second of a page.
pub const MARKER: &str = "<!-- tyr-report -->";

/// How a report for a reader is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    Markdown,
    #[default]
    Html,
}

impl Form {
    /// The ending of a file of this form, by which `--out` knows it.
    pub fn ending(self) -> &'static str {
        match self {
            Form::Markdown => "md",
            Form::Html => "html",
        }
    }
}

/// The last line of the report with its end, where it has a verdict.
pub fn verdict_line(r: &ReportResult) -> Option<String> {
    let v = r.verdict.as_ref()?;
    Some(markdown::text_line(&verdict::last_line(v)))
}

impl ReportResult {
    /// The report as Markdown.
    pub fn markdown(&self) -> String {
        markdown::report(&self.tree(), self.marks)
    }

    /// The report as one page of HTML, which needs no other file.
    pub fn html(&self) -> String {
        html::page(&self.tree())
    }

    /// The report as a tree of blocks, for a writer.
    pub fn tree(&self) -> Report {
        let mut blocks = Vec::new();
        if let Some(v) = &self.verdict {
            blocks.extend(verdict::blocks(self, v));
        }
        // The manifest, always.
        let facts = vec![Block::Facts(manifest::facts(self))];
        blocks.push(section(say("Manifest"), Line::default(), facts));
        let base = self.base.as_ref();
        if let Some(items) = &self.items {
            blocks.push(baseline::items(items, &self.decided));
        }
        if let Some(rules) = &self.trace {
            blocks.push(baseline::trace(rules, &self.columns));
        }
        if let Some(o) = &self.open {
            blocks.push(baseline::open(o, &self.columns));
        }
        blocks.extend(self.reviewed.as_ref().map(baseline::reviewed));
        if let Some(e) = &self.events {
            blocks.extend(events::sections(e, &self.columns));
        }
        blocks.extend(self.since.as_ref().map(|s| baseline::since(s, base)));
        blocks.extend(self.changed.as_ref().map(|c| change::changed(self, c)));
        let decided = self.decided_changed.as_ref();
        blocks.extend(decided.map(|r| change::decided_changed(r, base)));
        blocks.extend(self.impact.as_ref().map(change::impact));
        blocks.extend(self.findings.as_ref().map(change::findings));
        blocks.extend(self.gaps.as_ref().map(|g| change::gaps(g)));
        blocks.extend(self.reviews.as_ref().map(change::reviews));
        let kept = self.reviews_kept.as_ref();
        blocks.extend(kept.map(|r| change::reviews_kept(r, base)));
        blocks.extend(self.model.as_ref().map(change::model_section));
        blocks.extend(change::inputs(self));
        if !self.notes.is_empty() {
            blocks.push(Block::Notes(self.notes.iter().map(|n| data(n)).collect()));
        }
        let kind = match self.mode {
            Mode::Baseline => "baseline",
            Mode::Change => "change",
        };
        let title = format!("tyr report: {kind}");
        Report {
            page_title: match &self.project {
                Some(name) => format!("{}: {kind} report", tree::joined(name)),
                None => title.clone(),
            },
            title,
            shared: self.shared_names.clone(),
            blocks,
            last: self.verdict.as_ref().map(verdict::last_line),
        }
    }
}

fn section(title: Line, count: Line, body: Vec<Block>) -> Block {
    Block::Section(Section {
        folded: true,
        title,
        count,
        body,
    })
}

fn count(n: usize, what: &str) -> String {
    count_of(n, what)
}

fn short(id: &str) -> &str {
    &id[..id.len().min(12)]
}

/// Where something stands: `reqs/brake.md:12`.
fn place(file: &str, line: usize) -> Line {
    data(file).say(format!(":{line}"))
}

fn more_line<T>(rows: &Rows<T>) -> Option<Line> {
    match rows.more() {
        0 => None,
        n => Some(say(format!(
            "… and {n} more: the full report has them all."
        ))),
    }
}

/// `… and N more`, below a table that was cut.
fn more<T>(rows: &Rows<T>) -> Option<Block> {
    more_line(rows).map(Block::Para)
}

fn more_inline<T>(rows: &Rows<T>) -> String {
    match rows.more() {
        0 => String::new(),
        n => format!(" … and {n} more"),
    }
}

fn names(list: &[Named]) -> Line {
    Line::join(list.iter().map(|n| item(&n.name)), ", ")
}

/// The names, and how many more; or with `summary`, which leaves them out, how many there are.
fn names_or_count(rows: &Rows<Named>) -> Line {
    match rows.rows.is_empty() {
        true => say(rows.count.to_string()),
        false => names(&rows.rows).say(more_inline(rows)),
    }
}

fn named_as(name: &str, title: &str) -> Line {
    strong(item(name)).say(" ").title(title)
}

fn named(n: &Named) -> Line {
    named_as(&n.name, &n.title)
}

fn diagnostics(list: &Rows<Diagnostic>) -> Vec<Block> {
    if list.rows.is_empty() {
        return Vec::new();
    }
    let rows = (list.rows.iter())
        .map(|d| {
            vec![
                Line::default().status(d.severity),
                code(d.code.as_str()),
                d.item.as_deref().map(item).unwrap_or_default(),
                place(&d.file, d.line),
                data(&d.message),
            ]
        })
        .collect();
    let heads = ["Severity", "Code", "Item", "Place", "Message"];
    let table = Block::Table(Table::new(heads, rows));
    std::iter::once(table).chain(more(list)).collect()
}

fn links(list: &Rows<OpenLink>) -> Vec<Block> {
    if list.rows.is_empty() {
        return Vec::new();
    }
    let rows = (list.rows.iter())
        .map(|l| {
            vec![
                item(&l.item),
                data(&l.link_type),
                item(&l.target),
                link_state(&l.state),
                data(&l.reason),
            ]
        })
        .collect();
    let heads = ["Item", "Link", "Target", "State", "Why"];
    let table = Block::Table(Table::new(heads, rows));
    std::iter::once(table).chain(more(list)).collect()
}

/// The cells of the columns that `--field` names; empty for a field that the item, or its
/// type, does not have.
fn field_cells<'a>(
    columns: &'a [String],
    fields: &'a BTreeMap<String, String>,
) -> impl Iterator<Item = Line> + 'a {
    (columns.iter()).map(|c| fields.get(c).map(|v| data(v)).unwrap_or_default())
}

/// Items with the fields asked for, and how many more there are.
fn field_table(columns: &[String], items: &Rows<Named>) -> Vec<Block> {
    let heads = std::iter::once("Item").chain(columns.iter().map(String::as_str));
    let rows = (items.rows.iter())
        .map(|n| {
            (std::iter::once(named(n)))
                .chain(field_cells(columns, &n.fields))
                .collect()
        })
        .collect();
    let table = Block::Table(Table::new(heads, rows));
    std::iter::once(table).chain(more(items)).collect()
}

fn change_word(c: Change, became: Option<Became>) -> &'static str {
    match c {
        _ if became.is_some() => became.map_or("", Became::words),
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Retired => Became::NowObsolete.words(),
        Change::Removed => "removed",
    }
}

/// The base by the name it was given.
fn at_base(base: Option<&VersionInfo>) -> Line {
    base.map_or_else(|| say("the base"), |b| data(&b.rev))
}

/// `45 reviews stand though the item they are written in changed since v1.0`.
fn kept_line(n: usize, base: Option<&VersionInfo>) -> Line {
    let (stand, they) = match n {
        1 => ("stands", "it is"),
        _ => ("stand", "they are"),
    };
    say(format!(
        "{} {stand} though the item {they} written in changed since ",
        count(n, "review")
    ))
    .and(at_base(base))
}

/// The tests whose code changed and whose item did not, in a line; nothing without one.
fn test_code(rows: Option<&Rows<Named>>) -> Option<Block> {
    let rows = rows?;
    let items = match rows.count {
        1 => "its item did not",
        _ => "their items did not",
    };
    let tests = count(rows.count, "test");
    let l = say(format!("The code below {tests} changed, {items}"));
    Some(Block::Para(match rows.rows.is_empty() {
        true => l,
        false => l.say(": ").and(names_or_count(rows)),
    }))
}

/// The files changed outside of items, in tyr's words with their names as code.
fn outside_words(o: &Outside) -> Line {
    // Between signs that a shown name can't hold.
    Line::default().split(&o.words_as(|name| format!("\0{name}\0")), '\0')
}

/// The files changed outside of items, a line each; nothing where none did.
fn outside(o: Option<&Outside>) -> Vec<Block> {
    let Some(o) = o else {
        return Vec::new();
    };
    // At most three are named in a line of their own.
    if o.files.len() <= NAMED {
        return vec![Block::Para(say("Outside of items, ").and(outside_words(o)))];
    }
    let counted = o.counted();
    let mut out = vec![
        Block::Para(say(format!("Outside of items, {counted}:"))),
        Block::List(o.files.iter().map(|f| code(shown_name(f)).into()).collect()),
    ];
    let others = o.in_other_projects;
    let mut rest = Vec::new();
    match o.count.saturating_sub(o.files.len() + others) {
        0 => {}
        n => rest.push(format!("{n} more")),
    }
    match others {
        0 => {}
        1 => rest.push("1 in the folder of another project".to_string()),
        n => rest.push(format!("{n} in folders of other projects")),
    }
    if !rest.is_empty() {
        out.push(Block::Para(say(format!("and {}", rest.join(", and ")))));
    }
    out
}

/// `, 1 more changed itself`, or nothing.
fn also_changed(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {}", crate::api::history::also_changed(n)),
    }
}

/// The items affected downstream, then the upstream ones linked to a change.
fn affected(list: &Rows<Affected>, upstream: Option<&Rows<Affected>>) -> Vec<Block> {
    let mut out = affected_table("Affected", list);
    out.extend(upstream.map_or_else(Vec::new, |u| {
        affected_table("Upstream, linked to a change", u)
    }));
    out
}

fn affected_table(title: &str, list: &Rows<Affected>) -> Vec<Block> {
    if list.rows.is_empty() {
        return Vec::new();
    }
    let rows = (list.rows.iter())
        .map(|a| {
            let via = data(&a.link).say(" ").and(item(&a.via));
            let mark = crate::api::history::review_mark(a.review.as_deref(), a.reviewed);
            vec![
                named(&a.item),
                say(a.distance.to_string()),
                match mark {
                    Some(m) => via.say(" (").data(m).say(")"),
                    None => via,
                },
            ]
        })
        .collect();
    let table = Block::Table(Table::new([title, "Distance", "Via"], rows));
    std::iter::once(table).chain(more(list)).collect()
}

/// What changed in the model: first what its tool owner must read.
fn model(m: &ModelChanges) -> Vec<Block> {
    let capital = crate::api::link::asking::capital(m.what);
    let sentence = |l: &String| Line::default().sentence(l).into();
    let mut out = Vec::new();
    let mut put = |title: &str, entries: Vec<_>| {
        if !entries.is_empty() {
            out.push(Block::Para(strong(say(format!("{title}:")))));
            out.push(Block::List(entries));
        }
    };
    put(
        "Rules weakened (for the tool owner)",
        m.weakened.iter().map(sentence).collect(),
    );
    put(
        "Exceptions changed (for the tool owner)",
        m.exceptions_changed.iter().map(sentence).collect(),
    );
    put(&capital, m.lines.iter().map(|l| code(l).into()).collect());
    let notes = m.notes.iter().map(|n| Block::Para(say("Note: ").data(n)));
    out.extend(notes);
    out
}

#[cfg(test)]
mod tests;
