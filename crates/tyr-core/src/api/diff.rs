//! `tyr diff`: what changed in items between two versions, part by part.
//!
//! The two versions of each file come from the model's version control (see
//! [`crate::vcs`]); the comparison itself is tyr's own, on the scanned items: fields by
//! name, links as a set, and the text line by line (see [`crate::diff`]). Nothing here
//! reads a version control system's diff, so every backend gives the same result.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::became::Became;
use super::from_text::Prose;
use super::history::{
    self, At, Between, Derived, Ends, Given, ItemsById, Names, Outside, ScanCache, Versions,
    item_lines, pair::Untouched, versions,
};
use super::scope::Scope;
use super::version::{Changes, changes, commit_changes};
use super::{ItemSummary, Workspace};
use crate::diff::{self, Hunk, Options};
use crate::graph::item_key;
use crate::model::shared::Repositories;
use crate::scan::{Item, Link, RawFieldValue, canonical_id};
use crate::vcs::across::{Across, Unknown};
use crate::vcs::{self, Commit, Vcs};
use crate::{ErrorKind, Result, bail};

pub mod beside;
pub mod narrow;
pub mod stood;

use super::merge::{Merge, NotKept, not_kept};
use beside::{Beside, Counting};

/// A part of an item that can be compared on its own; `fields` holds its type and whether
/// it is obsolete too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Fields,
    Links,
    Text,
}

impl Part {
    pub const NAMES: &[&str] = &["fields", "links", "text"];

