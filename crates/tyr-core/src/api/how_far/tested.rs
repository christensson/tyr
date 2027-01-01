//! What a run says of the project (ADR 0063): the counts of the one judgement `tyr events`
//! makes of the files somebody named, and the lines a front end shows of them. Nothing here
//! looks at an event: what a status or an outcome is stands in the judgement.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use schemars::JsonSchema;
use serde::Serialize;

use super::{Groups, Open, Part, Row};
use crate::api::ItemSummary;
use crate::api::Workspace;
use crate::api::events::open::TARGETS;
use crate::api::events::results::{
    NOT_THE_EVIDENCE, PROBLEMS, Shown, TARGETS_PASS, Tone, WHOLE_RUN, judged_ago,
};
use crate::api::events::words::{Doubts, count_of, made_elsewhere, outdated_beside};
use crate::api::events::{EventsResult, Status, TypeSection, Verdict};
use crate::api::report::{EventTypeVerdict, event_type_verdicts};
use crate::api::stamp::FileStamp;

/// The counts of a run, as `tyr events` judges it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Tested {
    /// As `tyr events` ends: no error in the events. Not that all pass.
    pub ok: bool,
    /// There are results, and every outcome and status of the run is pass or excused by a model rule.
    pub all_pass: bool,
    pub errors: usize,
    pub warnings: usize,
    pub files: Vec<FileStamp>,
    /// The sources of the run by their type and commit.
    pub sources: Vec<TestedSources>,
    pub types: Vec<TestedType>,
    /// Which of several files hold no event, as `tyr events` says it.
    #[serde(skip)]
    without_events: Option<String>,
    /// The rows a UI lists, by which a number opens those it counts; none where nothing opens.
    #[serde(skip)]
    pub(crate) groups: Groups,
    /// The command that lists what is counted.
    #[serde(skip)]
    pub command: crate::shell::Word,
}

/// The sources of a run of one type that name the same commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TestedSources {
    #[serde(rename = "type")]
    pub source_type: String,
    /// As written; absent: they name none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// It is another commit than the project's last one.
    pub other_commit: bool,
    pub count: usize,
}

/// An event type's counts, as `tyr report --events` gives them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TestedType {
    #[serde(flatten)]
    pub counts: EventTypeVerdict,
    /// The model says which of its events pass; else they are only listed.
    #[serde(skip)]
    judged: bool,
    /// Every outcome and status of it is pass or excused.
    #[serde(skip)]
    all_pass: bool,
    /// With `through`: how many targets of each outcome but pass are in the status of no item,
    /// such as a failing test that links to nothing.
    #[serde(skip)]
    alone: BTreeMap<Verdict, usize>,
    /// How many passed, are outdated and make no item an outdated pass: below no item, and
    /// below items of another status, such as one that another test fails.
    #[serde(skip)]
    alone_outdated: [usize; 2],
    /// The item type of the targets, and of the items through each link; `None`: several.
    #[serde(skip)]
    target_type: Option<String>,
    #[serde(skip)]
    item_types: BTreeMap<String, Option<String>>,
    /// The links of `through` over which a target of this project passes with no review
    /// recorded: Review lists them.
    #[serde(skip)]
    to_review: BTreeSet<String>,
}

/// The one type of `items`, with its project's id where that is another; `None`: several.
fn one_type<'a>(mut items: impl Iterator<Item = &'a ItemSummary>) -> Option<String> {
    let of = |it: &ItemSummary| match &it.project {
        Some(p) => format!("{p}:{}", it.item_type),
        None => it.item_type.clone(),
    };
    let first = of(items.next()?);
    items.all(|it| of(it) == first).then_some(first)
}

