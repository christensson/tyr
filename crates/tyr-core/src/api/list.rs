//! Read commands: `tyr list`, `tyr show`, `tyr trace`.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::shell::Word;
use crate::{Result, bail};
use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace, split_field};
use crate::graph::{ItemRef, World, WorldEdge, value_text};
use crate::model::{DOC_TYPE, Direction, ItemType};
use crate::query::{Dropped, Query};

pub mod sort;
use sort::SortValue;

// ---------------------------------------------------------------------------------------------
// list

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListArgs {
    /// CEL expression, e.g. `type == "sw_req" && asil in ["C", "D"]`.
    #[serde(default)]
    pub query: Option<String>,
    /// Only items of these types (`tyr-doc`: the documents).
    #[serde(default, rename = "type", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub types: Vec<String>,
    /// Only items with this field (`name`), value (`name=value`) or without it (`name=`).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub field: Vec<String>,
    /// Only items linked either way to this item.
    #[serde(default)]
    pub linked_to: Option<String>,
    /// Each item's fields, text and outgoing links too.
    #[serde(default)]
    pub full: bool,
    /// Only items in these files, directories or globs.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Include obsolete items.
    #[serde(default)]
    pub obsolete: bool,
    /// An external project's items instead (read-only).
    #[serde(default)]
    pub project: Option<String>,
    /// Only these properties, as `rows`: `key`, `type`, `title`, `file`, `text`, `links`,
    /// `linked_from`, field names…
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub select: Vec<String>,
    /// Only how many items match.
    #[serde(default)]
    pub count: bool,
    /// Count per combination of these fields' values, no items.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub group_by: Vec<String>,
    /// At most this many; `count` says how many matched.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Skip this many first (a page, with `limit`).
    #[serde(default)]
    pub offset: Option<usize>,
    /// Only items whose title, key, text or text fields hold every one of these words.
    #[serde(default)]
    pub search: Option<String>,
    /// Order by these properties or fields (`-NAME`: descending), ties as listed.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub sort: Vec<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ListResult {
    /// The matching items; empty with `select` (they are in `rows`), `count` or `group_by`.
    pub items: Vec<ListItem>,
    /// With `select`: the names of the properties, in the order of `rows`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    /// With `select`: one array per item, its values in the order of `columns` (`null`
    /// for a field the item lacks, `[]` for a multiple one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<Vec<serde_json::Value>>>,
    /// How many items match: with `count`, `group_by` or `select`, and when `limit` or
    /// `offset` cut the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// With `group_by`: each combination of values that occurs, with its count, by count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<Group>>,
    /// An item with several values in a `group_by` field (a multiple field) is counted in
    /// the group of each value, so the counts add up to more than `count`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub groups_overlap: bool,
    /// The paths that limited the list, project-relative, when any did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Vec<String>>,
    /// Values asked for that the model has no more, with how many items still have each; an
    /// `offset` past the last item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// With `search` alone, found in no item here: the projects of the model's `externals`
    /// that have items with these words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<Elsewhere>,
}

/// Another project with items that hold the words searched for.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Elsewhere {
    pub project: String,
    /// How many, counted up to 100.
    pub count: usize,
    /// There are more than `count`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The words, for the command.
    #[serde(skip)]
    pub search: String,
}

/// How many items of another project are counted at most.
const COUNTED: usize = 100;

/// What the search views say of another project that has `count` items with the words, or
/// `more`.
pub fn elsewhere_said(project: &str, count: usize, more: bool) -> String {
    let over = if more { "more than " } else { "" };
    let s = if count == 1 && !more { "" } else { "s" };
    format!("{project} has {over}{count} item{s} with these words")
}

impl Elsewhere {
    /// `probe-kit has 3 items with these words`.
    pub fn said(&self) -> String {
        elsewhere_said(&self.project, self.count, self.more)
    }

    /// The command that lists them.
    pub fn command(&self) -> Word {
        crate::words!(
            "tyr list --project {} {}",
            super::command_word(&self.project),
            search_flag(&self.search)
        )
    }
}

/// Items that have the same values of the `group_by` fields.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Group {
    /// The fields' values; a field an item lacks is `null`.
    pub values: BTreeMap<String, serde_json::Value>,
    pub count: usize,
}

/// An item as `select` names it in `links` and `linked_from`: its key, else its short id,
/// with `PROJECT:` before it when it belongs to another project.
fn reference(s: ItemSummary) -> String {
    let r = s.key.unwrap_or(s.short_id);
    match s.project {
        Some(p) => format!("{p}:{r}"),
        None => r,
    }
}

/// The properties `select` may name besides fields.
pub const SELECTABLE: [&str; 16] = [
    "key",
    "id",
    "short_id",
    "type",
    "title",
    "file",
    "line",
    "end_line",
    "text",
    "obsolete",
    "hash",
    "links",
    "link_ids",
    "linked_from",
    "laid",
    "tyr-found-in",
];

/// The properties a `<tyr-table>` may show besides fields: those of [`SELECTABLE`] a
/// reader wants in a document (a hash, ids and an end line would only go stale there).
pub const TABLE_COLUMNS: [&str; 11] = [
    "key",
    "id",
    "short_id",
    "type",
    "title",
    "file",
    "line",
    "text",
    "obsolete",
    "links",
    "linked_from",
];