    pub fn parse(name: &str) -> std::result::Result<Part, String> {
        match name {
            "fields" => Ok(Part::Fields),
            "links" => Ok(Part::Links),
            "text" => Ok(Part::Text),
            other => Err(format!(
                "unknown part '{other}'; expected one of: {}",
                Part::NAMES.join(", ")
            )),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffArgs {
    /// One item (a removed one too, or another project's: the versions are then that
    /// project's). Without: every changed item.
    #[serde(default)]
    pub item: Option<String>,
    /// Only items in these files, directories or globs. Not with `item`.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Only items this CEL query finds in either version, those a change brought in or out too.
    #[serde(default)]
    pub query: Option<String>,
    /// The old version (default: the last commit).
    #[serde(default)]
    pub base: Option<String>,
    /// The new version (default: the working tree).
    #[serde(default)]
    pub head: Option<String>,
    /// What this commit changed; a merge: also what it lost or joined (`not_kept`). Not with `base` or `head`.
    #[serde(default)]
    pub commit: Option<String>,
    /// Only these parts (default: all).
    #[serde(default)]
    pub only: Vec<Part>,
    /// Only these fields (type, obsolete too).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub fields: Vec<String>,
    /// Unchanged lines around each change (default 3).
    #[serde(default)]
    pub context: Option<usize>,
    /// Ignore changes in whitespace only.
    #[serde(default)]
    pub ignore_whitespace: bool,
    /// One row per item, without values and text. For many items.
    #[serde(default)]
    pub summary: bool,
    /// Set by `report`, so in no schema: the item types whose items stand at a test, for
    /// [`DiffResult::test_code`].
    #[serde(skip)]
    pub test_code: BTreeSet<String>,
    /// Set by `report`, so in no schema: how many files to name in [`DiffResult::outside`]
    /// (default 3), and those not to count since the report says what changed in them.
    #[serde(skip)]
    pub outside: Option<(usize, Vec<String>)>,
}

/// One of the two versions compared.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Version {
    /// How to name the version: a short commit id, `working tree`, or `before <id>`.
    pub label: String,
    /// The commit, when the version is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<Commit>,
}

pub(super) fn short(id: &str) -> &str {
    &id[..id.len().min(8)]
}

impl Version {
    fn of(commit: Commit) -> Version {
        Version {
            label: short(&commit.id).to_string(),
            commit: Some(commit),
        }
    }

    pub fn working_tree() -> Version {
        Version {
            label: "working tree".into(),
            commit: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ItemChange {
    /// Only in the new version.
    Added,
    /// In both, and something compared differs.
    Modified,
    /// Only in the old version.
    Removed,
    /// In both, and nothing compared differs.
    Unchanged,
}

/// A field whose value differs. `old` is missing when the field was added, `new` when it
/// was removed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FieldDiff {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
    /// For a multiple field: the values it gained.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    /// For a multiple field: the values it lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// The model says that the value is Markdown: it may be compared as rendered.
    #[serde(skip)]
    pub markdown: bool,
}

impl FieldDiff {
    /// Whether the change is read as a text's is, not on one line
    /// ([`crate::diff::is_long`]); never the values a list gained and lost.
    pub fn is_long(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && crate::diff::is_long(self.old.as_deref(), self.new.as_deref())
    }

    /// A long value's change as a text's, for front ends to lay out alike; `None` for a
    /// short one, and where only the line ends differ. A change in whitespace alone is
    /// shown even where `opts` ignores it: the field is named as changed.
    pub fn text(&self, opts: &Options) -> Option<TextDiff> {
        if !self.is_long() {
            return None;
        }
        let old = self.old.clone().unwrap_or_default();
        let new = self.new.clone().unwrap_or_default();
        let mut hunks = crate::diff::hunks(&old, &new, opts);
        if hunks.is_empty() {
            let opts = Options {
                ignore_whitespace: false,
                ..*opts
            };
            hunks = crate::diff::hunks(&old, &new, &opts);
        }
        (!hunks.is_empty()).then_some(TextDiff { old, new, hunks })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LinkChange {
    Added,
    Removed,
    /// In both versions, with a new fingerprint: reviewed again (`tyr review`).
    Reviewed,
    /// In both versions, without the fingerprint it had: its review was removed.
    Unreviewed,
}

/// A link that is in one version only, that was reviewed again, or whose review was removed.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LinkDiff {
    pub change: LinkChange,
    #[serde(rename = "type")]
    pub link_type: String,
    /// The target's id as written.
    pub target: String,
    /// The id of the target's project, for a link into another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The target as the version had it that the change is of (a link removed: the old one);
    /// up to the working tree as it is now. Missing when it is not there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemSummary>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TextDiff {
    /// The whole text in the old version, for frontends that lay the diff out themselves.
    #[serde(skip)]
    pub old: String,
    /// The whole text in the new version.
    #[serde(skip)]
    pub new: String,
    pub hunks: Vec<Hunk>,
}

/// The item was in another file in the old version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Moved {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ItemDiff {
    /// The item in the new version; for a removed item, in the old one.
    pub item: ItemSummary,
    pub change: ItemChange,
    /// In both versions: whether it was made obsolete, or put in force again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub became: Option<Became>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
    /// The item's lines differ but its fields, links and text do not: only the way it is
    /// written changed (such as the order of attributes).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub formatting_only: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkDiff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextDiff>,
    /// With `summary`: the text changed (its diff is left out).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_changed: bool,
    /// Added: its text stood as prose in the same file before (made from the text), and
    /// `text` is diffed against that prose. Removed: its text stays there as prose (turned
    /// back into text), `text` diffed against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prose: Option<Prose>,
    /// Added: the items whose old text held sentences of its own and no longer does, as after a
    /// split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stood_in: Option<stood::StoodIn>,
    /// Of a document (type `tyr-doc`): the derived fields of its items that read a field
    /// that changed. These items are not listed for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived: Option<Derived>,
    /// With `query`: it finds the item in one of the versions only, though the item is in
    /// both.
    #[serde(default, rename = "query", skip_serializing_if = "Option::is_none")]
    pub in_query: Option<narrow::InQuery>,
    /// What brought it in or out, where its own fields do not say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
    /// What was asked of the text's lines, for a front end to compare a long field alike.
    #[serde(skip)]
    pub options: Options,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DiffResult {
    pub vcs: String,
    pub base: Version,
    pub head: Version,
    /// The paths the diff was limited to; empty for one item or the whole project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    /// For one item: that item, also when unchanged. Otherwise the items that changed,
    /// by file and line.
    pub items: Vec<ItemDiff>,
    /// For one item with no uncommitted change, compared by default: the last commit that
    /// changed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_change: Option<Commit>,
    /// For the whole project, every part compared: what changed in the model file, one line
    /// each (`links[satisfies].review: (none) → true`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model: Vec<String>,
    /// For the whole project or paths, every part compared: files with items or events that
    /// changed in no item; absent when none did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Outside>,
    /// With `only`, `fields` or `ignore_whitespace`: what changed in parts not asked for, and is
    /// not shown; absent when nothing did.
    #[serde(default, rename = "not_shown", skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
    /// With `query`: what it found and what is not listed.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub narrowed: Option<narrow::Narrowed>,
    /// With `commit`, a merge: what it did not keep of the branches it joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_kept: Option<NotKept>,
    /// External projects whose changes could not be compared, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Of the types that the arguments' `test_code` names: this project's items that are the
    /// same in both versions but for reviews, and the code of whose test is not.
    #[serde(skip)]
    pub test_code: Vec<ItemSummary>,
}

impl DiffResult {
    /// Whether anything compared differs, or with `query` could not be asked.
    pub fn differs(&self) -> bool {
        !self.model.is_empty()
            || (self.items.iter())
                .any(|d| d.change != ItemChange::Unchanged || d.in_query.is_some())
            || (self.narrowed.as_ref()).is_some_and(|n| !n.incomplete.is_empty())
    }
}

/// Which parts to compare, from `only` and `fields`.
pub(super) struct Selection<'a> {
    pub(super) only: &'a [Part],
    pub(super) fields: &'a [String],
}

impl Selection<'_> {
    pub(super) fn wants(&self, part: Part) -> bool {
        let named = part == Part::Fields && !self.fields.is_empty();
        if self.only.is_empty() {
            self.fields.is_empty() || named
        } else {
            self.only.contains(&part) || named
        }
    }

    fn wants_field(&self, name: &str) -> bool {
        self.fields.is_empty() || self.fields.iter().any(|f| f == name)
    }

    /// Whether every part is compared in full.
    pub(super) fn everything(&self) -> bool {
        self.only.is_empty() && self.fields.is_empty()
    }
}

/// Fail with `InvalidInput` for a field name that none of `models` has, neither for an item
/// type nor for documents. `others`: what the projects of the models after the first are.
pub(super) fn check_fields(
    models: &[&crate::model::Model],
    others: &str,
    fields: &[String],
) -> Result<()> {
    let types = || (models.iter()).flat_map(|m| m.items.iter().chain([&m.documents]));
    for f in fields {
        if matches!(f.as_str(), "type" | "obsolete") || types().any(|t| t.field(f).is_some()) {
            continue;
        }
        let mut names: BTreeSet<&str> = ["type", "obsolete"].into();
        names.extend(types().flat_map(|t| t.fields.iter().map(|f| f.name.as_str())));
        let others = match models {
            [_] => String::new(),
            _ => format!(", nor has that of another project {others}"),
        };
        let names: Vec<&str> = names.into_iter().collect();
        bail!(
            InvalidInput,
            "the model has no field '{f}'{others}; fields: {}{}",
            names.join(", "),
            crate::diagnostic::suggestion(f, &names)
        );
    }
    Ok(())
}

/// The models of the projects whose items `diff` and `log` compare: this one's and those of
/// the projects it lists that are loaded.
pub(super) fn models_compared(ws: &Workspace) -> Vec<&crate::model::Model> {
    let others = (ws.snapshot().externals.iter())
        .filter(|e| e.direct)
        .filter_map(|e| e.loaded());
    let own = [&ws.project().model].into_iter();
    own.chain(others.map(|l| &l.project.model)).collect()
}

pub fn diff(ws: &Workspace, args: &DiffArgs) -> Result<DiffResult> {
    diff_given(ws, args, ws, Given::default())
}

/// [`diff`], where the caller has the versions read whole already.
///
/// `ws` has the project, its model and its externals: those of a head version where the caller has
/// it, and then `now` only says where version control is.
pub(super) fn diff_given(
    now: &Workspace,
    args: &DiffArgs,
    ws: &Workspace,
    given: Given,
) -> Result<DiffResult> {
    let project = ws.project();
    let model = &project.model;
    if args.item.is_some() && !args.paths.is_empty() {
        bail!(InvalidInput, "give an item or paths, not both");
    }
    if args.commit.is_some() && (args.base.is_some() || args.head.is_some()) {
        bail!(
            InvalidInput,
            "give a commit, or a base and a head version, not both"
        );
    }
    // Blank: none, as in `list`.
    let query = args.query.as_deref().filter(|q| !q.trim().is_empty());
    if args.item.is_some() && query.is_some() {
        bail!(
            InvalidInput,
            "give an item or a query, not both: one item is compared whatever a query finds"
        );
    }
    check_fields(&models_compared(ws), "compared", &args.fields)?;
    let scope = Scope::resolve(ws, &args.paths)?;
    // The item named, when the project has it now. One that is gone is looked up in the
    // versions below. An item of an external project is compared through its own version
    // control, as `log` and `impact` read it.
    let (own, gone, external) = match &args.item {
        None => (None, None, None),
        Some(r) => match ws.resolve_any(r) {
            Ok(t) if t.is_local() => (Some(t.item), None, None),
            Ok(t) => (None, None, Some(t)),
            Err(e) if e.kind == ErrorKind::NotFound => (None, Some(r.as_str()), None),
            Err(e) => return Err(e),
        },
    };

    let sel = Selection {
        only: &args.only,
        fields: &args.fields,
    };
    let opts = Options {
        context: args.context.unwrap_or(3),
        ignore_whitespace: args.ignore_whitespace,
    };
    if let Some(q) = query {
        return narrow::diff(ws, q, args, &scope, &sel, &opts);
    }
    if let Some(t) = external {
        return external_item(ws, t, args, &sel, &opts);
    }
    if let Some((k, name)) = gone.and_then(|r| external_document(ws, r)) {
        return external_doc(ws, k, name, args, &sel);
    }
    let vcs = now.vcs()?;
    let default_versions = args.commit.is_none() && args.base.is_none() && args.head.is_none();
    let (base, head, changes, at) = versions_named(project, vcs.as_ref(), args)?;
    let lost = merged(ws, vcs.as_ref(), args, &sel)?;
    let (model_lines, model_notes) = if args.item.is_none() && scope.is_all() && sel.everything() {
        let between = match &head.commit {
            Some(c) if args.commit.is_some() => Between::Commit(&c.id, 0),
            _ => Between::Versions(at.0, at.1),
        };
        super::history::model_diff(
            model,
            &Repositories::new(vcs.as_ref()),
            between,
            &changes.all,
        )?
        .with_notes()
    } else {
        (Vec::new(), Vec::new())
    };
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let (before, after) = (&v.before, &v.now);

    // The documents whose own fields changed; or the one named, where no item is.
    let documents: Vec<ItemDiff> = match (own, gone) {
        (Some(_), _) => Vec::new(),
        (None, Some(r)) if find(ws, before, after, r).is_some() => Vec::new(),
        (None, Some(r)) => {
            // Named with this project's own id.
            let r = match r.rsplit_once(':') {
                Some((p, rest)) if ws.project_index(p).ok().flatten() == Some(0) => rest,
                _ => r,
            };
            (one_document(project, None, &v, ws.doc_index(r), r, &sel).into_iter()).collect()
        }
        (None, None) => (super::history::document::diffs(model, None, &v, &sel).into_iter())
            .filter(|d| {
                let was = d.moved.as_ref().map(|m| &m.from);
                scope.contains(&d.item.file) || was.is_some_and(|f| scope.contains(f))
            })
            .collect(),
    };
    let ids: Vec<String> = match (own, gone) {
        (Some(i), _) => vec![v.name_here(project, ws.item(i)).to_string()],
        (None, Some(r)) => match find(ws, before, after, r) {
            Some(id) => vec![id],
            None if !documents.is_empty() => Vec::new(),
            None if lost.iter().flat_map(NotKept::items).any(|i| is_named(i, r)) => Vec::new(),
            // A version given where the item goes (`tyr diff HEAD~1`): say where it goes.
            None if vcs.show(r).is_ok() => bail!(
                NotFound,
                "{}",
                crate::hint!(
                    "no item '{r}' in the project, nor among the items changed between {} and {}; \
                 '{r}' is a version: compare with it by `tyr diff --base {}`",
                    base.label,
                    head.label,
                    super::name_word(r)
                )
            ),
            None => bail!(
                NotFound,
                "no item '{r}' in the project, nor among the items changed between {} and {}{}",
                base.label,
                head.label,
                (ws.resolve_any(r).err()).map_or(String::new(), |e| e.near_key().to_string())
            ),
        },
        (None, None) => ids_in(before, after, &scope),
    };

    let lost = lost.and_then(|l| match (own, gone) {
        (Some(i), _) => l.only(|s| s.id == ws.item(i).id),
        (None, Some(r)) => l.only(|s| ids.contains(&s.id) || is_named(s, r)),
        (None, None) => l.in_scope(&scope),
    });
    let working_tree = matches!(at.1, At::WorkingTree);
    let single = args.item.is_some();
    let untouched = own.filter(|&i| {
        let it = ws.item(i);
        Untouched::between(model, vcs.as_ref(), at).has(&v, &it.file, &it.id)
    });
    let names = match args.head.is_some() && given.now.is_some() {
        true => Names::at_head(now, ws, vcs.as_ref()),
        false => Names::new(ws, Some(vcs.as_ref())),
    };
    let ends = Ends::new(&names, (0, vcs.as_ref()), &v, at, given);
    let mut items = match untouched {
        // What changed is another item, which had the same id.
        Some(i) => vec![unchanged(ends.item(crate::graph::ItemRef::local(i)))],
        None => item_diffs(ws, &v, &ids, &sel, &opts, &ends, single),
    };
    items.extend(documents);
    let mut beside = Counting::of(&sel, &opts);
    if let Some(b) = beside.as_mut().filter(|_| untouched.is_none()) {
        // A document is listed as its own, or is the one asked for.
        let in_scope = |d: &ItemDiff| match single {
            true => items
                .iter()
                .any(|i| i.item.file == d.item.file && ids.is_empty()),
            false => {
                let was = d.moved.as_ref().map(|m| &m.from);
                scope.contains(&d.item.file) || was.is_some_and(|f| scope.contains(f))
            }
        };
        b.add((project, None), &v, &ids, &in_scope, &items);
    }
    items.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    // The changes of the projects the model lists, each read through its own version control,
    // as `impact` counts them.
    let mut notes = model_notes;
    notes.extend(changes.note());
    if args.item.is_none() && scope.is_all() {
        let home = Home::new(vcs.as_ref(), model).with_uncommitted(model, &changes.all);
        let w = ws.snapshot().world();
        let listed = crate::users::Listed::new(&w);
        for k in 1..w.members.len() {
            let pid = w.ids[k].unwrap_or_default();
            if !listed.names(&w, pid) {
                continue;
            }
            let Some(m) = w.member(k) else {
                notes.push(format!(
                    "project '{pid}': its changes are not compared: it is not available ({})",
                    w.problems[k].unwrap_or("not loaded")
                ));
                continue;
            };
            match external_diffs(
                &names,
                &home,
                (k, m.project, pid),
                args,
                (&sel, &opts),
                given,
                beside.as_mut(),
            ) {
                Ok((d, note)) => {
                    items.extend(d);
                    notes.extend(note.map(|n| format!("project '{pid}': {n}")));
                }
                Err(e) => notes.push(format!(
                    "project '{pid}': its changes are not compared: {}",
                    e.message
                )),
            }
        }
    }

    let outside = match args.item.is_none() && sel.everything() {
        true => {
            let (names, told) =
                (args.outside.clone()).unwrap_or((super::history::outside::NAMED, Vec::new()));
            let asked = super::history::outside::Asked {
                changes: &changes,
                versions: &v,
                base: at.0,
                head: at.1,
                scope: &scope,
                told,
                moved: (items.iter())
                    .filter(|d| d.item.project.is_none())
                    .filter(|d| super::history::document::is_document(&d.item))
                    .filter_map(|d| d.moved.as_ref())
                    .map(|m| (m.from.as_str(), m.to.as_str()))
                    .collect(),
            };
            Some(super::history::outside::of(
                model,
                vcs.as_ref(),
                &asked,
                names,
            )?)
        }
        false => None,
    };
    let test_code = test_code_changed(ws, &v, &args.test_code, &scope, working_tree);
    let mut last_change = None;
    // Only when everything was compared: otherwise there may be changes not looked at.
    if let Some(i) = own
        && default_versions
        && sel.everything()
        && !opts.ignore_whitespace
        && !items.iter().any(|d| d.change != ItemChange::Unchanged)
    {
        let it = ws.item(i);
        last_change = super::history::last_change(&ws.project().model, vcs.as_ref(), it);
    }
    names.checked()?;
    let items = summarised(items, args.summary);
    Ok(DiffResult {
        vcs: vcs.name().to_string(),
        base,
        head,
        scope: scope.labels().to_vec(),
        items,
        last_change,
        model: model_lines,
        outside: outside.filter(|o| o.count > 0),
        beside: beside.and_then(Counting::done),
        narrowed: None,
        not_kept: lost,
        notes,
        test_code,
    })
}

/// The items in `scope` of the types `types` in the changed files that are the same in both
/// versions but for the reviews of their links, wherever they stand, and at a test whose code
/// is not. Each file is read once for all of its items.
pub(super) fn test_code_changed(
    ws: &Workspace,
    v: &Versions,
    types: &BTreeSet<String>,
    scope: &Scope,
    working_tree: bool,
) -> Vec<ItemSummary> {
    if types.is_empty() {
        return Vec::new();
    }
    let project = ws.project();
    let mut all: Vec<(&Item, &Item)> = Vec::new();
    // The items looked at in each file, before and now.
    let mut files: [BTreeMap<&str, (&str, BTreeSet<&str>)>; 2] = Default::default();
    for (id, (now, new)) in &v.now {
        let Some((was, old)) = v.before.get(id) else {
            continue;
        };
        if !types.contains(&now.item_type)
            || now.obsolete
            || !scope.contains(&now.file)
            || !was.same_but_reviews(now)
        {
            continue;
        }
        all.push((was, now));
        for (k, it, text) in [(0, was, &old.text), (1, now, &new.text)] {
            let file = files[k].entry(&it.file);
            file.or_insert((text, BTreeSet::new())).1.insert(&it.id);
        }
    }
    let [was, is] = files.map(|files| {
        // By file too: two items may share an id.
        let mut out: HashMap<&str, HashMap<String, String>> = HashMap::new();
        for (file, (text, ids)) in files {
            crate::stop::here();
            let path = project.model.root.join(file);
            let asked = |id: &str| ids.contains(id);
            let found = crate::edit::places::test_code(&project.model, &path, text, &asked);
            out.entry(file).or_default().extend(found);
        }
        out
    });
    let code = |all: &HashMap<&str, HashMap<String, String>>, it: &Item| {
        all.get(it.file.as_str())?.get(&it.id).cloned()
    };
    (all.into_iter())
        .filter(|(old, it)| match (code(&was, old), code(&is, it)) {
            (Some(a), Some(b)) => a != b,
            // At no test in one of them: `check` says so.
            _ => false,
        })
        .map(|(_, it)| match ws.graph().by_id.get(&it.id) {
            Some(&i) if working_tree => ws.summary(i),
            _ => ItemSummary::new(project, it),
        })
        .collect()
}

/// What the commit `args` names, when it is a merge, did not keep, of the parts asked for.
fn merged(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &DiffArgs,
    sel: &Selection,
) -> Result<Option<NotKept>> {
    let Some(rev) = &args.commit else {
        return Ok(None);
    };
    let lost = not_kept(ws, vcs, Merge::Commit(rev), None)?;
    Ok(lost.and_then(|l| of_these_parts(l, sel)))
}

/// Of what a merge did not keep, the parts asked for.
pub(super) fn of_these_parts(lost: NotKept, sel: &Selection) -> Option<NotKept> {
    if sel.everything() {
        return Some(lost);
    }
    lost.parts(|p| match p {
        "text" => sel.wants(Part::Text),
        p if p.starts_with("link ") || p.starts_with("review of ") => sel.wants(Part::Links),
        p => sel.wants(Part::Fields) && sel.wants_field(p.split(' ').next().unwrap_or_default()),
    })
}

/// Whether `reference` names the item `i`: its key, its id or the beginning of it.
fn is_named(i: &ItemSummary, reference: &str) -> bool {
    i.key.as_deref() == Some(reference)
        || reference.len() >= 4
            && i.id
                .starts_with(&canonical_id(reference).to_ascii_lowercase())
}

/// With `summary`: the diffs without the values and text, only whether the text changed.
fn summarised(mut items: Vec<ItemDiff>, summary: bool) -> Vec<ItemDiff> {
    if summary {
        for d in &mut items {
            for f in &mut d.fields {
                f.old = None;
                f.new = None;
            }
            d.text_changed = d.text.take().is_some();
        }
    }
    items
}

/// Two versions: base and head, the files changed between them, and where each is read.
type Named<'a> = (Version, Version, Changes, (At<'a>, At<'a>));

/// The two versions `args` names in the history of `project`, `vcs`, the files changed
/// between them, and where each version is read.
fn versions_named<'a>(
    project: &crate::scan::Project,
    vcs: &dyn Vcs,
    args: &'a DiffArgs,
) -> Result<Named<'a>> {
    Ok(match &args.commit {
        Some(rev) => {
            let cc = vcs.show(rev)?;
            let base = Version {
                label: format!("before {}", short(&cc.commit.id)),
                commit: None,
            };
            // Both versions come from the changes' content handles.
            let at = (At::Nowhere, At::Made(rev));
            (
                base,
                Version::of(cc.commit),
                commit_changes(project, cc.files),
                at,
            )
        }
        None => {
            let base_rev = args.base.as_deref().unwrap_or(vcs.head());
            let changes = changes(project, vcs, base_rev, args.head.as_deref())?;
            let base = Version::of(vcs.show(base_rev)?.commit);
            let (head, head_at) = match args.head.as_deref() {
                Some(h) => (Version::of(vcs.show(h)?.commit), At::Rev(h)),
                None => (Version::working_tree(), At::WorkingTree),
            };
            (base, head, changes, (At::Rev(base_rev), head_at))
        }
    })
}

/// One item of an external project, compared through the version control of the
/// repository it is in: the versions `args` names are revisions of that history, the
/// one `review` finds `reviewed_version` in.
fn external_item(
    ws: &Workspace,
    t: crate::graph::ItemRef,
    args: &DiffArgs,
    sel: &Selection,
    opts: &Options,
) -> Result<DiffResult> {
    let vcs = super::history::vcs_of(ws, t)?;
    let snap = ws.snapshot();
    let w = snap.world();
    let m = w
        .member(t.project)
        .ok_or_else(|| crate::err!(NotFound, "the item's project is not available"))?;
    let pid = w.ids[t.project].unwrap_or_default();
    let name = crate::graph::key_or_short(m.project, &m.project.items[t.item]);
    let (base, head, changes, at) = versions_named(m.project, vcs.as_ref(), args)
        .map_err(|e| foreign_rev(ws, vcs.as_ref(), args, &name, pid, e))?;
    let model = &m.project.model;
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let it = &m.project.items[t.item];
    let name = v.name_here(m.project, it);
    let untouched = Untouched::between(model, vcs.as_ref(), at).has(&v, &it.file, &it.id);
    let own = ws.vcs().ok();
    let names = Names::new(ws, own.as_deref());
    let ends = Ends::new(&names, (t.project, vcs.as_ref()), &v, at, Given::default());
    let d = match (v.before.get(&name), v.now.get(&name)) {
        // Its file did not change: neither did the item.
        (None, None) => unchanged(ends.item(t)),
        _ if untouched => unchanged(ends.item(t)),
        (old, new) => compare(Some(&ends), m.project, Some(pid), &v, (old, new), sel, opts),
    };
    names.checked()?;
    let mut beside = Counting::of(sel, opts);
    if let Some(b) = beside.as_mut().filter(|_| !untouched) {
        let (ids, d) = (std::slice::from_ref(&name), std::slice::from_ref(&d));
        b.add((m.project, Some(pid)), &v, ids, &|_| false, d);
    }
    // As for this project's item: only when everything was compared by default.
    let default_versions = args.commit.is_none() && args.base.is_none() && args.head.is_none();
    let last_change = (default_versions
        && sel.everything()
        && !opts.ignore_whitespace
        && d.change == ItemChange::Unchanged)
        .then(|| super::history::last_change(model, vcs.as_ref(), it))
        .flatten();
    Ok(DiffResult {
        vcs: vcs.name().to_string(),
        base,
        head,
        scope: Vec::new(),
        items: summarised(vec![d], args.summary),
        last_change,
        model: Vec::new(),
        outside: None,
        beside: beside.and_then(Counting::done),
        narrowed: None,
        not_kept: None,
        notes: changes.left_out.into_iter().collect(),
        test_code: Vec::new(),
    })
}

/// The external project whose document `reference` (`PROJECT:PATH`, or the document's id)
/// may name, and what names it there.
fn external_document<'r>(ws: &Workspace, reference: &'r str) -> Option<(usize, &'r str)> {
    let (p, name) = reference.trim().rsplit_once(':')?;
    let k = ws.project_index(p).ok().flatten().filter(|k| *k > 0)?;
    ws.snapshot().world().member(k)?;
    Some((k, name))
}

