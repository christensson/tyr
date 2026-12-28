//! The activity both UIs keep (the web UI's feed, the terminal UI's `A`): the changes
//! made since the UI started, who made them, and the items changed by others that the
//! user has not looked at yet (marked ●). The UIs only keep a [`Feed`], say when with
//! [`ago`] and show it; what counts as new is decided here.

use std::collections::HashSet;

use super::delta::Delta;
use super::wire::{CheckCounts, Source};

/// The changes kept: the newest since the UI started.
pub const KEPT: usize = 100;

/// Who made a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The user, in this UI.
    You,
    /// An agent, through the server's MCP endpoint.
    Agent,
    /// Anything else that changed the files: an editor, the command line.
    Disk,
}

/// Every write from the web is taken as the user's, and every one through MCP as the
/// agent's: the server has one user. A server of several users makes this
/// `By::of(source, actor, hello.user)`, telling the user's own writes from another
/// person's by the change's actor against the user the server's hello names (ADR 0020).
impl From<Source> for By {
    fn from(s: Source) -> By {
        match s {
            Source::Web => By::You,
            Source::Mcp => By::Agent,
            Source::Disk => By::Disk,
        }
    }
}

impl By {
    /// The row's word for it: "you", "agent", "disk".
    pub fn word(self) -> &'static str {
        match self {
            By::You => "you",
            By::Agent => "agent",
            By::Disk => "disk",
        }
    }

    /// Who, starting a sentence: "An agent (MCP): changed SW-1".
    pub fn who(self) -> &'static str {
        match self {
            By::You => "You",
            By::Agent => "An agent (MCP)",
            By::Disk => "A change on disk",
        }
    }
}

/// A change the activity lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    /// Its number in the feed, counting up.
    pub n: u64,
    /// When it came, in seconds since 1970.
    pub at: u64,
    pub by: By,
    pub actor: String,
    pub project: String,
    /// Added items by id: named when shown (they may have no name yet when the change
    /// comes).
    pub added: Vec<String>,
    /// Changed and removed items, named when the change came, and the files.
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub files: Vec<String>,
    /// The ids of the items added and changed: those it marks.
    pub items: Vec<String>,
    /// Opened, or never new: the user's own change, or another project's.
    pub seen: bool,
}

impl Activity {
    /// The row of a change of `project` by `by`, its changed and removed items named by
    /// `name` (id → key or short id) now, while the old names are known.
    pub fn from_delta(
        at: u64,
        by: By,
        actor: &str,
        project: &str,
        delta: &Delta,
        files: &[String],
        name: impl Fn(&str) -> String,
    ) -> Activity {
        let mut items = delta.added.clone();
        items.extend(delta.changed.iter().cloned());
        Activity {
            n: 0,
            at,
            by,
            actor: actor.to_string(),
            project: project.to_string(),
            added: delta.added.clone(),
            changed: delta.changed.iter().map(|id| name(id)).collect(),
            removed: delta.removed.iter().map(|id| name(id)).collect(),
            files: files.to_vec(),
            items,
            seen: false,
        }
    }

    /// What it did, in a line: the items named by `name` (id → key or short id), or how many
    /// where there are more than [`NAMED`].
    pub fn summary(&self, name: impl Fn(&str) -> Option<String>) -> String {
        self.says(name, NAMED)
    }

    /// [`Activity::summary`], every item and file named however many they are.
    pub fn in_full(&self, name: impl Fn(&str) -> Option<String>) -> String {
        self.says(name, usize::MAX)
    }

    fn says(&self, name: impl Fn(&str) -> Option<String>, named: usize) -> String {
        // A short id tells nobody which item is new: those without a key are counted.
        let added: Vec<Option<String>> = (self.added.iter())
            .map(|id| name(id).filter(|n| !id.starts_with(n.as_str())))
            .collect();
        // Named by a short id when it came (another project was shown): by its key now.
        let changed: Vec<Option<String>> = (self.changed.iter())
            .enumerate()
            .map(|(k, was)| {
                let id = self.items.get(self.added.len() + k);
                let now = (id.filter(|id| id.starts_with(was.as_str()))).and_then(|id| name(id));
                Some(now.unwrap_or_else(|| was.clone()))
            })
            .collect();
        let removed: Vec<Option<String>> = self.removed.iter().cloned().map(Some).collect();
        describe(&added, &changed, &removed, &self.files, named)
    }

