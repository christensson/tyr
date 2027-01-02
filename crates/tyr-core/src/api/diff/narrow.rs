//! `tyr diff --query`: the changed items that a query finds in the old version or in the
//! new one, and those it finds in one of them only, though they did not change themselves
//! (ADR 0066).
//!
//! Each version is read whole ([`version::at`]) and asked as `tyr list --query` asks a
//! checkout of it. What the query, `only` and `fields` leave out is counted, and what could
//! not be asked is said in [`Narrowed::incomplete`]: it is never "nothing changed", nor does
//! it bring an item in or out.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use super::*;
use crate::api::history::document::{self, field_words};
use crate::api::{Snapshot, version};
use crate::graph::ItemRef;
use crate::query::{FUNCTIONS, Query};
use crate::scan::Project;
use crate::users::{Listed, looked_into};

/// What a query left of a diff: how many items it finds, and all that is not listed.
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct Narrowed {
    pub query: String,
    pub found: Found,
    pub left_out: NotShown,
    /// What could not be asked or compared, and why: the items listed may not be all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incomplete: Vec<String>,
}

/// How many items the query finds in each version; missing where it could not be asked.
/// Projects not compared count in neither.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Found {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<usize>,
    /// From one to the other; missing where that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<FoundChange>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FoundChange {
    /// Found in the new version only; `new` of them are in that version only.
    pub more: usize,
    pub new: usize,
    /// Found in the old version only; `removed` of them are in that version only.
    pub fewer: usize,
    pub removed: usize,
}

/// What changed and is not listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NotShown {
    /// Changed items and documents that the query does not find, by type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, usize>,
    /// Changed items of which it is not known whether it finds them, by type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_asked: BTreeMap<String, usize>,
    /// Items it finds that changed only in parts not asked for.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub items: usize,
    /// Items listed that changed in such parts too.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also: usize,
    /// Those parts (`links`, `text`, a field's name), with the items found that changed there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, usize>,
    /// Parts that new items have and that are not shown, with how many of them have each.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub of_new: BTreeMap<String, usize>,
    /// Changes of the models.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub model: usize,
    /// Projects not compared, whose models have nothing the query asks for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Whether the query finds an item, which is in both versions, in one of them only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum InQuery {
    /// In the new version only.
    Entered,
    /// In the old version only.
    Left,
}

/// One of the two versions, read whole.
struct Side {
    /// `at v0.9`, `in the working tree`.
    at: String,
    state: State,
    /// The projects a query may look into there ([`looked_into`]), once asked.
    into: OnceLock<BTreeSet<String>>,
}

enum State {
    /// Before the first commit.
    Nothing,
    Unread(String),
    Read {
        ws: Box<Workspace>,
        /// By external project: its commit, or why it is not known; `None` for the working
        /// tree, where each is as it stands.
        commits: Option<HashMap<String, std::result::Result<String, String>>>,
    },
}

/// Where a project is in a version.
enum There<'a> {
    Nothing,
    Read {
        snap: &'a Snapshot,
        k: usize,
        commit: Option<&'a str>,
    },
}

/// Why another project is not known in a version.
enum Away {
    NotListed,
    Unknown(String),
}

impl Side {
    fn read(ws: &Workspace, vcs: &dyn Vcs, rev: &str, beside: bool, at: String) -> Result<Side> {
        let read = version::at(ws, vcs, rev, beside)?;
        let state = match read.snapshot {
            None => {
                let why = read.model.err().unwrap_or_default();
                let why = crate::model::shared::without_hint(&why).to_string();
                State::Unread(format!("the model there does not load: {why}"))
            }
            Some(snap) => {
                let mut ws = Box::new(ws.clone());
                ws.snapshot = Arc::new(snap);
                let commits = (read.externals.into_iter())
                    .map(|e| (e.id, e.commit.ok_or(e.unknown.unwrap_or_default())))
                    .collect();
                State::Read {
                    ws,
                    commits: Some(commits),
                }
            }
        };
        Ok(Side {
            at,
            state,
            into: OnceLock::new(),
        })
    }

    fn snapshot(&self) -> Option<&Snapshot> {
        match &self.state {
            State::Read { ws, .. } => Some(ws.snapshot()),
            _ => None,
        }
    }

    /// Whether the model of this version lists project `pid` itself.
    fn lists(&self, pid: &str) -> bool {
        (self.snapshot()).is_some_and(|s| s.project.model.externals.iter().any(|x| x.id == pid))
    }

    fn reach(&self) -> &BTreeSet<String> {
        self.into.get_or_init(|| {
            (self.snapshot().iter())
                .flat_map(|s| looked_into(&s.world()))
                .map(str::to_string)
                .collect()
        })
    }

    /// The external project `pid` in it, or why it is not known there. `into`: the projects a
    /// query may look into in either version, as a first link into one is no first listing.
    fn external(&self, pid: &str, into: &BTreeSet<&str>) -> std::result::Result<There<'_>, Away> {
        let at = &self.at;
        let (snap, commits) = match &self.state {
            State::Nothing => return Ok(There::Nothing),
            State::Unread(why) => return Err(Away::Unknown(format!("{at} {why}"))),
            State::Read { ws, commits } => (ws.snapshot(), commits),
        };
        let w = snap.world();
        let known = |k: &usize| *k > 0 && into.contains(pid);
        let k = w.index_of(pid).filter(known).ok_or(Away::NotListed)?;
        if w.member(k).is_none() {
            let why = w.problems[k].unwrap_or("not loaded");
            return Err(Away::Unknown(format!("it is not available ({why})")));
        }
        let commit = match commits {
            None => None,
            Some(c) => match c.get(pid) {
                Some(Ok(c)) => Some(c.as_str()),
                Some(Err(why)) => return Err(Away::Unknown(format!("{at} {why}"))),
                None => return Err(Away::Unknown(format!("{at} its version is not known"))),
            },
        };
        Ok(There::Read { snap, k, commit })
    }
}