/// The diff of the document that `name` names in `project` (an external one: `pid`) or in
/// either version of `v`, by its path or its tag's id; one that did not change is at `now`
/// among the project's documents. `None` when there is no such document.
fn one_document(
    project: &crate::scan::Project,
    pid: Option<&str>,
    v: &Versions,
    now: Option<usize>,
    name: &str,
    sel: &Selection,
) -> Option<ItemDiff> {
    let here = now.map(|i| &project.docs[i]);
    let path = here.map_or(name.trim_start_matches("./"), |d| &d.key);
    let id = canonical_id(name);
    let mut all = super::history::document::diffs(&project.model, pid, v, sel);
    // By its id, whole or a prefix as `diff` prints it; else by its path, the one there now
    // before the one that was.
    let has_id = |d: &ItemDiff| !d.item.short_id.is_empty() && d.item.id == id;
    let begins =
        |d: &ItemDiff| id.len() >= 8 && !d.item.short_id.is_empty() && d.item.id.starts_with(&id);
    let find = |f: &dyn Fn(&ItemDiff) -> bool| {
        let there = all
            .iter()
            .position(|d| d.change != ItemChange::Removed && f(d));
        there.or_else(|| all.iter().position(f))
    };
    let mut prefixed = all.iter().filter(|d| begins(d)).map(|d| &d.item.id);
    let first = prefixed.next();
    let unique = prefixed.all(|i| Some(i) == first);
    let at = find(&has_id)
        .or_else(|| find(&|d| d.item.file == path))
        .or_else(|| find(&|d| d.moved.as_ref().is_some_and(|m| m.from == path)))
        .or_else(|| find(&|d| unique && begins(d)));
    match at {
        Some(at) => Some(all.swap_remove(at)),
        None => here.map(|d| unchanged(super::list::summary_of(d, pid))),
    }
}