    /// What it did, for a UI that shows another project than this change's, called `name`:
    /// by its files, as the UI holds the names of the shown project's items only.
    pub fn summary_elsewhere(&self, name: &str) -> String {
        format!("{name}: {}", describe(&[], &[], &[], &self.files, NAMED))
    }
}

/// How many items or files of a kind a line of the activity names: of more it gives the number.
pub const NAMED: usize = 3;

/// What a change did, in the activity's words: "added SW-3; changed SW-1, SW-2", or how many
/// where there are more than `named` or one has no name ("added 7 items"); of a change of no
/// item, the files. The model comes first, since it can change what every item means.
pub fn describe(
    added: &[Option<String>],
    changed: &[Option<String>],
    removed: &[Option<String>],
    files: &[String],
    named: usize,
) -> String {
    let some = |names: &[Option<String>], one: &str, many: &str| -> String {
        let all: Option<Vec<&str>> = names.iter().map(Option::as_deref).collect();
        match (all, names.len()) {
            (Some(all), n) if n <= named => all.join(", "),
            (_, 1) => format!("1 {one}"),
            (_, n) => format!("{n} {many}"),
        }
    };
    let is_model = |f: &&String| crate::model::MODEL_NAMES.contains(&f.as_str());
    let (model, files): (Vec<&String>, Vec<&String>) = files.iter().partition(is_model);
    let mut parts: Vec<String> = model.iter().map(|f| format!("changed {f}")).collect();
    let mut items = false;
    for (verb, names) in [("added", added), ("changed", changed), ("removed", removed)] {
        if !names.is_empty() {
            items = true;
            parts.push(format!("{verb} {}", some(names, "item", "items")));
        }
    }
    if !items && !files.is_empty() {
        let files: Vec<Option<String>> = files.into_iter().cloned().map(Some).collect();
        parts.push(format!("changed {}", some(&files, "file", "files")));
    }
    parts.join("; ")
}

/// What a UI says when a change in the projects `names`, which the project shown uses, left
/// the project's own files as they were and its check, before `was`, worse: such a change
/// makes no row ([`Feed::record`]), and what it did here must not pass unseen.
pub fn made_worse(names: &[String], was: &CheckCounts, now: &CheckCounts) -> Option<String> {
    let more = now.more_than(was)?;
    let place = match names {
        [] => "another project".to_string(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        _ => format!("{} projects used here", names.len()),
    };
    Some(format!("A change in {place}: check finds {more}"))
}

/// How long ago `at` was at `now` (seconds), short for a column: "now", "12 s",
/// "3 min", "2 h", "4 d". Both UIs say every age so: an activity row's, an agent's
/// request's.
pub fn ago(at: u64, now: u64) -> String {
    let s = now.saturating_sub(at);
    match s {
        0..5 => "now".into(),
        5..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        3600..86400 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86400),
    }
}

/// Whether row `a` is new on `project`: a change by others not opened yet, some of whose
/// items are still marked ● (`fresh`), or that names no item.
pub fn unseen(a: &Activity, project: &str, fresh: &HashSet<String>) -> bool {
    !a.seen
        && a.by != By::You
        && a.project == project
        && (a.items.is_empty() || a.items.iter().any(|i| fresh.contains(i)))
}

/// The changes since the UI started, newest first, and the items changed by others that
/// the user has not looked at since (marked ●).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feed {
    pub rows: Vec<Activity>,
    /// The ids of the items marked ●.
    pub fresh: HashSet<String>,
    next: u64,
}

impl Feed {
    /// Add a change while `shown` is the project shown; its number. One with no items and no
    /// files makes no row and marks nothing: it is a change of another project that this
    /// one uses, which has a row of its own. Older rows no longer
    /// new are settled as seen first, so that this change marking their items again
    /// leaves them seen. A change by others to the project shown marks its items; one by
    /// the user, or to another project, is never new. Removed items lose their mark,
    /// whoever removed them.
    pub fn record(&mut self, mut row: Activity, shown: &str) -> Option<u64> {
        if row.items.is_empty() && row.removed.is_empty() && row.files.is_empty() {
            return None;
        }
        for a in &mut self.rows {
            if !a.seen && !unseen(a, shown, &self.fresh) {
                a.seen = true;
            }
        }
        self.next += 1;
        row.n = self.next;
        row.seen = row.by == By::You || row.project != shown;
        if !row.seen {
            self.fresh.extend(row.items.iter().cloned());
        }
        self.rows.insert(0, row);
        self.rows.truncate(KEPT);
        Some(self.next)
    }