/// What the query finds in a project of a version, by id.
struct Asked<'a> {
    project: &'a Project,
    /// Why `tyr list` would refuse the query there: its model lacks what it asks for.
    refusal: Option<String>,
    /// Every item.
    all: HashMap<&'a str, usize>,
    /// Those found, or why it could not be asked.
    found: std::result::Result<HashMap<&'a str, usize>, String>,
    /// How many it finds that have no id of their own.
    unnamed: usize,
    /// What it failed on, though it could be asked.
    problem: Option<String>,
}

fn ask<'a>(snap: &'a Snapshot, k: usize, q: &Query) -> Asked<'a> {
    let w = snap.world();
    let (project, graph) = match k {
        0 => (&*snap.project, &snap.graph),
        k => {
            let l = snap.externals[k - 1].loaded().expect("a loaded project");
            (&*l.project, &l.graph)
        }
    };
    let items = &project.items;
    let mut all = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        #[cfg(test)]
        crate::growth::step();
        if !it.id.is_empty() {
            all.entry(it.id.as_str()).or_insert(i);
        }
    }
    let obsolete = crate::api::list::mentions_obsolete(q.source());
    let candidates: Vec<usize> = (0..items.len())
        .filter(|&i| obsolete || !items[i].obsolete)
        .collect();
    let mut unnamed = 0;
    let mut problem = None;
    let refusal = q.refusal_now(&w, k).err().map(|r| r.message);
    // One that `tyr list` asks is asked as it does, which refuses a query that fails on
    // every item.
    let answer = q.filter_across(&w, k, graph, &candidates).and_then(|a| {
        match a.1.is_some() && refusal.is_none() {
            true => q.filter(&w, k, graph, &candidates).map(|hits| (hits, a.1)),
            false => Ok(a),
        }
    });
    let found = match answer {
        Err(e) => Err(e.message),
        Ok((hits, failed)) => {
            problem = failed;
            let mut found = HashMap::new();
            for i in hits {
                let id = items[i].id.as_str();
                // One whose id an earlier item has is not that item.
                match all.get(id) == Some(&i) {
                    true => drop(found.insert(id, i)),
                    false => unnamed += 1,
                }
            }
            Ok(found)
        }
    };
    Asked {
        project,
        refusal,
        all,
        found,
        unnamed,
        problem,
    }
}

/// What changed in one project: with every part compared, and with those asked for.
struct Compared {
    whole: Vec<ItemDiff>,
    limited: Vec<ItemDiff>,
    /// The items of the files compared.
    ids: HashSet<String>,
    /// The files that differ, whether or not the project reads them.
    files: HashSet<String>,
    model: usize,
    notes: Vec<String>,
}

/// What a diff by a query needs of its arguments.
struct Asking<'a> {
    names: &'a Names<'a>,
    given: Given<'a>,
    q: &'a Query,
    sel: &'a Selection<'a>,
    opts: &'a Options,
    scope: &'a Scope,
}

impl Asking<'_> {
    /// The changes of `project` (`pid`: an external one) in `changes`.
    fn compare(
        &self,
        project: &Project,
        pid: Option<&str>,
        vcs: &dyn Vcs,
        changes: &Changes,
        (at, between): ((At, At), Between),
    ) -> Result<Compared> {
        let ws = self.names.ws;
        let model = &project.model;
        let (model_lines, notes) =
            history::model_diff(model, &Repositories::new(vcs), between, &changes.all)?
                .with_notes();
        let v = versions(model, vcs, &mut ScanCache::default(), at, &changes.files)?;
        let w = ws.snapshot().world();
        // One that is not loaded here has no place among the projects.
        let k = pid
            .map_or(Some(0), |pid| w.index_of(pid))
            .unwrap_or(w.ids.len());
        let ends = Ends::new(self.names, (k, vcs), &v, at, self.given);
        let diffs = |sel: &Selection, opts: &Options| match pid {
            Some(pid) => external_item_diffs(project, pid, &v, sel, opts, &ends),
            None => {
                let ids = ids_in(&v.before, &v.now, &Scope::default());
                let mut out = item_diffs(ws, &v, &ids, sel, opts, &ends, false);
                out.extend(document::diffs(model, None, &v, sel));
                out
            }
        };
        let everything = Selection {
            only: &[],
            fields: &[],
        };
        let whole = diffs(
            &everything,
            &Options {
                ignore_whitespace: false,
                ..*self.opts
            },
        );
        let limited = match self.sel.everything() && !self.opts.ignore_whitespace {
            true => whole.clone(),
            false => diffs(self.sel, self.opts),
        };
        self.names.checked()?;
        Ok(Compared {
            whole,
            limited,
            ids: v.before.keys().chain(v.now.keys()).cloned().collect(),
            files: changes.all.iter().map(|f| f.path.clone()).collect(),
            model: model_lines.len(),
            notes,
        })
    }

    /// Whether the query may find something in project `k` of `snap`, or in another by a
    /// link of it.
    fn matters(&self, snap: &Snapshot, k: usize) -> bool {
        let w = snap.world();
        if w.member(k).is_none() || self.q.refusal_now(&w, k).is_ok() {
            return true;
        }
        if ask(snap, k, self.q).found.is_ok_and(|f| !f.is_empty()) {
            return true;
        }
        self.follows_links(snap)
            && (0..w.member(k).map_or(0, |m| m.project.items.len())).any(|item| {
                crate::stop::here();
                let at = ItemRef { project: k, item };
                w.edges(at).iter().any(|e| e.other.project != k)
            })
    }

    /// Whether what the query finds in one project may depend on another.
    fn follows_links(&self, snap: &Snapshot) -> bool {
        // `links_to` reads the item's own links only.
        let far = |f: &&&str| !matches!(**f, "links_to" | "selected");
        FUNCTIONS.iter().filter(far).any(|f| self.q.calls(f))
            || self.q.calls("selected")
                && (snap.project.queries.iter())
                    .any(|x| FUNCTIONS.iter().filter(far).any(|f| x.spec.q.contains(*f)))
    }
}

