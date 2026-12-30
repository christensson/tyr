//! The Check perspective: what `tyr check` finds, grouped, with each problem tied to its
//! item, and the marks that show problems where items are listed.

use std::collections::HashMap;

use tyr_core::api::Workspace;
use tyr_core::api::check::{rule_of, shown};
use tyr_core::api::coverage::{self, CoverageArgs, RuleCoverage};
use tyr_core::api::known_gaps;
use tyr_core::api::scope::Scope;
use tyr_core::diagnostic::{BROKEN_LINKS, Code, Diagnostic, Severity};
use tyr_core::graph::ItemRef;

/// How bad the worst problem of an item is, for the mark beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    /// A warning, or a link a rule requires or wants and the item lacks.
    Gap,
    Error,
}

/// What kind of problem a diagnostic is, in the order the Check lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Error,
    /// A link a rule requires or wants and the item lacks.
    Gap,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Problem {
    pub kind: Kind,
    pub diagnostic: Diagnostic,
    /// The item of this project it is about, if any.
    pub item: Option<usize>,
}

impl Problem {
    /// Whether it is a link between documents that leads nowhere (ADR 0067).
    pub fn broken_link(&self) -> bool {
        self.diagnostic.code == Code::BrokenLink
    }
}

/// A row of the Check pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A group heading: what the problems below have in common, and how many there are.
    Group { label: String, count: usize },
    /// A problem, by its index in [`Check::problems`].
    Problem(usize),
    /// The heading of the gaps the project knows, with how many there are.
    KnownGaps(usize),
    /// What an entry of the list accepts, by its index in [`Check::known`].
    Accepted(usize),
    /// Why it does, a row of its own: beside the first it would be cut.
    Why(usize),
    /// The item, by its index, that has the gap of an entry of [`Check::known`].
    Known(usize, usize),
    /// The heading of what only `--strict` finds, the last group, with how many there are.
    OnlyStrict(usize),
    /// A finding only `--strict` reports, by its index in [`Check::only_strict`].
    Strict(usize),
    /// In coverage mode, a coverage rule as `tyr coverage` shows it, by its index in
    /// [`Check::coverage`].
    Rule(usize),
    /// In coverage mode, a line on which projects' links cover the rule's items, where
    /// missing ones may be, what its exceptions excuse, or known gaps with their reason, whose
    /// items follow.
    Note(String),
    /// In coverage mode, an item a rule finds without its link.
    Uncovered(ItemRef),
}

/// The gaps an entry of the project's list accepts (`tyr_core::api::known_gaps`).
#[derive(Debug, Clone)]
pub struct Accepted {
    pub missing: String,
    pub reason: String,
    pub items: Vec<ItemRef>,
}

/// What the Check perspective shows, as the arguments of `tyr check` and `tyr coverage`
/// that it opened with.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Show the coverage of each rule instead of the problems (`tyr coverage --tui`, `z c`).
    pub coverage: bool,
    /// Show a test run instead (`tyr events --tui`, `z e`); never with `coverage`.
    pub results: bool,
    /// `tyr check --strict`.
    pub strict: bool,
    /// `tyr check --require-externals`.
    pub require_externals: bool,
    /// `tyr check --unscanned`.
    pub unscanned: bool,
    /// What `--unscanned` found, kept until the project is read again whole (`r`): its
    /// walk reads files no look or write tells about.
    pub found: Option<Vec<tyr_core::diagnostic::Diagnostic>>,
    /// `tyr coverage --rule`.
    pub rules: Vec<String>,
    /// `tyr coverage --type`.
    pub types: Vec<String>,
}

