//! How far a project is (ADR 0063): how many items are decided, linked and tested, and what
//! is left to review and to repair, in lines that every front end draws. The numbers are
//! those of `tyr info`, which takes each from the function that `tyr check`, `coverage`,
//! `review` and `events` use; here they only get their words, and the place where a UI opens
//! the items a number counts.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

mod counted;
mod tested;
mod using;

pub use counted::Counted;
pub(crate) use counted::Groups;
pub use tested::{Run, Tested, TestedSources, TestedType};
pub use using::{NOT_SERVED, UNREAD, Using, UsingRow, in_order, not_available, short};

use super::Workspace;
use super::coverage::{Doubts, RuleCoverage};
use super::events::results::Tone;
use super::info::InfoResult;
use super::scope::Scope;
use crate::diagnostic::Severity;
use crate::display::Case;
use crate::model::{FieldDef, Model};
use crate::query_builder::{
    Builder, BuilderField, Catalog, Condition, Joiner, Node, Op, Row as QueryRow, Section, Shape,
    to_cel,
};
use crate::scan::Project;

/// The items of one type, counted by a field whose type says with `done` which values mean
/// that an item is decided. `total` is the sum of the values' counts, `unset` and `invalid`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Progress {
    #[serde(rename = "type")]
    pub item_type: String,
    pub field: String,
    /// Its items that are not obsolete.
    pub total: usize,
    /// Those with a value that means done.
    pub done: usize,
    /// In the model's order.
    pub values: Vec<ValueCount>,
    /// Those without a value.
    pub unset: usize,
    /// Those with a value the type does not have.
    pub invalid: usize,
}

/// The items with one value of the field.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ValueCount {
    pub value: String,
    pub count: usize,
    /// It means done.
    pub done: bool,
}

/// The items of `project` in `scope`, counted by each field of
/// [`Model::counted_fields`]: this project's own, not the obsolete ones.
pub fn progress(project: &Project, scope: &Scope) -> Vec<Progress> {
    let mut out: Vec<Progress> = Vec::new();
    let mut of_type: HashMap<&str, Vec<usize>> = HashMap::new();
    for (t, f) in project.model.counted_fields() {
        let values = f.fixed_values().unwrap_or_default();
        of_type.entry(&t.name).or_default().push(out.len());
        out.push(Progress {
            item_type: t.name.clone(),
            field: f.name.clone(),
            total: 0,
            done: 0,
            values: (values.iter().filter_map(Value::as_str))
                .map(|v| ValueCount {
                    value: v.to_string(),
                    count: 0,
                    done: f.done.iter().any(|d| d == v),
                })
                .collect(),
            unset: 0,
            invalid: 0,
        });
    }
    if out.is_empty() {
        return out;
    }
    for it in (project.items.iter()).filter(|it| !it.obsolete && scope.contains(&it.file)) {
        for &k in of_type.get(it.item_type.as_str()).into_iter().flatten() {
            #[cfg(test)]
            crate::growth::step();
            let p = &mut out[k];
            p.total += 1;
            let Some(v) = it.fields.get(&p.field) else {
                p.unset += 1;
                continue;
            };
            // Written as the type has it, or no value of the type at all.
            match (p.values.iter_mut()).find(|x| v.as_str() == Some(x.value.as_str())) {
                Some(x) => {
                    x.count += 1;
                    p.done += usize::from(x.done);
                }
                None => p.invalid += 1,
            }
        }
    }
    out
}

/// What the project comes to, line by line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HowFar {
    pub lines: Vec<Line>,
}

/// Which line it is; they come in this order, and one that does not apply is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    NotRead,
    Decided,
    Linked,
    Tested,
    ToReview,
    ToRepair,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::NotRead,
        Kind::Decided,
        Kind::Linked,
        Kind::Tested,
        Kind::ToReview,
        Kind::ToRepair,
    ];

    /// The line's name, as every front end writes it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::NotRead => "Not read",
            Kind::Decided => "Decided",
            Kind::Linked => "Linked",
            Kind::Tested => "Tested",
            Kind::ToReview => "To review",
            Kind::ToRepair => "To repair",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// At least one.
    pub rows: Vec<Row>,
}

