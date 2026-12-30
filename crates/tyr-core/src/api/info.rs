//! `tyr info`: how far the project is (`how_far.rs`), and what it holds, at a glance: its files
//! and documents, items and links per type, references, external projects, the check's result
//! and coverage in numbers.

use std::collections::BTreeMap;

use crate::Result;
use serde::{Deserialize, Serialize};

use super::Workspace;
use super::coverage::{Doubts, RuleCoverage};
use super::how_far::{HowFar, Progress, Run, Tested};
use super::scope::Scope;

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InfoArgs {
    /// Only count items in these files, directories or globs.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Also count a run: its files or globs, judged as by `tyr_events`.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub events: Vec<String>,
    /// Add the versions of tyr, model and commit.
    #[serde(default)]
    pub stamp: bool,
}

/// The part of the project a result covers, when it is not all of it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ScopeInfo {
    /// Project-relative paths (`reqs/sw/`, `src/a.rs`, `reqs/**/*.md`).
    pub paths: Vec<String>,
    /// Items in scope, and in the whole project.
    pub items: usize,
    pub items_total: usize,
}

/// Which project this is.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ProjectInfo {
    /// Its `id` in the model, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Its root directory.
    pub root: String,
    /// The model file, relative to the root.
    pub model: String,
    /// The version control it uses (`vcs:` in the model), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<String>,
    /// The tyr-index.yaml that opened it, when tyr was started above the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<String>,
}

/// The check's result in numbers, as `tyr check` gives it for the same paths.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CheckCounts {
    pub errors: usize,
    pub warnings: usize,
    /// Missing links and fields that `tyr-known-gaps.yaml` accepts for now, neither errors nor
    /// warnings (ADR 0065); left out when there are none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub known_gaps: usize,
    /// Findings of `check` with `strict` alone, none of them a problem; left out when there
    /// are none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_strict: usize,
    /// How many of `known_gaps` are fields, which no coverage rule shows.
    #[serde(skip)]
    pub known_fields: usize,
}

/// The files tyr tracks as documents: those with items, references, lists, tables or a
/// `<tyr-doc>` tag.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DocumentCounts {
    pub total: usize,
    /// Per file type (`markdown`, `rust`, …, as the model names them).
    pub by_file_type: BTreeMap<String, usize>,
    pub with_items: usize,
    /// With references, lists or tables but no item.
    pub without_items: usize,
}

/// Links of the types the model reviews (`review: true`).
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewCounts {
    /// Their target changed since they were reviewed (`suspect-link`).
    pub suspect: usize,
    /// No review recorded (`unreviewed-link`): never reviewed, or the review was taken away.
    pub unreviewed: usize,
}

/// An external project, and how this project uses it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ExternalInfo {
    pub id: String,
    pub available: bool,
    /// Its items (not obsolete), when it is available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<usize>,
    /// Links written here into it.
    pub links: usize,
    /// References written here to its items.
    pub refs: usize,
    /// Why it is not available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// This project's model marks it `readonly: true`: not changed from here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub readonly: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct InfoResult {
    pub project: ProjectInfo,
    pub check: CheckCounts,
    pub files_scanned: usize,
    pub documents: DocumentCounts,
    /// Items that are not obsolete; the counts and coverage are about these.
    pub items: usize,
    /// Obsolete items, not counted elsewhere.
    pub obsolete: usize,
    pub items_by_type: BTreeMap<String, usize>,
    pub links: usize,
    pub links_by_type: BTreeMap<String, usize>,
    /// Present when the model reviews a link type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewCounts>,
    /// References, lists, tables and queries in the files counted; left out when there are
    /// none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refs: Option<RefStats>,
    /// The projects listed under `externals`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub externals: Vec<ExternalInfo>,
    /// How many items are decided, per item type and field whose type names with `done` the
    /// values that mean so; left out when no field is counted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<Progress>,
    /// With `events`: what the run says of the items, as `tyr events` counts them, of the whole
    /// project also when paths limit the rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested: Option<Tested>,
    /// The same numbers and those of `coverage`, `review` and `check` in the words every front
    /// end shows, for text output.
    #[serde(skip)]
    pub how_far: HowFar,
    /// Each rule's numbers; `coverage` lists the items without the link.
    pub coverage: Vec<RuleCoverage>,
    /// Why the numbers may promise too much, as `coverage` says it.
    #[serde(skip_serializing_if = "Doubts::is_empty")]
    pub doubts: Doubts,
    /// How long reading and indexing the project took for this result.
    pub timing: Timing,
    /// Present when paths limited the counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeInfo>,
    /// With `stamp`: which tyr, model and commit made the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::stamp::Stamp>,
}