/// The document `name` of external project `k`, compared as its items are
/// ([`external_item`]).
fn external_doc(
    ws: &Workspace,
    k: usize,
    name: &str,
    args: &DiffArgs,
    sel: &Selection,
) -> Result<DiffResult> {
    let vcs = super::history::vcs_of(
        ws,
        crate::graph::ItemRef {
            project: k,
            item: 0,
        },
    )?;
    let snap = ws.snapshot();
    let w = snap.world();
    let m = (w.member(k)).ok_or_else(|| crate::err!(NotFound, "the project is not available"))?;
    let pid = w.ids[k].unwrap_or_default();
    let (base, head, changes, at) = versions_named(m.project, vcs.as_ref(), args)
        .map_err(|e| foreign_rev(ws, vcs.as_ref(), args, name, pid, e))?;
    let model = &m.project.model;
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let (id, path) = (canonical_id(name), name.trim_start_matches("./"));
    let here = (m.project.docs.iter()).position(|d| d.key == path || d.id == id);
    let Some(d) = one_document(m.project, Some(pid), &v, here, name, sel) else {
        bail!(
            NotFound,
            "no item or document '{name}' in project '{pid}', nor among what changed between \
             {} and {}{}",
            base.label,
            head.label,
            (ws.resolve_any(&format!("{pid}:{name}")).err())
                .map_or(String::new(), |e| e.near_key().to_string())
        );
    };
    let opts = Options {
        ignore_whitespace: args.ignore_whitespace,
        ..Default::default()
    };
    let mut beside = Counting::of(sel, &opts);
    if let Some(b) = &mut beside {
        let this = |o: &ItemDiff| o.item.file == d.item.file;
        b.add(
            (m.project, Some(pid)),
            &v,
            &[],
            &this,
            std::slice::from_ref(&d),
        );
    }
    Ok(DiffResult {
        vcs: vcs.name().to_string(),
        base,
        head,
        scope: Vec::new(),
        items: summarised(vec![d], args.summary),
        last_change: None,
        model: Vec::new(),
        outside: None,
        beside: beside.and_then(Counting::done),
        narrowed: None,
        not_kept: None,
        notes: changes.left_out.into_iter().collect(),
        test_code: Vec::new(),
    })
}