/// A row of a line: its parts, `, ` between them. A UI with too little room breaks it between
/// two parts, never inside one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub parts: Vec<Part>,
}

impl Row {
    /// The row as one text.
    pub fn text(&self) -> String {
        let parts: Vec<&str> = self.parts.iter().map(|p| p.text.as_str()).collect();
        parts.join(", ")
    }
}

/// A part of a row, mostly one number with its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// Never one that says that all is well: a full count is not an approval.
    pub tone: Tone,
    /// Where a UI shows what it counts.
    pub open: Option<Open>,
}

/// Where a UI shows the items or links a number counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// Search with this query, which finds as many items as the part says.
    Search(String),
    /// Check's problems.
    Problems,
    /// Check's coverage.
    Coverage,
    /// Check's results of a run, at the rows it counts, where they are known.
    Results(Option<Counted>),
    Review,
}

/// The lines for `info`, a result for `ws`, with the run a front end has: what a run says
/// stands there only for files that somebody named.
pub fn lines(ws: &Workspace, info: &InfoResult, run: Run) -> HowFar {
    let decided = decided(&ws.project().model, &info.progress);
    let all = [
        (Kind::NotRead, not_read(&info.doubts)),
        (Kind::Decided, decided),
        (Kind::Linked, linked(&info.coverage)),
        (Kind::Tested, tested::rows_of(&run, info.scope.is_some())),
        (Kind::ToReview, to_review(info)),
        (Kind::ToRepair, to_repair(info)),
    ];
    HowFar {
        lines: (all.into_iter())
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(kind, rows)| Line { kind, rows })
            .collect(),
    }
}

/// The rows of `Not read`, before the numbers that may lack an item for it: none when every place
/// is read.
fn not_read(doubts: &Doubts) -> Vec<Row> {
    let row = |n: &crate::not_read::NotRead| {
        let places = super::events::words::count_of(n.places, "place");
        let (text, tone) = match &n.project {
            None => (
                format!("{places}: the numbers below may lack items"),
                Tone::Failed,
            ),
            Some(p) => (
                format!("{places} of {p}: the numbers below may lack items of it"),
                Tone::Warn,
            ),
        };
        Row {
            parts: vec![problem(n.places, text, tone, Open::Problems)],
        }
    };
    doubts.not_read.iter().map(row).collect()
}

fn part(text: String, open: Open) -> Part {
    Part {
        text,
        tone: Tone::Plain,
        open: Some(open),
    }
}

/// `part` in the tone `wrong` when it counts something.
fn problem(n: usize, text: String, wrong: Tone, open: Open) -> Part {
    let tone = if n > 0 { wrong } else { Tone::Plain };
    Part {
        tone,
        ..part(text, open)
    }
}

/// `a`, `b or c`: `list` with `word` before the last.
fn join(list: &[String], word: &str) -> String {
    match list.split_last() {
        None => String::new(),
        Some((one, [])) => one.clone(),
        Some((last, rest)) => format!("{} {word} {last}", rest.join(", ")),
    }
}

/// `text` with `a` or `an` before it: `a unittest`.
fn with_article(text: &str) -> String {
    format!("{} {text}", crate::display::article(text))
}

/// The field's name inside a sentence: as views show it, but for the capital that starts a
/// sentence.
fn name_in_text(f: &FieldDef, m: &Model) -> String {
    let d = &m.display;
    match (&f.label, f.as_written, d.names) {
        (None, false, Case::Sentence) => {
            crate::display::styled(&f.name, Case::Lower, &d.words).into_owned()
        }
        _ => f.shown_name(d).into_owned(),
    }
}