/// A link a rule requires or wants and an item lacks, and on which side of the item it belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// `verifies from unittest`, `refines to stakeholder-req`.
    pub what: String,
    /// The linked item would be upstream of this one.
    pub upstream: bool,
    /// An error, as the tree marks its item: the model requires the link, not only wants it.
    pub required: bool,
    /// The project knows and accepts it: no problem of the item.
    pub known: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Check {
    pub problems: Vec<Problem>,
    /// What `tyr check --strict` reports beyond [`Check::problems`]: no problems, so neither
    /// counted nor marked. Empty when Check shows the strict check itself.
    pub only_strict: Vec<Problem>,
    /// The known gaps, by entry of the list: no problems either, and counted apart.
    pub known: Vec<Accepted>,
    marks: HashMap<usize, Mark>,
    missing: HashMap<usize, Vec<Missing>>,
    /// What it shows and how it was computed.
    pub options: Options,
    /// The coverage of each rule in the scope, as `tyr coverage` gives it.
    pub coverage: Vec<RuleCoverage>,
    /// Why its numbers may promise too much.
    doubts: coverage::Doubts,
    /// How many of the links counted are to be reviewed.
    to_review: usize,
    /// Why the coverage could not be computed (an unknown rule or item type).
    pub coverage_error: Option<String>,
    /// The items each rule of [`Check::coverage`] finds without its link and nobody accepted,
    /// in its order.
    uncovered: Vec<Vec<ItemRef>>,
    /// Those of each rule that are known gaps, under how many they are and why.
    uncovered_known: Vec<Vec<([String; 2], Vec<ItemRef>)>>,
    /// What `tyr check` adds when links are suspect: where to look further down.
    pub hint: Option<String>,
}