    /// Take the marks off items that are gone; whether any was marked.
    pub fn forget(&mut self, gone: &[String]) -> bool {
        let n = self.fresh.len();
        self.fresh.retain(|id| !gone.contains(id));
        self.fresh.len() != n
    }

    /// The user looked at item `id`: its mark goes. Whether it had one.
    pub fn looked_at(&mut self, id: &str) -> bool {
        self.fresh.remove(id)
    }

    pub fn is_fresh(&self, id: &str) -> bool {
        self.fresh.contains(id)
    }

    /// Open row `n`: it is seen, and so is its first item, which is returned to focus.
    pub fn open(&mut self, n: u64) -> Option<String> {
        let a = self.rows.iter_mut().find(|a| a.n == n)?;
        a.seen = true;
        let first = a.items.first().cloned();
        if let Some(i) = &first {
            self.fresh.remove(i);
        }
        first
    }

    /// Mark every change seen: the rows and the items' marks.
    pub fn mark_all_seen(&mut self) {
        self.fresh.clear();
        self.rows.iter_mut().for_each(|a| a.seen = true);
    }

    /// Empty the list, keeping the items' marks; how many items stay marked.
    pub fn clear(&mut self) -> usize {
        self.rows.clear();
        self.fresh.len()
    }

    /// Whether row `a` is new on `project` ([`unseen`]).
    pub fn is_new(&self, a: &Activity, project: &str) -> bool {
        unseen(a, project, &self.fresh)
    }