/// What to add of a project that could not be compared or asked: the same reason once.
#[derive(Default)]
struct Incomplete(Vec<(Vec<String>, String)>);

impl Incomplete {
    fn add(&mut self, project: &str, why: String) {
        match self.0.iter_mut().find(|(_, w)| *w == why) {
            Some((names, _)) if names.iter().any(|n| n == project) => {}
            Some((names, _)) => names.push(project.to_string()),
            None => self.0.push((vec![project.to_string()], why)),
        }
    }

    fn lines(self) -> Vec<String> {
        (self.0.into_iter())
            .map(|(names, why)| format!("{} {why}", names.join(", ")))
            .collect()
    }
}

/// How messages name the opened project.
const THIS: &str = "this project";

pub(super) fn diff(
    ws: &Workspace,
    source: &str,
    args: &DiffArgs,
    scope: &Scope,
    sel: &Selection,
    opts: &Options,
) -> Result<DiffResult> {
    let q = &Query::compile(source)?;
    let vcs = ws.vcs()?;
    let project = ws.project();
    let (base, head, changes, at) = versions_named(project, vcs.as_ref(), args)?;
    let (then, now) = sides(ws, vcs.as_ref(), args, &head)?;
    if let (State::Unread(why), State::Unread(_) | State::Nothing)
    | (State::Nothing, State::Unread(why)) = (&then.state, &now.state)
    {
        bail!(InvalidInput, "the query cannot be asked {}: {why}", now.at);
    }
    refuse(q, &[&then, &now])?;
    let asking = Asking {
        names: &Names::new(ws, Some(vcs.as_ref())),
        given: Given {
            before: then.snapshot(),
            now: now.snapshot(),
        },
        q,
        sel,
        opts,
        scope,
    };

    let mut out = Out::default();
    let mut notes = Vec::new();
    // The items a file that is not in the work tree holds are in neither version.
    if let Some(left) = changes.note() {
        out.incomplete.add("not all is compared:", left);
    }
    let between = match &head.commit {
        Some(c) if args.commit.is_some() => Between::Commit(&c.id, 0),
        _ => Between::Versions(at.0, at.1),
    };
    let not_kept = merged(ws, vcs.as_ref(), args, sel)?.and_then(|l| l.in_scope(scope));
    let own = asking.compare(project, None, vcs.as_ref(), &changes, (at, between))?;
    notes.extend(own.notes.iter().cloned());
    let mut all: Vec<(Option<String>, Compared, [Option<Asked>; 2])> = Vec::new();
    for s in [&then, &now] {
        if let State::Unread(why) = &s.state {
            out.incomplete
                .add(THIS, format!("cannot be asked {}: {why}", s.at));
        }
    }
    let asked = [&then, &now].map(|s| s.snapshot().map(|snap| ask(snap, 0, q)));
    all.push((None, own, asked));

    // The other projects, each between its versions of the two. Paths are of this one: then
    // none is compared, but the query may still follow links into one that is not known.
    let far = ([&then, &now].iter()).any(|s| s.snapshot().is_some_and(|s| asking.follows_links(s)));
    let mut phantom = Vec::new();
    let into: BTreeSet<&str> = (then.reach().iter().chain(now.reach()))
        .map(String::as_str)
        .collect();
    for pid in projects(ws, &then, &now) {
        // The items of a project that neither version lists are none of these: it may only
        // matter by a link that leads into it.
        let whole = scope.is_all() && (then.lists(&pid) || now.lists(&pid));
        if !whole && !far {
            continue;
        }
        let (a, b) = (then.external(&pid, &into), now.external(&pid, &into));
        if let (Err(Away::NotListed), Err(Away::NotListed)) = (&a, &b) {
            // The working tree lists it, neither of the versions does.
            continue;
        }
        let snaps =
            || ([then.snapshot(), now.snapshot(), Some(ws.snapshot())].into_iter()).flatten();
        let why = match (&a, &b) {
            (Ok(_), Ok(_)) if !whole => continue,
            (Ok(a), Ok(b)) => match external(&asking, &pid, vcs.as_ref(), args, (a, b)) {
                Ok((c, left)) => {
                    notes.extend(c.notes.iter().map(|n| format!("project '{pid}': {n}")));
                    if let Some(left) = left {
                        out.incomplete
                            .add("not all is compared:", format!("in {pid}, {left}"));
                    }
                    let asked = [a, b].map(|t| match t {
                        There::Nothing => None,
                        There::Read { snap, k, .. } => Some(ask(snap, *k, q)),
                    });
                    all.push((Some(pid), c, asked));
                    continue;
                }
                Err(why) => why,
            },
            (Err(Away::Unknown(why)), _) | (_, Err(Away::Unknown(why))) => why.clone(),
            (a, _) => {
                let s = if a.is_err() { &then } else { &now };
                format!("{} this project's model does not list it", s.at)
            }
        };
        let matters = (snaps().filter(|_| whole))
            .map(|s| s.world().index_of(&pid).map(|k| asking.matters(s, k)))
            .fold(None, |m: Option<bool>, x| m.max(x));
        match matters {
            Some(false) => out.left_out.projects.push(pid),
            _ => {
                // Read as it is now in one version, and as of a commit in the other.
                let committed = |t: &std::result::Result<There, Away>| {
                    matches!(
                        t,
                        Ok(There::Read {
                            commit: Some(_),
                            ..
                        })
                    )
                };
                if committed(&a) != committed(&b)
                    && !matches!(now.state, State::Read { commits: None, .. })
                {
                    phantom.push(pid.clone());
                }
                let what = match whole {
                    true => "is not compared",
                    false => "cannot be asked for its links",
                };
                out.incomplete.add(&pid, format!("{what}: {why}"));
            }
        }
    }

    if let [Some(first), ..] = all[0]
        .2
        .each_ref()
        .map(|a| a.as_ref().and_then(|a| a.found.as_ref().err()))
        && (all.iter().flat_map(|(.., a)| a.iter().flatten())).all(|a| a.found.is_err())
    {
        bail!(InvalidInput, "{first}");
    }
    out.unsure = !phantom.is_empty() && far;
    // What the selections changed in, for the items they brought in or out.
    let selecting = selecting(ws, q, &all[0].1.whole);
    out.left_out.model = all.iter().map(|(_, c, _)| c.model).sum();
    for (pid, compared, asked) in all {
        let p = Compare {
            asking: &asking,
            pid: pid.as_deref(),
            compared,
            asked,
            sides: [&then, &now],
            selecting: &selecting,
        };
        p.narrow(&mut out);
    }
    if out.unsure && out.unmarked > 0 {
        let (s, are) = if out.unmarked == 1 {
            ("", "is")
        } else {
            ("s", "are")
        };
        out.incomplete.add(
            &format!("{} item{s}", out.unmarked),
            format!(
                "found in one version only {are} not listed: that may come from the version of {} \
                 that is not known",
                phantom.join(", ")
            ),
        );
    }
    notes.append(&mut out.notes);
    crate::model::shared::said_once(&mut notes);
    Ok(DiffResult {
        vcs: vcs.name().to_string(),
        base,
        head,
        scope: scope.labels().to_vec(),
        items: summarised(out.items, args.summary),
        last_change: None,
        model: Vec::new(),
        outside: None,
        not_kept,
        narrowed: Some(Narrowed {
            query: source.to_string(),
            found: Found {
                change: out.change.filter(|_| !out.unsure),
                ..out.found
            },
            left_out: out.left_out,
            incomplete: out.incomplete.lines(),
        }),
        notes,
        test_code: Vec::new(),
    })
}