/// The error for a revision given with an external project's item that its history does
/// not have: when it is one of this project's, in another repository, say so; otherwise
/// `e` as it is. Asked only after a failure, so the usual path costs nothing.
fn foreign_rev(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &DiffArgs,
    name: &str,
    pid: &str,
    e: crate::Error,
) -> crate::Error {
    let Ok(own) = ws.vcs() else {
        return e;
    };
    let mine = own.repository();
    if mine.is_none() || vcs.repository() == mine {
        return e;
    }
    let revs = [&args.commit, &args.base, &args.head];
    for rev in revs.into_iter().flatten() {
        if vcs.show(rev).is_err() && own.show(rev).is_ok() {
            return crate::err!(
                NotAllowed,
                "'{rev}' is a version of this project's history, but {name} is in project \
                 '{pid}', in another repository: give one of its own (`tyr log --project \
                 {pid}` lists them), or none for its last commit"
            );
        }
    }
    e
}

/// This project's version control, to tell which version of an external project stands for a
/// revision given (`diff` and `impact`, [`Across`]).
pub(super) struct Home<'v> {
    across: Across<'v>,
    vcs: &'v dyn Vcs,
    /// The model file, from the project's directory.
    model: String,
    /// By revision: the externals its model lists, with the versions it names.
    listed: std::cell::RefCell<HashMap<String, Vec<crate::model::ExternalDecl>>>,
    /// Where the model file has changes not committed: the versions it names now.
    uncommitted: Option<HashMap<String, Option<String>>>,
}

impl<'v> Home<'v> {
    pub(super) fn new(vcs: &'v dyn Vcs, model: &crate::model::Model) -> Self {
        Home {
            across: Across::new(vcs, &model.root),
            vcs,
            model: model.rel_path(&model.model_path),
            listed: Default::default(),
            uncommitted: None,
        }
    }