/// The targets of `t` that do not pass and stand below no item counted, by outcome; and how many
/// passed, are outdated and make no item counted an outdated pass: of those below none, and of
/// the others.
fn alone(ws: &Workspace, t: &TypeSection) -> (BTreeMap<Verdict, usize>, [usize; 2]) {
    let (mut out, mut outdated) = (BTreeMap::new(), [0; 2]);
    if t.through.is_empty() {
        return (out, outdated);
    }
    // By project too: a copy of an item has the same id.
    let mut linked: HashSet<(Option<String>, String)> = HashSet::new();
    let mut told: HashSet<(Option<String>, String)> = HashSet::new();
    for i in t.through.iter().flat_map(|x| &x.items) {
        for l in &i.targets {
            let it = ws.summary_ref(l.at);
            let at = (it.project, it.id);
            if i.status == Status::OutdatedPass && l.outdated() {
                told.insert(at.clone());
            }
            linked.insert(at);
        }
    }
    for row in &t.targets {
        let at = (row.item.project.clone(), row.item.id.clone());
        let below = linked.contains(&at);
        if row.outdated() && !told.contains(&at) {
            outdated[usize::from(below)] += 1;
        }
        match row.outcome.filter(|_| !below) {
            Some(v) if v != Verdict::Pass => *out.entry(v).or_default() += 1,
            _ => {}
        }
    }
    // Where results are expected in named runs, one without any is missing.
    if let Some(w) = t.without_result.as_ref().filter(|_| !t.runs.is_empty())
        && !w.unlinked.is_empty()
    {
        *out.entry(Verdict::None).or_default() += w.unlinked.len();
    }
    (out, outdated)
}

impl Tested {
    /// The counts of `r`, a run judged whole for `ws` (no query, nothing left out);
    /// `command` lists them.
    pub(crate) fn of(ws: &Workspace, r: &EventsResult, command: crate::shell::Word) -> Tested {
        let model = &ws.project().model;
        // A source stands in the section of each event type it holds.
        let mut places: BTreeMap<(&str, usize), TestedSources> = BTreeMap::new();
        for s in r.types.iter().flat_map(|t| &t.sources) {
            let field = (model.event_source(&s.source_type)).and_then(|d| d.commit.as_ref());
            let commit = field.and_then(|f| s.fields.get(f)?.as_str());
            let one = (places.entry((&s.file, s.line))).or_insert_with(|| TestedSources {
                source_type: s.source_type.clone(),
                commit: commit.map(str::to_string),
                other_commit: false,
                count: 1,
            });
            one.other_commit |= s.other_commit;
        }
        let mut sources: Vec<TestedSources> = Vec::new();
        for s in places.into_values() {
            let same = |o: &&mut TestedSources| {
                (&o.source_type, &o.commit, o.other_commit)
                    == (&s.source_type, &s.commit, s.other_commit)
            };
            match sources.iter_mut().find(same) {
                Some(o) => o.count += 1,
                None => sources.push(s),
            }
        }
        Tested {
            ok: r.ok,
            all_pass: r.all_pass,
            errors: r.errors,
            warnings: r.warnings,
            files: (r.files.iter())
                .map(|f| FileStamp {
                    file: f.file.clone(),
                    sha256: f.sha256.clone(),
                })
                .collect(),
            sources,
            types: (r.types.iter().zip(event_type_verdicts(r)))
                .map(|(t, counts)| (t, counts, alone(ws, t)))
                .map(|(t, counts, (alone, alone_outdated))| TestedType {
                    counts,
                    judged: t.outcome.is_some(),
                    all_pass: t.all_pass(),
                    alone,
                    alone_outdated,
                    // Also of those without an event, which are only counted.
                    target_type: (model.event_type(&t.event_type))
                        .and_then(|e| <[String; 1]>::try_from(e.targets.clone()).ok())
                        .map(|[one]| one),
                    item_types: (t.through.iter())
                        .map(|x| (x.link.clone(), one_type(x.items.iter().map(|i| &i.item))))
                        .collect(),
                    to_review: (t.through.iter())
                        .filter(|x| {
                            (x.items.iter().filter(|i| i.passes_unreviewed()))
                                .flat_map(|i| &i.targets)
                                .any(|l| l.unreviewed && l.is_local())
                        })
                        .map(|x| x.link.clone())
                        .collect(),
                })
                .collect(),
            without_events: r.without_events(),
            groups: Groups::default(),
            command,
        }
    }
}