/// The two versions that `args` names, read whole; `head` is the new one.
fn sides(ws: &Workspace, vcs: &dyn Vcs, args: &DiffArgs, head: &Version) -> Result<(Side, Side)> {
    if let (Some(rev), Some(commit)) = (&args.commit, &head.commit) {
        let before = vcs.before(&commit.id);
        let at = format!("before {rev}");
        let then = match vcs.show(&before) {
            Ok(_) => Side::read(ws, vcs, &before, false, at)?,
            Err(_) => {
                let state = match vcs.cut_off()? {
                    true => State::Unread("the history here is cut off (a shallow clone)".into()),
                    false => State::Nothing,
                };
                Side {
                    at,
                    state,
                    into: OnceLock::new(),
                }
            }
        };
        return Ok((then, Side::read(ws, vcs, rev, false, format!("at {rev}"))?));
    }
    let base = args.base.as_deref().unwrap_or(vcs.head());
    let head = args.head.as_deref();
    let then = Side::read(ws, vcs, base, head.is_none(), format!("at {base}"))?;
    let now = match head {
        Some(h) => Side::read(ws, vcs, h, false, format!("at {h}"))?,
        None => Side {
            at: "in the working tree".into(),
            state: State::Read {
                ws: Box::new(ws.clone()),
                commits: None,
            },
            into: OnceLock::new(),
        },
    };
    Ok((then, now))
}

/// Refuse a query that can match in none of `sides`, as `tyr list` refuses it.
fn refuse(q: &Query, sides: &[&Side]) -> Result<()> {
    let mut why = None;
    for snap in sides.iter().filter_map(|s| s.snapshot()) {
        let w = snap.world();
        let listed = Listed::new(&w);
        let ks: Vec<usize> = (0..w.members.len())
            .filter(|&k| listed.sees(k) && w.member(k).is_some())
            .collect();
        match q.refusal_over(&w, &ks, false) {
            Some(r) if ks.iter().all(|&k| q.refusal_now(&w, k).is_err()) => why = Some(r),
            _ => return Ok(()),
        }
    }
    match why {
        Some(r) => bail!(InvalidInput, "{}", r.for_list()),
        None => Ok(()),
    }
}

/// The other projects of the working tree and of both versions.
fn projects(ws: &Workspace, then: &Side, now: &Side) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for snap in [Some(&**ws.snapshot()), then.snapshot(), now.snapshot()] {
        for e in snap.iter().flat_map(|s| &s.externals) {
            if !out.contains(&e.id) {
                out.push(e.id.clone());
            }
        }
    }
    out
}