    /// With the versions the working tree's `model` names, when the model file is among
    /// `changes` from the last commit to it: only then is one looked up in the last commit.
    pub(super) fn with_uncommitted(
        mut self,
        model: &crate::model::Model,
        changes: &[crate::vcs::FileChange],
    ) -> Self {
        if changes.iter().any(|c| c.path == self.model) {
            let named = (model.externals.iter()).map(|d| (d.id.clone(), d.version.clone()));
            self.uncommitted = Some(named.collect());
        }
        self
    }

    /// Whether the working tree names another version of `pid` than the last commit does.
    fn moved(&self, pid: &str) -> Result<bool> {
        let Some(now) = self.uncommitted.as_ref().and_then(|n| n.get(pid)) else {
            return Ok(false);
        };
        let then = self.named_at(self.vcs.head(), pid)?;
        Ok(then.is_some() && then != *now)
    }

    /// The version of external project `pid` that this project's model names at `rev`.
    fn named_at(&self, rev: &str, pid: &str) -> Result<Option<String>> {
        let mut listed = self.listed.borrow_mut();
        if !listed.contains_key(rev) {
            let text = self.vcs.read_at(Some(rev), &self.model)?;
            let model = text.and_then(|t| crate::model::shared::as_written(&t));
            listed.insert(rev.to_string(), model.map_or(Vec::new(), |m| m.externals));
        }
        Ok((listed[rev].iter().find(|d| d.id == pid)).and_then(|d| d.version.clone()))
    }

    /// The revision that stands for `rev` in the history `ext` of the external project
    /// `pid` in `dir`. A revision names a commit of this project's history: the external
    /// project is compared at it when it is in the same repository, or when its own has the
    /// same commit; else at the version this project's model names at `rev`, or at the
    /// commit a nested repository is recorded at there. Refused where it names none. The
    /// hint names operation `op`.
    pub(super) fn there(
        &self,
        ext: &dyn Vcs,
        dir: &std::path::Path,
        (op, pid): (&str, &str),
        rev: &str,
    ) -> Result<String> {
        if self.across.same(ext) {
            return Ok(rev.to_string());
        }
        let Some(version) = self.named_at(rev, pid)? else {
            if self.across.same_commit(rev, ext)? {
                return Ok(rev.to_string());
            }
            bail!(
                NotAllowed,
                "it is in another repository, where {rev} is not this project's commit \
                 (`tyr {op} --project {pid}` compares it in its own; a `version` named under \
                 `externals` lets later changes be compared here)"
            );
        };
        match self.across.at(rev, ext, dir, Some(&version))? {
            Ok(s) => Ok(s.rev),
            Err(Unknown::Named(why)) => bail!(
                NotAllowed,
                "it is in another repository, and at {rev} {why} (`tyr {op} --project {pid}` \
                 compares it in its own)"
            ),
            Err(Unknown::Unnamed) => unreachable!("a version is named"),
        }
    }

    /// [`Home::there`] of `base` and `head`, those that are given. With a `head` alone, the
    /// base is this project's last commit, where that stands for another one there; and so it
    /// is with neither, where the model names another version than that commit did.
    pub(super) fn both(
        &self,
        ext: &dyn Vcs,
        dir: &std::path::Path,
        of: (&str, &str),
        (base, head): (Option<&str>, Option<&str>),
    ) -> Result<(Option<String>, Option<String>)> {
        let there = |rev: Option<&str>| rev.map(|r| self.there(ext, dir, of, r)).transpose();
        let now = there(head)?;
        let base = match base {
            None if now.as_deref() != head => Some(self.vcs.head()),
            None if head.is_none() && !self.across.same(ext) && self.moved(of.1)? => {
                Some(self.vcs.head())
            }
            b => b,
        };
        Ok((there(base)?, now))
    }
}

/// The changed items of an external project between the versions `args` names, read
/// through its own version control, and what could not be compared.
fn external_diffs(
    names: &Names,
    home: &Home,
    (k, project, pid): (usize, &crate::scan::Project, &str),
    args: &DiffArgs,
    (sel, opts): (&Selection, &Options),
    given: Given,
    beside: Option<&mut Counting>,
) -> Result<(Vec<ItemDiff>, Option<String>)> {
    let model = &project.model;
    let Some(vcs) = names.history(k)? else {
        // Without version control of its own, and not in this project's: no history.
        return Ok((Vec::new(), None));
    };
    let (then, now);
    let (changes, at) = match &args.commit {
        Some(rev) => {
            let there = home.there(vcs.as_ref(), &model.root, ("diff", pid), rev)?;
            if there == *rev {
                (
                    commit_changes(project, vcs.show(rev)?.files),
                    (At::Nowhere, At::Made(rev)),
                )
            } else {
                // A commit here is none there: what it changed is the version named.
                let before = home.vcs.before(rev);
                if home.vcs.show(&before).is_err() {
                    bail!(
                        NotAllowed,
                        "it is in another repository, and {rev} has no commit before it that \
                         could name the version it changed from"
                    );
                }
                then = home.there(vcs.as_ref(), &model.root, ("diff", pid), &before)?;
                now = Some(there);
                let head = now.as_deref();
                (
                    changes(project, vcs.as_ref(), &then, head)?,
                    (At::Rev(&then), head.map_or(At::WorkingTree, At::Rev)),
                )
            }
        }
        None => {
            let revs = (args.base.as_deref(), args.head.as_deref());
            let (base, head) = home.both(vcs.as_ref(), &model.root, ("diff", pid), revs)?;
            then = base.unwrap_or(vcs.head().to_string());
            now = head;
            let (base, head) = (then.as_str(), now.as_deref());
            (
                changes(project, vcs.as_ref(), base, head)?,
                (At::Rev(base), head.map_or(At::WorkingTree, At::Rev)),
            )
        }
    };
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let (base, head) = match &args.commit {
        Some(rev) => (home.vcs.before(rev), Some(rev.as_str())),
        None => {
            let base = args.base.as_deref().unwrap_or(home.vcs.head());
            (base.to_string(), args.head.as_deref())
        }
    };
    let ends = Ends::new(names, (k, vcs.as_ref()), &v, at, given).at_home(base, head);
    let items = external_item_diffs(project, pid, &v, sel, opts, &ends);
    if let Some(b) = beside {
        let ids: Vec<String> = v.before.keys().cloned().collect();
        b.add((project, Some(pid)), &v, &ids, &|_| true, &items);
    }
    Ok((items, changes.left_out))
}

/// The diffs of an external project's items between two versions of its changed files,
/// changed ones only, by file and line; `ends`: of the same versions.
pub(super) fn external_item_diffs(
    project: &crate::scan::Project,
    pid: &str,
    v: &Versions,
    sel: &Selection,
    opts: &Options,
    ends: &Ends,
) -> Vec<ItemDiff> {
    let ids: BTreeSet<&String> = v.before.keys().chain(v.now.keys()).collect();
    let mut out: Vec<ItemDiff> = ids
        .into_iter()
        .map(|id| {
            let pair = (v.before.get(id), v.now.get(id));
            compare(Some(ends), project, Some(pid), v, pair, sel, opts)
        })
        .filter(|d| d.change != ItemChange::Unchanged)
        .collect();
    if sel.wants(Part::Text) {
        stood::mark(project, Some(pid), v, ends.head(), &mut out);
    }
    let model = &project.model;
    out.extend(super::history::document::diffs(model, Some(pid), v, sel));
    out.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    out
}