/// The run a front end has.
pub enum Run<'a> {
    /// Nobody named files.
    None,
    /// One judged for this answer.
    Judged(&'a Tested),
    /// One a UI keeps, as it shows it at `now` (seconds since 1970).
    Kept { shown: &'a Shown, now: u64 },
}

/// The rows of `run`, none without one; `in_part`: only a part of the project is shown.
pub(super) fn rows_of(run: &Run, in_part: bool) -> Vec<Row> {
    match run {
        Run::None => Vec::new(),
        Run::Judged(t) => rows(t, in_part),
        Run::Kept { shown, now } => kept(shown, *now, in_part),
    }
}

fn part(tone: Tone, text: impl Into<String>) -> Part {
    Part {
        text: text.into(),
        tone,
        open: Some(Open::Results(None)),
    }
}

/// The part `p`, opening the rows it counts: `n` of the group `group`, those of the word `of`.
fn counts(p: Part, t: &Tested, n: usize, (group, of): (&str, &str), title: String) -> Part {
    Part {
        open: Some(Open::Results(t.groups.counted(n, group, of, title))),
        ..p
    }
}

fn row(tone: Tone, text: impl Into<String>) -> Row {
    Row {
        parts: vec![part(tone, text)],
    }
}

fn kept(shown: &Shown, now: u64, in_part: bool) -> Vec<Row> {
    if shown.none.is_some() {
        return Vec::new();
    }
    let r = &shown.results;
    if shown.at == 0 {
        return vec![match &shown.stale {
            Some(why) => row(Tone::Warn, why),
            None => row(Tone::Muted, JUDGING),
        }];
    }
    // First, before a number that may be wrong by now.
    let mut out: Vec<Row> = (shown.stale.iter()).map(|why| doubted(why)).collect();
    if let Some(why) = &r.refused {
        out.push(row(Tone::Warn, why));
        return out;
    }
    out.extend(r.tested.iter().flat_map(|t| rows(t, in_part)));
    if r.version.is_some() {
        out.push(row(Tone::Muted, format!("judged {}", r.against)));
    }
    out.push(when_judged(shown.at, now));
    out
}

const JUDGING: &str = "judging…";

/// What the row says first that tells why the numbers below it may be wrong by now.
const DOUBT: &str = "may be out of date: ";

fn doubted(why: &str) -> Row {
    row(Tone::Warn, format!("{DOUBT}{why}"))
}

fn when_judged(at: u64, now: u64) -> Row {
    let when = judged_ago(at, now);
    row(Tone::Muted, format!("{when}; {NOT_THE_EVIDENCE}"))
}

/// The rows of a run judged `at`, as they are to be shown at `now`, a while after they were
/// made: how long ago it was judged, and first why that may be out of date, where the one who
/// shows them knows of a `doubt`.
pub(super) fn later(rows: &mut Vec<Row>, at: u64, now: u64, doubt: Option<&str>) {
    // Not judged yet: they say so, or why not.
    if at == 0 {
        if let ([only], Some(why)) = (rows.as_mut_slice(), doubt)
            && only.text() == JUDGING
        {
            *only = row(Tone::Warn, why);
        }
        return;
    }
    if let Some(last) = rows.last_mut()
        && last.text().ends_with(NOT_THE_EVIDENCE)
    {
        *last = when_judged(at, now);
    }
    if let Some(why) = doubt {
        if rows.first().is_some_and(|r| r.text().starts_with(DOUBT)) {
            rows.remove(0);
        }
        rows.insert(0, doubted(why));
    }
}

/// The counts of each event type, a row each, then what they were made of.
fn rows(t: &Tested, in_part: bool) -> Vec<Row> {
    let judged: Vec<&TestedType> = t.types.iter().filter(|x| x.judged).collect();
    let mut out: Vec<Row> = Vec::new();
    for x in &judged {
        let label = match judged.len() {
            1 => String::new(),
            _ => format!("{}: ", x.counts.label),
        };
        out.extend(type_rows(t, x, &label));
    }
    if judged.is_empty() {
        let why = match t.types.iter().map(|x| x.counts.events).sum::<usize>() {
            0 => "no events in the files",
            _ => "no event type has an outcome",
        };
        out.push(row(Tone::Warn, why));
    }
    let parts = made_of(t, in_part);
    if !parts.is_empty() {
        out.push(Row { parts });
    }
    out
}

/// The statuses and outcomes in the order they are said; the pass comes before them.
const AFTER_PASS: [Status; 8] = [
    Status::Fail,
    Status::NotConcluded,
    Status::Partly,
    Status::None,
    Status::NoLink,
    Status::OutdatedPass,
    Status::OutOfScope,
    Status::NoLinkNeeded,
];

/// What `n` counted things of one type, or of several, are called.
fn called(n: usize, of: &Option<String>, several: &str) -> String {
    match of {
        Some(t) => format!("{n} {t}"),
        None => count_of(n, several),
    }
}

fn type_rows(t: &Tested, x: &TestedType, label: &str) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    // As the headings of Results name a section.
    let title = |link: Option<&str>| match link {
        Some(l) if x.counts.through.len() > 1 => format!("{} through {l}", x.counts.label),
        _ if t.types.len() > 1 => x.counts.label.clone(),
        _ => String::new(),
    };
    for (link, counts) in &x.counts.through {
        let through = match x.counts.through.len() {
            1 => String::new(),
            _ => format!("through {link}: "),
        };
        let of = x.item_types.get(link).cloned().flatten();
        let what = called(counts.values().sum(), &of, "item");
        out.push(counts_row(
            &format!("{label}{through}{what}"),
            &|s| counts.get(&s).copied().unwrap_or(0),
            &|p, n, s| self::counts(p, t, n, (s.word(), ""), title(Some(link))),
        ));
    }
    if x.counts.through.is_empty() {
        let c = |v: Verdict| x.counts.outcomes.get(&v).copied().unwrap_or(0);
        let all = x.counts.targets + x.counts.without_result;
        let what = called(all, &x.target_type, "item");
        out.push(counts_row(
            &format!("{label}{what}"),
            &|s| match s {
                Status::Pass => c(Verdict::Pass),
                Status::Fail => c(Verdict::Fail),
                Status::NotConcluded => c(Verdict::NotConcluded),
                Status::Partly => c(Verdict::Partly),
                Status::None => c(Verdict::None) + x.counts.without_result,
                _ => 0,
            },
            &|p, n, s| {
                let group = match s {
                    Status::Pass => (TARGETS_PASS, ""),
                    s => (TARGETS, s.word()),
                };
                self::counts(p, t, n, group, title(None))
            },
        ));
    }
    // What no item's status shows.
    if let Some(last) = out.last_mut() {
        for (v, n) in &x.alone {
            let tone = match v {
                Verdict::Fail => Tone::Failed,
                _ => Tone::Warn,
            };
            let word = match v {
                Verdict::None => Status::None.of_a_project(),
                v => v.word(),
            };
            let p = part(tone, format!("{n} {word} outside these items"));
            (last.parts).push(counts(p, t, *n, (TARGETS, v.word()), title(None)));
        }
        for (n, place) in x.alone_outdated.iter().zip(["outside", "below"]) {
            if *n > 0 {
                let word = Status::OutdatedPass.word();
                let said = format!("{n} {word} {place} these items");
                last.parts.push(part(Tone::Warn, said));
            }
        }
    }
    let says_so = |r: &Row| r.parts.iter().any(|p| p.tone != Tone::Plain);
    if !x.all_pass
        && !out.iter().any(says_so)
        && let Some(last) = out.last_mut()
    {
        last.parts
            .push(part(Tone::Warn, "not all of the run passes"));
    }
    if x.counts.through.is_empty() {
        let pass = x.counts.outcomes.get(&Verdict::Pass).copied().unwrap_or(0);
        let said = outdated_beside(x.counts.pass_outdated, pass);
        (out[0].parts).splice(1..1, said.map(|said| part(Tone::Warn, said)));
    }
    // A pass all the same, so said after what the others are looked at for.
    for (row, (link, counts)) in out.iter_mut().zip(&x.counts.through) {
        let pass = counts.get(&Status::Pass).copied().unwrap_or(0);
        let doubts = Doubts::of(&x.counts, link);
        if let Some(said) = doubts.beside(pass) {
            let mut said = part(Tone::Warn, said);
            if doubts.unreviewed > 0 && x.to_review.contains(link) {
                said.open = Some(Open::Review);
            }
            row.parts.insert(1, said);
        }
    }
    out
}