/// The value `v` of the field inside a sentence, likewise.
fn value_in_text(f: &FieldDef, v: &str, m: &Model) -> String {
    let d = &m.display;
    match (f.labels.get(v), f.value_case.unwrap_or(d.values)) {
        (None, Case::Sentence) => crate::display::styled(v, Case::Lower, &d.words).into_owned(),
        _ => f.shown_value(d, &v.into()),
    }
}

/// The entries that have items, each with its field and what a row starts with: the item type,
/// with the field where the type is counted by several.
fn named<'a>(m: &'a Model, list: &'a [Progress]) -> Vec<(&'a Progress, &'a FieldDef, String)> {
    (list.iter().filter(|p| p.total > 0))
        .filter_map(|p| {
            let f = m.item_type(&p.item_type)?.field(&p.field)?;
            let several = list.iter().filter(|q| q.item_type == p.item_type).count() > 1;
            let name = match several {
                true => format!("{}, {}", p.item_type, name_in_text(f, m)),
                false => p.item_type.clone(),
            };
            Some((p, f, name))
        })
        .collect()
}

/// The values that mean done, in words: `approved or implemented`.
fn done_values(p: &Progress, f: &FieldDef, m: &Model) -> String {
    let done: Vec<String> = (p.values.iter().filter(|v| v.done))
        .map(|v| value_in_text(f, &v.value, m))
        .collect();
    join(&done, "or")
}

/// The rows of `Decided`: `sw_req: 41, 25 under review, 12 approved, 4 without a status`.
pub fn decided(m: &Model, list: &[Progress]) -> Vec<Row> {
    let row = |(p, f, name): (&Progress, &FieldDef, String)| {
        let search = |more: Vec<(Op, Vec<String>, bool)>| Open::Search(query(p, more));
        let mut parts = vec![part(format!("{name}: {}", p.total), search(Vec::new()))];
        for v in p.values.iter().filter(|v| v.count > 0) {
            parts.push(part(
                format!("{} {}", v.count, value_in_text(f, &v.value, m)),
                search(vec![(Op::Is, vec![v.value.clone()], false)]),
            ));
        }
        if p.done == 0 {
            parts.push(Part {
                text: format!("0 {}", done_values(p, f, m)),
                tone: Tone::Plain,
                open: None,
            });
        }
        if p.unset > 0 {
            let without = with_article(&name_in_text(f, m));
            parts.push(part(
                format!("{} without {without}", p.unset),
                search(vec![(Op::NotSet, Vec::new(), false)]),
            ));
        }
        if p.invalid > 0 {
            let all = p.values.iter().map(|v| v.value.clone()).collect();
            parts.push(problem(
                p.invalid,
                format!("{} with a value the model doesn't have", p.invalid),
                Tone::Failed,
                search(vec![(Op::IsSet, Vec::new(), false), (Op::AnyOf, all, true)]),
            ));
        }
        Row { parts }
    };
    named(m, list).into_iter().map(row).collect()
}

/// The same in short, for one line: `sw_req 12 of 41 approved`, one for each field counted,
/// named where its item type is counted by several: `need (state) 1 of 2 approved`.
pub fn decided_short(m: &Model, list: &[Progress]) -> Vec<String> {
    (named(m, list).into_iter())
        .map(|(p, f, name)| {
            let field = match name == p.item_type {
                true => String::new(),
                false => format!(" ({})", name_in_text(f, m)),
            };
            let (done, total) = (p.done, p.total);
            let values = done_values(p, f, m);
            format!("{}{field} {done} of {total} {values}", p.item_type)
        })
        .collect()
}

