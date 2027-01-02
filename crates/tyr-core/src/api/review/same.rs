//! The suspect links whose targets have only the same small change (ADR 0057): what changed
//! in each target since its review, and the groups that are confirmed after one look.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use serde::Serialize;

use super::kept::AsOf;
use super::{Pending, ReviewArgs, written};
use crate::api::history::{Reviewed, ReviewedCache, reviewed_in, reviewed_version};
use crate::api::{Workspace, command_word, hashes_in_file, option_word, query_word};
use crate::graph::{ItemRef, World};
use crate::model::Model;
use crate::review::same::{Alone, Change, Past, SmallChange, Then, parts_changed, small, words};
use crate::review::{LinkReview, fingerprint_in};
use crate::shell::Word;
use crate::vcs::{Commit, Vcs};
use crate::{Result, bail, err};

/// Suspect links whose targets have only the same small change since they were reviewed: a
/// name of the model replaced by a new one, the key, the level of the headings, the line
/// breaks of paragraphs. Each is proven: with the change taken back, its target has the
/// fingerprint the link records.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewGroup {
    /// Names the group and all it holds: `group` marks these links, and none once a target or
    /// a link of it changed.
    pub group: String,
    /// The change, the same in each target; of a key, that it changed.
    pub changes: Vec<SmallChange>,
    /// The change in words: `priority: high → essential`.
    pub words: String,
    /// How many links it holds.
    pub links: usize,
    /// Every target, in the order of the project.
    pub targets: Vec<GroupTarget>,
    /// The command that marks its links reviewed.
    pub command: Word,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct GroupTarget {
    /// Its key, else its short id (`PROJECT:KEY` for one of another project).
    pub name: String,
    /// How many links of the group go to it.
    pub links: usize,
    /// The key it had when a link to it was reviewed, when that changed; several when its
    /// links were reviewed under different ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// Its project (none: this one) and id, as `ReviewLink::target` has them: for a front end
    /// that draws the links beside it.
    #[serde(skip)]
    #[schemars(skip)]
    pub item: (Option<String>, String),
}

impl ReviewGroup {
    /// `450 links to 150 items`, in the words every front end uses.
    pub fn counts(&self) -> String {
        format!(
            "{} to {}",
            counted(self.links, "link"),
            counted(self.targets.len(), "item")
        )
    }

    /// The question before its links are marked, in both UIs: `Mark 450 links to 150 items
    /// reviewed?`.
    pub fn asks(&self) -> String {
        format!("Mark {} reviewed?", self.counts())
    }

    /// What answers it: `mark 450 links reviewed`.
    pub fn marks(&self) -> String {
        format!("mark {} reviewed", counted(self.links, "link"))
    }

    /// What is said once they are left as they are.
    pub fn stays(&self) -> String {
        let stay = if self.links == 1 { "stays" } else { "stay" };
        let links = counted(self.links, "link");
        format!("{links} {stay} suspect: {}", self.words)
    }

    /// The change, told to whoever judges it, and that nothing else changed.
    pub fn explained(&self) -> String {
        let mut out: Vec<String> = (self.changes.iter()).map(SmallChange::explained).collect();
        out.push(match self.targets.len() {
            1 => "Nothing else that counts in a review changed in this item.".into(),
            n => format!("Nothing else that counts in a review changed in these {n} items."),
        });
        out.join(" ")
    }

    /// What is said once its links are marked.
    pub fn reviewed(&self) -> String {
        let only = match self.words.starts_with("only ") {
            true => "",
            false => ", nothing else",
        };
        format!("reviewed {}: {}{only}", self.counts(), self.words)
    }
}

