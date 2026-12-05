//! The Audit perspective: what `tyr check` finds, grouped, with each problem tied to its
//! item, and the marks that show problems where items are listed.

use std::collections::HashMap;

use tyr_core::api::Workspace;
use tyr_core::diagnostic::{Code, Diagnostic, Severity};

/// How bad the worst problem of an item is, for the mark beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    /// A warning, or a link a rule requires and the item lacks.
    Gap,
    Error,
}

/// What kind of problem a diagnostic is, in the order the Audit lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Error,
    /// A link a rule requires and the item lacks.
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

/// A row of the Audit pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A group heading: what the problems below have in common, and how many there are.
    Group { label: String, count: usize },
    /// A problem, by its index in [`Audit::problems`].
    Problem(usize),
}

/// A link a rule requires and an item lacks, and on which side of the item it belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// `verifies from unittest`, `refines to stakeholder-req`.
    pub what: String,
    /// The linked item would be upstream of this one.
    pub upstream: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Audit {
    pub problems: Vec<Problem>,
    marks: HashMap<usize, Mark>,
    missing: HashMap<usize, Vec<Missing>>,
}

impl Audit {
    /// Check the project as `tyr check` does, without its options.
    pub fn compute(ws: &Workspace) -> Audit {
        let snap = ws.snapshot();
        let diags = tyr_core::check::check(&snap.world());
        let items = &ws.project().items;
        // Items by file, to find the one a diagnostic's line is in.
        let mut by_file: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, it) in items.iter().enumerate() {
            by_file.entry(it.file.as_str()).or_default().push(i);
        }
        let mut audit = Audit::default();
        for d in diags {
            // A missing link is a gap whatever the model's severity for it.
            let kind = match (d.severity, d.code) {
                (_, Code::MissingIncomingLink | Code::MissingOutgoingLink) => Kind::Gap,
                (Severity::Error, _) => Kind::Error,
                _ => Kind::Warning,
            };
            let item = by_file.get(d.file.as_str()).and_then(|is| {
                is.iter()
                    .copied()
                    .filter(|&i| {
                        items[i].line <= d.line && d.line <= items[i].end_line.max(items[i].line)
                    })
                    .max_by_key(|&i| items[i].line)
            });
            if let Some(i) = item {
                let mark = match d.severity {
                    Severity::Error => Mark::Error,
                    _ => Mark::Gap,
                };
                let m = audit.marks.entry(i).or_insert(mark);
                *m = (*m).max(mark);
            }
            audit.problems.push(Problem {
                kind,
                diagnostic: d,
                item,
            });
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
            for &i in &c.missing {
                audit.missing.entry(i).or_default().push(Missing {
                    what: what.clone(),
                    upstream,
                });
            }
        }
        audit
    }

    /// The links item `i` lacks on one side.
    pub fn missing(&self, i: usize, upstream: bool) -> impl Iterator<Item = &Missing> {
        self.missing
            .get(&i)
            .into_iter()
            .flatten()
            .filter(move |m| m.upstream == upstream)
    }

    /// Whether row `k` of [`Audit::rows`] is a problem (not a heading).
    pub fn is_problem(rows: &[Row], k: usize) -> bool {
        matches!(rows.get(k), Some(Row::Problem(_)))
    }

    pub fn count(&self, kind: Kind) -> usize {
        self.problems.iter().filter(|p| p.kind == kind).count()
    }

    /// The mark for item `i`, if it has a problem.
    pub fn mark(&self, i: usize) -> Option<Mark> {
        self.marks.get(&i).copied()
    }

    /// The problems of item `i`.
    pub fn of(&self, i: usize) -> impl Iterator<Item = &Problem> {
        self.problems.iter().filter(move |p| p.item == Some(i))
    }

    /// The rows of the Audit pane: errors, then each kind of gap, then warnings by code,
    /// each under a heading with its count.
    pub fn rows(&self) -> Vec<Row> {
        let mut groups: Vec<((Kind, String), Vec<usize>)> = Vec::new();
        for (k, p) in self.problems.iter().enumerate() {
            let label = match p.kind {
                Kind::Error => "Errors".to_string(),
                // The rule's message, without the item: the same for every item it fits.
                Kind::Gap => format!("Gaps: {}", p.diagnostic.message),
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
        out
    }
}