/// The query for the items of `p` that meet each condition on its field (negated with
/// `true`), as Search's builder writes it, so that it can read it back.
fn query(p: &Progress, conditions: Vec<(Op, Vec<String>, bool)>) -> String {
    let field = |name: &str, values: Vec<String>| BuilderField {
        name: name.to_string(),
        label: String::new(),
        phrase: String::new(),
        shape: Shape::Choice(values),
        optional: true,
        section: Section::Item,
        values_shown: Vec::new(),
    };
    let catalog = Catalog {
        fields: vec![
            field("type", vec![p.item_type.clone()]),
            field(&p.field, p.values.iter().map(|v| v.value.clone()).collect()),
        ],
        link_types: Vec::new(),
    };
    let condition = |field: &str, op: Op, values: Vec<String>, not: bool| QueryRow {
        joiner: Joiner::And,
        node: Node::Cond {
            cond: Condition {
                field: field.to_string(),
                op,
                values,
                link: None,
            },
            not,
        },
    };
    let mut b = Builder::of(true, Vec::new());
    b.root.rows = std::iter::once(condition("type", Op::Is, vec![p.item_type.clone()], false))
        .chain((conditions.into_iter()).map(|(op, v, not)| condition(&p.field, op, v, not)))
        .collect();
    to_cel(&catalog, &b)
}

/// What a rule asks of an item, in words: `a test`, `a unittest or integrationtest`,
/// `a refines link to sys_req`; and without the article, after `no`.
fn asked(r: &RuleCoverage) -> String {
    let links = std::iter::once(&r.link).chain(&r.any_of).cloned();
    let links = join(&links.collect::<Vec<_>>(), "or");
    let others = join(&r.other_types, "or");
    match (r.direction == "incoming", others.is_empty()) {
        (true, false) => others,
        (_, true) => format!("{links} link"),
        (false, false) => format!("{links} link to {others}"),
    }
}

/// The items a rule is about, in words.
fn subjects(r: &RuleCoverage, n: usize) -> String {
    match r.item_types.as_slice() {
        [any] if any == "any" => if n == 1 { "item" } else { "items" }.to_string(),
        types => join(types, "and"),
    }
}

/// The most rules with a row each: with more, those every item meets share one.
const RULES: usize = 4;

/// The rows of `Linked`, one for each coverage rule that has items: `38 of 41 sw_req have a
/// test`, in the rules' order.
fn linked(rules: &[RuleCoverage]) -> Vec<Row> {
    let shown: Vec<&RuleCoverage> = rules.iter().filter(|r| !r.no_items()).collect();
    // Two that would read the same name their link.
    let alike = |r: &RuleCoverage| {
        let same = |o: &&&RuleCoverage| (&o.item_types, asked(o)) == (&r.item_types, asked(r));
        shown.iter().filter(same).count() > 1
    };
    let is_met = |r: &RuleCoverage| {
        r.total > 0
            && r.covered == r.total
            && r.unavailable.is_empty()
            && r.doubt_lines().is_empty()
    };
    let met = shown.iter().filter(|r| is_met(r)).count();
    let together = shown.len() > RULES && met > 1;
    let mut rows: Vec<Row> = (shown.iter())
        .filter(|r| !(together && is_met(r)))
        .map(|r| linked_row(r, alike(r)))
        .collect();
    if together {
        let more = if rows.is_empty() { "" } else { "more " };
        rows.push(Row {
            parts: vec![part(
                format!("{met} {more}rules met by every item"),
                Open::Coverage,
            )],
        });
    }
    rows
}