impl Check {
    /// Check the project as `tyr check PATH…` does with `options`; the problems of files
    /// outside `scope` are left out (those of the model are kept), and the coverage of the
    /// items in it is computed as `tyr coverage PATH…` does.
    pub fn compute(ws: &Workspace, scope: &Scope, paths: &[String], options: &Options) -> Check {
        let snap = ws.snapshot();
        let mut diags =
            tyr_core::api::check::diagnostics(ws, scope, options.strict, options.require_externals);
        let found = (options.unscanned).then(|| {
            (options.found.clone()).unwrap_or_else(|| tyr_core::api::check::unscanned(ws))
        });
        if let Some(found) = &found {
            tyr_core::api::check::add_unscanned(scope, found, &mut diags);
        }
        let items = &ws.project().items;
        // Items by file, to find the one a diagnostic's line is in.
        let mut by_file: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, it) in items.iter().enumerate() {
            by_file.entry(it.file.as_str()).or_default().push(i);
        }
        let item_of = |d: &Diagnostic| {
            // A line of the list is about the item it names.
            if let (Code::StaleKnownGap, Some(name)) = (d.code, &d.item) {
                let r = ws.resolve_any(name).ok().filter(ItemRef::is_local);
                return r.map(|r| r.item);
            }
            by_file.get(d.file.as_str()).and_then(|is| {
                is.iter()
                    .copied()
                    .filter(|&i| {
                        items[i].line <= d.line && d.line <= items[i].end_line.max(items[i].line)
                    })
                    .max_by_key(|&i| items[i].line)
            })
        };
        let mut check = Check {
            hint: tyr_core::api::check::suspect_hint(&diags),
            ..Check::default()
        };
        for d in diags {
            let kind = match d.severity {
                _ if tyr_core::diagnostic::is_gap(d.code.as_str()) => Kind::Gap,
                Severity::Error => Kind::Error,
                _ => Kind::Warning,
            };
            let item = item_of(&d);
            if let Some(i) = item {
                let mark = match d.severity {
                    Severity::Error => Mark::Error,
                    _ => Mark::Gap,
                };
                let m = check.marks.entry(i).or_insert(mark);
                *m = (*m).max(mark);
            }
            check.problems.push(Problem {
                kind,
                diagnostic: d,
                item,
            });
        }
        check.known = (known_gaps::entries(ws, scope).into_iter())
            .map(|(e, items)| Accepted {
                missing: e.missing.words(),
                reason: e.reason.clone(),
                items,
            })
            .collect();
        if !options.strict {
            let found = shown::only_strict(ws, scope);
            // Each stands on its item's first line, and an old project has thousands.
            let mut starts: HashMap<(&str, usize), usize> = HashMap::new();
            if !found.is_empty() {
                starts.extend((items.iter().enumerate()).map(|(i, it)| ((&*it.file, it.line), i)));
            }
            check.only_strict = (found.into_iter())
                .map(|d| Problem {
                    kind: Kind::Error,
                    item: starts.get(&(&*d.file, d.line)).copied(),
                    diagnostic: d,
                })
                .collect();
        }
        let model = &ws.project().model;
        for c in tyr_core::check::coverage(&snap.world()) {
            let Some(rule) = model.links.iter().find(|r| r.name == c.link) else {
                continue;
            };
            let up = rule.direction == tyr_core::model::Direction::Up;
            // Incoming: the other item writes the link; it is upstream when its link points
            // down to this one. Outgoing: this item writes it; the other is upstream when the
            // link points up.
            let upstream = if c.incoming { !up } else { up };
            let what = format!(
                "{} {} {}",
                c.links_text(),
                if c.incoming { "from" } else { "to" },
                c.other_types.join("|")
            );
            let known: std::collections::HashSet<ItemRef> =
                c.known.iter().map(|(_, r)| *r).collect();
            for &i in &c.missing {
                let known = known.contains(&ItemRef::local(i));
                check.missing.entry(i).or_default().push(Missing {
                    what: what.clone(),
                    known,
                    upstream,
                    required: !known && (options.strict || c.severity == Severity::Error),
                });
            }
        }
        check.options = Options {
            found,
            ..options.clone()
        };
        // The coverage only where it is shown: check found the gaps already.
        if !options.coverage {
            return check;
        }
        match coverage::run(
            ws,
            &CoverageArgs {
                paths: paths.to_vec(),
                rules: options.rules.clone(),
                types: options.types.clone(),
                summary: false,
                stamp: false,
            },
        ) {
            Ok(r) => {
                (check.coverage, check.doubts, check.to_review) = (r.rules, r.doubts, r.to_review)
            }
            Err(e) => check.coverage_error = Some(e.message),
        }
        let w = snap.world();
        let find = |id: &str| {
            (0..w.members.len()).find_map(|k| {
                let item = *w.member(k)?.graph.by_id.get(id)?;
                Some(ItemRef { project: k, item })
            })
        };
        check.uncovered = check
            .coverage
            .iter()
            .map(|r| r.unknown().filter_map(|s| find(&s.id)).collect())
            .collect();
        check.uncovered_known = (check.coverage.iter())
            .map(|r| {
                let of = |g: &known_gaps::RuleKnownGaps| {
                    let items = g.items.iter().filter_map(|s| find(&s.id)).collect();
                    // The reason has a row of its own: beside the count it would be cut.
                    let count = known_gaps::heading(g.count, "").trim_end().to_string();
                    ([count, format!("  {}", g.reason)], items)
                };
                r.known_gaps.iter().map(of).collect()
            })
            .collect();
        check
    }

    /// The links item `i` lacks on one side.
    pub fn missing(&self, i: usize, upstream: bool) -> impl Iterator<Item = &Missing> {
        self.missing
            .get(&i)
            .into_iter()
            .flatten()
            .filter(move |m| m.upstream == upstream)
    }

    /// The last line of `tyr coverage`, for the status line, or why there is no coverage.
    pub fn coverage_summary(&self) -> String {
        if let Some(e) = &self.coverage_error {
            return e.clone();
        }
        let narrowed = !self.options.rules.is_empty() || !self.options.types.is_empty();
        let plain = crate::render::Styles::PLAIN;
        crate::render::coverage_verdict(&plain, &self.coverage, &self.doubts, narrowed)
            .trim_end()
            .to_string()
    }

    /// Whether row `k` of [`Check::rows`] can be selected: a problem, a finding of the strict
    /// check, a known gap or an item without its link (not a heading).
    pub fn is_problem(rows: &[Row], k: usize) -> bool {
        matches!(
            rows.get(k),
            Some(Row::Problem(_) | Row::Strict(_) | Row::Uncovered(_) | Row::Known(..))
        )
    }

    /// The problem or finding of the strict check that `row` shows.
    pub fn problem(&self, row: &Row) -> Option<&Problem> {
        match row {
            Row::Problem(k) => self.problems.get(*k),
            Row::Strict(k) => self.only_strict.get(*k),
            _ => None,
        }
    }

    /// The item of row `k`, if it has one.
    pub fn row_item(&self, rows: &[Row], k: usize) -> Option<ItemRef> {
        match rows.get(k)? {
            Row::Uncovered(r) => Some(*r),
            Row::Known(e, n) => self.known.get(*e)?.items.get(*n).copied(),
            row => self.problem(row)?.item.map(ItemRef::local),
        }
    }

    pub fn count(&self, kind: Kind) -> usize {
        self.problems.iter().filter(|p| p.kind == kind).count()
    }

    /// How many known gaps there are, as `tyr check` counts them.
    pub fn known_gaps(&self) -> usize {
        self.known.iter().map(|a| a.items.len()).sum()
    }

    /// What the project has though [`Check::problems`] is empty, in the core's words.
    pub fn beside_no_problems(&self) -> Option<String> {
        shown::beside_no_problems(self.known_gaps(), self.only_strict.len())
    }

    /// The known gaps of an item, what is missing and why.
    pub fn known_of(&self, r: ItemRef) -> impl Iterator<Item = &Accepted> {
        self.known.iter().filter(move |a| a.items.contains(&r))
    }

    /// How many of the known gaps are of this project's items in `file`.
    pub fn known_in(&self, ws: &Workspace, file: &str) -> usize {
        (self.known.iter().flat_map(|a| &a.items))
            .filter(|r| r.is_local() && ws.item_ref(**r).file == file)
            .count()
    }

    /// How many problems it found, by kind.
    pub fn found(&self) -> tyr_core::api::wire::CheckCounts {
        tyr_core::api::wire::CheckCounts {
            errors: self.count(Kind::Error),
            gaps: self.count(Kind::Gap),
            warnings: self.count(Kind::Warning),
        }
    }

    /// The mark for item `i`, if it has a problem.
    pub fn mark(&self, i: usize) -> Option<Mark> {
        self.marks.get(&i).copied()
    }

    /// The problems of item `i`.
    pub fn of(&self, i: usize) -> impl Iterator<Item = &Problem> {
        self.problems.iter().filter(move |p| p.item == Some(i))
    }

    /// What only `--strict` finds of item `i`.
    pub fn only_strict_of(&self, i: usize) -> impl Iterator<Item = &Problem> {
        self.only_strict.iter().filter(move |p| p.item == Some(i))
    }

    /// The rows of the Check pane: errors, then each kind of gap, then warnings by code, then
    /// the known gaps by entry, then what only `--strict` finds, each under a heading with its
    /// count. In coverage mode, each rule followed by the items it finds without their link, the
    /// known gaps last under their reasons.
    pub fn rows(&self) -> Vec<Row> {
        if self.options.coverage {
            let mut out = Vec::new();
            for (k, items) in self.uncovered.iter().enumerate() {
                out.push(Row::Rule(k));
                if let Some(r) = self.coverage.get(k) {
                    let lines = r.where_lines().into_iter().chain(r.exception_lines());
                    out.extend(lines.map(Row::Note));
                }
                out.extend(items.iter().copied().map(Row::Uncovered));
                for (reason, items) in self.uncovered_known.get(k).into_iter().flatten() {
                    out.extend(reason.iter().cloned().map(Row::Note));
                    out.extend(items.iter().copied().map(Row::Uncovered));
                }
            }
            // The list is narrow and cuts a line: what it is about stands first.
            out.extend((self.to_review > 0).then(|| {
                Row::Note(format!(
                    "to review: {} of the links counted (5 Review)",
                    self.to_review
                ))
            }));
            return out;
        }
        let mut groups: Vec<((Kind, String), Vec<usize>)> = Vec::new();
        for (k, p) in self.problems.iter().enumerate() {
            let label = match p.kind {
                Kind::Error => "Errors".to_string(),
                Kind::Gap => match rule_of(&p.diagnostic) {
                    Some((rule, _)) => format!("Gaps: {rule}"),
                    None => format!("Gaps: {}", p.diagnostic.message),
                },
                // Before the other warnings: the core's heading comes first of its kind.
                Kind::Warning if p.broken_link() => BROKEN_LINKS.to_string(),
                Kind::Warning => format!("Warnings: {}", p.diagnostic.code.as_str()),
            };
            let key = (p.kind, label);
            match groups.iter_mut().find(|(g, _)| *g == key) {
                Some((_, v)) => v.push(k),
                None => groups.push((key, vec![k])),
            }
        }
        groups.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = Vec::new();
        for ((_, label), ks) in groups {
            out.push(Row::Group {
                label,
                count: ks.len(),
            });
            out.extend(ks.into_iter().map(Row::Problem));
        }
        if !self.known.is_empty() {
            out.push(Row::KnownGaps(self.known_gaps()));
            for (e, a) in self.known.iter().enumerate() {
                out.extend([Row::Accepted(e), Row::Why(e)]);
                out.extend((0..a.items.len()).map(|n| Row::Known(e, n)));
            }
        }
        if !self.only_strict.is_empty() {
            out.push(Row::OnlyStrict(self.only_strict.len()));
            out.extend((0..self.only_strict.len()).map(Row::Strict));
        }
        out
    }
}