/// What changed in the external project `pid` between where it is in the two versions, and
/// which of its files are not compared; else why nothing is.
fn external(
    asking: &Asking,
    pid: &str,
    own: &dyn Vcs,
    args: &DiffArgs,
    (then, now): (&There, &There),
) -> std::result::Result<(Compared, Option<String>), String> {
    let ws = asking.names.ws;
    let There::Read { snap, k, commit } = now else {
        return Err("it is in no commit".into());
    };
    let (w, there) = (ws.snapshot().world(), snap.world());
    // As it is loaded here, as `tyr diff` compares it, unless it was read elsewhere.
    let read = there.member(*k);
    let project = (read.filter(|m| m.project.model.held_in.is_some()))
        .or_else(|| w.index_of(pid).and_then(|k| w.member(k)))
        .or(read)
        .ok_or("it is not available")?
        .project;
    let said = |e: crate::Error| e.message;
    let vcs = vcs::open_external(&ws.project().model, &project.model)
        .map_err(said)?
        .ok_or("it has no history")?;
    let vcs = vcs.as_ref();
    let (changes, at) = match (then, &args.commit) {
        (There::Read { commit: then, .. }, _) => {
            let then = then.ok_or("its version is not known")?;
            let changes = changes(project, vcs, then, *commit).map_err(said)?;
            (
                changes,
                (At::Rev(then), commit.map_or(At::WorkingTree, At::Rev)),
            )
        }
        // This project's first commit: the first of another one there too, or none.
        (There::Nothing, Some(rev)) => {
            if !Across::new(own, &ws.project().model.root).same(vcs) {
                return Err(format!("no commit before {rev} could name its version"));
            }
            let files = vcs.show(rev).map_err(said)?.files;
            (commit_changes(project, files), (At::Nowhere, At::Made(rev)))
        }
        (There::Nothing, None) => return Err("its version is not known".into()),
    };
    let left_out = changes.left_out.clone();
    let between = match (then, commit) {
        (There::Nothing, Some(c)) => Between::Commit(c, 0),
        _ => Between::Versions(at.0, at.1),
    };
    let c = (asking.compare(project, Some(pid), vcs, &changes, (at, between))).map_err(said)?;
    Ok((c, left_out))
}

/// The selection items that changed, whose selections the query reads.
fn selecting(ws: &Workspace, q: &Query, whole: &[ItemDiff]) -> Vec<String> {
    if !q.calls("selected") {
        return Vec::new();
    }
    let named = q.selected_names();
    let types = ws.project().model.selection_types();
    (whole.iter().map(|d| &d.item))
        .filter(|i| match named.iter().any(Option::is_none) {
            true => types.iter().any(|t| *t == i.item_type),
            false => named.iter().flatten().any(|t| *t == i.item_type),
        })
        .map(|i| i.key.clone().unwrap_or_else(|| i.short_id.clone()))
        .collect()
}

/// What the projects add up to.
#[derive(Default)]
struct Out {
    items: Vec<ItemDiff>,
    found: Found,
    change: Option<FoundChange>,
    left_out: NotShown,
    incomplete: Incomplete,
    notes: Vec<String>,
    /// Another project was read as it is now in one version only, and the query looks into
    /// it: that alone could bring an item in or out.
    unsure: bool,
    /// The items not listed for that.
    unmarked: usize,
}