fn linked_row(r: &RuleCoverage, name_link: bool) -> Row {
    let mut what = asked(r);
    if name_link && !what.contains(" link") {
        let links = std::iter::once(&r.link).chain(&r.any_of).cloned();
        what += &format!(" ({})", join(&links.collect::<Vec<_>>(), "or"));
    }
    let warn = |text: String| problem(1, text, Tone::Warn, Open::Coverage);
    let mut parts = Vec::new();
    let excused = r.excepted();
    if r.total > 0 {
        let verb = if r.covered == 1 { "has" } else { "have" };
        let wrong = match r.severity {
            Severity::Error if r.known() < r.missing() => Tone::Failed,
            _ => Tone::Warn,
        };
        parts.push(problem(
            r.total - r.covered,
            format!(
                "{} of {} {} {verb} {}",
                r.covered,
                r.total,
                subjects(r, r.total),
                with_article(&what)
            ),
            wrong,
            Open::Coverage,
        ));
        if r.known() > 0 {
            let text = super::known_gaps::counted(r.known());
            parts.push(part(text, Open::Coverage));
        }
        if excused > 0 {
            let need = if excused == 1 { "needs" } else { "need" };
            parts.push(part(format!("{excused} {need} none"), Open::Coverage));
        }
        parts.extend(r.may_be_in_line().filter(|_| r.covered < r.total).map(warn));
        parts.extend(r.doubt_lines().into_iter().map(warn));
    } else {
        if excused > 0 {
            let need = if excused == 1 { "needs" } else { "need" };
            let who = subjects(r, excused);
            parts.push(part(
                format!("{excused} {who} {need} no {what}"),
                Open::Coverage,
            ));
        }
        if !r.unavailable.is_empty() && r.unchecked == 0 {
            let who = subjects(r, 2);
            parts.push(warn(format!(
                "{who}: not checked for {}",
                with_article(&what)
            )));
        }
    }
    if r.unchecked > 0 {
        let who = subjects(r, r.unchecked);
        parts.push(warn(match r.total {
            0 => format!(
                "{} {who} not checked for {}",
                r.unchecked,
                with_article(&what)
            ),
            _ => format!("{} not checked", r.unchecked),
        }));
    }
    parts.extend((r.unavailable.iter()).map(|p| warn(format!("{p} not available"))));
    Row { parts }
}

/// The row of `To review`: none when the model reviews no link type.
fn to_review(info: &InfoResult) -> Vec<Row> {
    let row = |r: &super::info::ReviewCounts| {
        let changed = match r.suspect {
            1 => "1 link changed since its review".to_string(),
            n => format!("{n} links changed since their review"),
        };
        let never = format!("{} with no review recorded", r.unreviewed);
        Row {
            parts: vec![
                problem(r.suspect, changed, Tone::Warn, Open::Review),
                problem(r.unreviewed, never, Tone::Warn, Open::Review),
            ],
        }
    };
    info.review.iter().map(row).collect()
}

/// The row of `To repair`, there also when nothing is: its absence would read as not looked at.
fn to_repair(info: &InfoResult) -> Vec<Row> {
    let c = &info.check;
    let count = super::events::words::count_of;
    // A known gap is nothing to repair now; one in a field is told here, as no other line does.
    let fields = (c.known_fields > 0).then(|| {
        let known = super::known_gaps::counted(c.known_fields);
        part(format!("{known} in required fields"), Open::Problems)
    });
    vec![Row {
        parts: [
            problem(
                c.errors,
                count(c.errors, "error"),
                Tone::Failed,
                Open::Problems,
            ),
            problem(
                c.warnings,
                count(c.warnings, "warning"),
                Tone::Warn,
                Open::Problems,
            ),
        ]
        .into_iter()
        .chain(fields)
        // No problem, but a gate with `--strict` fails on it.
        .chain((c.only_strict > 0).then(|| Part {
            tone: Tone::Muted,
            ..part(super::check::shown::counted(c.only_strict), Open::Problems)
        }))
        .collect(),
    }]
}

impl HowFar {
    /// The lines as a browser shows them at `now`, a while after the server made them of a run
    /// judged `at` (0: none, or not yet), with why that run may be out of date (`doubt`), where
    /// the browser knows of a change the answer does not.
    pub fn later(mut self, at: u64, now: u64, doubt: Option<&str>) -> HowFar {
        let tested = |l: &&mut Line| l.kind == Kind::Tested;
        if let Some(l) = self.lines.iter_mut().find(tested) {
            tested::later(&mut l.rows, at, now, doubt);
        }
        self
    }
}