/// An item as `select` names it in `link_ids`: its whole id, with `PROJECT:` before it
/// when it belongs to another project.
fn id_reference(s: ItemSummary) -> String {
    match s.project {
        Some(p) => format!("{p}:{}", s.id),
        None => s.id,
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ListItem {
    #[serde(flatten)]
    pub summary: ItemSummary,
    /// With `search`: the fields that hold a word its title, key and text do not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found_in: Vec<String>,
    /// Present with `full`.
    #[serde(flatten)]
    pub detail: Option<ItemDetail>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ItemDetail {
    /// The fields, except the one that gives the key (it is `key` already).
    pub fields: BTreeMap<String, serde_json::Value>,
    pub data: String,
    pub links: Vec<LinkRef>,
    /// The item's hash, for `expected` on a write (ADR 0022).
    pub hash: String,
}

/// A link as written: its type and target id.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkRef {
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// The id of the target's project, for a link into another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The target's key, when it has one and is loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Whether `have` (an item's or a document's fields) matches every `field` argument:
/// `name` (it has the field), `name=value`, `name=a,b` (a multiple field holding both),
/// `name=` (it lacks it). A value is compared as it is written, and read as the field of `def`
/// takes it: `10`, `10.0` and `1e1` are one number.
fn fields_match(
    def: Option<&ItemType>,
    have: &BTreeMap<String, serde_json::Value>,
    fields: &[(String, Option<String>)],
) -> bool {
    let read = |name: &str, want: &str| def?.field(name)?.kind.read(want);
    fields.iter().all(|(k, v)| match (have.get(k), v) {
        // A multiple field matches when it holds every value given.
        (Some(serde_json::Value::Array(have)), Some(want)) if want.trim().is_empty() => {
            have.is_empty()
        }
        (Some(serde_json::Value::Array(have)), Some(want)) => want
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .all(|w| have.iter().any(|h| value_text(h) == w)),
        (Some(have), Some(want)) => {
            value_text(have) == *want || read(k, want).is_some_and(|w| w == *have)
        }
        (Some(_), None) => true,
        // `name=`: items without the field.
        (None, Some(want)) => want.trim().is_empty(),
        (None, None) => false,
    })
}

/// The query `q` over project `k`'s items (`docs`: its documents), refused when it names a
/// field, an item type or a value of an enum the project does not have: the answer would
/// be empty, or for a negation everything, and look like one.
fn possible(w: &World, k: usize, docs: bool, q: &str) -> Result<(Query, Vec<Dropped>)> {
    let query = Query::compile(q)?;
    let dropped = match docs {
        true => query.refusal(w, k, true).map_or(Ok(Vec::new()), Err),
        false => query.refusal_now(w, k),
    };
    match dropped {
        Err(r) => bail!(InvalidInput, "{}", r.for_list()),
        Ok(dropped) => Ok((query, dropped)),
    }
}

/// As [`possible`], for the `field` arguments.
fn refuse_fields(
    w: &World,
    k: usize,
    docs: bool,
    fields: &[(String, Option<String>)],
) -> Result<Vec<Dropped>> {
    let mut dropped = Vec::new();
    for (name, value) in fields {
        match crate::query::field_refusal(w, k, docs, name, value.as_deref()) {
            Err(r) => bail!(InvalidInput, "{}", r.for_list()),
            Ok(d) => dropped.extend(d),
        }
    }
    Ok(dropped)
}

/// The `field` arguments as name and value (`None`: only the name was given).
fn field_args(args: &ListArgs) -> Vec<(String, Option<String>)> {
    args.field
        .iter()
        .map(|f| match split_field(f) {
            Ok((k, v)) => (k, Some(v)),
            Err(_) => (f.trim().to_string(), None),
        })
        .collect()
}

/// Every combination of the values of the fields `group_by` in `have`, each once: a multiple
/// field gives each of its values, an empty one or a missing field gives `null`. A field
/// named twice counts as one.
pub(crate) fn combinations(
    group_by: &[String],
    have: &BTreeMap<String, serde_json::Value>,
) -> Vec<BTreeMap<String, serde_json::Value>> {
    let mut combos: Vec<BTreeMap<String, serde_json::Value>> = vec![BTreeMap::new()];
    for (i, f) in group_by.iter().enumerate() {
        if group_by[..i].contains(f) {
            continue;
        }
        let mut options = match have.get(f).cloned() {
            Some(serde_json::Value::Array(a)) if !a.is_empty() => a,
            Some(serde_json::Value::Array(_)) | None => vec![serde_json::Value::Null],
            Some(v) => vec![v],
        };
        let mut seen = Vec::new();
        options.retain(|o| {
            let new = !seen.contains(o);
            if new {
                seen.push(o.clone());
            }
            new
        });
        combos = combos
            .into_iter()
            .flat_map(|c| {
                options.iter().map(move |o| {
                    let mut c = c.clone();
                    c.insert(f.clone(), o.clone());
                    c
                })
            })
            .collect();
    }
    combos
}

/// The groups `group_by` makes of `entries`, each the values of one item or document (its
/// type under `type`), sorted; and whether an entry counts in several (a multiple field).
fn groups_of(
    group_by: &[String],
    entries: impl Iterator<Item = BTreeMap<String, serde_json::Value>>,
) -> (Vec<Group>, bool) {
    let mut overlap = false;
    let mut counts: BTreeMap<Vec<String>, (BTreeMap<String, serde_json::Value>, usize)> =
        BTreeMap::new();
    for have in entries {
        let combos = combinations(group_by, &have);
        overlap |= combos.len() > 1;
        for values in combos {
            let k: Vec<String> = values.values().map(value_text).collect();
            counts.entry(k).or_insert((values, 0)).1 += 1;
        }
    }
    let mut groups: Vec<Group> = counts
        .into_values()
        .map(|(values, count)| Group { values, count })
        .collect();
    // With several fields, the first one's values stay together: by their total, then
    // their combinations by count.
    let first = group_by.first().cloned().unwrap_or_default();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for g in &groups {
        let v = g.values.get(&first).map(value_text).unwrap_or_default();
        *totals.entry(v).or_default() += g.count;
    }
    let lead = |g: &Group| g.values.get(&first).map(value_text).unwrap_or_default();
    groups.sort_by(|a, b| {
        let (la, lb) = (lead(a), lead(b));
        totals[&lb]
            .cmp(&totals[&la])
            .then_with(|| la.cmp(&lb))
            .then_with(|| b.count.cmp(&a.count))
    });
    (groups, overlap)
}

/// The items of this project [`list`] finds with `args`, by their places in it, in its
/// order; without pages.
pub(crate) fn found(ws: &Workspace, args: &ListArgs) -> Result<Vec<usize>> {
    let w = ws.snapshot().world();
    Ok(matching(ws, &w, 0, &scope_of(ws, &args.paths)?, args)?.items)
}

/// What [`matching`] finds.
struct Matching {
    items: Vec<usize>,
    /// For an item that has some of the words in fields alone: those fields.
    found_in: HashMap<usize, Vec<String>>,
    /// The values asked for that the model has no more.
    dropped: Vec<Dropped>,
}

/// The values of `it`'s text fields as read: what words are looked for in besides its title,
/// key and text. Not those of a fixed set, numbers and dates, which filters answer, nor
/// derived ones, which repeat others.
fn text_fields<'a>(p: &'a crate::scan::Project, it: &crate::scan::Item) -> Vec<(&'a str, String)> {
    use crate::model::FieldKind::{Markdown, String, Text};
    let Some(def) = p.model.item_type(&it.item_type) else {
        return Vec::new();
    };
    (def.fields.iter())
        .filter(|f| f.derive.is_none() && matches!(f.kind, String | Text | Markdown))
        .filter_map(|f| {
            let text = value_text(it.fields.get(&f.name)?);
            Some((f.name.as_str(), crate::refs::as_read(&text).into_owned()))
        })
        .collect()
}

/// How well `words` match `it`, an item of `p` ([`crate::query::words_rank`]).
fn words_in<'a>(
    p: &'a crate::scan::Project,
    it: &crate::scan::Item,
    words: &[String],
) -> Option<(u8, Vec<&'a str>)> {
    crate::query::words_rank(
        words,
        crate::graph::item_key(p, it).as_deref(),
        &it.title,
        || crate::refs::as_read(&it.data).into_owned(),
        || text_fields(p, it),
    )
}

/// The items of project `k` that `args` finds: by type, field, link, words and query.
fn matching(
    ws: &Workspace,
    w: &World,
    k: usize,
    scope: &Scope,
    args: &ListArgs,
) -> Result<Matching> {
    let p = w.member(k).expect("a loaded project").project;
    for t in &args.types {
        if p.model.item_type(t).is_none() {
            bail!(
                InvalidInput,
                "unknown item type '{t}' (the model defines: {})",
                p.model
                    .items
                    .iter()
                    .map(|i| i.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let fields = field_args(args);
    let mut dropped = refuse_fields(w, k, false, &fields)?;
    let linked = match &args.linked_to {
        Some(r) => Some(ws.resolve_any(r)?),
        None => None,
    };
    let query = args.query.as_deref().filter(|q| !q.trim().is_empty());
    let compiled =
        (query.map(|q| possible(w, k, false, q)).transpose()).map_err(|e| searched(e, query))?;
    let compiled = match compiled {
        Some((q, more)) => {
            dropped.extend(
                more.into_iter()
                    .filter(|d| !dropped.contains(d))
                    .collect::<Vec<_>>(),
            );
            Some(q)
        }
        None => None,
    };
    let with_obsolete = args.obsolete || query.is_some_and(mentions_obsolete);
    let words = crate::query::search_words(args.search.as_deref().unwrap_or_default());
    let at = |i: usize| ItemRef {
        project: k,
        item: i,
    };
    // Words: found in the title or key first, then in the text too, then in fields.
    let mut rank: HashMap<usize, u8> = HashMap::new();
    let mut found_in: HashMap<usize, Vec<String>> = HashMap::new();
    let mut candidates: Vec<usize> = (0..p.items.len())
        .filter(|&i| {
            crate::stop::here();
            let it = &p.items[i];
            (with_obsolete || !it.obsolete)
                && (k != 0 || scope.contains(&it.file))
                && (args.types.is_empty() || args.types.contains(&it.item_type))
                && fields_match(p.model.item_type(&it.item_type), &it.fields, &fields)
                && linked.is_none_or(|l| w.edges(at(i)).iter().any(|e| e.other == l))
                && (words.is_empty()
                    || words_in(p, it, &words)
                        .inspect(|(r, fields)| {
                            if *r > 0 {
                                rank.insert(i, *r);
                            }
                            if !fields.is_empty() {
                                found_in.insert(i, fields.iter().map(|f| f.to_string()).collect());
                            }
                        })
                        .is_some())
        })
        .collect();
    if !rank.is_empty() {
        // Stable: in project order within each rank.
        candidates.sort_by_key(|i| rank.get(i).copied().unwrap_or(0));
    }
    if let Some(q) = compiled {
        let snap = ws.snapshot();
        let graph = match k {
            0 => &snap.graph,
            k => &snap.externals[k - 1].loaded().expect("checked above").graph,
        };
        candidates = (q.filter(w, k, graph, &candidates)).map_err(|e| searched(e, query))?;
    }
    Ok(Matching {
        items: candidates,
        found_in,
        dropped,
    })
}

/// The listed projects that have items with `words` (as typed), found in none here.
fn elsewhere(w: &World, words: &str) -> Vec<Elsewhere> {
    let split = crate::query::search_words(words);
    let listed = crate::users::Listed::new(w);
    (listed.loaded.iter())
        .filter_map(|&k| {
            let p = w.member(k)?.project;
            let found = |it: &&crate::scan::Item| {
                crate::stop::here();
                !it.obsolete && words_in(p, it, &split).is_some()
            };
            let n = p.items.iter().filter(found).take(COUNTED + 1).count();
            (n > 0).then_some(Elsewhere {
                project: w.ids[k]?.to_string(),
                count: n.min(COUNTED),
                more: n > COUNTED,
                search: words.to_string(),
            })
        })
        .collect()
}

/// The refusal `e` of a query that is only words, with the search that finds items by them;
/// the variables there are would hide it, unless one is near.
fn searched(mut e: crate::Error, query: Option<&str>) -> crate::Error {
    let words = query.and_then(crate::query::only_words);
    if let Some(words) = words.filter(|_| !e.message.contains("did you mean")) {
        if let Some(at) = e.message.find(" (variables: ") {
            e.message.truncate(at);
        }
        e.message.push_str(&format!("; {}", by_words(words)));
    }
    e
}

/// The search for items by `words`, as a hint names it.
fn by_words(words: &str) -> String {
    crate::hint!("to find items by words: `tyr list {}`", search_flag(words))
}

/// `--search` with `words`, for a command.
fn search_flag(words: &str) -> Word {
    // `=`: words that start with a dash would be read as a flag.
    match words.starts_with('-') {
        true => crate::api::flag_word("--search", words),
        false => crate::api::option_word("--search", words),
    }
}

/// The scope of `paths`; the refusal of one that is not there says how to find an item, or
/// items by their words.
fn scope_of(ws: &Workspace, paths: &[String]) -> Result<Scope> {
    Scope::resolve(ws, paths).map_err(|mut e| {
        let words = (paths.iter())
            .find(|p| e.message.contains(&format!("directory '{p}'")))
            .and_then(|p| crate::query::only_words(p));
        if let Some(words) = words.filter(|_| !e.message.contains("is an item")) {
            e.message.push_str(&format!("; {}", by_words(words)));
        }
        e
    })
}

pub fn list(ws: &Workspace, args: &ListArgs) -> Result<ListResult> {
    let w = ws.snapshot().world();
    // The project listed: this one, or an external one (read-only, to find link targets).
    let k = match args.project.as_deref() {
        None => 0,
        Some(name) => match ws.project_index(name)? {
            Some(k) => k,
            None => bail!(
                NotFound,
                "no project '{name}' (this project knows: {})",
                w.ids
                    .iter()
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
    };
    let Some(member) = w.member(k) else {
        bail!(
            NotFound,
            "project '{}' is not available: {} (see `tyr projects`)",
            w.ids[k].unwrap_or_default(),
            w.problems[k].unwrap_or("not loaded")
        );
    };
    let p = member.project;
    if k != 0 && !args.paths.is_empty() {
        bail!(
            InvalidInput,
            "paths select files of this project; leave them out with a project"
        );
    }
    if args.types.iter().any(|t| t == DOC_TYPE) {
        return list_documents(ws, &w, k, args);
    }
    let scope = scope_of(ws, &args.paths)?;
    let Matching {
        items: mut candidates,
        mut found_in,
        dropped,
    } = matching(ws, &w, k, &scope, args)?;
    let mut notes: Vec<String> = dropped.iter().map(Dropped::note).collect();
    // Only the words say what is looked for: with another filter, that may be why.
    let alone = candidates.is_empty()
        && k == 0
        && scope.is_all()
        && args.query.as_deref().is_none_or(|q| q.trim().is_empty())
        && args.types.is_empty()
        && args.field.is_empty()
        && args.linked_to.is_none();
    let elsewhere = match args.search.as_deref().map(str::trim) {
        Some(words) if alone && !words.is_empty() => elsewhere(&w, words),
        _ => Vec::new(),
    };
    let at = |i: usize| ItemRef {
        project: k,
        item: i,
    };
    let scope_labels = (!scope.is_all()).then(|| scope.labels().to_vec());
    let field_names: Vec<&str> = p
        .model
        .items
        .iter()
        .flat_map(|t| t.fields.iter().map(|f| f.name.as_str()))
        .collect();
    for name in &args.select {
        if !SELECTABLE.contains(&name.as_str()) && !field_names.contains(&name.as_str()) {
            bail!(
                InvalidInput,
                "'{name}' is not a field of the model (select also takes {})",
                SELECTABLE.join(", ")
            );
        }
    }
    for name in &args.group_by {
        if name != "type" && !field_names.contains(&name.as_str()) {
            bail!(
                InvalidInput,
                "'{name}' is not a field of the model (group_by also takes type)"
            );
        }
    }
    sort::alone(args)?;
    let order = sort::names(
        &args.sort,
        |n| sort::SORTABLE.contains(&n) || field_names.contains(&n),
        &{
            let mut takes = sort::SORTABLE.to_vec();
            for n in &field_names {
                if !takes.contains(n) {
                    takes.push(n);
                }
            }
            takes.join(", ")
        },
    )?;
    let total = candidates.len();
    if args.count || !args.group_by.is_empty() {
        let (groups, overlap) = if args.group_by.is_empty() {
            (None, false)
        } else {
            let (g, o) = groups_of(
                &args.group_by,
                candidates.iter().map(|&i| {
                    let it = &p.items[i];
                    let mut have = it.fields.clone();
                    have.insert("type".into(), it.item_type.clone().into());
                    have
                }),
            );
            (Some(g), o)
        };
        return Ok(ListResult {
            items: Vec::new(),
            columns: None,
            rows: None,
            count: Some(total),
            groups,
            groups_overlap: overlap,
            scope: scope_labels,
            notes,
            elsewhere,
        });
    }
    sorted(&mut candidates, &order, args, |i, n| {
        sort::item_value(p, &p.items[i], n)
    });
    notes.extend(page(&mut candidates, args, "item"));
    let count = (candidates.len() < total).then_some(total);
    if !args.select.is_empty() {
        let listed = crate::users::Listed::new(&w);
        let rows: Vec<Vec<serde_json::Value>> = candidates
            .iter()
            .map(|&i| {
                let it = &p.items[i];
                let s = ws.summary_ref(at(i));
                args.select
                    .iter()
                    .map(|name| {
                        let v = match name.as_str() {
                            "key" => Some(s.key.clone().unwrap_or(s.short_id.clone()).into()),
                            "id" => Some(s.id.clone().into()),
                            "short_id" => Some(s.short_id.clone().into()),
                            "type" => Some(s.item_type.clone().into()),
                            "title" => Some(s.title.clone().into()),
                            "file" => Some(s.file.clone().into()),
                            "line" => Some(s.line.into()),
                            "end_line" => Some(s.end_line.into()),
                            "text" => Some(it.data.clone().into()),
                            "obsolete" => Some(it.obsolete.into()),
                            // The fields a word was found in alone, with `search`.
                            // A model's own `found_in` stays its field's.
                            "tyr-found-in" => {
                                Some(found_in.get(&i).cloned().unwrap_or_default().into())
                            }
                            "hash" => Some(it.hash().into()),
                            // Where its own document's layout places its values.
                            "laid" => super::document::layout_of_file(p, &it.file).ok().and_then(
                                |choice| {
                                    let page = super::document::Page {
                                        model: &p.model,
                                        choice: &choice,
                                    };
                                    let laid = super::document::lay_item_named(page, &w, at(i));
                                    serde_json::to_value(laid).ok()
                                },
                            ),
                            // Outgoing links as `type KEY`, across projects too.
                            "links" => Some(
                                w.edges(at(i))
                                    .into_iter()
                                    .filter(|e| e.outgoing)
                                    .map(|e| {
                                        format!(
                                            "{} {}",
                                            it.links[e.link].link_type,
                                            reference(ws.summary_ref(e.other))
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .into(),
                            ),
                            // Outgoing links as `type ID`: what a front end keeps to
                            // follow them by id.
                            "link_ids" => Some(
                                w.edges(at(i))
                                    .into_iter()
                                    .filter(|e| e.outgoing)
                                    .map(|e| {
                                        format!(
                                            "{} {}",
                                            it.links[e.link].link_type,
                                            id_reference(ws.summary_ref(e.other))
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .into(),
                            ),
                            // Incoming links as `KEY type` ("SYS-1 satisfies"), so that a
                            // row reads as a sentence; from the projects the model
                            // lists too.
                            "linked_from" => Some(
                                w.edges(at(i))
                                    .into_iter()
                                    .filter(|e| !e.outgoing && listed.sees(e.other.project))
                                    .map(|e| {
                                        format!(
                                            "{} {}",
                                            reference(ws.summary_ref(e.other)),
                                            w.link(&e).link_type
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .into(),
                            ),
                            // An unset multiple field is an empty list, as in queries.
                            f => it.fields.get(f).cloned().or_else(|| {
                                p.model
                                    .item_type(&it.item_type)
                                    .and_then(|d| d.field(f))
                                    .filter(|d| d.multiple)
                                    .map(|_| serde_json::Value::Array(Vec::new()))
                            }),
                        };
                        v.unwrap_or(serde_json::Value::Null)
                    })
                    .collect()
            })
            .collect();
        return Ok(ListResult {
            items: Vec::new(),
            columns: Some(args.select.clone()),
            // How many: `items` is empty, and must not read as nothing found.
            count: count.or(Some(rows.len())),
            rows: Some(rows),
            groups: None,
            groups_overlap: false,
            scope: scope_labels,
            notes,
            elsewhere,
        });
    }
    Ok(ListResult {
        columns: None,
        rows: None,
        count,
        groups: None,
        groups_overlap: false,
        scope: scope_labels,
        notes,
        elsewhere,
        items: candidates
            .into_iter()
            .map(|i| {
                let it = &p.items[i];
                let mut summary = ws.summary_ref(at(i));
                let found_in = found_in.remove(&i).unwrap_or_default();
                if !args.full {
                    return ListItem {
                        summary,
                        found_in,
                        detail: None,
                    };
                }
                // In full, the id is there whole: the short id would repeat it.
                summary.short_id.clear();
                let mut fields = it.fields.clone();
                if summary.key.is_some()
                    && let Some(def) = p.model.item_type(&it.item_type)
                    && let Some(f) = def
                        .fields
                        .iter()
                        .find(|f| f.unique && it.fields.contains_key(&f.name))
                {
                    fields.remove(&f.name);
                }
                let links = it
                    .links
                    .iter()
                    .map(|l| {
                        // A target is in the item's own project unless the link names one.
                        let reference = match (&l.project, w.ids[k]) {
                            (Some(pid), _) => format!("{pid}:{}", l.target),
                            (None, Some(pid)) if k != 0 => format!("{pid}:{}", l.target),
                            _ => l.target.clone(),
                        };
                        LinkRef {
                            link_type: l.link_type.clone(),
                            target: l.target.clone(),
                            project: l.project.clone(),
                            key: ws
                                .resolve_any(&reference)
                                .ok()
                                .and_then(|r| ws.summary_ref(r).key),
                        }
                    })
                    .collect();
                ListItem {
                    summary,
                    found_in,
                    detail: Some(ItemDetail {
                        fields,
                        data: it.data.clone(),
                        links,
                        hash: it.hash(),
                    }),
                }
            })
            .collect(),
    })
}

/// `candidates` in the order `sort` asks for (`order`, its names parsed), each one's values
/// read by `value`; only as many as the page needs.
fn sorted(
    candidates: &mut Vec<usize>,
    order: &[(&str, bool)],
    args: &ListArgs,
    value: impl Fn(usize, &str) -> Option<SortValue>,
) {
    if order.is_empty() {
        return;
    }
    let keys: Vec<Vec<Option<SortValue>>> = (candidates.iter())
        .map(|&i| order.iter().map(|(n, _)| value(i, n)).collect())
        .collect();
    let descending: Vec<bool> = order.iter().map(|&(_, d)| d).collect();
    let upto = args
        .limit
        .map(|n| n.saturating_add(args.offset.unwrap_or(0)));
    sort::sort_by_keys(candidates, &keys, &descending, upto);
}

/// The page `offset` and `limit` ask for; a note where it begins behind the last of `what`, so
/// that an empty answer with their number does not read as a page of them.
fn page(candidates: &mut Vec<usize>, args: &ListArgs, what: &str) -> Option<String> {
    let all = candidates.len();
    let note = args.offset.filter(|n| *n >= all && all > 0).map(|n| {
        let (s, are) = if all == 1 { ("", "is") } else { ("s", "are") };
        format!("offset {n} leaves none to list: there {are} {all} {what}{s}")
    });
    let skip = args.offset.unwrap_or(0).min(candidates.len());
    candidates.drain(..skip);
    if let Some(n) = args.limit {
        candidates.truncate(n);
    }
    note
}

/// A document as `list` gives it: type `tyr-doc`, its path as key and file, its id (the
/// path when its tag gives none) and title; `project` for a document of project `k` > 0.
pub fn doc_summary(w: &World, k: usize, doc: &crate::scan::Document) -> ItemSummary {
    summary_of(doc, (k != 0).then(|| w.ids[k].unwrap_or_default()))
}

/// [`doc_summary`] of a document of any version, `project` naming an external project's.
pub(super) fn summary_of(doc: &crate::scan::Document, project: Option<&str>) -> ItemSummary {
    ItemSummary {
        id: doc.id.clone(),
        short_id: if doc.raw_id.is_some() {
            crate::scan::short_id(&doc.id).to_string()
        } else {
            String::new()
        },
        key: Some(doc.key.clone()),
        item_type: DOC_TYPE.to_string(),
        title: doc.title.clone(),
        file: doc.key.clone(),
        line: doc.line,
        end_line: doc.line,
        obsolete: false,
        project: project.map(str::to_string),
    }
}

/// `list` of documents (`types: ["tyr-doc"]`): by paths, fields and a query over the
/// documents' variables; documents have no links, text or obsolete state.
fn list_documents(ws: &Workspace, w: &World, k: usize, args: &ListArgs) -> Result<ListResult> {
    let p = w.member(k).expect("checked by list").project;
    if args.types.len() > 1 {
        bail!(
            InvalidInput,
            "{DOC_TYPE} lists documents, which are no items: give it alone, without other types"
        );
    }
    if args.linked_to.is_some() {
        bail!(
            InvalidInput,
            "documents have no links: leave out linked_to with {DOC_TYPE}"
        );
    }
    let def = &p.model.documents;
    let known = |name: &str| {
        crate::model::DOC_FIELDS.contains(&name)
            || ["id", "type", "title", "file", "line", "short_id"].contains(&name)
            || def.field(name).is_some()
    };
    for name in &args.select {
        if !known(name) {
            bail!(
                InvalidInput,
                "'{name}' is not a field of documents (they have {}, id, type, title, file, line{})",
                crate::model::DOC_FIELDS.join(", "),
                def.fields
                    .iter()
                    .map(|f| format!(", {}", f.name))
                    .collect::<String>()
            );
        }
    }
    for name in &args.group_by {
        if !known(name) {
            bail!(InvalidInput, "'{name}' is not a field of documents");
        }
    }
    sort::alone(args)?;
    let order = sort::names(
        &args.sort,
        known,
        &format!(
            "{}, id, short_id, type, title, file, line{}",
            crate::model::DOC_FIELDS.join(", "),
            def.fields
                .iter()
                .map(|f| format!(", {}", f.name))
                .collect::<String>()
        ),
    )?;
    let fields = field_args(args);
    refuse_fields(w, k, true, &fields)?;
    let scope = scope_of(ws, &args.paths)?;
    let words = crate::query::search_words(args.search.as_deref().unwrap_or_default());
    let values = |d: &crate::scan::Document| {
        let mut have = d.fields.clone();
        for b in ["id", "type", "title", "file", "name", "key", "dir"] {
            have.insert(b.into(), d.value(b).unwrap_or_default());
        }
        have.insert("line".into(), d.line.into());
        have
    };
    let mut candidates: Vec<usize> = (0..p.docs.len())
        .filter(|&i| {
            let d = &p.docs[i];
            (k != 0 || scope.contains(&d.key))
                && fields_match(Some(&p.model.documents), &values(d), &fields)
                && (words.is_empty() || crate::query::words_match(&words, Some(&d.key), &d.title))
        })
        .collect();
    if let Some(q) = args.query.as_deref().filter(|q| !q.trim().is_empty()) {
        candidates = possible(w, k, true, q)?.0.filter_docs(p, &candidates)?;
    }
    let scope_labels = (!scope.is_all()).then(|| scope.labels().to_vec());
    let total = candidates.len();
    if args.count || !args.group_by.is_empty() {
        let (groups, overlap) = if args.group_by.is_empty() {
            (None, false)
        } else {
            let (g, o) = groups_of(
                &args.group_by,
                candidates.iter().map(|&i| values(&p.docs[i])),
            );
            (Some(g), o)
        };
        return Ok(ListResult {
            items: Vec::new(),
            columns: None,
            rows: None,
            count: Some(total),
            groups,
            groups_overlap: overlap,
            scope: scope_labels,
            notes: Vec::new(),
            elsewhere: Vec::new(),
        });
    }
    sorted(&mut candidates, &order, args, |i, n| {
        sort::doc_value(p, &p.docs[i], n)
    });
    let notes: Vec<String> = page(&mut candidates, args, "document")
        .into_iter()
        .collect();
    let count = (candidates.len() < total).then_some(total);
    if !args.select.is_empty() {
        let rows: Vec<Vec<serde_json::Value>> = candidates
            .iter()
            .map(|&i| {
                let d = &p.docs[i];
                let have = values(d);
                let s = doc_summary(w, k, d);
                (args.select.iter())
                    .map(|name| match name.as_str() {
                        "short_id" => s.short_id.clone().into(),
                        f => have.get(f).cloned().unwrap_or_else(|| {
                            if def.field(f).is_some_and(|d| d.multiple) {
                                serde_json::Value::Array(Vec::new())
                            } else {
                                serde_json::Value::Null
                            }
                        }),
                    })
                    .collect()
            })
            .collect();
        return Ok(ListResult {
            items: Vec::new(),
            columns: Some(args.select.clone()),
            // How many: `items` is empty, and must not read as nothing found.
            count: count.or(Some(rows.len())),
            rows: Some(rows),
            groups: None,
            groups_overlap: false,
            scope: scope_labels,
            notes,
            elsewhere: Vec::new(),
        });
    }
    Ok(ListResult {
        columns: None,
        rows: None,
        count,
        groups: None,
        groups_overlap: false,
        scope: scope_labels,
        notes,
        elsewhere: Vec::new(),
        items: candidates
            .into_iter()
            .map(|i| {
                let d = &p.docs[i];
                let mut summary = doc_summary(w, k, d);
                if !args.full {
                    return ListItem {
                        summary,
                        found_in: Vec::new(),
                        detail: None,
                    };
                }
                summary.short_id.clear();
                ListItem {
                    summary,
                    found_in: Vec::new(),
                    detail: Some(ItemDetail {
                        fields: d.fields.clone(),
                        data: String::new(),
                        links: Vec::new(),
                        hash: String::new(),
                    }),
                }
            })
            .collect(),
    })
}

/// The CEL query that finds what `list` finds with `args`' query, `types`, `field` and
/// `linked_to` (the TUI's filter for `tyr list --tui`), or `None` when none is given.
/// Paths, obsolete items and the other arguments are not part of it. A value of a `url`
/// field cannot be compared in a query.
pub fn as_query(ws: &Workspace, args: &ListArgs) -> Result<Option<String>> {
    let model = &ws.project().model;
    let mut parts: Vec<String> = Vec::new();
    if let Some(q) = args.query.as_deref().filter(|q| !q.trim().is_empty()) {
        parts.push(format!("({})", q.trim()));
    }
    if !args.types.is_empty() {
        for t in &args.types {
            if model.item_type(t).is_none() {
                bail!(
                    InvalidInput,
                    "unknown item type '{t}' (the model defines: {})",
                    model
                        .items
                        .iter()
                        .map(|i| i.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        let names: Vec<String> = args.types.iter().map(|t| cel_string(t)).collect();
        parts.push(format!("type in [{}]", names.join(", ")));
    }
    let fields = field_args(args);
    refuse_fields(&ws.snapshot().world(), 0, false, &fields)?;
    for (name, want) in fields {
        parts.push(field_query(model, &name, want.as_deref())?);
    }
    if let Some(r) = &args.linked_to {
        let s = ws.summary_ref(ws.resolve_any(r)?);
        parts.push(format!("related({})", cel_string(&s.key.unwrap_or(s.id))));
    }
    Ok((!parts.is_empty()).then(|| parts.join(" && ")))
}

/// The query for one `--field NAME[=VALUE]` of `list`: the same items, by the field's kind
/// in the model.
fn field_query(model: &crate::model::Model, name: &str, want: Option<&str>) -> Result<String> {
    use crate::model::FieldKind;
    let ident = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let defs: Vec<&crate::model::FieldDef> =
        model.items.iter().filter_map(|t| t.field(name)).collect();
    if defs.iter().any(|d| matches!(d.kind, FieldKind::Url)) && want.is_some_and(|w| !w.is_empty())
    {
        bail!(
            InvalidInput,
            "{}",
            crate::hint!(
                "a value of the url field '{name}' cannot be compared in a query; list without --tui: `tyr list --field {}`",
                crate::api::name_flag(name, want.unwrap_or_default())
            )
        );
    }
    let multiple = defs.iter().any(|d| d.multiple);
    if multiple && defs.iter().any(|d| !d.multiple) {
        bail!(
            InvalidInput,
            "'{name}' holds one value in some item types and several in others: it cannot be compared in a query"
        );
    }
    // A name that is not an identifier is reached by index (`fields["a-b"]`).
    let (f, has) = if ident {
        (format!("fields.{name}"), format!("has(fields.{name})"))
    } else {
        let n = cel_string(name);
        (format!("fields[{n}]"), format!("{n} in fields"))
    };
    // The literals a value written as `w` stands for, by the kinds the field has.
    let literals = |w: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for d in &defs {
            // A field of several values holds each as text.
            let lit = match d.kind.read(w).filter(|_| !d.multiple) {
                Some(v) if v.is_number() || v.is_boolean() => Some(v.to_string()),
                None if !d.multiple => None,
                _ => Some(cel_string(w)),
            };
            if let Some(l) = lit
                && !out.contains(&l)
            {
                out.push(l);
            }
        }
        // One that the model dropped and items still have.
        if out.is_empty() {
            out.push(cel_string(w));
        }
        out
    };
    let any_of = |lits: Vec<String>, test: &dyn Fn(&str) -> String| -> String {
        match lits.len() {
            0 => "false".to_string(),
            1 => test(&lits[0]),
            _ => format!(
                "({})",
                lits.iter()
                    .map(|l| test(l))
                    .collect::<Vec<_>>()
                    .join(" || ")
            ),
        }
    };
    Ok(match (want, multiple) {
        (None, false) => has,
        (None, true) => format!("({has} && size({f}) > 0)"),
        // As `list`: an unset field, or the value as written (spaces only).
        (Some(w), false) if w.trim().is_empty() => {
            format!("(!({has}) || {f} == {})", cel_string(w))
        }
        (Some(w), true) if w.trim().is_empty() => format!("(!({has}) || size({f}) == 0)"),
        (Some(w), false) => format!(
            "({has} && {})",
            any_of(literals(w), &|l| format!("{f} == {l}"))
        ),
        (Some(w), true) => {
            let values: Vec<&str> = w
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .collect();
            let mut all = vec![has.clone()];
            for v in values {
                all.push(any_of(literals(v), &|l| format!("{l} in {f}")));
            }
            format!("({})", all.join(" && "))
        }
    })
}

/// `s` as a CEL string literal.
pub(super) fn cel_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether a CEL query uses the `obsolete` variable (then it decides about obsolete items).
pub fn mentions_obsolete(query: &str) -> bool {
    let b = query.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    query.match_indices("obsolete").any(|(i, m)| {
        (i == 0 || !ident(b[i - 1]) && b[i - 1] != b'.' && b[i - 1] != b'"' && b[i - 1] != b'\'')
            && b.get(i + m.len()).is_none_or(|&c| !ident(c))
    })
}

// ---------------------------------------------------------------------------------------------
// show

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowArgs {
    /// The item.
    pub item: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkView {
    #[serde(rename = "type")]
    pub link_type: String,
    /// The linked item, or `None` if the target does not exist.
    pub item: Option<ItemSummary>,
    /// Target id as written (for dangling links).
    pub target: String,
    /// The id of the target's project, for a link into another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// True if the link is written in the shown item (→), false if in the other one (←).
    pub outgoing: bool,
    /// `suspect` or `unreviewed`, for a link of a reviewed type that needs review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// In `show`: `up` towards what this item fulfils, `down` towards what fulfils or
    /// verifies it, as `trace` and the TUI group links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
}

/// A reference (`<tyr-ref>`) seen from an item: one it writes, or one written to it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefView {
    /// In `refs`: the item named, `None` when it does not exist. In `referenced_by`: the
    /// item the reference is written in, `None` for one in a document's text outside items.
    pub item: Option<ItemSummary>,
    /// Where the reference is written, project-relative.
    pub file: String,
    pub line: usize,
    /// The target as written.
    pub target: String,
    /// The target's project, for an item of another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub show: crate::refs::Show,
    /// `stale` or `dangling`, as `check` reports the reference; left out when current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// A `<tyr-query>` whose list shows an item.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct QueryView {
    /// The item the query is written in, `None` for one in a document's text outside items.
    pub item: Option<ItemSummary>,
    /// Where the query is written, project-relative.
    pub file: String,
    pub line: usize,
    /// The query.
    pub q: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ShowResult {
    #[serde(flatten)]
    pub summary: ItemSummary,
    /// In a source file, the code its comment stands above, without arguments or body
    /// (`fn show_and_trace`), as `create` answers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_below: Option<String>,
    /// The title as written, where its Markdown makes it differ from `title`: what `set`
    /// takes as `title` to keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_source: Option<String>,
    /// The document the item is written in, with its fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocView>,
    pub fields: BTreeMap<String, serde_json::Value>,
    /// The names of its type's derived fields (ADR 0026): computed from other fields,
    /// never written; those with a value are in `fields`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived: Vec<String>,
    pub data: String,
    /// The item's hash: give it as `expected` to a write, which is then refused if the
    /// item changed meanwhile (ADR 0022).
    pub hash: String,
    /// The links written in this item, in the order they are written.
    pub links_out: Vec<LinkView>,
    /// The links written in other items to this one.
    pub links_in: Vec<LinkView>,
    /// The links by direction, as `trace` and the TUI group them: towards what this item
    /// fulfils, broken links included. Not in the JSON, where each link has `direction`.
    #[serde(skip)]
    pub upstream: Vec<LinkView>,
    /// The links by direction: towards what fulfils or verifies this item.
    #[serde(skip)]
    pub downstream: Vec<LinkView>,
    /// The references written in this item's text, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<RefView>,
    /// The references to this item, in items and in documents' text, in file order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referenced_by: Vec<RefView>,
    /// The `<tyr-query>` queries whose lists show this item, in file order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed_by: Vec<QueryView>,
    /// The text as a reader sees it: each reference a Markdown link to the item it names
    /// as it is now (see [`crate::refs::display`]). Not in the JSON, where `data` is the
    /// text as written.
    #[serde(skip)]
    pub display: String,
    /// Its `markdown` fields' values as a reader sees them, with their autolinks (ADR
    /// 0031). Not in the JSON.
    #[serde(skip)]
    pub display_fields: BTreeMap<String, String>,
    /// The autolinks in its `text` fields that name rules, by field. Not in the JSON.
    #[serde(skip)]
    pub field_links: BTreeMap<String, Vec<crate::autolink::Found>>,
    /// Its fields' and its document's fields' names and fixed values as reading views
    /// show them (ADR 0037). Not in the JSON.
    #[serde(skip)]
    pub shown: Shown,
}

/// Names and values as reading views show them, where they differ from the written
/// (ADR 0037).
#[derive(Debug, Clone, Default)]
pub struct Shown {
    /// The item's fields' names.
    pub names: BTreeMap<String, String>,
    /// The item's fields' values.
    pub values: BTreeMap<String, String>,
    /// Its document's fields' names.
    pub doc_names: BTreeMap<String, String>,
    /// Its document's fields' values.
    pub doc_values: BTreeMap<String, String>,
}

impl Shown {
    /// The names and values of `fields` of `item_type` that read otherwise in `model`.
    pub fn of(
        model: &crate::model::Model,
        item_type: &str,
        fields: &BTreeMap<String, serde_json::Value>,
    ) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let (mut names, mut values) = (BTreeMap::new(), BTreeMap::new());
        for (k, v) in fields {
            let n = model.field_name(item_type, k);
            if n != k.as_str() {
                names.insert(k.clone(), n.into_owned());
            }
            let t = model.value_shown(item_type, k, v);
            if t != crate::graph::value_text(v) {
                values.insert(k.clone(), t);
            }
        }
        (names, values)
    }

    /// The name of field `k` as shown.
    pub fn name<'a>(&'a self, k: &'a str) -> &'a str {
        self.names.get(k).map_or(k, String::as_str)
    }

    /// The name of the document's field `k` as shown.
    pub fn doc_name<'a>(&'a self, k: &'a str) -> &'a str {
        self.doc_names.get(k).map_or(k, String::as_str)
    }
}

/// A document as `show` names it beside an item: its path, title, id and fields.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DocView {
    /// Its path, project-relative: the document's key.
    pub key: String,
    pub title: String,
    /// The id its `<tyr-doc>` gives, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, serde_json::Value>,
}

impl DocView {
    pub fn new(d: &crate::scan::Document) -> DocView {
        DocView {
            key: d.key.clone(),
            title: d.title.clone(),
            id: d.raw_id.as_ref().map(|_| d.id.clone()),
            fields: d.fields.clone(),
        }
    }
}

pub fn show(ws: &Workspace, args: &ShowArgs) -> Result<ShowResult> {
    let r = ws.resolve_any(&args.item)?;
    let mut out = show_ref(ws, r);
    let (w, it) = (ws.snapshot().world(), ws.item_ref(r));
    // A file that changed or went since it was read has no code to name.
    out.code_below = (w.member(r.project))
        .and_then(|m| crate::edit::code_below(&m.project.model, &it.path, &it.id).ok()?);
    Ok(out)
}

pub fn show_index(ws: &Workspace, i: usize) -> ShowResult {
    show_ref(ws, ItemRef::local(i))
}

/// An item of this project or of an external one, with its links in both directions,
/// also those that cross projects.
pub fn show_ref(ws: &Workspace, r: ItemRef) -> ShowResult {
    let w = ws.snapshot().world();
    let it = w.item(r);
    let edges = w.edges(r);
    let mut links_out: Vec<LinkView> = it
        .links
        .iter()
        .enumerate()
        .map(|(li, l)| {
            let edge = edges.iter().find(|e| e.outgoing && e.link == li);
            LinkView {
                link_type: l.link_type.clone(),
                item: edge.map(|e| ws.summary_ref(e.other)),
                target: l.target.clone(),
                project: l.project.clone(),
                outgoing: true,
                review: edge
                    .and_then(|e| crate::review::edge_word(&w, r, e))
                    .map(String::from),
                direction: None,
            }
        })
        .collect();
    let view = |e: &WorldEdge| {
        let l = w.link(e);
        LinkView {
            link_type: l.link_type.clone(),
            item: Some(ws.summary_ref(e.other)),
            target: if e.outgoing {
                l.target.clone()
            } else {
                it.id.clone()
            },
            project: if e.outgoing { l.project.clone() } else { None },
            outgoing: e.outgoing,
            review: crate::review::edge_word(&w, r, e).map(String::from),
            direction: None,
        }
    };
    let in_edges: Vec<WorldEdge> = edges.iter().filter(|e| !e.outgoing).copied().collect();
    let mut links_in: Vec<LinkView> = in_edges.iter().map(view).collect();
    let side = |dir| {
        let mut v: Vec<LinkView> = sorted_neighbours(&w, r, dir).iter().map(view).collect();
        v.extend(
            dangling(&w, r, dir)
                .into_iter()
                .map(|li| links_out[li].clone()),
        );
        v
    };
    let (upstream, downstream) = (side(Direction::Up), side(Direction::Down));
    for (dir, word) in [(Direction::Up, "up"), (Direction::Down, "down")] {
        for e in w.neighbours(r, dir) {
            let view = if e.outgoing {
                links_out.get_mut(e.link)
            } else {
                in_edges
                    .iter()
                    .position(|x| *x == e)
                    .and_then(|p| links_in.get_mut(p))
            };
            if let Some(v) = view {
                v.direction = Some(word.to_string());
            }
        }
        for li in dangling(&w, r, dir) {
            links_out[li].direction = Some(word.to_string());
        }
    }
    let state = |x: &crate::scan::Ref| match crate::refs::state(&w, x) {
        crate::refs::State::Stale => Some("stale".to_string()),
        crate::refs::State::Dangling => Some("dangling".to_string()),
        _ => None,
    };
    let refs = if r.project == 0 {
        crate::refs::refs_in(ws.project(), r.item)
            .into_iter()
            .map(|x| RefView {
                item: match crate::refs::target(&w, x) {
                    crate::refs::Target::Found { item, .. } => Some(ws.summary_ref(item)),
                    _ => None,
                },
                file: x.file.clone(),
                line: x.line,
                target: x.target.clone(),
                project: x.project.clone(),
                show: x.show,
                state: state(x),
            })
            .collect()
    } else {
        Vec::new()
    };
    let referenced_by = crate::refs::referrers(&w, r)
        .into_iter()
        .map(|x| RefView {
            item: x.item.map(|i| ws.summary(i)),
            file: x.file.clone(),
            line: x.line,
            target: x.target.clone(),
            project: x.project.clone(),
            show: x.show,
            state: state(x),
        })
        .collect();
    let listed_by = crate::refs::listing_queries(&w, r)
        .into_iter()
        .map(|q| QueryView {
            item: q.item.map(|i| ws.summary(i)),
            file: q.file.clone(),
            line: q.line,
            q: q.spec.q.clone(),
        })
        .collect();
    let doc = (w.members[r.project].map(|m| m.project))
        .and_then(|p| p.docs.get(it.doc))
        .filter(|d| d.key == it.file)
        .map(DocView::new);
    let derived = (w.members[r.project].map(|m| m.project))
        .and_then(|p| p.model.item_type(&it.item_type))
        .map(|t| {
            (t.fields.iter())
                .filter(|f| f.derive.is_some())
                .map(|f| f.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let (mut display_fields, mut field_links) = (BTreeMap::new(), BTreeMap::new());
    let def =
        (w.members[r.project].map(|m| m.project)).and_then(|p| p.model.item_type(&it.item_type));
    for f in def
        .into_iter()
        .flat_map(|t| &t.fields)
        .filter(|f| f.kind.is_long())
    {
        let Some(v) = it.fields.get(&f.name).and_then(|v| v.as_str()) else {
            continue;
        };
        if matches!(f.kind, crate::model::FieldKind::Markdown) {
            display_fields.insert(
                f.name.clone(),
                crate::refs::display_field(&w, r, &f.name, v),
            );
        } else {
            let found = crate::refs::field_autolinks(&w, r, &f.name, v);
            if !found.is_empty() {
                field_links.insert(f.name.clone(), found);
            }
        }
    }
    let mut shown = Shown::default();
    if let Some(p) = w.members[r.project].map(|m| m.project) {
        (shown.names, shown.values) = Shown::of(&p.model, &it.item_type, &it.fields);
        if let Some(d) = &doc {
            (shown.doc_names, shown.doc_values) =
                Shown::of(&p.model, crate::model::DOC_TYPE, &d.fields);
        }
    }
    let title_source = (w.members[r.project])
        .map(|m| it.title_as_written(&m.project.model))
        .filter(|t| *t != it.title);
    ShowResult {
        summary: ws.summary_ref(r),
        code_below: None,
        title_source,
        doc,
        fields: it.fields.clone(),
        derived,
        data: it.data.clone(),
        hash: it.hash(),
        display: crate::refs::display_item(&w, r),
        display_fields,
        field_links,
        shown,
        upstream,
        downstream,
        links_out,
        links_in,
        refs,
        referenced_by,
        listed_by,
    }
}

/// The edges of `r` in a direction, in the order `show`, `trace` and the TUI list them:
/// by project, then by where the other item is written.
fn sorted_neighbours(w: &World, r: ItemRef, dir: Direction) -> Vec<WorldEdge> {
    let mut edges = w.neighbours(r, dir);
    edges.sort_by_key(|e| {
        let it = w.item(e.other);
        (e.other.project, it.file.clone(), it.line)
    });
    edges
}

/// The links written in `r` that lead nowhere (a missing item, or one in a project that is
/// not available), by index, whose link type points in `dir`. Without a target, the
/// direction is the link type's own.
fn dangling(w: &World, r: ItemRef, dir: Direction) -> Vec<usize> {
    let it = w.item(r);
    let edges = w.edges(r);
    let model = &w.members[r.project].expect("loaded").project.model;
    it.links
        .iter()
        .enumerate()
        .filter(|(li, _)| !edges.iter().any(|e| e.outgoing && e.link == *li))
        .filter(|(_, l)| model.direction(&l.link_type, &it.item_type, "") == dir)
        .map(|(li, _)| li)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// trace

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceArgs {
    /// The item.
    pub item: String,
    /// Only follow upstream links.
    #[serde(default)]
    pub up: bool,
    /// Only follow downstream links.
    #[serde(default)]
    pub down: bool,
    /// Maximum depth (default: unlimited).
    #[serde(default)]
    pub depth: Option<usize>,
    /// Only follow these link types.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub link: Vec<String>,
    /// Also follow links to obsolete items.
    #[serde(default)]
    pub obsolete: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TraceNode {
    pub link: String,
    /// True if the link is written on the parent node (parent → child).
    pub outgoing: bool,
    /// The linked item, or `None` for a broken link (see `missing`).
    pub item: Option<ItemSummary>,
    /// The link leads nowhere: its target is missing, or in a project that is not
    /// available. The node has no children.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Target id as written, for a broken link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The target's project, for a broken link into another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The item already appears on the path to this node; its links are not followed again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cycle: bool,
    /// `suspect` or `unreviewed`, for a link of a reviewed type that needs review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TraceNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TraceResult {
    pub item: ItemSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Vec<TraceNode>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downstream: Option<Vec<TraceNode>>,
}

pub fn trace(ws: &Workspace, args: &TraceArgs) -> Result<TraceResult> {
    let r = ws.resolve_any(&args.item)?;
    let w = ws.snapshot().world();
    for l in &args.link {
        let known = w
            .members
            .iter()
            .flatten()
            .any(|m| m.project.model.has_link(l));
        if !known {
            bail!(InvalidInput, "unknown link type '{l}'");
        }
    }
    Ok(trace_ref(ws, r, args))
}

/// The trace of an item of this project or of an external one. Links are followed across
/// projects, each judged by the model of the project it is written in.
pub fn trace_ref(ws: &Workspace, r: ItemRef, args: &TraceArgs) -> TraceResult {
    let (up, down) = match (args.up, args.down) {
        (false, false) => (true, true),
        other => other,
    };
    let w = ws.snapshot().world();
    let walk = |dir| {
        let mut path = HashSet::from([r]);
        walk(ws, &w, r, dir, args, 1, &mut path)
    };
    TraceResult {
        item: ws.summary_ref(r),
        upstream: up.then(|| walk(Direction::Up)),
        downstream: down.then(|| walk(Direction::Down)),
    }
}

fn walk(
    ws: &Workspace,
    w: &World,
    r: ItemRef,
    dir: Direction,
    args: &TraceArgs,
    depth: usize,
    path: &mut HashSet<ItemRef>,
) -> Vec<TraceNode> {
    if args.depth.is_some_and(|d| depth > d) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for e in sorted_neighbours(w, r, dir) {
        let link = w.link(&e).link_type.clone();
        if !args.link.is_empty() && !args.link.contains(&link) {
            continue;
        }
        if w.item(e.other).obsolete && !args.obsolete {
            continue;
        }
        let cycle = path.contains(&e.other);
        let children = if cycle {
            Vec::new()
        } else {
            path.insert(e.other);
            let c = walk(ws, w, e.other, dir, args, depth + 1, path);
            path.remove(&e.other);
            c
        };
        out.push(TraceNode {
            link,
            outgoing: e.outgoing,
            item: Some(ws.summary_ref(e.other)),
            missing: false,
            target: None,
            project: None,
            cycle,
            review: crate::review::edge_word(w, r, &e).map(String::from),
            children,
        });
    }
    let it = w.item(r);
    for li in dangling(w, r, dir) {
        let l = &it.links[li];
        if !args.link.is_empty() && !args.link.contains(&l.link_type) {
            continue;
        }
        out.push(TraceNode {
            link: l.link_type.clone(),
            outgoing: true,
            item: None,
            missing: true,
            target: Some(l.target.clone()),
            project: l.project.clone(),
            cycle: false,
            review: None,
            children: Vec::new(),
        });
    }
    out
}