/// The ids of the items in the two versions of the changed files that are in `scope` in
/// either version.
pub(super) fn ids_in(before: &ItemsById, now: &ItemsById, scope: &Scope) -> Vec<String> {
    let ids: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    ids.into_iter()
        .filter(|id| {
            [now, before]
                .iter()
                .filter_map(|m| m.get(*id))
                .any(|(it, _)| scope.contains(&it.file))
        })
        .cloned()
        .collect()
}

/// The diffs of the items `ids` between the two versions of the changed files, by file
/// and line; `ends`: of the same versions. Unchanged items are left out unless
/// `keep_unchanged`. For the working tree, items are summarised as the project has them now.
#[allow(clippy::too_many_arguments)]
pub(super) fn item_diffs(
    ws: &Workspace,
    v: &Versions,
    ids: &[String],
    sel: &Selection,
    opts: &Options,
    ends: &Ends,
    keep_unchanged: bool,
) -> Vec<ItemDiff> {
    let working_tree = matches!(ends.head().1, At::WorkingTree);
    let mut items = Vec::new();
    for id in ids {
        let d = match (v.before.get(id), v.now.get(id)) {
            // Its file did not change: neither did the item.
            (None, None) => match ws.graph().by_id.get(id) {
                Some(&i) => unchanged(ends.item(crate::graph::ItemRef::local(i))),
                None => continue,
            },
            (old, new) => {
                let mut d = compare(Some(ends), ws.project(), None, v, (old, new), sel, opts);
                if working_tree
                    && d.change != ItemChange::Removed
                    && let Some(&i) = ws.graph().by_id.get(&d.item.id)
                    && (ws.item(i).file == d.item.file && ws.item(i).line == d.item.line)
                {
                    d.item = ws.summary(i);
                }
                d
            }
        };
        if keep_unchanged || d.change != ItemChange::Unchanged {
            items.push(d);
        }
    }
    if sel.wants(Part::Text) {
        stood::mark(ws.project(), None, v, ends.head(), &mut items);
    }
    items.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    items
}

/// What changed in an item of which a link lost its review ([`reviews_removed`]).
pub const REVIEW_REMOVED: &str = "review removed";

/// What makes two links the same: type, target and project.
fn link_key(l: &Link) -> (&str, String, Option<&str>) {
    (&l.link_type, canonical_id(&l.target), l.project.as_deref())
}

/// The links of `now`, an item as it was `before` in another version, that had a fingerprint
/// there and have none now, nor another link that says the same.
pub(super) fn reviews_removed<'a>(before: &Item, now: &'a Item) -> Vec<&'a Link> {
    let marked = |it: &'a Item| (it.links.iter()).filter(|l| is_marked(l)).map(link_key);
    let had: BTreeSet<_> = (before.links.iter())
        .filter(|l| is_marked(l))
        .map(link_key)
        .collect();
    if had.is_empty() {
        return Vec::new();
    }
    let has: BTreeSet<_> = marked(now).collect();
    (now.links.iter())
        .filter(|l| had.contains(&link_key(l)) && !has.contains(&link_key(l)))
        .collect()
}

/// Whether a link records a review: a value that is no fingerprint is none.
pub(super) fn is_marked(l: &Link) -> bool {
    (l.reviewed.as_deref()).is_some_and(crate::review::is_fingerprint)
}

/// What changed in an item, as `impact` and the report's `--since` name it: `fields`,
/// `links`, `review removed`, `text`, `file`.
pub(super) fn parts(d: &ItemDiff) -> Vec<String> {
    let removed = |l: &LinkDiff| l.change == LinkChange::Unreviewed;
    let parts = [
        ("fields", !d.fields.is_empty()),
        ("links", d.links.iter().any(|l| !removed(l))),
        (REVIEW_REMOVED, d.links.iter().any(removed)),
        ("text", d.text_changed || d.text.is_some()),
        ("file", d.moved.is_some()),
    ];
    (parts.into_iter().filter(|(_, changed)| *changed))
        .map(|(name, _)| name.to_string())
        .collect()
}

/// [`parts`] of the item `id` of `project` (an external one: `pid`), which is in both
/// versions of `v`; empty when only the way it is written changed. And whether another field
/// than `obsolete` changed.
pub(super) fn parts_changed(
    project: &crate::scan::Project,
    pid: Option<&str>,
    v: &Versions,
    id: &str,
) -> (Vec<String>, bool) {
    let (old, new) = (v.before.get(id), v.now.get(id));
    let (Some((a, _)), Some((b, _))) = (old, new) else {
        return (Vec::new(), false);
    };
    // The text by itself: only whether it differs, without the lines.
    let sel = Selection {
        only: &[Part::Fields, Part::Links],
        fields: &[],
    };
    let opts = Options::default();
    let mut d = compare(None, project, pid, v, (old, new), &sel, &opts);
    d.text_changed = diff::differ(&a.data, &b.data, &opts);
    let other = d.fields.iter().any(|f| f.name != "obsolete");
    (parts(&d), other)
}

/// The id of the item `reference` names among the items of the two versions: by id, by a
/// unique id prefix, or by its key.
fn find(ws: &Workspace, before: &ItemsById, now: &ItemsById, reference: &str) -> Option<String> {
    let project = ws.project();
    let wanted = canonical_id(reference);
    if before.contains_key(&wanted) || now.contains_key(&wanted) {
        return Some(wanted);
    }
    // Where items share an id, the beginning of it finds the one that has it.
    let start = reference.to_ascii_lowercase();
    let mut found: BTreeSet<&String> = BTreeSet::new();
    for (id, (it, _)) in before.iter().chain(now.iter()) {
        let prefix = reference.len() >= 4 && *id == it.id && id.starts_with(&start);
        if prefix || item_key(project, it).as_deref() == Some(reference) {
            found.insert(id);
        }
    }
    match found.len() {
        1 => found.into_iter().next().cloned(),
        _ => None,
    }
}

/// A field's value as written in the file, so that a diff shows what the author typed
/// (`10`, not the number `10.0` it stands for). A field written more than once gives its
/// values joined.
fn written(fields: &[RawFieldValue], name: &str) -> Option<String> {
    let values: Vec<&str> = fields
        .iter()
        .filter(|f| f.name == name)
        .map(|f| f.value.as_str())
        .collect();
    (!values.is_empty()).then(|| values.join(", "))
}

pub(super) fn unchanged(item: ItemSummary) -> ItemDiff {
    ItemDiff {
        item,
        change: ItemChange::Unchanged,
        became: None,
        moved: None,
        formatting_only: false,
        fields: Vec::new(),
        links: Vec::new(),
        text: None,
        text_changed: false,
        prose: None,
        stood_in: None,
        derived: None,
        in_query: None,
        because: None,
        options: Options::default(),
    }
}