/// What the web UI's first page shows, one answer of one state of the project: the numbers of
/// `tyr info` as JSON, the lines, and when the run in them was judged (0: none, or not yet).
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub info: Value,
    pub lines: HowFar,
    pub at: u64,
}

impl Page {
    pub fn to_json(&self) -> Value {
        json!({"info": self.info, "lines": self.lines.to_json(), "at": self.at})
    }

    /// What [`Page::to_json`] wrote; `None` for anything else.
    pub fn read(v: &Value) -> Option<Page> {
        Some(Page {
            info: v.get("info")?.clone(),
            lines: HowFar::read(&v["lines"])?,
            at: v["at"].as_u64()?,
        })
    }
}

/// Written and read by hand, as [`super::events::results::Shown`] is: for the browser, whose
/// code serde would make larger.
impl Row {
    fn to_json(&self) -> Value {
        let part = |p: &Part| {
            let mut v = json!({"text": p.text});
            if p.tone != Tone::Plain {
                v["tone"] = json!(tone_name(p.tone));
            }
            let open = match &p.open {
                None => return v,
                Some(Open::Search(q)) => {
                    v["query"] = json!(q);
                    "search"
                }
                Some(Open::Problems) => "problems",
                Some(Open::Coverage) => "coverage",
                Some(Open::Results(c)) => {
                    if let Some(c) = c {
                        v["counted"] = json!(c.line());
                    }
                    "results"
                }
                Some(Open::Review) => "review",
            };
            v["open"] = json!(open);
            v
        };
        Value::Array(self.parts.iter().map(part).collect())
    }

    fn read(v: &Value) -> Option<Row> {
        let part = |v: &Value| {
            Some(Part {
                text: v["text"].as_str()?.to_string(),
                tone: match v.get("tone") {
                    None => Tone::Plain,
                    Some(t) => (TONES.iter()).find(|(_, n)| t == n)?.0,
                },
                open: match v.get("open").map(Value::as_str) {
                    None => None,
                    Some(Some("search")) => Some(Open::Search(v["query"].as_str()?.to_string())),
                    Some(Some("problems")) => Some(Open::Problems),
                    Some(Some("coverage")) => Some(Open::Coverage),
                    Some(Some("results")) => {
                        let c = v.get("counted").and_then(Value::as_str);
                        Some(Open::Results(c.and_then(Counted::read)))
                    }
                    Some(Some("review")) => Some(Open::Review),
                    Some(_) => return None,
                },
            })
        };
        let parts = v.as_array()?.iter().map(part).collect::<Option<_>>()?;
        Some(Row { parts })
    }
}

impl HowFar {
    pub fn to_json(&self) -> Value {
        (self.lines.iter())
            .map(|l| json!({"name": l.kind.name(), "rows": l.rows.iter().map(Row::to_json).collect::<Vec<_>>()}))
            .collect()
    }

    /// What [`HowFar::to_json`] wrote; `None` for anything else.
    pub fn read(v: &Value) -> Option<HowFar> {
        let line = |v: &Value| {
            Some(Line {
                kind: *(Kind::ALL.iter()).find(|k| v["name"] == k.name())?,
                rows: v["rows"]
                    .as_array()?
                    .iter()
                    .map(Row::read)
                    .collect::<Option<_>>()?,
            })
        };
        let lines = v.as_array()?.iter().map(line).collect::<Option<_>>()?;
        Some(HowFar { lines })
    }
}

/// The names of the tones but the plain one, which is left out.
const TONES: [(Tone, &str); 4] = [
    (Tone::Muted, "muted"),
    (Tone::Warn, "warn"),
    (Tone::Strong, "strong"),
    (Tone::Failed, "failed"),
];

fn tone_name(t: Tone) -> &'static str {
    (TONES.iter()).find(|(x, _)| *x == t).map_or("", |(_, n)| n)
}

#[cfg(test)]
mod tests;