/// References (`<tyr-ref>`) and lists (`<tyr-list>`): where they are written and whether
/// `tyr check` finds them current.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefStats {
    /// Every reference, in items or not.
    pub total: usize,
    /// Written in an item's text.
    pub in_items: usize,
    /// Written in a document's text outside items.
    pub outside_items: usize,
    /// References whose text is empty or out of date, or that name their target by key or
    /// short id (`stale-ref`; `tyr check --fix` rewrites them).
    pub stale: usize,
    /// References to an item that does not exist (`dangling-ref`).
    pub dangling: usize,
    /// The items referred to, each once.
    pub items_referred_to: usize,
    /// Lists (`<tyr-list>`).
    pub lists: usize,
    /// Tables (`<tyr-table>`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tables: usize,
    /// Tables whose text is not their rows as tyr writes them (`stale-table`; `tyr check
    /// --fix` rewrites them).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stale_tables: usize,
    /// Queries (`<tyr-query>`) in lists and tables.
    pub queries: usize,
    /// Queries whose text is not the items they find (`stale-query`; `tyr check --fix`
    /// rewrites them).
    pub stale_queries: usize,
    /// Queries that fail (`invalid-query`) or name a project the model does not list.
    pub invalid_queries: usize,
}

/// Load time of the project, in milliseconds, by phase.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Timing {
    /// Finding and validating the model file.
    pub model_ms: f64,
    /// Walking the project, reading files and parsing items.
    pub scan_ms: f64,
    /// Building the link graph and lookup indexes.
    pub index_ms: f64,
    /// Computing derived values, part of `scan_ms`; left out when the model derives none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derive_ms: Option<f64>,
    pub total_ms: f64,
    /// Bytes read from the scanned files.
    pub bytes_scanned: u64,
}

impl Timing {
    pub fn new(t: &super::LoadTiming, bytes_scanned: u64) -> Timing {
        let ms = |d: std::time::Duration| (d.as_secs_f64() * 100_000.0).round() / 100.0;
        Timing {
            model_ms: ms(t.model),
            scan_ms: ms(t.scan),
            index_ms: ms(t.index),
            derive_ms: (!t.derive.is_zero()).then(|| ms(t.derive)),
            total_ms: ms(t.total()),
            bytes_scanned,
        }
    }
}

/// The run of the files `args` names, judged as `tyr events` judges them.
fn tested(ws: &Workspace, args: &InfoArgs) -> Result<Option<Tested>> {
    use super::events::{EventsArgs, judge_at, results};
    if args.events.is_empty() {
        return Ok(None);
    }
    super::report::refuse_left_out(ws, &args.paths, &args.events, "info")?;
    let run = EventsArgs {
        paths: args.events.clone(),
        ..Default::default()
    };
    let r = judge_at(ws, None, &run, &mut Default::default())?;
    let named = results::ResultsArgs {
        paths: args.events.clone(),
        head: None,
    };
    Ok(Some(Tested::of(ws, &r, results::command(ws, &named))))
}