/// The change of field `name`, of an item or a document whose fields `def` declares, from
/// `old` to `new`; `None` when it is none, or not asked for.
fn field_diff(
    def: Option<&crate::model::ItemType>,
    name: &str,
    (old, new): (Option<String>, Option<String>),
    sel: &Selection,
) -> Option<FieldDiff> {
    if old == new || !sel.wants_field(name) {
        return None;
    }
    let def = def.and_then(|d| d.field(name));
    let (mut added, mut removed) = (Vec::new(), Vec::new());
    if let Some(fd) = def.filter(|f| f.multiple) {
        // Each side whole, also a value that the model has no more.
        let list = |v: &Option<String>| fd.values_as_written(v.as_deref().unwrap_or(""));
        let (was, now) = (list(&old), list(&new));
        // The same values in another order or spacing: not a change.
        if was == now {
            return None;
        }
        added = now.iter().filter(|v| !was.contains(v)).cloned().collect();
        removed = was.iter().filter(|v| !now.contains(v)).cloned().collect();
    }
    Some(FieldDiff {
        name: name.to_string(),
        old,
        new,
        added,
        removed,
        markdown: def.is_some_and(|f| matches!(f.kind, crate::model::FieldKind::Markdown)),
    })
}

/// What changed from the fields `a` to `b`, as two versions of a document write them.
pub(super) fn doc_field_diffs(
    def: &crate::model::ItemType,
    a: &[RawFieldValue],
    b: &[RawFieldValue],
    sel: &Selection,
) -> Vec<FieldDiff> {
    let names: BTreeSet<&str> = a.iter().chain(b).map(|f| f.name.as_str()).collect();
    (names.into_iter())
        .filter_map(|n| field_diff(Some(def), n, (written(a, n), written(b, n)), sel))
        .collect()
}

type Versioned<'a> = Option<&'a (Item, std::rc::Rc<super::history::Scanned>)>;

/// Compare the two versions of an item; one of them may be missing. An item added where
/// its text stood as prose in its file's other version in `v`, or removed where it stays
/// as prose, is marked so and its text compared with that prose.
/// `project` is the opened project, or an external one whose id is `pid`; without `ends` the
/// links do not say which item they lead to.
fn compare(
    ends: Option<&Ends>,
    project: &crate::scan::Project,
    pid: Option<&str>,
    v: &Versions,
    (old, new): (Versioned, Versioned),
    sel: &Selection,
    opts: &Options,
) -> ItemDiff {
    let a = old.map(|(it, _)| it);
    let b = new.map(|(it, _)| it);
    // Only for an item in one version, of a Markdown file in both.
    let prose = match (a, b) {
        (None, Some(it)) => v.prose(&project.model, it, true),
        (Some(it), None) => v.prose(&project.model, it, false),
        _ => None,
    };
    let shown = b.or(a).expect("one version exists");
    let mut d = unchanged(ItemSummary {
        project: pid.map(str::to_string),
        ..ItemSummary::new(project, shown)
    });
    d.options = *opts;

    if sel.wants(Part::Fields) {
        let value = |it: Option<&Item>, name: &str| -> Option<String> {
            let it = it?;
            match name {
                "type" => Some(it.item_type.clone()),
                // Not obsolete is the same as never marked.
                "obsolete" => it.obsolete.then(|| "true".to_string()),
                _ => written(&it.raw_fields, name),
            }
        };
        let mut names: Vec<&str> = Vec::new();
        // The type is part of the heading; it is a change only between two versions.
        if a.is_some() && b.is_some() {
            names.push("type");
        }
        names.push("obsolete");
        let mut own: BTreeSet<&str> = BTreeSet::new();
        for it in [a, b].into_iter().flatten() {
            own.extend(
                it.raw_fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .filter(|n| !matches!(*n, "id" | "type" | "obsolete")),
            );
        }
        names.extend(own);
        let def = project.model.item_type(&shown.item_type);
        d.fields = (names.into_iter())
            .filter_map(|n| field_diff(def, n, (value(a, n), value(b, n)), sel))
            .collect();
    }

    if sel.wants(Part::Links) {
        let key = |l: &Link| {
            (
                l.link_type.clone(),
                canonical_id(&l.target),
                l.project.clone(),
            )
        };
        fn links(it: Option<&Item>) -> &[Link] {
            it.map(|it| it.links.as_slice()).unwrap_or_default()
        }
        let olds: BTreeSet<_> = links(a).iter().map(key).collect();
        let news: BTreeSet<_> = links(b).iter().map(key).collect();
        let mut seen = BTreeSet::new();
        let mut push = |l: &Link, change: LinkChange| {
            // A link written twice is one link.
            if !seen.insert((change as u8, key(l))) {
                return;
            }
            d.links.push(LinkDiff {
                change,
                link_type: l.link_type.clone(),
                target: l.target.clone(),
                project: l.project.clone(),
                item: ends.and_then(|e| e.end(l, change)),
            });
        };
        for l in links(a).iter().filter(|l| !news.contains(&key(l))) {
            push(l, LinkChange::Removed);
        }
        for l in links(b).iter().filter(|l| !olds.contains(&key(l))) {
            push(l, LinkChange::Added);
        }
        // Reviewed again: the link is in both, and the fingerprint written now is new.
        for l in links(b).iter().filter(|l| is_marked(l)) {
            let before = links(a).iter().find(|o| key(o) == key(l));
            if before.is_some_and(|o| o.reviewed != l.reviewed) {
                push(l, LinkChange::Reviewed);
            }
        }
        if let (Some(a), Some(b)) = (a, b) {
            for l in reviews_removed(a, b) {
                push(l, LinkChange::Unreviewed);
            }
        }
    }

    if sel.wants(Part::Text) {
        fn text(it: Option<&Item>) -> &str {
            it.map(|it| it.data.as_str()).unwrap_or_default()
        }
        let (mut o, mut n) = (text(a), text(b));
        match (prose, a) {
            (Some(p), None) => o = &p.text,
            (Some(p), Some(_)) => n = &p.text,
            _ => {}
        }
        // The same words as the prose, and no title added: the text did not change.
        let same = prose.is_some_and(|p| !p.prose.differs());
        if !same && diff::differ(o, n, opts) {
            d.text = Some(TextDiff {
                old: o.to_string(),
                new: n.to_string(),
                hunks: diff::hunks(o, n, opts),
            });
        }
    }

    d.prose = prose.map(|p| p.prose.clone());
    let (Some((a, av)), Some((b, bv))) = (old, new) else {
        d.change = if new.is_some() {
            ItemChange::Added
        } else {
            ItemChange::Removed
        };
        return d;
    };
    if a.file != b.file {
        d.moved = Some(Moved {
            from: a.file.clone(),
            to: b.file.clone(),
        });
    }
    let differs =
        d.moved.is_some() || !d.fields.is_empty() || !d.links.is_empty() || d.text.is_some();
    if differs {
        d.change = ItemChange::Modified;
    } else if sel.everything()
        && !opts.ignore_whitespace
        && !item_lines(av, a).eq(item_lines(bv, b))
    {
        d.change = ItemChange::Modified;
        d.formatting_only = true;
    }
    // Also where the fields were not asked for: it is listed for something else then.
    if d.change == ItemChange::Modified {
        d.became = Became::of(a, b);
    }
    d
}

#[cfg(test)]
mod tests;