    /// How many rows are new on `project`.
    pub fn new_count(&self, project: &str) -> usize {
        self.rows.iter().filter(|a| self.is_new(a, project)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(by: By, project: &str, items: &[&str], seen: bool) -> Activity {
        Activity {
            n: 1,
            at: 0,
            by,
            actor: String::new(),
            project: project.into(),
            added: Vec::new(),
            changed: Vec::new(),
            removed: Vec::new(),
            files: vec!["a.md".into()],
            items: items.iter().map(|s| s.to_string()).collect(),
            seen,
        }
    }

    /// <tyr-item id="5c2e8f14-7a3b-4d96-b0e2-1f9a6c4d8e02" type="unittest">
    /// A change is told as the items it added, changed and removed, by key (the changed
    /// and removed ones named when it came, the added ones when shown), as a number where
    /// there are more than three of a kind or an added one has no key, else as the files it
    /// changed, counted likewise; the model first, also beside items. In full it names every
    /// one. Its age reads "now", "N s", "N min", "N h", "N d".
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
    /// </tyr-item>
    #[test]
    fn changes_are_told_by_key() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let delta = Delta {
            added: s(&["n1", "n2"]),
            changed: s(&["c1"]),
            removed: s(&["r1"]),
            files: s(&["a.md"]),
        };
        let name = |id: &str| id.to_uppercase();
        let a = Activity::from_delta(7, By::Agent, "the agent (MCP)", "p", &delta, &[], name);
        assert_eq!(a.items, s(&["n1", "n2", "c1"]));
        assert_eq!(
            (a.changed.clone(), a.removed.clone()),
            (s(&["C1"]), s(&["R1"]))
        );
        let keys = |id: &str| (id == "n1").then(|| "SW-9".to_string());
        assert_eq!(a.summary(keys), "added 2 items; changed C1; removed R1");
        let both = |id: &str| Some(id.replace('n', "SW-"));
        assert_eq!(a.summary(both), "added SW-1, SW-2; changed C1; removed R1");
        // The model first; of more than three of a kind, how many.
        let m = Activity {
            changed: s(&["SW-1", "SW-2", "SW-3", "SW-4"]),
            files: s(&["a.md", "tyr-model.yaml"]),
            ..a.clone()
        };
        assert_eq!(
            m.summary(both),
            "changed tyr-model.yaml; added SW-1, SW-2; changed 4 items; removed R1"
        );
        assert_eq!(
            m.in_full(both),
            "changed tyr-model.yaml; added SW-1, SW-2; changed SW-1, SW-2, SW-3, SW-4; removed R1"
        );
        // A test has no key: its short id says nothing.
        let tests = Activity {
            added: s(&["0a1b2c3d-1"]),
            changed: Vec::new(),
            removed: Vec::new(),
            ..a.clone()
        };
        assert_eq!(tests.summary(|id| Some(id[..8].into())), "added 1 item");
        let files =
            Activity::from_delta(7, By::Disk, "", "p", &Delta::default(), &s(&["b.md"]), name);
        assert_eq!(files.summary(|_| None), "changed b.md");
        let of = |f: &[&str]| describe(&[], &[], &[], &s(f), NAMED);
        assert_eq!(of(&["a", "b", "c", "d"]), "changed 4 files");
        assert_eq!(
            of(&["a.md", "tyr-model.yaml"]),
            "changed tyr-model.yaml; changed a.md"
        );
        assert_eq!(of(&["tyr-model.yaml"]), "changed tyr-model.yaml");
        assert_eq!(By::from(Source::Mcp).who(), "An agent (MCP)");
        assert_eq!(By::from(Source::Disk).word(), "disk");
        assert_eq!(By::from(Source::Web), By::You);
        let ages: Vec<String> = [0, 4, 5, 59, 60, 3599, 3600, 86399, 86400 * 3]
            .iter()
            .map(|s| ago(100, 100 + s))
            .collect();
        assert_eq!(
            ages,
            [
                "now", "now", "5 s", "59 s", "1 min", "59 min", "1 h", "23 h", "3 d"
            ]
        );
        assert_eq!(ago(100, 50), "now", "a clock set back");
    }

    /// <tyr-item id="dc4d683b-8cf8-42e5-a33a-1e366ab1a13f" type="unittest">
    /// An activity row is new while it is another's change to this project, not opened,
    /// and an item of it is still marked (or it names none); the user's own rows and
    /// another project's are never new, and a row once no longer new stays so.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
    /// </tyr-item>
    #[test]
    fn activity_rows_are_new_until_opened() {
        let fresh: HashSet<String> = ["a".to_string()].into();
        let none = HashSet::new();
        let agent = activity(By::Agent, "p", &["a", "b"], false);
        assert!(unseen(&agent, "p", &fresh));
        // Its items looked at elsewhere (the tree): no longer new.
        assert!(!unseen(&agent, "p", &none));
        // Opened.
        assert!(!unseen(
            &Activity {
                seen: true,
                ..agent.clone()
            },
            "p",
            &fresh
        ));
        // Another project's, the user's own.
        assert!(!unseen(&agent, "q", &fresh));
        assert!(!unseen(&activity(By::You, "p", &["a"], false), "p", &fresh));
        // A change naming no item (a file, removed items) is new until opened.
        let disk = activity(By::Disk, "p", &[], false);
        assert!(unseen(&disk, "p", &none));
        assert!(!unseen(&Activity { seen: true, ..disk }, "p", &none));
        // Its items looked at, the row is settled as seen when the next change comes:
        // marked again by it, it stays seen.
        let mut feed = Feed::default();
        feed.record(agent.clone(), "p");
        feed.record(activity(By::Disk, "p", &[], false), "p");
        assert_eq!(feed.new_count("p"), 2);
        assert!(feed.looked_at("a") && feed.looked_at("b"));
        assert!(!feed.looked_at("a"), "once");
        feed.record(activity(By::Agent, "p", &["a"], false), "p");
        let n: Vec<(u64, bool)> = feed
            .rows
            .iter()
            .map(|a| (a.n, feed.is_new(a, "p")))
            .collect();
        assert_eq!(n, [(3, true), (2, true), (1, false)]);
        assert!(feed.rows[2].seen);
    }

    /// <tyr-item id="35ef1558-a0c0-42b5-8418-adda4896276c" type="unittest">
    /// The feed marks the items of a change by others to the project shown, never the
    /// user's own or another project's; opening a row marks it seen and gives its first
    /// item, whose mark goes; "mark all seen" clears rows and marks; Clear empties the
    /// list and keeps the marks, saying how many; removed items lose their mark; it keeps
    /// the last 100 changes.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_feed_keeps_marks_and_rows() {
        let mut feed = Feed::default();
        feed.record(activity(By::You, "p", &["y"], false), "p");
        feed.record(activity(By::Agent, "q", &["q"], false), "p");
        assert!(feed.fresh.is_empty() && feed.rows.iter().all(|a| a.seen));
        let n = feed.record(activity(By::Agent, "p", &["a", "b"], false), "p");
        let n = n.unwrap();
        assert!(feed.is_fresh("a") && feed.is_fresh("b"));
        assert_eq!(feed.open(n).as_deref(), Some("a"));
        assert!(!feed.is_fresh("a") && feed.is_fresh("b"));
        assert_eq!(feed.new_count("p"), 0);
        assert_eq!(feed.open(99), None);
        feed.record(activity(By::Disk, "p", &["c"], false), "p");
        assert!(feed.forget(&["c".to_string(), "x".to_string()]));
        assert!(!feed.forget(&["x".to_string()]));
        assert_eq!(feed.clear(), 1);
        assert!(feed.rows.is_empty() && feed.is_fresh("b"));
        feed.record(activity(By::Disk, "p", &["d"], false), "p");
        feed.mark_all_seen();
        assert!(feed.fresh.is_empty() && feed.new_count("p") == 0);
        for _ in 0..KEPT + 5 {
            feed.record(activity(By::Disk, "p", &[], false), "p");
        }
        assert_eq!(feed.rows.len(), KEPT);
        assert_eq!(feed.rows[0].n, KEPT as u64 + 10);
    }

