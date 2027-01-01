//! What a judged run says of one item, for the item pane of a UI (ADR 0060): looked up in the
//! run judged last, never judged by itself, so that a requirement has the status `tyr events`
//! gives it, whichever tests it is read beside.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::super::open::{List, Section};
use super::super::words::{
    beside_words, count_of, linking_reasons, no_link_words, qualified, target_reasons,
    untested_words,
};
use super::super::{
    EventsResult, Linking, OpenRow, ScopeRule, Status, StatusRow, Through, TypeSection, Verdict,
};
use super::{Results, Workspace, alert};
use crate::api::command_word;
use crate::graph::{ItemRef, World};

/// Of an item that no part of the run names.
pub const NOTHING_OF_IT: &str = "this run says nothing of this item";

/// A run as judged last, to look items up in: empty for one that was refused.
#[derive(Clone, Default)]
pub struct ByItem(Option<Arc<Run>>);

struct Run {
    judged: EventsResult,
    sections: Vec<Section>,
    /// The project and title of each target that has no event.
    others: HashMap<ItemRef, (Option<String>, String)>,
    alert: Option<String>,
    /// Of each item that reads otherwise now than at the version judged, by its project and
    /// id: the line that says so.
    other_texts: HashMap<(Option<String>, String), String>,
}

impl ByItem {
    /// Of `judged`, by the project as `ws` has it; `now`: the project of now, which the items
    /// are shown from, when that is another version. Nothing of either is kept.
    pub(super) fn new(ws: &Workspace, now: Option<&Workspace>, judged: EventsResult) -> ByItem {
        let sections: Vec<Section> = (judged.types.iter()).map(|t| Section::new(ws, t)).collect();
        let mut others = HashMap::new();
        for (t, s) in judged.types.iter().zip(&sections) {
            for l in t
                .through
                .iter()
                .flat_map(|x| &x.items)
                .flat_map(|i| &i.targets)
            {
                if s.row(t, l).is_none() {
                    others.entry(l.at).or_insert_with(|| {
                        let of = ws.summary_ref(l.at);
                        (of.project, of.title)
                    });
                }
            }
        }
        let other_texts = now.map_or_else(HashMap::new, |now| other_texts(ws, now, &judged));
        let alert = alert(&judged, super::notes(&judged).len(), "in Check's Results");
        ByItem(Some(Arc::new(Run {
            alert,
            judged,
            sections,
            others,
            other_texts,
        })))
    }

    /// What `all`, the results of this run, say of the item `id` of `project` (`None`: the
    /// opened one): its status with each test and every result of it, or a test's own results
    /// and the items it counts for, the worst first. What makes them less sure stays.
    pub fn item(&self, all: &Results, project: Option<&str>, id: &str) -> Results {
        let mut out = Results {
            refused: all.refused.clone(),
            against: all.against.clone(),
            command: all.command.clone(),
            version: all.version.clone(),
            ..Results::default()
        };
        let Some(run) = &self.0 else {
            return out;
        };
        out.alert.clone_from(&run.alert);
        let of = (project.map(str::to_string), id.to_string());
        out.other_text = run.other_texts.get(&of).cloned();
        for (t, s) in run.judged.types.iter().zip(&run.sections) {
            run.of_type(t, s, project, id, &mut out.rows);
        }
        if out.rows.is_empty() {
            out.rows.push(OpenRow {
                level: 1,
                text: NOTHING_OF_IT.to_string(),
                ..OpenRow::default()
            });
        }
        let named: HashSet<&String> = out.rows.iter().map(|r| &r.file).collect();
        let files = all.files.iter().filter(|(f, _)| named.contains(f));
        out.files = files.cloned().collect();
        out
    }
}

/// Of each item that `judged`, a run judged by `then`, names: that it reads otherwise `now`,
/// where it does.
fn other_texts(
    then: &Workspace,
    now: &Workspace,
    judged: &EventsResult,
) -> HashMap<(Option<String>, String), String> {
    let rev = judged.head.as_ref().map_or("", |h| h.rev.as_str());
    let (was, is) = (then.snapshot().world(), now.snapshot().world());
    let mut out = HashMap::new();
    let mut seen = HashSet::new();
    let mut look = |project: Option<String>, id: &str| {
        let of = (project, id.to_string());
        if seen.contains(&of) {
            return;
        }
        let at = |w: &World| {
            let k = of.0.as_deref().map_or(Some(0), |p| w.index_of(p))?;
            let m = w.member(k)?;
            let item = m.graph.resolve(&m.project.items, id).ok()?;
            Some(ItemRef { project: k, item })
        };
        if let (Some(a), Some(b)) = (at(&was), at(&is))
            && crate::review::reads_otherwise((&was, a), (&is, b))
        {
            let of_now = now.summary_ref(b);
            let more = of.0.is_none().then(|| {
                let (name, rev) = (command_word(&of_now.name()), command_word(rev));
                let at = (now.home_id()).map_or(String::new(), |id| format!("--project {id} "));
                crate::hint!(
                    ": `tyr {at}diff {} --base {}` shows what changed",
                    name,
                    rev
                )
            });
            let line = format!(
                "this verdict is for another text of {} than the one shown here{}",
                qualified(&of_now),
                more.unwrap_or_default()
            );
            out.insert(of.clone(), line);
        }
        seen.insert(of);
    };
    for t in &judged.types {
        let unlinked = t.without_result.iter().flat_map(|w| &w.unlinked);
        let items = t.through.iter().flat_map(|x| &x.items);
        let all = (t.targets.iter().map(|r| &r.item))
            .chain(unlinked)
            .chain(items.clone().map(|i| &i.item));
        all.for_each(|i| look(i.project.clone(), &i.id));
        for l in items.flat_map(|i| &i.targets) {
            look(
                was.ids[l.at.project]
                    .filter(|_| l.at.project > 0)
                    .map(str::to_string),
                &l.id,
            );
        }
    }
    out
}