/// `1 link`, `2 links`.
fn counted(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

/// How the refusal starts when no group has the id given ([`super::group_changed`]).
pub(super) const NO_GROUP: &str = "no group ";

/// The heading over the groups of a list, in every front end.
pub const ONLY_SMALL: &str = "Only a small change, the same in each";
/// The heading over the other links, when there are groups.
pub const ONE_BY_ONE: &str = "To judge one by one";

/// What changed in a link's target since its review.
pub(super) struct Judged {
    /// The commit of the version reviewed.
    pub(super) commit: Commit,
    /// The parts of the target that changed ([`parts_changed`]).
    pub(super) changed: Vec<String>,
    change: Change,
}

/// The project of a target and its history, asked about one target.
struct Asked<'a, 'v> {
    world: World<'a>,
    target: ItemRef,
    commit: &'a str,
    cache: &'a mut ReviewedCache<'v>,
}

impl Past for Asked<'_, '_> {
    fn then(&mut self) -> Result<Option<Rc<Model>>> {
        let m = self.world.member(self.target.project);
        let now = &m.expect("a target of a loaded project").project.model;
        self.cache.model_at(now, self.commit)
    }

    fn never(&mut self, words: &[&str], holds: &dyn Fn(&Model) -> bool) -> Result<bool> {
        let m = self.world.member(self.target.project);
        let now = &m.expect("a target of a loaded project").project.model;
        let none = !(self.cache.every_model(now)?.iter()).any(|m| holds(m));
        Ok(none && self.cache.all_read_but(words)?)
    }

    fn names_another(&self, key: &str) -> bool {
        let m = self.world.member(self.target.project);
        let m = m.expect("a target of a loaded project");
        m.graph
            .names_another(&m.project.items, key, self.target.item)
    }
}

/// For each link of `pending`, what changed in its target since the review; `None` where that
/// cannot be told: an unreviewed link, one whose reviewed version is not found, a target
/// without a history.
pub(super) fn judged(ws: &Workspace, pending: &[Pending]) -> Result<Vec<Option<Arc<Judged>>>> {
    // Where the walk for each reviewed version starts: the commit that wrote the
    // fingerprint, found once per link file for all its links.
    let written = written(ws, pending)?;
    // The history of each project with a suspect target, opened once.
    let mut opened: HashMap<usize, Option<Box<dyn Vcs>>> = HashMap::new();
    for p in pending.iter().filter(|p| p.state == LinkReview::Suspect) {
        if let Entry::Vacant(e) = opened.entry(p.target.project) {
            e.insert(reviewed_in(ws, p.target)?);
        }
    }
    // Each commit, each version of a target's file and each model is read once, for all
    // the targets of a project.
    let mut caches: HashMap<usize, ReviewedCache> = HashMap::new();
    let mut as_of: HashMap<usize, AsOf> = HashMap::new();
    // Each version once per target, fingerprint and start.
    type Lookup = (ItemRef, String, Option<String>);
    let mut found: HashMap<Lookup, Option<Arc<Judged>>> = HashMap::new();
    let mut out = Vec::with_capacity(pending.len());
    for p in pending {
        crate::stop::here();
        let item = ws.item(p.item);
        let recorded = match &item.links[p.link].reviewed {
            Some(r) if p.state == LinkReview::Suspect => r,
            _ => {
                out.push(None);
                continue;
            }
        };
        let start = written.get(&(item.file.clone(), recorded.clone())).cloned();
        let key = (p.target, recorded.clone(), start);
        if let Some(j) = found.get(&key) {
            out.push(j.clone());
            continue;
        }
        let project = p.target.project;
        let mut read = |vcs| {
            let cache = (caches.entry(project)).or_insert_with(|| ReviewedCache::new(vcs));
            reviewed_version(ws, p.target, recorded, key.2.as_deref(), cache)?
                .map(|v| judge(ws, p.target, recorded, v, cache))
                .transpose()
                .map(|j| j.map(Arc::new))
        };
        let j = match (opened.get(&project).and_then(|v| v.as_deref()), &ws.judged) {
            (Some(vcs), Some(kept)) => {
                let w = ws.snapshot().world();
                let m = w.member(project).expect("a target of a loaded project");
                let model = &m.project.model;
                let as_of = match as_of.entry(project) {
                    Entry::Occupied(e) => e.into_mut(),
                    Entry::Vacant(e) => e.insert(AsOf::now(vcs, model)?),
                };
                let it = w.item(p.target);
                let (id, file, start) = (it.id.clone(), it.file.clone(), key.2.clone());
                // What its references name is no part of its hash, and changes with the keys
                // of other items.
                let holds = format!("{} {:?}", it.hash(), it.ref_targets);
                let q = (id, file, holds, recorded.clone(), start);
                let known = (kept.judged(&model.root, as_of, &q)).filter(|j| {
                    j.as_ref()
                        .is_none_or(|j| key_stands(&w, p.target, &j.change))
                });
                match known {
                    Some(j) => j,
                    None => {
                        let j = read(vcs)?;
                        kept.keep_judged(&model.root, as_of, q, j.clone());
                        j
                    }
                }
            }
            (Some(vcs), None) => read(vcs)?,
            (None, _) => None,
        };
        found.insert(key, j.clone());
        out.push(j);
    }
    Ok(out)
}

/// Whether what `change` says of the old key of `target` still holds: whether it names
/// another item is up to the other items, not to the target or its history.
fn key_stands(w: &World, target: ItemRef, change: &Change) -> bool {
    let another = |key: &str| {
        let m = w.member(target.project);
        let m = m.expect("a target of a loaded project");
        m.graph.names_another(&m.project.items, key, target.item)
    };
    match change {
        Change::Small { was: Some(key), .. } => !another(key),
        Change::Alone(Alone::KeyOfAnother(key)) => another(key),
        _ => true,
    }
}

/// What changed in `target` since version `v`, whose fingerprint is `recorded`.
fn judge(
    ws: &Workspace,
    target: ItemRef,
    recorded: &str,
    v: Reviewed,
    cache: &mut ReviewedCache,
) -> Result<Judged> {
    let world = ws.snapshot().world();
    let m = (world.member(target.project)).expect("a target of a loaded project");
    let model = &m.project.model;
    let then = Then {
        item: &v.item,
        model: v.model.as_deref().unwrap_or(model),
        recorded,
    };
    let now = world.item(target);
    let changed = parts_changed(&then, model, now);
    let mut asked = Asked {
        world,
        target,
        commit: &v.commit.id,
        cache,
    };
    let change = small(&then, model, now, &mut asked)?;
    Ok(Judged {
        changed,
        change,
        commit: v.commit,
    })
}

/// The groups of `pending`, the largest first, each with its links as places in `pending`.
/// A target in a file with an open merge conflict is in none: its text has both sides in it.
pub(super) fn groups(
    ws: &Workspace,
    pending: &[Pending],
    judged: &[Option<Arc<Judged>>],
    args: &ReviewArgs,
) -> Vec<(ReviewGroup, Vec<usize>)> {
    let w = ws.snapshot().world();
    let mut by: BTreeMap<&[SmallChange], Vec<usize>> = BTreeMap::new();
    for (k, (p, j)) in pending.iter().zip(judged).enumerate() {
        if let Some(Change::Small { changes, .. }) = j.as_deref().map(|j| &j.change)
            && !p.conflict
            // What changed may be the copy's fault: `check` gives no command either.
            && !w.other_version(p.target.project)
            && told(&w, p.target)
            && told(&w, ItemRef::local(p.item))
        {
            by.entry(changes).or_default().push(k);
        }
    }
    let narrowed = narrowed(args);
    let tyr = tyr_here(ws);
    // Each target's fingerprint is calculated once.
    let mut prints: HashMap<ItemRef, String> = HashMap::new();
    let mut out: Vec<(ReviewGroup, Vec<usize>)> = Vec::new();
    for (changes, links) in by {
        let words = words(changes);
        let mut targets: BTreeMap<ItemRef, GroupTarget> = BTreeMap::new();
        let mut held: Vec<String> = Vec::with_capacity(links.len());
        for &k in &links {
            #[cfg(test)]
            crate::growth::step();
            let p = &pending[k];
            let was = match judged[k].as_deref().map(|j| &j.change) {
                Some(Change::Small { was, .. }) => was.clone(),
                _ => None,
            };
            let item = ws.item(p.item);
            let link = &item.links[p.link];
            let print = (prints.entry(p.target)).or_insert_with(|| fingerprint_in(&w, p.target));
            let parts = [
                &item.id,
                &link.link_type,
                w.ids[p.target.project].unwrap_or_default(),
                &w.item(p.target).id,
                link.reviewed.as_deref().unwrap_or_default(),
                print,
                was.as_deref().unwrap_or_default(),
            ];
            held.push(serde_json::to_string(&parts).unwrap_or_default());
            let t = targets.entry(p.target).or_insert_with(|| GroupTarget {
                name: target_name(&w, p.target),
                links: 0,
                was: Vec::new(),
                item: (
                    (w.ids[p.target.project].filter(|_| !p.target.is_local())).map(str::to_string),
                    w.item(p.target).id.clone(),
                ),
            });
            t.links += 1;
            if let Some(was) = was
                && !t.was.contains(&was)
            {
                t.was.push(was);
            }
        }
        // Whatever order the files have: another order is no other group.
        held.sort_unstable();
        held.push(words.clone());
        let mut group = crate::model::sha256_hex(held.join("\n").as_bytes());
        group.truncate(16);
        let group = ReviewGroup {
            command: crate::words!("{} review --group {}{}", tyr, group, narrowed),
            group,
            changes: changes.to_vec(),
            words,
            links: links.len(),
            targets: targets.into_values().collect(),
        };
        out.push((group, links));
    }
    out.sort_by(|(a, _), (b, _)| (b.links, &a.changes).cmp(&(a.links, &b.changes)));
    out
}

/// A target's name in its group: `K-7`, `PROJECT:K-7` for one of another project.
fn target_name(w: &World, t: ItemRef) -> String {
    let m = w.member(t.project).expect("a target of a loaded project");
    let name = crate::graph::unique_name(m.project, m.graph, w.item(t));
    match w.ids[t.project].filter(|_| !t.is_local()) {
        Some(p) => format!("{p}:{name}"),
        None => name,
    }
}

/// Whether an item is told from every other by its id: one without an id, or with the id of
/// another, cannot be confirmed as it was listed.
fn told(w: &World, r: ItemRef) -> bool {
    let m = w.member(r.project).expect("an item of a loaded project");
    let id = &m.project.items[r.item].id;
    let copied = |&c: &usize| m.project.items[c].id == *id;
    !id.is_empty() && !m.graph.copies.iter().any(copied)
}

/// `tyr`, with `--project ID` when another project opened this one: what a command that is
/// run where the user is starts with.
pub fn tyr_here(ws: &Workspace) -> Word {
    match ws.home_id() {
        Some(id) => crate::words!("tyr --project {id}"),
        None => Word::plain("tyr"),
    }
}

/// What narrows the list, as the command line writes it after `--group ID`: a narrowed
/// list has groups of its own.
fn narrowed(args: &ReviewArgs) -> Word {
    // Each with a space before it.
    let mut all = vec![Word::default()];
    all.extend(args.items.iter().map(|i| command_word(i)));
    for (flag, value) in [("--link", &args.link_type), ("--to", &args.to)] {
        if let Some(v) = value {
            all.push(option_word(flag, v));
        }
    }
    all.extend(args.query.iter().map(|q| query_word(q)));
    Word::all(&all)
}

/// The one of `groups` that is named `id`, for its links to be marked: refused when none is,
/// since one of its targets or links changed since it was listed, and when a file does not
/// hold what the group was worked out from.
pub(super) fn named(
    ws: &Workspace,
    pending: &[Pending],
    groups: Vec<(ReviewGroup, Vec<usize>)>,
    id: &str,
    args: &ReviewArgs,
) -> Result<(ReviewGroup, Vec<usize>)> {
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!(
            InvalidInput,
            "'{id}' names no group: its name is 16 hex digits, as `tyr review --list` gives it"
        );
    }
    let gone = || {
        err!(
            Conflict,
            "{}",
            crate::hint!(
                "{NO_GROUP}{id} any more: a requirement or a link in it changed since it was listed, or the list was narrowed in another way. List again: `{} review --list{}`",
                tyr_here(ws),
                narrowed(args)
            )
        )
    };
    let found = (groups.into_iter().find(|(g, _)| g.group == id)).ok_or_else(gone)?;
    // Another program's write that kept a file's time is not in the snapshot.
    let w = ws.snapshot().world();
    let mut files: HashMap<(usize, PathBuf), HashMap<String, String>> = HashMap::new();
    let mut as_read = |r: ItemRef| {
        let it = w.item(r);
        let m = w.member(r.project).expect("an item of a loaded project");
        let hashes = (files.entry((r.project, it.path.clone())))
            .or_insert_with(|| hashes_in_file(&m.project.model, &it.path));
        hashes.get(&it.id) == Some(&it.hash())
    };
    for &k in &found.1 {
        let p = &pending[k];
        if !as_read(p.target) || !as_read(ItemRef::local(p.item)) {
            return Err(gone());
        }
    }
    Ok(found)
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use super::super::{ReviewResult, pending, run};
    use super::*;
    use crate::api::Access;
    use crate::review::same::Alone::*;
    use crate::review::same::broken;
    use crate::vcs::testing::{file_url, git, has_git};

    /// The model as it was, and as it is: `high` is called `essential`, `uk` `gb`, `soon`
    /// `now`, the field `note` `remark` and the type `need` `demand`; `phase` counts only now,
    /// and `stage` had both its values for one commit between.
    pub(in crate::api::review) fn model(version: usize) -> String {
        let pick = |of: [&'static str; 3]| of[version];
        let (priority, urgency) = (
            pick(["high", "high", "essential"]),
            pick(["soon", "soon", "now"]),
        );
        let (market, note) = (pick(["uk", "uk", "gb"]), pick(["note", "note", "remark"]));
        let need = pick(["need", "need", "demand"]);
        let stage = pick(["early", "early, late", "late"]);
        let phase = pick([", suspect: false", ", suspect: false", ""]);
        format!(
            "vcs: git
files:
  - {{name: markdown, tags: hidden}}
items:
  - name: req
    fields: &fields
      - {{name: key, type: string, unique: true}}
      - {{name: priority, type: {{type: enum, values: [{priority}, should, must]}}}}
      - {{name: urgency, type: {{type: enum, values: [{urgency}, later]}}}}
      - {{name: stage, type: {{type: enum, values: [{stage}, last]}}}}
      - {{name: grade, type: {{type: enum, values: [B, C, D]}}}}
      - {{name: market, type: {{type: enum, values: [eu, {market}, us]}}, multiple: true}}
      - {{name: limit, type: int}}
      - {{name: owner, type: string}}
      - {{name: {note}, type: string}}
      - {{name: why, type: markdown}}
      - {{name: status, type: string, suspect: false}}
      - {{name: phase, type: string{phase}}}
  - name: {need}
    fields: *fields
  - name: info
    fields: *fields
  - name: test
links:
  - {{name: verifies, from: test, to: [req, {need}, info], review: true}}
"
        )
    }

    pub(in crate::api::review) fn id(n: usize) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    pub(in crate::api::review) fn item(n: usize, attrs: &str, text: &str) -> String {
        // The type and the key, unless the row gives them.
        let or = |name: &str, value: String| match attrs.contains(&format!("{name}=")) {
            true => String::new(),
            false => format!(" {name}=\"{value}\""),
        };
        let (ty, key) = (or("type", "req".into()), or("key", format!("R-{n}")));
        format!(
            "<tyr-item id=\"{}\"{ty}{key} {attrs}>\n\n{text}\n\n</tyr-item>\n\n",
            id(n)
        )
    }

    pub(in crate::api::review) fn test(n: usize, target: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"test\">\n\nTest {n}.\n\n<tyr-link type=\"verifies\" target=\"{target}\"/>\n\n</tyr-item>\n\n",
            id(1000 + n)
        )
    }

    pub(in crate::api::review) fn write(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
    }

    pub(in crate::api::review) fn commit(dir: &Path, name: &str) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", name]);
    }

    pub(in crate::api::review) fn open(dir: &Path) -> Workspace {
        Workspace::open(dir, Access::ReadWrite).unwrap()
    }

    fn review(dir: &Path, args: ReviewArgs) -> Result<ReviewResult> {
        run(&mut open(dir), &args)
    }

    fn listed(dir: &Path) -> ReviewResult {
        review(dir, ReviewArgs::default()).unwrap()
    }

    pub(in crate::api::review) fn all(dir: &Path) {
        let args = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        review(dir, args).unwrap();
    }

    fn group(dir: &Path, id: &str) -> Result<ReviewResult> {
        let args = ReviewArgs {
            group: Some(id.into()),
            ..Default::default()
        };
        review(dir, args)
    }

    /// What became of each target, by its number: the words of its small change, or why it is
    /// judged alone; `None` for one whose version was not found.
    fn verdicts(dir: &Path) -> HashMap<usize, Option<std::result::Result<String, Alone>>> {
        let ws = open(dir);
        let every: Vec<usize> = (0..ws.project().items.len()).collect();
        let (pending, _) = pending(&ws, &every, None, None, true);
        let judged = judged(&ws, &pending).unwrap();
        (pending.iter().zip(judged))
            .map(|(p, j)| {
                let target = ws.item_ref(p.target);
                let n = usize::from_str_radix(&target.id[..8], 16).unwrap();
                let change = j.map(|j| match &j.change {
                    Change::Small { changes, .. } => Ok(words(changes)),
                    Change::Alone(why) => Err(why.clone()),
                });
                (n, change)
            })
            .collect()
    }

    const TITLE: &str = "### Valve\n\nThe valve shall close within 5 s.";
    const HIGH: &str = "priority=\"high\"";
    const ESSENTIAL: &str = "priority=\"essential\"";

    /// A change of a target: its name, attributes and text then and now, and the verdict.
    type Row = (
        &'static str,
        (&'static str, &'static str),
        (&'static str, &'static str),
        std::result::Result<&'static str, Alone>,
    );

    fn rows() -> Vec<Row> {
        let field = |f: &str| Err(Field(f.into()));
        let known = |f: &str| Err(Known(f.into()));
        // The text alone changed.
        let text = |name, a, b, verdict| (name, ("", a), ("", b), verdict);
        // The attributes alone.
        let attrs = |name, a, b, verdict| (name, (a, TITLE), (b, TITLE), verdict);
        const P: &str = "One two three four.";
        vec![
            attrs(
                "a renamed value",
                HIGH,
                ESSENTIAL,
                Ok("priority: high → essential"),
            ),
            attrs(
                "with a status changed, which does not count",
                "priority=\"high\" status=\"draft\"",
                "priority=\"essential\" status=\"done\"",
                Ok("priority: high → essential"),
            ),
            attrs(
                "two values renamed",
                "priority=\"high\" urgency=\"soon\"",
                "priority=\"essential\" urgency=\"now\"",
                Ok("priority: high → essential; urgency: soon → now"),
            ),
            attrs("the key", "key=\"R-150\"", "key=\"R-V-150\"", Ok("key")),
            attrs(
                "the key and a value",
                "key=\"R-151\" priority=\"high\"",
                "key=\"R-V-151\" priority=\"essential\"",
                Ok("key; priority: high → essential"),
            ),
            attrs(
                "one of several values renamed",
                "market=\"eu, uk\"",
                "market=\"eu, gb\"",
                Ok("market: uk → gb"),
            ),
            attrs(
                "a field renamed",
                "note=\"x\"",
                "remark=\"x\"",
                Ok("field note → remark"),
            ),
            attrs(
                "a type renamed",
                "type=\"need\"",
                "type=\"demand\"",
                Ok("type need → demand"),
            ),
            text(
                "the heading's level",
                "### A\n\nText.\n\n#### B ##x\n\nMore.",
                "#### A\n\nText.\n\n##### B ##x\n\nMore.",
                Ok("heading level ### → ####"),
            ),
            text(
                "line breaks",
                P,
                "One two\nthree four.",
                Ok("only line breaks"),
            ),
            text(
                "line breaks taken out",
                "One\ntwo **three**\n(four).",
                "One two **three** (four).",
                Ok("only line breaks"),
            ),
            text(
                "the first line's indentation",
                P,
                "  One two\nthree four.",
                Ok("only line breaks"),
            ),
            text(
                "level and line breaks",
                "### A\n\nOne two three.",
                "## A\n\nOne two\nthree.",
                Ok("heading level ### → ##; line breaks"),
            ),
            // Values and fields.
            attrs(
                "a value that was there",
                "priority=\"should\"",
                "priority=\"must\"",
                known("must"),
            ),
            attrs("a grade", "grade=\"B\"", "grade=\"D\"", known("D")),
            attrs(
                "a value gone, into one that was there",
                HIGH,
                "priority=\"must\"",
                known("must"),
            ),
            attrs(
                "both there for one commit",
                "stage=\"early\"",
                "stage=\"late\"",
                known("late"),
            ),
            attrs(
                "a value and a grade",
                "priority=\"high\" grade=\"B\"",
                "priority=\"essential\" grade=\"C\"",
                known("C"),
            ),
            attrs(
                "a value added",
                "market=\"eu\"",
                "market=\"eu, us\"",
                field("market"),
            ),
            attrs(
                "a value removed",
                "market=\"eu, us\"",
                "market=\"eu\"",
                field("market"),
            ),
            attrs(
                "two of several values",
                "market=\"eu, uk\"",
                "market=\"gb, us\"",
                field("market"),
            ),
            attrs(
                "one of several into one there",
                "market=\"eu, uk\"",
                "market=\"eu, us\"",
                known("us"),
            ),
            attrs("a number", "limit=\"5\"", "limit=\"6\"", field("limit")),
            attrs("a string", "owner=\"a\"", "owner=\"b\"", field("owner")),
            attrs(
                "a string that is a value's name",
                "owner=\"high\"",
                "owner=\"essential\"",
                field("owner"),
            ),
            attrs("a field added", "", "grade=\"B\"", field("grade")),
            attrs("a field removed", "grade=\"B\"", "", field("grade")),
            attrs("a field blank", "grade=\"B\"", "grade=\"\"", field("grade")),
            attrs(
                "a field renamed, another value",
                "note=\"x\"",
                "remark=\"y\"",
                field("note"),
            ),
            attrs(
                "a value moved to another field",
                "owner=\"x\"",
                "remark=\"x\"",
                known("remark"),
            ),
            attrs(
                "another type that was there",
                "type=\"req\"",
                "type=\"info\"",
                Err(Type),
            ),
            attrs(
                "a type gone, into one that was there",
                "type=\"need\"",
                "type=\"info\"",
                known("info"),
            ),
            attrs(
                "a field that counts only now",
                "phase=\"1\"",
                "phase=\"2\"",
                field("phase"),
            ),
            (
                "a long field wrapped",
                (
                    "",
                    "<tyr-field name=\"why\">\nOne two.\n</tyr-field>\n\nText.",
                ),
                (
                    "",
                    "<tyr-field name=\"why\">\nOne\ntwo.\n</tyr-field>\n\nText.",
                ),
                field("why"),
            ),
            attrs(
                "a key another item has now",
                "key=\"R-OLD\"",
                "key=\"R-NEW\"",
                Err(KeyOfAnother("R-OLD".into())),
            ),
            (
                "the key and a word",
                ("key=\"R-152\"", "Close."),
                ("key=\"R-V-152\"", "Open."),
                Err(Text),
            ),
            // Words.
            text(
                "a number in the text",
                "Within 5 s.",
                "Within 6 s.",
                Err(Text),
            ),
            text(
                "a negation",
                "It shall not open.",
                "It shall open.",
                Err(Text),
            ),
            text(
                "letter case",
                "The pump stops.",
                "The Pump stops.",
                Err(Text),
            ),
            text(
                "the title",
                "### Pump stop\n\nX.",
                "### Pump halt\n\nX.",
                Err(Text),
            ),
            text(
                "the title and its level",
                "### Pump stop\n\nX.",
                "#### Pump halt\n\nX.",
                Err(Text),
            ),
            text(
                "levels moved differently",
                "## A\n\n### B",
                "### A\n\n### B",
                Err(Levels),
            ),
            text(
                "levels moved apart",
                "## A\n\n### B",
                "### A\n\n##### B",
                Err(Levels),
            ),
            text(
                "an underlined heading left behind",
                "### A\n\nB\n---\n\nC.",
                "#### A\n\nB\n---\n\nC.",
                Err(Levels),
            ),
            text("two spaces in a line", P, "One  two three four.", Err(Text)),
            text(
                "lines of a raw block",
                "<pre>\n\none two\nthree\n\n</pre>",
                "<pre>\n\none two three\n\n</pre>",
                Err(Text),
            ),
            text(
                "a level in a raw block",
                "<pre>\n\n# step\n\n</pre>",
                "<pre>\n\n## step\n\n</pre>",
                Err(Text),
            ),
            text(
                "a level under a tag",
                "<div>\n# step\n</div>",
                "<div>\n## step\n</div>",
                Err(Text),
            ),
            text(
                "a definition over two lines",
                "[a\nb]: /url \"title\"\nThe valve stays open.",
                "[a b]: /url \"title\" The valve stays open.",
                Err(Text),
            ),
            text(
                "letters in brackets",
                "(a) open (b) close",
                "(a) open\n(b) close",
                Err(Text),
            ),
            text(
                "numbers in brackets",
                "(1) open (2) close",
                "(1) open\n(2) close",
                Err(Text),
            ),
            text(
                "numbers of sections",
                "3.1 valve 3.2 pump",
                "3.1 valve\n3.2 pump",
                Err(Text),
            ),
            text(
                "numbers in circles",
                "① open ② close",
                "① open\n② close",
                Err(Text),
            ),
            text(
                "a no-break space",
                "Within 5 s.",
                "Within 5\u{a0}s.",
                Err(Text),
            ),
            text(
                "an HTML comment",
                P,
                "One two three four.\n\n<!-- x -->",
                Err(Text),
            ),
            text(
                "a word parted at its hyphen",
                "It is fail-safe now.",
                "It is fail-\nsafe now.",
                Err(Text),
            ),
            // Layout that can say something.
            text(
                "a break that makes a list",
                "Stop the pump - at once.",
                "Stop the pump\n- at once.",
                Err(Text),
            ),
            text(
                "a break that makes a number",
                "It was in 1986. A great year.",
                "It was in\n1986. A great year.",
                Err(Text),
            ),
            text(
                "a break that makes a letter",
                "Do one of a) this.",
                "Do one of\na) this.",
                Err(Text),
            ),
            text(
                "a break that makes a heading",
                "Use the # sign.",
                "Use the\n# sign.",
                Err(Text),
            ),
            text(
                "a break that makes a quote",
                "If a > b stop.",
                "If a\n> b stop.",
                Err(Text),
            ),
            text(
                "a break that makes a table",
                "a | b c | d",
                "a | b\nc | d",
                Err(Text),
            ),
            text(
                "a break that makes an underline",
                "One two --- three",
                "One two\n---\nthree",
                Err(Text),
            ),
            text(
                "a break that makes a tag",
                "One <div> two",
                "One\n<div> two",
                Err(Text),
            ),
            text(
                "a paragraph made two",
                "One two. Three.",
                "One two.\n\nThree.",
                Err(Text),
            ),
            text(
                "a paragraph made code",
                "One two.",
                "    One two.\n\nX",
                Err(Text),
            ),
            text(
                "a hard break",
                "One\\\ntwo three.",
                "One\\\ntwo\nthree.",
                Err(Text),
            ),
            text(
                "a list nested otherwise",
                "- a\n- b\n- c",
                "- a\n  - b\n- c",
                Err(Text),
            ),
            text("a list wrapped", "- a b\n- c", "- a\n  b\n- c", Err(Text)),
            text("a list's marks", "- a\n- b", "* a\n* b", Err(Text)),
            text("a list item less", "- a\n- b", "- a", Err(Text)),
            text("a quote wrapped", "> a b", "> a\n> b", Err(Text)),
            text(
                "code indented",
                "```\nif x:\n  y\n```",
                "```\nif x:\ny\n```",
                Err(Text),
            ),
            text("code wrapped", "```\na b\n```", "```\na\nb\n```", Err(Text)),
            text(
                "a table wrapped",
                "| a | b |\n|---|---|\n| 1 | 2 |",
                "| a | b |\n|---|---|\n| 1 |\n| 2 |",
                Err(Text),
            ),
            text(
                "a reference to another item",
                "As <tyr-ref target=\"000001f5-1111-4111-8111-111111111111\">A</tyr-ref> says.",
                "As <tyr-ref target=\"000001f6-1111-4111-8111-111111111111\">A</tyr-ref> says.",
                Err(References),
            ),
            text(
                "a reference's text, with a break",
                "As <tyr-ref target=\"000001f5-1111-4111-8111-111111111111\">A</tyr-ref> says so.",
                "As <tyr-ref target=\"000001f5-1111-4111-8111-111111111111\">B</tyr-ref>\nsays so.",
                Ok("only line breaks"),
            ),
        ]
    }

    /// The targets of `rows` reviewed in the first of three commits and changed in the third,
    /// the model with them; each row twice, the second time with a renamed value besides.
    fn changed(dir: &Path, rows: &[Row]) {
        git(dir, &["init", "-q"]);
        let with = |attrs: &str, more: &str| match attrs.contains("priority=") {
            true => attrs.to_string(),
            false => format!("{attrs} {more}"),
        };
        let others = item(501, "key=\"A-1\"", "One.") + &item(502, "key=\"A-2\"", "Two.");
        let (mut then, mut now, mut tests) = (others.clone(), others, String::new());
        now += &item(503, "key=\"R-OLD\"", "It took the key.");
        for (k, (_, a, b, _)) in rows.iter().enumerate() {
            let twin = |attrs: &str| attrs.replace("key=\"R-", "key=\"S-");
            then += &item(k, a.0, a.1);
            now += &item(k, b.0, b.1);
            then += &item(200 + k, &with(&twin(a.0), HIGH), a.1);
            now += &item(200 + k, &with(&twin(b.0), ESSENTIAL), b.1);
            tests += &(test(k, &id(k)) + &test(200 + k, &id(200 + k)));
        }
        // The key `S-OLD` is taken as `R-OLD` is.
        now += &item(504, "key=\"S-OLD\"", "It took the other key.");
        write(dir, "tyr-model.yaml", &model(0));
        write(dir, "r.md", &then);
        write(dir, "t.md", &tests);
        all(dir);
        commit(dir, "reviewed");
        write(dir, "tyr-model.yaml", &model(1));
        commit(dir, "both values");
        write(dir, "tyr-model.yaml", &model(2));
        write(dir, "r.md", &now);
        commit(dir, "changed");
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a01" type="unittest">
    /// A table of changes to a link's target since its review, each with the words of the group
    /// its link is in, or with why it is judged alone. Small are a value, a field or a type
    /// renamed in the model, the key, the level of all headings, line breaks of paragraphs, and
    /// several of these; not a value into one that was there (also for one commit between), nor
    /// any word, number, list, table, code, quote or reference, a field that counts only since,
    /// or a key that names another item now. Each change that is not small, made together with a
    /// renamed value, is not in that value's group either.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn small_changes() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let rows = rows();
        changed(t.path(), &rows);
        let found = verdicts(t.path());
        let mut wrong = Vec::new();
        for (k, (name, _, _, want)) in rows.iter().enumerate() {
            let want = want.clone().map(str::to_string);
            let have = found.get(&k).cloned().flatten();
            if have.as_ref() != Some(&want) {
                wrong.push(format!("{name}: {have:?}, the table says {want:?}"));
            }
            let twin = found.get(&(200 + k)).cloned().flatten();
            if want.is_err() && !matches!(twin, Some(Err(_))) {
                wrong.push(format!("{name}, with a renamed value: {twin:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // The groups hold what the table groups, and nothing else.
        let r = listed(t.path());
        let alone = |l: &crate::api::review::ReviewLink| l.group.is_none();
        for l in r.links.iter().filter(|l| alone(l)) {
            let n = usize::from_str_radix(&l.target.id[..8], 16).unwrap();
            assert!(matches!(found[&n], Some(Err(_))), "{l:?}");
        }
        let grouped: usize = r.groups.iter().map(|g| g.links).sum();
        assert_eq!(grouped, r.links.iter().filter(|l| !alone(l)).count());
        assert_eq!(r.groups[0].words, "priority: high → essential");
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a02" type="unittest">
    /// What the comparison of a target with its reviewed version overlooks does not pass: with a
    /// changed field left out of it on purpose, one that counted at the review and one that
    /// counts only since, the link is still in no group, since the fingerprints calculated with
    /// the renamed value taken back, and made, are not those recorded and of now. Without that
    /// proof both would be in the value's group.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_overlooked_is_grouped() {
        if !has_git() {
            return;
        }
        struct Whole;
        impl Drop for Whole {
            fn drop(&mut self) {
                broken::OVERLOOKED.with(|o| o.borrow_mut().clear());
                broken::UNPROVEN.with(|u| u.set(false));
            }
        }
        let _whole = Whole;
        let t = tempfile::tempdir().unwrap();
        let row = |name, a, b| (name, (a, TITLE), (b, TITLE), Err(NotProven));
        let rows: Vec<Row> = vec![
            row(
                "counted then",
                "priority=\"high\" owner=\"a\"",
                "priority=\"essential\" owner=\"b\"",
            ),
            row(
                "counts only now",
                "priority=\"high\" phase=\"1\"",
                "priority=\"essential\" phase=\"2\"",
            ),
        ];
        changed(t.path(), &rows);
        broken::OVERLOOKED.with(|o| o.replace(vec!["owner".into(), "phase".into()]));
        let found = verdicts(t.path());
        assert_eq!(found[&0], Some(Err(NotProven)));
        assert_eq!(found[&1], Some(Err(NotProven)));
        broken::UNPROVEN.with(|u| u.set(true));
        let found = verdicts(t.path());
        let value = || Some(Ok("priority: high → essential".to_string()));
        assert_eq!((&found[&0], &found[&1]), (&value(), &value()));
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a03" type="unittest">
    /// A link that still records a fingerprint of the older form, which did not count the item
    /// type, is grouped by a renamed value as others are, but not when the target's type
    /// changed too: the review saw another type.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_older_fingerprint_hides_no_type() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        git(dir, &["init", "-q"]);
        write(dir, "tyr-model.yaml", &model(0));
        let then = item(1, HIGH, TITLE) + &item(2, HIGH, TITLE);
        write(dir, "r.md", &then);
        write(dir, "t.md", &(test(1, &id(1)) + &test(2, &id(2))));
        all(dir);
        let ws = open(dir);
        let mut tests = std::fs::read_to_string(dir.join("t.md")).unwrap();
        for n in [1, 2] {
            let it = ws.item(ws.resolve(&id(n)).unwrap());
            let model = &ws.project().model;
            let now = crate::review::fingerprint(model, it);
            tests = tests.replace(&now, &crate::review::older_fingerprint(model, it));
        }
        assert!(!tests.contains("v2:"), "{tests}");
        write(dir, "t.md", &tests);
        commit(dir, "reviewed");
        write(dir, "tyr-model.yaml", &model(2));
        let other = format!("type=\"info\" {ESSENTIAL}");
        write(
            dir,
            "r.md",
            &(item(1, ESSENTIAL, TITLE) + &item(2, &other, TITLE)),
        );
        let found = verdicts(dir);
        assert_eq!(found[&1], Some(Ok("priority: high → essential".into())));
        assert_eq!(found[&2], Some(Err(Type)));
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a04" type="unittest">
    /// Only what was listed is confirmed: after a word of a target of the group changed, after a
    /// link was added to it or one of it reviewed, `group` with the id listed fails with a
    /// conflict that names the list, and no file changes; so it does when a target's file
    /// changed behind a snapshot. After a change of a status it marks the group's links, all of
    /// them and no other. An id of a narrowed list is none of the whole list, and the command
    /// listed repeats what narrowed it.
    /// <tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_group_is_confirmed_as_listed() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        git(dir, &["init", "-q"]);
        write(dir, "tyr-model.yaml", &model(0));
        let items = |f: &dyn Fn(usize) -> (String, &'static str)| -> String {
            (0..4)
                .map(f)
                .enumerate()
                .map(|(n, (a, t))| item(n, &a, t))
                .collect()
        };
        write(dir, "r.md", &items(&|_| (HIGH.into(), TITLE)));
        write(
            dir,
            "t.md",
            &(test(0, &id(0)) + &test(1, &id(1)) + &test(2, &id(2))),
        );
        write(dir, "u.md", &(test(3, &id(3)) + &test(4, &id(0))));
        all(dir);
        commit(dir, "reviewed");
        write(dir, "tyr-model.yaml", &model(2));
        let now = |n: usize| match n {
            3 => (ESSENTIAL.to_string(), "Another text."),
            _ => (ESSENTIAL.to_string(), TITLE),
        };
        let renamed = items(&now);
        write(dir, "r.md", &renamed);

        let r = listed(dir);
        let [g] = r.groups.as_slice() else {
            panic!("{:?}", r.groups)
        };
        assert_eq!(g.counts(), "4 links to 3 items");
        let names: Vec<_> = g
            .targets
            .iter()
            .map(|t| (t.name.as_str(), t.links))
            .collect();
        assert_eq!(names, [("R-0", 2), ("R-1", 1), ("R-2", 1)]);
        assert_eq!(g.command, format!("tyr review --group {}", g.group));
        let changed: Vec<_> = (r.links.iter())
            .map(|l| (l.changed.join(" "), l.group.is_some()))
            .collect();
        let value = || ("priority".to_string(), true);
        let word = ("text priority".to_string(), false);
        assert_eq!(changed, [value(), value(), value(), word, value()]);
        let shown = g.group.clone();
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let (t_md, u_md) = (read("t.md"), read("u.md"));

        // Refused, with nothing written.
        let refused = |why: &str| {
            let before = (read("t.md"), read("u.md"));
            let e = group(dir, &shown).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Conflict, "{why}: {e}");
            assert!(e.message.contains("List again: `tyr review --list`"), "{e}");
            assert_eq!((read("t.md"), read("u.md")), before, "{why}");
        };
        write(dir, "r.md", &renamed.replacen("5 s", "50 s", 1));
        refused("a word of a target");
        write(dir, "r.md", &renamed);
        // A link to the version reviewed, added to another item.
        let link = u_md.lines().find(|l| l.contains(&id(0))).unwrap();
        write(
            dir,
            "u.md",
            &u_md.replacen("Test 3.\n", &format!("Test 3.\n\n{link}\n"), 1),
        );
        refused("a link added");
        write(dir, "u.md", &u_md);
        let one = ReviewArgs {
            items: vec![id(1001)],
            ..Default::default()
        };
        review(dir, one).unwrap();
        refused("a link reviewed");
        write(dir, "t.md", &t_md);

        // Behind the snapshot of a server.
        let mut ws = open(dir);
        write(dir, "r.md", &renamed.replacen("5 s", "50 s", 1));
        let args = ReviewArgs {
            group: Some(shown.clone()),
            ..Default::default()
        };
        assert_eq!(
            run(&mut ws, &args).unwrap_err().kind,
            crate::ErrorKind::Conflict
        );
        assert_eq!((read("t.md"), read("u.md")), (t_md.clone(), u_md.clone()));

        // A narrowed list has groups of its own.
        write(dir, "r.md", &renamed);
        let narrow = |group: Option<String>| ReviewArgs {
            items: vec!["t.md".into()],
            list: group.is_none(),
            query: Some("type == \"test\"".into()),
            group,
            ..Default::default()
        };
        let there = review(dir, narrow(None)).unwrap();
        let of_file = there.groups[0].clone();
        assert!(of_file.group != shown && of_file.links == 3, "{of_file:?}");
        let ends = crate::shell::command_here(&format!(
            "{} t.md --query 'type == \"test\"'",
            of_file.group
        ));
        assert!(of_file.command.or_why().ends_with(&ends), "{of_file:?}");
        assert_eq!(
            group(dir, &of_file.group).unwrap_err().kind,
            crate::ErrorKind::Conflict
        );
        let e = review(dir, narrow(Some(shown.clone()))).unwrap_err();
        assert!(e.message.contains("--list t.md --query"), "{e}");
        assert_eq!((read("t.md"), read("u.md")), (t_md.clone(), u_md));

        // Nothing is written when one of the files cannot be.
        let lock = |on: bool| {
            let path = dir.join("u.md");
            let mut p = std::fs::metadata(&path).unwrap().permissions();
            p.set_readonly(on);
            std::fs::set_permissions(&path, p).unwrap();
        };
        lock(true);
        let e = group(dir, &shown).unwrap_err();
        lock(false);
        assert!(e.message.contains("u.md"), "{e}");
        assert_eq!(read("t.md"), t_md);

        // A status is not part of the review.
        let status = renamed.replacen(ESSENTIAL, "priority=\"essential\" status=\"done\"", 1);
        write(dir, "r.md", &status);
        let r = group(dir, &shown).unwrap();
        assert!(
            r.reviewed && r.links.len() == 4 && r.skipped.is_empty(),
            "{r:?}"
        );
        assert!(r.links.iter().all(|l| l.state == "reviewed"), "{r:?}");
        let left = listed(dir);
        assert!(left.groups.is_empty(), "{:?}", left.groups);
        let left: Vec<_> = left.links.iter().map(|l| l.target.key.as_deref()).collect();
        assert_eq!(left, [Some("R-3")]);
        let ids = ["5b1e", "5b1e09c2a7d4f31g", ""];
        for bad in ids {
            assert_eq!(
                group(dir, bad).unwrap_err().kind,
                crate::ErrorKind::InvalidInput
            );
        }
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a05" type="unittest">
    /// Targets of another project are judged by its own models, then and now, and are in one
    /// group with those of this one that changed the same way, named with their project. A
    /// value of a definition taken from another project of the repository is renamed as one of
    /// the model's own; not when that project had both values in a commit between that left
    /// this model as it is, nor when it is outside the repository, where its old values are not
    /// known. A target in a file with an open merge conflict is in no group.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// <tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"></tyr-link>
    /// </tyr-item>
    #[test]
    fn groups_across_projects() {
        if !has_git() {
            return;
        }
        // The platform's own items; `between`: the values of a commit in the middle.
        let run_in = |between: Option<&str>, outside: bool, conflict: bool| {
            let t = tempfile::tempdir().unwrap();
            let top = t.path();
            let (app, up) = (top.join("app"), top.join("up"));
            std::fs::create_dir_all(&app).unwrap();
            std::fs::create_dir_all(&up).unwrap();
            let platform = |values: &str| {
                let text = format!(
                    "id: x/up\nvcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nfield_types:\n  - {{name: priority, type: enum, values: [{values}, low]}}\nitems:\n  - name: need\n    fields:\n      - {{name: key, type: string, unique: true}}\n      - {{name: priority, type: priority}}\n"
                );
                write(&up, "tyr-model.yaml", &text);
            };
            let own = "id: x/app\nvcs: git\nexternals:\n  - {id: x/up, path: ../up, uses: {field_types: [priority]}}\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: priority, type: priority}\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: [req, 'x/up:need'], review: true}\n";
            write(&app, "tyr-model.yaml", own);
            let need = |attrs: &str| {
                let text = item(7, &format!("type=\"need\" key=\"N-7\" {attrs}"), "Need.");
                write(&up, "n.md", &text);
            };
            let there = test(2, &id(7)).replace("target=", "project=\"x/up\" target=");
            write(&app, "t.md", &(test(1, &id(1)) + &there));
            platform("high");
            need(HIGH);
            write(&app, "r.md", &item(1, HIGH, TITLE));
            let commit_all = |name: &str| match outside {
                true => (commit(&app, name), commit(&up, name)),
                false => (commit(top, name), ()),
            };
            match outside {
                true => (git(&app, &["init", "-q"]), git(&up, &["init", "-q"])),
                false => (git(top, &["init", "-q"]), String::new()),
            };
            all(&app);
            commit_all("reviewed");
            if let Some(values) = between {
                platform(values);
                commit(top, "between");
            }
            platform("essential");
            need(ESSENTIAL);
            let mut now = item(1, ESSENTIAL, TITLE);
            if conflict {
                now += "<<<<<<< HEAD\nOne.\n=======\nTwo.\n>>>>>>> other\n";
            }
            write(&app, "r.md", &now);
            let r = listed(&app);
            assert_eq!(r.links.len(), 2, "{r:?}");
            let names = |g: &ReviewGroup| {
                let names: Vec<_> = g.targets.iter().map(|t| t.name.clone()).collect();
                format!("{}: {}", g.words, names.join(", "))
            };
            let groups: Vec<String> = r.groups.iter().map(names).collect();
            if let [g] = r.groups.as_slice() {
                // A UI finds a link's target in the group by these.
                for l in r.links.iter().filter(|l| l.group.is_some()) {
                    let item = (l.target.project.clone(), l.target.id.clone());
                    assert!(
                        g.targets.iter().any(|t| t.item == item),
                        "{item:?} in {g:?}"
                    );
                }
                let marked = group(&app, &g.group).unwrap();
                assert_eq!(marked.links.len(), g.links);
                assert_eq!(listed(&app).links.len(), 2 - g.links);
            }
            groups
        };
        let both = "priority: high → essential: R-1, x/up:N-7";
        assert_eq!(run_in(None, false, false), [both]);
        assert_eq!(run_in(Some("high, urgent"), false, false), [both]);
        assert!(run_in(Some("high, essential"), false, false).is_empty());
        // Of the project outside, its own items are still judged by its own history.
        let there = "priority: high → essential: x/up:N-7";
        assert_eq!(run_in(None, true, false), [there]);
        assert_eq!(run_in(None, false, true), [there]);
    }

    /// A project with one reviewed link, whose target has the attributes `was`, taken through
    /// the commits `steps`: what each does, then all is committed. The words of its groups.
    fn after(first: &str, was: &str, steps: &[&dyn Fn(&Path)]) -> Vec<String> {
        let t = tempfile::tempdir().unwrap();
        let top = t.path();
        let dir = top.join("p");
        std::fs::create_dir_all(&dir).unwrap();
        git(top, &["init", "-q"]);
        write(&dir, "tyr-model.yaml", first);
        write(&dir, "r.md", &item(1, was, TITLE));
        write(&dir, "t.md", &test(1, &id(1)));
        all(&dir);
        commit(top, "reviewed");
        for step in steps {
            step(&dir);
            commit(top, "step");
        }
        let at = match dir.is_dir() {
            true => dir,
            false => top.join("q"),
        };
        let r = listed(&at);
        assert_eq!(r.links.len(), 1, "{r:?}");
        r.groups.into_iter().map(|g| g.words).collect()
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a10" type="unittest">
    /// A name counts as renamed only when there was nothing to choose: one value, type or field
    /// for one. Not when one was split in two or two made one, in one commit or for one between;
    /// when both names were there while the field or type around them had another name, in a
    /// commit whose model does not load, or before the project's directory was moved; nor in a
    /// clone whose history is cut off.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_name_is_renamed_only_without_a_choice() {
        if !has_git() {
            return;
        }
        let typed = |ty: &str, field: &str, values: &str| {
            format!(
                "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: {ty}\n    fields:\n      - {{name: key, type: string, unique: true}}\n      - {{name: {field}, type: {{type: enum, values: [{values}]}}}}\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: {ty}, review: true}}\n"
            )
        };
        let of = |values: &str| typed("req", "priority", values);
        let set = |model: String, attrs: &'static str| {
            move |d: &Path| {
                write(d, "tyr-model.yaml", &model);
                write(d, "r.md", &item(1, attrs, TITLE));
            }
        };
        let end = set(of("essential, low"), ESSENTIAL);
        let first = of("high, low");
        let none: Vec<String> = Vec::new();
        assert_eq!(after(&first, HIGH, &[&end]), ["priority: high → essential"]);
        // Another value came or went in the commits between, before the new one was there.
        let more = set(of("high, low, odd"), HIGH);
        assert_eq!(
            after(&first, HIGH, &[&more, &end]),
            ["priority: high → essential"]
        );
        let split = set(of("essential, minor, low"), ESSENTIAL);
        assert_eq!(after(&first, HIGH, &[&split]), none, "split");
        assert_eq!(after(&first, HIGH, &[&split, &end]), none, "split between");
        assert_eq!(
            after(&of("high, top, low"), HIGH, &[&end]),
            none,
            "made one"
        );
        let swapped = set(of("essential, minor"), "priority=\"minor\"");
        assert_eq!(after(&first, HIGH, &[&swapped]), none, "two at once");
        let both = "high, essential, low";
        let field = set(typed("req", "rank", both), "rank=\"high\"");
        assert_eq!(
            after(&first, HIGH, &[&field, &end]),
            none,
            "the field's name"
        );
        let ty = set(
            typed("need", "priority", both),
            "type=\"need\" priority=\"high\"",
        );
        assert_eq!(after(&first, HIGH, &[&ty, &end]), none, "the type's name");
        let broken = set(of(both) + "no_such_key: 1\n", HIGH);
        assert_eq!(after(&first, HIGH, &[&broken, &end]), none, "does not load");
        let gone = |d: &Path| std::fs::rename(d, d.with_file_name("q")).unwrap();
        let there = |d: &Path| end(&d.with_file_name("q"));
        assert_eq!(
            after(&first, HIGH, &[&gone, &there]),
            ["priority: high → essential"]
        );
        let (two, back) = (set(of(both), HIGH), set(first.clone(), HIGH));
        assert_eq!(
            after(&first, HIGH, &[&two, &back, &gone, &there]),
            none,
            "moved"
        );

        // A clone that lacks the commit with both.
        let t = tempfile::tempdir().unwrap();
        let (dir, clone) = (t.path().join("p"), t.path().join("c"));
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        write(&dir, "t.md", &test(1, &id(1)));
        back(&dir);
        all(&dir);
        for step in [&back, &two, &back, &end] {
            step(&dir);
            git(&dir, &["add", "-A"]);
            git(&dir, &["commit", "-qm", "step", "--allow-empty"]);
        }
        let from = file_url(&dir);
        git(t.path(), &["clone", "-q", "--depth", "2", &from, "c"]);
        let r = listed(&clone);
        assert!(r.links[0].reviewed_version.is_some(), "{r:?}");
        assert!(r.groups.is_empty(), "{:?}", r.groups);
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a11" type="unittest">
    /// A target whose links were reviewed under two keys is listed with both. A link of an item
    /// without an id, or to an id that two items have, is in no group: it could not be
    /// confirmed as it was listed.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_group_names_every_old_key() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        git(dir, &["init", "-q"]);
        write(dir, "tyr-model.yaml", &model(0));
        write(dir, "t.md", &test(1, &id(1)));
        write(dir, "r.md", &item(1, "key=\"R-1a\"", TITLE));
        all(dir);
        commit(dir, "first");
        write(dir, "r.md", &item(1, "key=\"R-1b\"", TITLE));
        write(dir, "u.md", &test(2, &id(1)));
        let second = ReviewArgs {
            items: vec!["u.md".into()],
            ..Default::default()
        };
        review(dir, second).unwrap();
        commit(dir, "second");
        write(dir, "r.md", &item(1, "key=\"R-1c\"", TITLE));
        let r = listed(dir);
        assert_eq!(r.groups[0].targets[0].was, ["R-1a", "R-1b"], "{r:?}");
        assert_eq!(r.groups[0].links, 2);
        let named = std::fs::read_to_string(dir.join("u.md")).unwrap();
        write(
            dir,
            "u.md",
            &named.replace(&format!("id=\"{}\" ", id(1002)), ""),
        );
        let r = listed(dir);
        assert_eq!((r.links.len(), r.groups[0].links), (2, 1), "{r:?}");
        write(dir, "s.md", &item(1, "key=\"R-1d\"", TITLE));
        assert!(listed(dir).groups.is_empty());
    }

    /// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a06" type="unittest">
    /// Grouping reads no more for many targets than for a few: as many programs of the version
    /// control run, and as many models are read, for 160 suspect links as for 10, in as many
    /// commits; and its own work grows as the links do.
    /// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn grouping_reads_each_model_once() {
        if !has_git() {
            return;
        }
        let made = |n: usize| {
            let t = tempfile::tempdir().unwrap();
            let dir = t.path();
            git(dir, &["init", "-q"]);
            let items = |attrs: &str, key: &str| -> String {
                (0..n)
                    .map(|k| item(k, &format!("{attrs} key=\"{key}-{k}\""), TITLE))
                    .collect()
            };
            write(dir, "tyr-model.yaml", &model(0));
            write(dir, "r.md", &items(HIGH, "R"));
            write(
                dir,
                "t.md",
                &(0..n).map(|k| test(k, &id(k))).collect::<String>(),
            );
            all(dir);
            commit(dir, "reviewed");
            write(dir, "tyr-model.yaml", &model(2));
            write(dir, "r.md", &items(ESSENTIAL, "Q"));
            commit(dir, "renamed");
            (t, n)
        };
        let read = |(t, n): &(tempfile::TempDir, usize)| {
            let _ = (
                crate::vcs::take_runs(),
                super::super::super::history::take_models(),
            );
            let r = listed(t.path());
            assert_eq!(r.groups[0].links, *n);
            let models = super::super::super::history::take_models().len();
            (crate::vcs::take_runs().len(), models)
        };
        let (few, many) = (made(10), made(160));
        let (a, b) = (read(&few), read(&many));
        assert_eq!(a, b);
        assert_eq!(b.1, 1, "one model beside today's");
        let grown = crate::growth::growth(
            10,
            || drop(listed(few.0.path())),
            || drop(listed(many.0.path())),
        );
        assert!(grown.ratio() < crate::growth::LIMIT, "{grown}");
    }

    /// <tyr-item id="2f81bd5c-8df7-4aca-8614-5ea60b9ac1fa" type="unittest">
    /// A front end that keeps running lists the links again, also after it marked one, without
    /// a look into the history of the others, and with the same answer as one just started: after a
    /// target changed, after another item took the old key of one, after the model changed, and
    /// after a commit in which a value has both its names.
    /// <tyr-link type="verifies" target="f40dffaf-c18f-4021-aaa4-b57feb12c263"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_was_found_is_kept_while_it_holds() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        git(dir, &["init", "-q"]);
        let items = |attrs: &str, key: &str, text: &str| -> String {
            (0..6)
                .map(|k| item(k, &format!("{attrs} key=\"{key}-{k}\""), text))
                .collect()
        };
        write(dir, "tyr-model.yaml", &model(0));
        write(dir, "r.md", &items(HIGH, "R", TITLE));
        write(
            dir,
            "t.md",
            &(0..6).map(|k| test(k, &id(k))).collect::<String>(),
        );
        all(dir);
        commit(dir, "reviewed");
        write(dir, "tyr-model.yaml", &model(2));
        write(dir, "r.md", &items(ESSENTIAL, "Q", TITLE));

        let mut ws = open(dir).watched();
        let mut list = |scan: bool| {
            if scan {
                ws.refresh().unwrap();
            }
            let _ = crate::vcs::take_runs();
            let kept = run(&mut ws, &ReviewArgs::default()).unwrap();
            let runs = crate::vcs::take_runs().len();
            let new = listed(dir);
            let said = |r: &ReviewResult| serde_json::to_string(&(&r.links, &r.groups)).unwrap();
            assert_eq!(said(&kept), said(&new));
            (
                runs,
                kept.groups.iter().map(|g| g.links).collect::<Vec<_>>(),
            )
        };
        let (first, groups) = list(false);
        assert_eq!(groups, [6]);
        let (again, _) = list(false);
        assert!(again < first && again <= 6, "{again} of {first} runs");
        // One link is marked.
        let args = ReviewArgs {
            items: vec![id(1000)],
            ..Default::default()
        };
        review(dir, args).unwrap();
        let (marked, groups) = list(true);
        assert_eq!((marked, groups), (again, vec![5]));

        // A word of one target, and the old key of another.
        let now = items(ESSENTIAL, "Q", TITLE);
        write(dir, "r.md", &now.replacen("within 5 s", "within 6 s", 2));
        assert_eq!(list(true).1, [4]);
        write(dir, "s.md", &item(9, "key=\"R-3\"", TITLE));
        assert_eq!(list(true).1, [3]);
        // A model that had both values.
        let both = model(2).replace("[essential, should", "[high, essential, should");
        write(dir, "tyr-model.yaml", &both);
        assert!(list(true).1.is_empty());
        commit(dir, "both");
        write(dir, "tyr-model.yaml", &model(2));
        assert!(list(true).1.is_empty());
    }

    /// <tyr-item id="65082902-65be-47f4-bc63-e8da8617f67a" type="unittest">
    /// What the list can be narrowed to are the types, folders and documents the links that wait
    /// are written in, each with their number, but none that holds them all; the query of each
    /// lists as many links, also for a name with a quote in it.
    /// <tyr-link type="verifies" target="44870a72-f64a-4d6e-820b-4160811d6777"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_choice_lists_what_it_counts() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        write(dir, "tyr-model.yaml", &model(0).replace("vcs: git\n", ""));
        write(dir, "r.md", &item(0, "", TITLE));
        std::fs::create_dir_all(dir.join("tests/it's")).unwrap();
        write(dir, "tests/a.md", &(test(0, &id(0)) + &test(1, &id(0))));
        write(dir, "tests/it's/b.md", &test(2, &id(0)));
        let mut ws = open(dir);
        let choices = super::super::narrow::choices(&ws, &crate::api::scope::Scope::default());
        let said: Vec<_> = (choices.iter())
            .map(|c| (c.by.word(), c.words(), c.links))
            .collect();
        assert_eq!(
            said,
            [
                ("Folder", "in tests/it's/".to_string(), 1),
                ("Document", "in tests/a.md".to_string(), 2),
                ("Document", "in tests/it's/b.md".to_string(), 1),
            ]
        );
        for c in choices {
            let args = ReviewArgs {
                query: Some(c.query),
                ..Default::default()
            };
            assert_eq!(run(&mut ws, &args).unwrap().links.len(), c.links);
        }
    }

    /// <tyr-item id="389c7357-ea4d-4be7-b6d3-0706ca93d47f" type="unittest">
    /// What was kept of a target is not used once a reference in it, written by key, names
    /// another item, though no byte of the target changed, nor once more of a shallow clone's
    /// history was fetched.
    /// <tyr-link type="verifies" target="f40dffaf-c18f-4021-aaa4-b57feb12c263"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_was_found_is_asked_again() {
        if !has_git() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("p");
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        let see = |target: &str| format!("{TITLE}\n\nSee <tyr-ref target=\"{target}\"/>.");
        let named = |a: &str, b: &str| {
            let one = |n: usize, key: &str| item(n, &format!("key=\"{key}\""), TITLE);
            one(20, a) + &one(21, b)
        };
        write(&dir, "tyr-model.yaml", &model(0));
        write(&dir, "r.md", &item(1, HIGH, &see(&id(20))));
        write(&dir, "n.md", &named("R-20", "R-21"));
        write(&dir, "t.md", &test(1, &id(1)));
        all(&dir);
        commit(&dir, "reviewed");
        write(&dir, "tyr-model.yaml", &model(2));
        write(&dir, "r.md", &item(1, ESSENTIAL, &see("R-20")));
        let mut ws = open(&dir).watched();
        let groups = |ws: &mut Workspace| run(ws, &ReviewArgs::default()).unwrap().groups.len();
        assert_eq!(groups(&mut ws), 1);
        write(&dir, "n.md", &named("R-22", "R-20"));
        ws.refresh().unwrap();
        assert_eq!((groups(&mut ws), listed(&dir).groups.len()), (0, 0));

        for name in ["second", "third"] {
            git(&dir, &["commit", "-qm", name, "--allow-empty"]);
        }
        write(&dir, "r.md", &item(1, ESSENTIAL, TITLE));
        commit(&dir, "changed");
        let from = file_url(&dir);
        git(t.path(), &["clone", "-q", "--depth", "1", &from, "c"]);
        let clone = t.path().join("c");
        let mut ws = open(&clone).watched();
        let mut found = || {
            let r = run(&mut ws, &ReviewArgs::default()).unwrap();
            r.links[0].reviewed_version.is_some()
        };
        assert!(!found());
        git(&clone, &["fetch", "-q", "--depth", "4"]);
        git(&clone, &["rev-parse", "HEAD~3"]);
        assert!(found());
    }
}