pub fn run(ws: &Workspace, args: &InfoArgs) -> Result<InfoResult> {
    let p = &ws.project();
    let model = &p.model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let mut items_by_type = BTreeMap::new();
    let mut links_by_type = BTreeMap::new();
    let mut in_scope = 0;
    let mut obsolete = 0;
    for it in p.items.iter().filter(|it| scope.contains(&it.file)) {
        if it.obsolete {
            obsolete += 1;
            continue;
        }
        in_scope += 1;
        *items_by_type.entry(it.item_type.clone()).or_insert(0) += 1;
        for l in &it.links {
            *links_by_type.entry(l.link_type.clone()).or_insert(0) += 1;
        }
    }
    let world = ws.snapshot().world();

    // The check, as `tyr check` reports it for the same paths.
    let model_file = model.rel_path(&model.model_path);
    let diagnostics = super::check::diagnostics(ws, &scope, false, false);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == crate::diagnostic::Severity::Error)
        .count();
    let count = |code| diagnostics.iter().filter(|d| d.code == code).count();
    let review = model.links.iter().any(|l| l.review).then(|| ReviewCounts {
        suspect: count(crate::diagnostic::Code::SuspectLink),
        unreviewed: count(crate::diagnostic::Code::UnreviewedLink),
    });

    let docs: Vec<&crate::scan::Document> =
        p.docs.iter().filter(|d| scope.contains(&d.key)).collect();
    let mut by_file_type = BTreeMap::new();
    for d in &docs {
        if let Some(ft) = model.file_type_for(std::path::Path::new(d.key.as_str())) {
            *by_file_type.entry(ft.name.clone()).or_insert(0) += 1;
        }
    }
    let has_refs =
        |d: &str| p.refs.iter().any(|r| r.file == d) || p.lists.iter().any(|l| l.file == d);
    let documents = DocumentCounts {
        total: docs.len(),
        by_file_type,
        with_items: docs.iter().filter(|d| !d.items.is_empty()).count(),
        without_items: docs
            .iter()
            .filter(|d| d.items.is_empty() && has_refs(&d.key))
            .count(),
    };

    // Those this project rests on: none that only another project lists.
    let rests = crate::users::rests_on_in(&world);
    let externals = (1..world.ids.len())
        .filter_map(|k| {
            let id = world.ids[k].filter(|id| rests.contains(id))?;
            let links = p
                .items
                .iter()
                .filter(|it| !it.obsolete && scope.contains(&it.file))
                .flat_map(|it| &it.links)
                .filter(|l| l.project.as_deref() == Some(id))
                .count();
            let refs = p
                .refs
                .iter()
                .filter(|r| scope.contains(&r.file) && r.project.as_deref() == Some(id))
                .count();
            let member = world.members[k];
            Some(ExternalInfo {
                id: id.to_string(),
                available: member.is_some(),
                items: member.map(|m| m.project.items.iter().filter(|it| !it.obsolete).count()),
                links,
                refs,
                problem: world.problems[k].map(str::to_string),
                readonly: model.readonly_external(id),
            })
        })
        .collect();

    let known: Vec<(bool, usize)> = (super::known_gaps::known(ws, &scope))
        .map(|(_, e)| (matches!(e.missing, crate::known_gaps::Missing::Field(_)), 1))
        .collect();
    let coverage = super::coverage::rules(ws, &scope, &[], &[], false);
    let refs = ref_stats(&world, &scope);
    let mut result = InfoResult {
        project: ProjectInfo {
            id: model.id.clone(),
            root: model.root.display().to_string(),
            model: model_file.clone(),
            vcs: model.vcs.map(|v| v.name().to_string()),
            index: model.index.as_ref().map(|i| i.display().to_string()),
        },
        check: CheckCounts {
            errors,
            warnings: diagnostics.len() - errors,
            known_gaps: known.iter().map(|(_, n)| n).sum(),
            only_strict: super::check::shown::count_only_strict(ws, &scope),
            known_fields: (known.iter())
                .filter(|(field, _)| *field)
                .map(|(_, n)| n)
                .sum(),
        },
        files_scanned: p.files_scanned,
        documents,
        refs,
        externals,
        review,
        items: in_scope,
        obsolete,
        items_by_type,
        links: links_by_type.values().sum(),
        links_by_type,
        progress: super::how_far::progress(p, &scope),
        tested: tested(ws, args)?,
        how_far: HowFar::default(),
        doubts: Doubts::of(ws, &coverage),
        coverage,
        timing: Timing::new(&ws.snapshot().timing, p.bytes_scanned),
        scope: (!scope.is_all()).then(|| ScopeInfo {
            paths: scope.labels().to_vec(),
            items: in_scope,
            items_total: p.items.iter().filter(|it| !it.obsolete).count(),
        }),
        stamp: super::stamp::if_asked(ws, args.stamp)?,
    };
    let run = result.tested.as_ref().map_or(Run::None, Run::Judged);
    result.how_far = super::how_far::lines(ws, &result, run);
    Ok(result)
}

/// The references and lists of the files in `scope`; `None` when there are none.
fn ref_stats(w: &crate::graph::World, scope: &Scope) -> Option<RefStats> {
    use crate::refs::{State, Target};
    let p = w.own().project;
    let refs: Vec<_> = p.refs.iter().filter(|r| scope.contains(&r.file)).collect();
    let lists = p.lists.iter().filter(|l| scope.contains(&l.file)).count();
    let tables: Vec<usize> = (0..p.lists.len())
        .filter(|&li| p.lists[li].columns.is_some() && scope.contains(&p.lists[li].file))
        .collect();
    let queries: Vec<_> = p
        .queries
        .iter()
        .filter(|q| scope.contains(&q.file))
        .collect();
    if refs.is_empty() && lists == 0 {
        return None;
    }
    let mut stats = RefStats {
        total: refs.len(),
        in_items: refs.iter().filter(|r| r.item.is_some()).count(),
        outside_items: refs.iter().filter(|r| r.item.is_none()).count(),
        stale: 0,
        dangling: 0,
        items_referred_to: 0,
        lists: lists - tables.len(),
        tables: tables.len(),
        stale_tables: tables
            .iter()
            .filter(|&&li| {
                !crate::refs::table_current(w, li) && !crate::refs::table_left_as_written(w, li)
            })
            .count(),
        queries: queries.len(),
        stale_queries: 0,
        invalid_queries: 0,
    };
    let mut targets = std::collections::BTreeSet::new();
    for r in refs {
        match crate::refs::state(w, r) {
            State::Stale => stats.stale += 1,
            State::Dangling => stats.dangling += 1,
            State::Current | State::Unchecked => {}
        }
        if let Target::Found { item, .. } = crate::refs::target(w, r) {
            targets.insert((item.project, item.item));
        }
    }
    stats.items_referred_to = targets.len();
    for q in queries {
        // Of one without an answer the text is left, and not called stale.
        let rows = match crate::refs::unanswered(w, q) {
            None => crate::refs::rows_of(w, 0, q),
            Some(e) => Err(e),
        };
        match rows {
            Ok(rows) => {
                let lines = crate::refs::query_lines(w, q, &rows);
                if q.content.as_deref().unwrap_or_default() != lines.as_slice()
                    && !crate::refs::left_as_written(w, q)
                {
                    stats.stale_queries += 1;
                }
            }
            Err(crate::refs::QueryError::Unavailable(_)) => {}
            Err(_) => stats.invalid_queries += 1,
        }
    }
    Some(stats)
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}