    /// <tyr-item id="10c16e58-1803-4162-817a-288914687994" type="unittest">
    /// A change of another project that the one shown uses, with no items and no files, makes
    /// no row and marks nothing; that it made the check worse is said, naming the project and
    /// what there is more and fewer of, and nothing where there is more of nothing. In a UI that
    /// shows another project, a row names its project and files, and its items by key once
    /// its project is shown.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// <tyr-link type="verifies" target="74af3048-35ac-47f1-acf6-09aae90c5228"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_elsewhere_makes_no_row() {
        let mut feed = Feed::default();
        let mut nothing = activity(By::Disk, "p", &[], false);
        nothing.files.clear();
        assert_eq!(feed.record(nothing.clone(), "p"), None);
        assert_eq!(feed, Feed::default());
        let removed = Activity {
            removed: vec!["SW-1".into()],
            ..nothing
        };
        assert_eq!(feed.record(removed, "p"), Some(1));

        let counts = |errors, gaps, warnings| CheckCounts {
            errors,
            gaps,
            warnings,
        };
        let said = |names: &[&str], was, now| {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            made_worse(&names, &was, &now)
        };
        assert_eq!(
            said(&["Pump"], counts(0, 3, 1), counts(1, 0, 3)).as_deref(),
            Some("A change in Pump: check finds 1 more error, 2 more warnings, 3 fewer gaps")
        );
        assert_eq!(
            said(&["Pump", "Valve"], counts(0, 0, 0), counts(0, 2, 0)).as_deref(),
            Some("A change in Pump and Valve: check finds 2 more gaps")
        );
        assert_eq!(
            said(&["a", "b", "c"], counts(0, 0, 0), counts(0, 0, 1)).as_deref(),
            Some("A change in 3 projects used here: check finds 1 more warning")
        );
        assert_eq!(said(&["Pump"], counts(1, 1, 1), counts(1, 1, 0)), None);

        let other = activity(By::Disk, "q", &["a"], false);
        assert_eq!(other.summary_elsewhere("Pump"), "Pump: changed a.md");
        // Once its project is shown, its items have names.
        let delta = Delta {
            changed: vec!["0a1b2c3d-1".into()],
            ..Default::default()
        };
        let short = |id: &str| id[..8].to_string();
        let row = Activity::from_delta(0, By::Disk, "", "q", &delta, &[], short);
        assert_eq!(row.summary(|_| None), "changed 0a1b2c3d");
        assert_eq!(row.summary(|_| Some("SW-1".into())), "changed SW-1");
    }
}