/// One project, compared and asked in both versions.
struct Compare<'a> {
    asking: &'a Asking<'a>,
    pid: Option<&'a str>,
    compared: Compared,
    /// By version; `None` where nothing is there, or it could not be read.
    asked: [Option<Asked<'a>>; 2],
    sides: [&'a Side; 2],
    selecting: &'a [String],
}

type Ids<'a> = HashMap<&'a str, usize>;

impl<'a> Compare<'a> {
    fn name(&self) -> &str {
        self.pid.unwrap_or(THIS)
    }

    fn in_scope(&self, file: &str) -> bool {
        self.pid.is_some() || self.asking.scope.contains(file)
    }

    /// What the query finds in each version, `None` where that is not known: then why goes
    /// to `out`.
    fn found<'s>(&'s self, none: &'s Ids<'a>, out: &mut Out) -> [Option<&'s Ids<'a>>; 2] {
        let q = self.asking.q;
        let mut found = [0, 1].map(|i| match (&self.asked[i], &self.sides[i].state) {
            (None, State::Nothing) => Some(none),
            (None, _) => None,
            (Some(a), _) => a.found.as_ref().ok(),
        });
        let mut cannot = |i: usize, why: &str| {
            let at = &self.sides[i].at;
            (out.incomplete).add(self.name(), format!("cannot be asked {at}: {why}"));
        };
        // It fails there, and not for want of what its model lacks in both.
        let failed = self.asked.each_ref().map(|a| {
            let a = a.as_ref()?;
            Some((a.found.as_ref().err()?, a.refusal.is_some()))
        });
        match failed {
            [Some((_, true)), Some((_, true))] => found = [Some(none), Some(none)],
            _ => (failed.iter().enumerate())
                .filter_map(|(i, f)| Some((i, f.as_ref()?.0)))
                .for_each(|(i, why)| cannot(i, why)),
        }
        // What one of the models lacks and the other has: `tyr list` refuses it there.
        if let [Some(a), Some(b)] = &self.asked
            && let [Some(in_a), Some(in_b)] = found
        {
            let nothing = in_a.is_empty() && in_b.is_empty();
            let both = a.refusal.is_some() && b.refusal.is_some();
            let lacks = [(a, b), (b, a)].map(|(x, y)| {
                let more = || {
                    let theirs = q.unknown_in(&y.project.model);
                    !q.unknown_in(&x.project.model).is_subset(&theirs)
                };
                (x.refusal.as_ref()).filter(|_| y.refusal.is_none() || !nothing && more())
            });
            if !(both && nothing) {
                for (i, why) in lacks.iter().enumerate() {
                    if let Some(why) = why {
                        found[i] = None;
                        cannot(i, why);
                    }
                }
            }
        }
        found
    }

    fn narrow(mut self, out: &mut Out) {
        let none = Ids::new();
        let whole = std::mem::take(&mut self.compared.whole);
        let limited = std::mem::take(&mut self.compared.limited);
        let this = &self;
        let found = this.found(&none, out);
        let asked = this.asked.each_ref().map(Option::as_ref);
        // Every item of each version; `None` where it is not known.
        let all = [0, 1].map(|i| match (asked[i], &this.sides[i].state) {
            (None, State::Nothing) => Some(&none),
            (a, _) => a.map(|a| &a.all),
        });
        this.count(found, all, out);
        for a in asked.iter().flatten() {
            if let Some(p) = &a.problem {
                let n = format!("the query fails on some items of {}: {p}", this.name());
                if !out.notes.contains(&n) {
                    out.notes.push(n);
                }
            }
        }
        let unnamed = asked.iter().flatten().map(|a| a.unnamed).max();
        if let Some(n) = unnamed.filter(|n| *n > 0) {
            let (s, have) = if n == 1 { ("", "has") } else { ("s", "have") };
            out.incomplete.add(
                this.name(),
                format!(
                    "is not compared whole: {n} item{s} that the query finds {have} no id of {} own (`tyr check` names {})",
                    if n == 1 { "its" } else { "their" },
                    if n == 1 { "it" } else { "them" }
                ),
            );
        }

        let key = |d: &ItemDiff| {
            let doc = d.item.item_type == crate::model::DOC_TYPE;
            (doc, d.item.id.clone(), d.item.file.clone(), d.item.line)
        };
        let mut limited: HashMap<_, ItemDiff> = limited.into_iter().map(|d| (key(&d), d)).collect();
        let documents: HashMap<&str, &ItemDiff> = (whole.iter())
            .filter(|d| d.item.item_type == crate::model::DOC_TYPE)
            .map(|d| (d.item.file.as_str(), d))
            .collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut items = Vec::new();
        for w in &whole {
            #[cfg(test)]
            crate::growth::step();
            let id = w.item.id.as_str();
            let was = w.moved.as_ref().map(|m| m.from.as_str());
            if !this.in_scope(&w.item.file) && !was.is_some_and(|f| this.in_scope(f)) {
                continue;
            }
            let document = w.item.item_type == crate::model::DOC_TYPE;
            if !document {
                seen.insert(id.to_string());
            }
            let is = |i: usize| found[i].map(|f| !document && f.contains_key(id));
            let (was, now) = (is(0), is(1));
            if was != Some(true) && now != Some(true) {
                let there = [
                    w.change != ItemChange::Added,
                    w.change != ItemChange::Removed,
                ];
                let open = !document && (there[0] && was.is_none() || there[1] && now.is_none());
                let counts = match open {
                    true => &mut out.left_out.not_asked,
                    false => &mut out.left_out.types,
                };
                *counts.entry(w.item.item_type.clone()).or_default() += 1;
                continue;
            }
            let flip = match (was, now) {
                _ if w.change != ItemChange::Modified || out.unsure => None,
                (Some(false), Some(true)) => Some(InQuery::Entered),
                (Some(true), Some(false)) => Some(InQuery::Left),
                _ => None,
            };
            let l = limited.remove(&key(w));
            let hidden = l.is_none();
            let mut d = l.unwrap_or_else(|| ItemDiff {
                change: ItemChange::Modified,
                options: *this.asking.opts,
                ..unchanged(w.item.clone())
            });
            if flip.is_some() {
                d.in_query = flip;
                this.explain(&mut d, w, &documents);
            }
            let parts = match w.change {
                ItemChange::Modified => not_shown(w, &d),
                // What a new item has besides may matter as much, such as an option it needs.
                ItemChange::Added => {
                    for p in not_shown(w, &d).into_iter().filter(|p| p != "key") {
                        *out.left_out.of_new.entry(p).or_default() += 1;
                    }
                    Vec::new()
                }
                // Gone with all it had.
                _ => Vec::new(),
            };
            for p in &parts {
                *out.left_out.parts.entry(p.clone()).or_default() += 1;
            }
            match hidden && flip.is_none() {
                true => out.left_out.items += 1,
                false => {
                    out.left_out.also += usize::from(!parts.is_empty());
                    items.push(d);
                }
            }
        }
        // Named to who reads what the query finds: only what is there too.
        for d in &mut items {
            let known =
                |o: &ItemSummary| (found.iter().flatten()).any(|f| f.contains_key(o.id.as_str()));
            d.stood_in = d.stood_in.take().and_then(|s| s.only(known));
        }
        this.unlisted(found, all, &mut seen, &documents, &mut items, out);
        this.unread(found, &seen, &whole, out);
        items.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
        out.items.append(&mut items);
    }

    /// Adds how many the query finds to the counts.
    fn count(&self, found: [Option<&Ids>; 2], all: [Option<&Ids>; 2], out: &mut Out) {
        let within = |i: usize| -> Option<HashSet<&str>> {
            let f = found[i]?;
            let file = |at: usize| {
                let a = self.asked[i]
                    .as_ref()
                    .expect("asked, since it found something");
                a.project.items[at].file.as_str()
            };
            Some(
                (f.iter())
                    .filter(|(_, at)| self.in_scope(file(**at)))
                    .map(|(id, _)| *id)
                    .collect(),
            )
        };
        let (was, now) = (within(0), within(1));
        for (sum, f) in [(&mut out.found.base, &was), (&mut out.found.head, &now)] {
            if let Some(f) = f {
                *sum.get_or_insert(0) += f.len();
            }
        }
        if let (Some(was), Some(now), [Some(a), Some(b)]) = (was, now, all) {
            let c = out.change.get_or_insert_default();
            for id in now.difference(&was) {
                c.more += 1;
                c.new += usize::from(!a.contains_key(id));
            }
            for id in was.difference(&now) {
                c.fewer += 1;
                c.removed += usize::from(!b.contains_key(id));
            }
        }
    }

    /// The items found in one version only that no changed file holds, and those that a file
    /// holds which the diff does not read.
    fn unlisted(
        &self,
        found: [Option<&Ids>; 2],
        all: [Option<&Ids>; 2],
        seen: &mut HashSet<String>,
        documents: &HashMap<&str, &ItemDiff>,
        items: &mut Vec<ItemDiff>,
        out: &mut Out,
    ) {
        let mut not_read = 0;
        // The new version first: an item in both is shown where it is now.
        for i in [1, 0] {
            let (Some(here), Some(there)) = (found[i], all[1 - i]) else {
                continue;
            };
            for (&id, &at) in here {
                #[cfg(test)]
                crate::growth::step();
                if seen.contains(id) {
                    continue;
                }
                let it = self.item(i, at);
                let Some(&other) = there.get(id) else {
                    // Its file is read in this version only.
                    if self.in_scope(&it.file) {
                        seen.insert(id.to_string());
                        // The diff goes by the files the model here reads.
                        let changed = self.compared.files.contains(&it.file);
                        not_read += usize::from(changed);
                        items.push(ItemDiff {
                            change: match i {
                                1 => ItemChange::Added,
                                _ => ItemChange::Removed,
                            },
                            because: Some(match changed {
                                true => "the model here does not read its file: its content is \
                                         not shown"
                                    .to_string(),
                                false => format!(
                                    "its file did not change: it is read {} only (the model or \
                                     an ignore file changed)",
                                    self.sides[i].at
                                ),
                            }),
                            ..self.bare(it)
                        });
                    }
                    continue;
                };
                // Not known there: neither come in nor gone out.
                let Some(finds) = found[1 - i] else { continue };
                let (was, now) = match i {
                    1 => (self.item(0, other), it),
                    _ => (it, self.item(1, other)),
                };
                if !self.in_scope(&was.file) && !self.in_scope(&now.file) {
                    continue;
                }
                seen.insert(id.to_string());
                let changed = !self.compared.ids.contains(id) && !same(was, now);
                not_read += usize::from(changed);
                if finds.contains_key(id) {
                    continue;
                }
                if out.unsure {
                    out.unmarked += 1;
                    continue;
                }
                let mut d = ItemDiff {
                    in_query: Some(match i {
                        1 => InQuery::Entered,
                        _ => InQuery::Left,
                    }),
                    ..self.bare(now)
                };
                match changed {
                    true => d.change = ItemChange::Modified,
                    false => self.explain(&mut d, &self.bare(now), documents),
                }
                items.push(d);
            }
        }
        if not_read > 0 {
            let (s, their) = match not_read {
                1 => ("", "its file"),
                _ => ("s", "their files"),
            };
            out.incomplete.add(
                self.name(),
                format!(
                    "is not compared whole: {not_read} item{s} that the query finds changed, and \
                     the model here does not read {their}"
                ),
            );
        }
    }

    /// Counts what changed in files that the diff does not read, or that one version alone
    /// reads, and that the query does not find: `seen` are the items told of.
    fn unread(
        &self,
        found: [Option<&Ids>; 2],
        seen: &HashSet<String>,
        whole: &[ItemDiff],
        out: &mut Out,
    ) {
        let sides = self.asked.each_ref().map(Option::as_ref);
        // One version alone is no change, but where there was nothing before.
        let ([Some(_), Some(_)] | [None, Some(_)]) = sides else {
            return;
        };
        if sides[0].is_none() && !matches!(self.sides[0].state, State::Nothing) {
            return;
        }
        let item = |i: usize, id: &str| {
            let a = sides[i]?;
            a.all.get(id).map(|&at| &a.project.items[at])
        };
        for i in [1, 0] {
            let Some(a) = sides[i] else { continue };
            for (&id, &at) in &a.all {
                #[cfg(test)]
                crate::growth::step();
                let here = &a.project.items[at];
                let there = item(1 - i, id);
                // One in both is counted once, where it is now.
                if i == 0 && there.is_some() || seen.contains(id) || self.compared.ids.contains(id)
                {
                    continue;
                }
                if there.is_some_and(|there| same(here, there))
                    || !self.in_scope(&here.file)
                        && !there.is_some_and(|there| self.in_scope(&there.file))
                {
                    continue;
                }
                let unknown = found[i].is_none() || there.is_some() && found[1 - i].is_none();
                let counts = match unknown {
                    true => &mut out.left_out.not_asked,
                    false => &mut out.left_out.types,
                };
                *counts.entry(here.item_type.clone()).or_default() += 1;
            }
        }
        // Documents likewise, by their own fields.
        let told: HashSet<&str> = (whole.iter())
            .filter(|d| d.item.item_type == crate::model::DOC_TYPE)
            .flat_map(|d| {
                let from = d.moved.as_ref().map(|m| m.from.as_str());
                from.into_iter().chain([d.item.file.as_str()])
            })
            .collect();
        let fields = |i: usize| -> BTreeMap<&str, Vec<(&str, &str)>> {
            (sides[i].iter().flat_map(|a| &a.project.docs))
                .map(|d| {
                    let fields = d.raw_fields.iter();
                    let fields = fields.map(|f| (f.name.as_str(), f.value.as_str()));
                    (d.key.as_str(), fields.collect())
                })
                .collect()
        };
        let (was, now) = (fields(0), fields(1));
        let paths: BTreeSet<&str> = was.keys().chain(now.keys()).copied().collect();
        let none = Vec::new();
        let n = (paths.into_iter())
            .filter(|p| !told.contains(p) && self.in_scope(p))
            .filter(|p| was.get(p).unwrap_or(&none) != now.get(p).unwrap_or(&none))
            .count();
        if n > 0 {
            let doc = crate::model::DOC_TYPE.to_string();
            *out.left_out.types.entry(doc).or_default() += n;
        }
    }

    fn item(&self, side: usize, at: usize) -> &Item {
        let a = self.asked[side].as_ref().expect("a version that was read");
        &a.project.items[at]
    }

    fn bare(&self, it: &Item) -> ItemDiff {
        let project = (self.asked.iter().rev().flatten().next())
            .expect("a version that was read")
            .project;
        ItemDiff {
            options: *self.asking.opts,
            ..unchanged(ItemSummary {
                project: self.pid.map(str::to_string),
                ..ItemSummary::new(project, it)
            })
        }
    }

    /// Says in `d`, which came in or went out, what did that: the fields of its own that the
    /// query reads, also where they are not asked for, else why it did. `whole` is all that
    /// changed in it.
    fn explain(&self, d: &mut ItemDiff, whole: &ItemDiff, documents: &HashMap<&str, &ItemDiff>) {
        d.became = whole.became;
        let q = self.asking.q;
        let reads = q.reads_of();
        let read: HashSet<&str> = reads.fields().map(String::as_str).collect();
        let selected = q.calls("selected");
        let own = |f: &&FieldDiff| {
            read.contains(f.name.as_str())
                || f.name == "obsolete"
                || f.name == "type" && q.reads("type")
        };
        let mut fields: Vec<&FieldDiff> = whole.fields.iter().filter(own).collect();
        if fields.is_empty() && selected {
            // What the selection's queries read is not told apart.
            fields = whole.fields.iter().collect();
        }
        for f in &fields {
            if !d.fields.iter().any(|x| x.name == f.name) {
                d.fields.push((*f).clone());
            }
        }
        // An obsolete item is not asked for unless the query names it: nothing else counts.
        if fields.iter().any(|f| f.name == "obsolete")
            && !crate::api::list::mentions_obsolete(q.source())
        {
            return;
        }
        let mut because: Vec<String> = Vec::new();
        if whole.moved.is_some() && (!reads.doc.is_empty() || q.reads("doc")) {
            because.push("it is in another document".into());
        }
        // Computed from its other fields, from its document's or by the model.
        let both = [0, 1].map(|i| {
            let a = self.asked[i].as_ref()?;
            Some(&a.project.items[*a.all.get(d.item.id.as_str())?])
        });
        let mut derived = false;
        if let [Some(was), Some(now)] = both {
            let value = |it: &Item, f: &str| {
                (it.fields.get(f)).map_or("(none)".to_string(), crate::graph::value_text)
            };
            for f in reads.fields().collect::<BTreeSet<_>>() {
                if was.fields.get(f) != now.fields.get(f)
                    && !whole.fields.iter().any(|x| x.name == *f)
                {
                    derived = true;
                    because.push(format!("{f}: {} → {}", value(was, f), value(now, f)));
                }
            }
        }
        if let Some(doc) = documents.get(d.item.file.as_str()) {
            let read = |f: &&FieldDiff| reads.doc.contains(&f.name) || selected || derived;
            let words: Vec<String> = (doc.fields.iter().filter(read))
                .map(|f| field_words(f, true))
                .collect();
            if !words.is_empty() {
                because.push(format!("its document: {}", words.join(", ")));
            }
        }
        if !self.selecting.is_empty() {
            const SHOWN: usize = 3;
            let all = self.selecting;
            let more = match all.len().saturating_sub(SHOWN) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let some = all[..all.len().min(SHOWN)].join(", ");
            because.push(format!("{some}{more} changed"));
        }
        let text = whole.text.is_some() && (["text", "data", "title"].iter()).any(|v| q.reads(v));
        let links =
            !whole.links.is_empty() && (q.reads("links") || FUNCTIONS.iter().any(|f| q.calls(f)));
        let moved = whole.moved.is_some() && (q.reads("file") || selected);
        if because.is_empty() {
            let hidden: Vec<&str> = [
                (text && d.text.is_none(), "its text changed"),
                (links && d.links.is_empty(), "its links changed"),
            ]
            .into_iter()
            .filter_map(|(is, what)| is.then_some(what))
            .collect();
            because.extend(hidden.iter().map(|h| h.to_string()));
            if because.is_empty() && fields.is_empty() && !text && !links && !moved {
                because.push(
                    match FUNCTIONS.iter().any(|f| q.calls(f)) {
                        true => "a link to it, an item it is linked with, or the model changed",
                        false => "the model changed what it is asked for",
                    }
                    .to_string(),
                );
            }
        }
        d.because = (!because.is_empty()).then(|| because.join("; "));
    }
}