/// `41 sw_req: 35 pass, 4 fail, 2 not run`: how many are of each status, the pass first, also
/// when there is none.
/// Each part opens what `opens` says.
fn counts_row(
    what: &str,
    count: &dyn Fn(Status) -> usize,
    opens: &dyn Fn(Part, usize, Status) -> Part,
) -> Row {
    let pass = count(Status::Pass);
    let first = part(Tone::Plain, format!("{what}: {pass} pass"));
    let mut parts = vec![opens(first, pass, Status::Pass)];
    for s in AFTER_PASS {
        let n = count(s);
        if n == 0 {
            continue;
        }
        let tone = match s {
            Status::Fail => Tone::Failed,
            s if s.accepted() => Tone::Plain,
            _ => Tone::Warn,
        };
        let p = part(tone, format!("{n} {}", s.of_a_project()));
        parts.push(opens(p, n, s));
    }
    Row { parts }
}

/// The run's commits, and what makes its counts less sure than they look.
fn made_of(t: &Tested, in_part: bool) -> Vec<Part> {
    const SHOWN: usize = 3;
    let mut parts = Vec::new();
    let mut commits: Vec<&str> = Vec::new();
    for c in t.sources.iter().filter_map(|s| s.commit.as_deref()) {
        // A commit in short; anything else, a date too, as it is written.
        let is_id = c.bytes().all(|b| b.is_ascii_hexdigit())
            && (c.len() >= 12 || c.bytes().any(|b| b.is_ascii_alphabetic()));
        let short = c.get(..7).filter(|_| is_id).unwrap_or(c);
        if !commits.contains(&short) {
            commits.push(short);
        }
    }
    if !commits.is_empty() {
        let more = match commits.len().saturating_sub(SHOWN) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        let word = if commits.len() == 1 {
            "commit"
        } else {
            "commits"
        };
        commits.truncate(SHOWN);
        let said = format!("{word} {}{more}", commits.join(", "));
        parts.push(part(Tone::Plain, said));
    }
    let of = |f: &dyn Fn(&TestedSources) -> bool| -> usize {
        t.sources.iter().filter(|s| f(s)).map(|s| s.count).sum()
    };
    let all = of(&|_| true);
    match of(&|s| s.commit.is_none()) {
        0 => {}
        n if n == all => parts.push(part(Tone::Muted, "commit not named")),
        n => parts.push(part(
            Tone::Muted,
            format!("{n} of {all} sources name no commit"),
        )),
    }
    parts.extend(made_elsewhere(of(&|s| s.other_commit), all).map(|w| part(Tone::Warn, w)));
    for (n, what, tone) in [
        (t.errors, "error", Tone::Failed),
        (t.warnings, "warning", Tone::Warn),
    ] {
        if n > 0 {
            let p = part(tone, format!("{} in the events", count_of(n, what)));
            parts.push(counts(p, t, n, (PROBLEMS, what), String::new()));
        }
    }
    parts.extend(t.without_events.clone().map(|w| part(Tone::Warn, w)));
    if in_part {
        parts.push(part(Tone::Warn, WHOLE_RUN));
    }
    parts
}

#[cfg(test)]
mod tests;