impl Run {
    fn of_type(
        &self,
        t: &TypeSection,
        s: &Section,
        project: Option<&str>,
        id: &str,
        out: &mut Vec<OpenRow>,
    ) {
        let label = match self.judged.types.len() {
            1 => String::new(),
            _ => t.label.clone(),
        };
        let is = |l: &Linking| l.id == id && self.of(t, s, l).0.as_deref() == project;
        // What it is a target of, with its outcome there.
        let for_items: Vec<(&Through, &StatusRow, &Linking)> = (t.through.iter())
            .flat_map(|x| x.items.iter().map(move |i| (x, i)))
            .filter_map(|(x, i)| Some((x, i, i.targets.iter().find(|l| is(l))?)))
            .collect();
        let from = out.len();
        let own =
            (t.targets.iter()).find(|r| r.item.id == id && r.item.project.as_deref() == project);
        let unlinked = || {
            let mut all = t.without_result.iter().flat_map(|w| &w.unlinked);
            all.any(|i| i.id == id && i.project.as_deref() == project)
        };
        if let Some(row) = own {
            let mut why = target_reasons(row);
            if row.outcome.is_none() {
                why.push(count_of(row.events.len(), "event"));
            }
            s.results(t, row, row.outcome, why, List::All, out);
        } else if let Some((_, _, l)) = (for_items.iter())
            // Out of scope only where every item says so: another one may lack its result.
            .min_by_key(|(_, _, l)| l.out_of_scope.is_some())
        {
            let (word, text) = without_event(t, l);
            out.push(row(2, word, text));
        } else if unlinked() {
            let none = no_link_words(t.outcome.iter().flat_map(|o| &o.through));
            out.push(row(2, Verdict::None.word(), none));
        }
        // It is the item the pane shows.
        if let Some(first) = out.get_mut(from) {
            (first.id, first.name) = (id.to_string(), String::new());
            first.title.clone_from(&label);
        }
        for x in &t.through {
            let mut items = for_items
                .iter()
                .filter(|(of, ..)| std::ptr::eq(*of, x))
                .peekable();
            if items.peek().is_none() {
                continue;
            }
            let mut heading = row(0, &format!("counts for, through {}", x.link), String::new());
            heading.text = items.clone().count().to_string();
            out.push(heading);
            out.extend(items.map(|(_, i, _)| OpenRow {
                id: i.item.id.clone(),
                project: i.item.project.clone(),
                name: qualified(&i.item),
                title: i.item.title.clone(),
                ..row(1, i.status.word(), String::new())
            }));
        }
        for x in &t.through {
            let is = |i: &&StatusRow| i.item.id == id && i.item.project.as_deref() == project;
            for i in x.items.iter().filter(is) {
                let tests = match i.targets.len() {
                    0 => String::new(),
                    n => count_of(n, "target"),
                };
                let why = i.excused_by().map(|k| match i.status {
                    Status::NoLinkNeeded => x.exceptions[k].reason.clone(),
                    _ => reason(&t.out_of_scope, k),
                });
                let mut why = vec![why.unwrap_or(tests)];
                why.extend(beside_words(i));
                why.extend(untested_words(i));
                why.retain(|w| !w.is_empty());
                out.push(OpenRow {
                    id: id.to_string(),
                    title: match t.through.len() {
                        1 => label.clone(),
                        _ => format!("{label} through {}", x.link).trim().to_string(),
                    },
                    ..row(1, i.status.word(), why.join("; "))
                });
                for l in &i.targets {
                    self.target(t, s, l, out);
                }
            }
        }
    }

    /// The project and title of the target `l` links from.
    fn of(&self, t: &TypeSection, s: &Section, l: &Linking) -> (Option<String>, String) {
        match s.row(t, l) {
            Some(r) => (r.item.project.clone(), r.item.title.clone()),
            None => self.others.get(&l.at).cloned().unwrap_or_default(),
        }
    }

    /// A target of an item, its outcome the one for that item, with every result of it.
    fn target(&self, t: &TypeSection, s: &Section, l: &Linking, out: &mut Vec<OpenRow>) {
        if let Some(r) = s.row(t, l) {
            s.results(t, r, Some(l.outcome), linking_reasons(l), List::All, out);
            return;
        }
        let (project, title) = self.of(t, s, l);
        let (word, text) = without_event(t, l);
        out.push(OpenRow {
            id: l.id.clone(),
            project,
            name: l.name.clone(),
            title,
            ..row(2, word, text)
        });
    }
}

fn row(level: u8, word: &str, text: String) -> OpenRow {
    OpenRow {
        level,
        word: word.to_string(),
        text,
        ..OpenRow::default()
    }
}

/// What there is to say of a target without an event, and why.
fn without_event(t: &TypeSection, l: &Linking) -> (&'static str, String) {
    match l.out_of_scope {
        Some(k) => (Status::OutOfScope.word(), reason(&t.out_of_scope, k)),
        None => (l.outcome.word(), linking_reasons(l).join("; ")),
    }
}

fn reason(rules: &[ScopeRule], k: usize) -> String {
    rules.get(k).map_or(String::new(), |r| r.reason.clone())
}