/// Whether two versions of an item say the same, however they are written.
fn same(a: &Item, b: &Item) -> bool {
    let fields = |it: &Item| -> Vec<(String, String)> {
        (it.raw_fields.iter())
            .map(|f| (f.name.clone(), f.value.clone()))
            .collect()
    };
    let links = |it: &Item| -> Vec<(String, String, Option<String>, bool)> {
        (it.links.iter())
            .map(|l| {
                let to = canonical_id(&l.target);
                (
                    l.link_type.clone(),
                    to,
                    l.project.clone(),
                    l.reviewed.is_some(),
                )
            })
            .collect()
    };
    a.file == b.file
        && a.item_type == b.item_type
        && a.obsolete == b.obsolete
        && a.data == b.data
        && fields(a) == fields(b)
        && links(a) == links(b)
}

/// The parts that changed in `whole` and that `d` does not show, by name.
fn not_shown(whole: &ItemDiff, d: &ItemDiff) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if whole.links.len() > d.links.len() {
        out.push("links".into());
    }
    if whole.text.is_some() && d.text.is_none() {
        out.push("text".into());
    }
    out.extend(
        (whole.fields.iter())
            .filter(|f| !d.fields.iter().any(|x| x.name == f.name))
            .map(|f| f.name.clone()),
    );
    if whole.formatting_only && !d.formatting_only {
        out.push("formatting".into());
    }
    out
}

#[cfg(test)]
mod tests;
