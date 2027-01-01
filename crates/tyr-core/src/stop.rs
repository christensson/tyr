//! Stopping a read that nobody waits for any more (ADR 0020): a server sets a flag, and the
//! read ends at the next place that looks at it ([`here`]).
//!
//! The read ends by unwinding, not by an error. An error would pass places that keep it (the
//! answers of a snapshot's queries, its check), that turn it into a finding or that leave it
//! out, and what they made of it would be given to every other reader. Unwinding passes them
//! all: what is computed once and kept stays not computed, and the next reader computes it.
//! This is the only file that unwinds on purpose (a test holds the others to it).
//!
//! Only a read is ever run under a flag, on the one thread that runs it: never a write, a
//! scan of a served project or a rescan, which would leave half of their work behind.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// Set by whoever may stop the read, and never cleared.
pub type Flag = Arc<AtomicBool>;

/// How many reads of this process were stopped on their way.
static STOPPED: AtomicUsize = AtomicUsize::new(0);

/// How many reads of this process were stopped on their way, for the front ends' tests.
#[doc(hidden)]
pub fn stopped() -> usize {
    STOPPED.load(Relaxed)
}

/// Whoever waits for a read's answer: when it goes, the read is to stop.
#[derive(Default)]
pub struct Waiting(Flag);

impl Waiting {
    pub fn flag(&self) -> Flag {
        self.0.clone()
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

thread_local! {
    static FLAG: RefCell<Option<Flag>> = const { RefCell::new(None) };
}

/// What a stopped read unwinds with.
struct Stopped;

/// What the read `f` gives; `None` when `flag` was set before it ended. Any other panic
/// goes on.
pub fn with<T>(flag: &Flag, f: impl FnOnce() -> T) -> Option<T> {
    struct Back(Option<Flag>);
    impl Drop for Back {
        fn drop(&mut self) {
            FLAG.set(self.0.take());
        }
    }
    if flag.load(Relaxed) {
        return None;
    }
    let _back = Back(FLAG.replace(Some(flag.clone())));
    // Safe to go on after: a snapshot is immutable but for what is computed once, and its
    // locks are taken also after a panic.
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(out) => Some(out),
        Err(e) if e.is::<Stopped>() => {
            STOPPED.fetch_add(1, Relaxed);
            None
        }
        Err(e) => resume_unwind(e),
    }
}

/// End this thread's read when it is to stop. Without a flag this costs next to nothing.
pub fn here() {
    if asked() {
        resume_unwind(Box::new(Stopped));
    }
}

/// Whether this thread's read is to stop: for code that may not be unwound through, which
/// returns to where [`here`] can be called.
pub(crate) fn asked() -> bool {
    #[cfg(test)]
    tests::look();
    FLAG.with_borrow(|f| f.as_ref().is_some_and(|f| f.load(Relaxed)))
}

/// Whether this thread runs something that may be stopped: no write may start there.
pub(crate) fn may_stop() -> bool {
    FLAG.with_borrow(Option::is_some)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::panic::catch_unwind;

    use serde_json::{Value, json};

    use super::*;
    use crate::api::{Access, Workspace, ops};

    thread_local! {
        /// At which look, counted down, the flag of this thread's read is set.
        static LOOKS: Cell<usize> = const { Cell::new(0) };
        /// The most git runs between two looks of this thread, while a test counts them.
        static RUNS: Cell<Option<usize>> = const { Cell::new(None) };
    }

    /// One look at the flag: sets it when it is the one to.
    pub(super) fn look() {
        if let Some(most) = RUNS.get() {
            RUNS.set(Some(most.max(crate::vcs::take_runs().len())));
        }
        let left = LOOKS.get();
        LOOKS.set(left.saturating_sub(1));
        if left == 1 {
            FLAG.with_borrow(|f| f.iter().for_each(|f| f.store(true, Relaxed)));
        }
    }

    const MODEL: &str = concat!(
        "vcs: git\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        "  - {name: test}\n",
        "links:\n  - name: verifies\n    from: test\n    to: req\n    review: true\n",
        "    require_incoming: {severity: warn, except: [{items: 'title == \"R3\"', reason: R.}]}\n",
        "event_sources:\n  - {name: run, default_event: result, fields: [{name: commit, type: string, role: commit}]}\n",
        "events:\n  - name: result\n    targets: test\n",
        "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        "    out_of_scope:\n      - {items: 'links.exists(l, l.type == \"x\")', reason: O.}\n",
    );

    /// A project in git: requirements of which a test verifies one, reviewed as it was
    /// before its text changed, and a list a query writes.
    fn project() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        let id = |n: usize| format!("{n:08x}-0000-4000-8000-000000000000");
        let git = |args: &[&str]| {
            let out = crate::vcs::command_outside_repository("git")
                .args(["-c", "user.name=A", "-c", "user.email=a@example.com"])
                .args(args)
                .current_dir(dir)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        git(&["init", "-q"]);
        for version in 1..=3 {
            let mut doc = String::from(
                "# R\n\n<tyr-list>\n<tyr-query q='links.all(l, l.type != \"x\") && type == \"req\"'/>\n</tyr-list>\n\n",
            );
            for n in 1..=3 {
                doc += &format!(
                    "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\nR{n}\n\nIn version {version}.\n</tyr-item>\n\n",
                    id(n)
                );
            }
            doc += &format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
                id(9),
                id(1)
            );
            std::fs::write(dir.join("r.md"), doc).unwrap();
            if version == 1 {
                let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
                let args = json!({"items": [id(9)]});
                ops::find("review").unwrap().run(&mut ws, args).unwrap();
            }
            git(&["add", "-A"]);
            git(&["commit", "-qm", &format!("Version {version}")]);
        }
        std::fs::write(
            dir.join("run.log"),
            format!(
                "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
                id(9)
            ),
        )
        .unwrap();
        // A run of the version before, whose items are read to compare them.
        let old = std::fs::read_to_string(dir.join("run.log")).unwrap();
        let head = crate::vcs::testing::git(dir, &["rev-parse", "HEAD~1"]);
        let old = old.replace(
            "\"run\"/>",
            &format!("\"run\" commit=\"{}\"/>", head.trim()),
        );
        std::fs::write(dir.join("old.log"), old).unwrap();
        d
    }

    /// <tyr-item id="5da41666-dfed-4371-97d3-b1f4defa5e4b" type="unittest">
    /// A read stopped at any of the places where it looks gives nothing, and leaves nothing
    /// in the snapshot: it answers the same read then as one never stopped. So for `check`, `coverage`, `list` with a query and
    /// with words, `doc` with a query's list, `events`, also while it reads the version a run was
    /// made on, `log`, `diff`, `impact` and
    /// `review` with `list`, each of which looks at least once; `find` stops too.
    /// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_stopped_read_leaves_nothing() {
        let d = project();
        let open = || Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let reads: [(&str, Value); 12] = [
            ("check", json!({})),
            ("coverage", json!({})),
            (
                "list",
                json!({"query": "links.exists(l, l.type == 'verifies')"}),
            ),
            (
                "list",
                json!({"type": ["tyr-doc"], "query": "name == 'r.md'"}),
            ),
            ("list", json!({"search": "version"})),
            ("doc", json!({"file": "r.md"})),
            ("events", json!({"paths": ["run.log"]})),
            ("events", json!({"paths": ["old.log"]})),
            ("log", json!({"patch": true})),
            ("diff", json!({"base": "HEAD~2"})),
            ("impact", json!({"base": "HEAD~1"})),
            ("review", json!({"list": true})),
        ];
        let mut looks = Vec::new();
        for (name, args) in reads {
            let op = ops::find(name).unwrap();
            assert!(op.stoppable(&args), "{name}");
            let ask = |ws: &Workspace, look: usize| {
                let mut ws = ws.clone();
                LOOKS.set(look);
                let out = with(&Flag::default(), || op.run(&mut ws, args.clone()));
                LOOKS.set(0);
                out.map(|o| o.unwrap().to_json())
            };
            let want = ask(&open(), 0).unwrap();
            let mut stopped = 0;
            loop {
                let ws = open();
                if ask(&ws, stopped + 1).is_some() {
                    break;
                }
                stopped += 1;
                assert_eq!(ask(&ws, 0).unwrap(), want, "{name} after look {stopped}");
            }
            assert!(stopped > 0, "{name} never looks");
            if name == "events" {
                looks.push(stopped);
            }
        }
        // Before the commit is compared, and at the one file that it holds otherwise; before the
        // version, at its three files that differ (the logs are new), before its scan, and at
        // each of the two items compared; and at the one directory each time the work tree is
        // compared: with the last commit and with the version. No changes are not committed: the
        // logs, not added, are none of the project's files.
        assert_eq!(looks[1] - looks[0], 11, "the version of a run: {looks:?}");
        let ws = open();
        let args = crate::api::wire::FindArgs {
            words: "version".into(),
            ..Default::default()
        };
        LOOKS.set(2);
        let found = with(&Flag::default(), || crate::api::find::find(&ws, &args));
        LOOKS.set(0);
        assert!(found.is_none(), "find goes on");
    }

    /// <tyr-item id="6c8a4f95-69ec-4f20-9eb8-e86e98b6f78a" type="unittest">
    /// The search for the versions that links were reviewed against looks whether it is still
    /// wanted between the files the links are written in, so that one that was abandoned ends
    /// after a few runs of git, however many files are left.
    /// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_abandoned_search_for_reviewed_versions_stops() {
        const FILES: usize = 12;
        let d = project();
        let dir = d.path();
        let git = |args: &[&str]| crate::vcs::testing::git(dir, args);
        let r3 = "00000003-0000-4000-8000-000000000000";
        for n in 0..FILES {
            let test = format!(
                "<tyr-item id=\"{:08x}-0000-4000-8000-000000000000\" type=\"test\">\nT\n<tyr-link type=\"verifies\" target=\"{r3}\"/>\n</tyr-item>\n",
                100 + n
            );
            std::fs::write(dir.join(format!("t{n}.md")), test).unwrap();
        }
        let review = ops::find("review").unwrap();
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        review.run(&mut ws, json!({"items": ["."]})).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "Reviewed"]);
        let doc = std::fs::read_to_string(dir.join("r.md")).unwrap();
        std::fs::write(dir.join("r.md"), doc.replace("version 3", "version 4")).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "Version 4"]);

        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let _ = crate::vcs::take_runs();
        RUNS.set(Some(0));
        let listed = review
            .run(&mut ws, json!({"list": true}))
            .unwrap()
            .to_json();
        look();
        let most = RUNS.take().unwrap();
        let versions = (listed["links"].as_array().unwrap().iter())
            .filter(|l| l["reviewed_version"].is_object())
            .count();
        assert_eq!(versions, FILES + 1);
        // One search in one file, and the two versions of it that are compared.
        assert!((1..=4).contains(&most), "{most} runs without a look");
    }

    /// <tyr-item id="eb50bff6-3bdf-44fd-833f-684e42586133" type="unittest">
    /// A read is stopped only under its own flag: one whose flag is set already doesn't
    /// start, without a flag nothing stops, a panic goes through as it was, and after each
    /// the thread is as before. An operation that writes, or looks at what a write would do,
    /// is none that may be stopped, and a file written in one that may is a fault that
    /// debug builds refuse. Only this file unwinds on purpose.
    /// <tyr-link type="verifies" target="de1bb4bc-60d4-4a50-8bc8-e608134b5634"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_reads_are_stopped() {
        let set = Flag::new(true.into());
        assert_eq!(with(&set, || panic!("started")), None::<()>);
        here();
        let flag = Flag::default();
        assert_eq!(with(&flag, || (may_stop(), asked())), Some((true, false)));
        let stopped = with(&flag, || {
            flag.store(true, Relaxed);
            here();
        });
        assert_eq!((stopped, may_stop()), (None, false));
        let e = catch_unwind(|| with(&Flag::default(), || std::panic::panic_any(7))).unwrap_err();
        assert_eq!((e.downcast_ref(), may_stop()), (Some(&7), false));

        for op in ops::operations() {
            let reads = matches!(op.kind, ops::Kind::Read);
            assert_eq!(
                op.stoppable(&json!({})),
                reads || op.name == "review",
                "{}",
                op.name
            );
        }
        let stoppable = |name: &str, args: Value| ops::find(name).unwrap().stoppable(&args);
        assert!(!stoppable("review", json!({"items": ["R-1"]})));
        assert!(!stoppable("set", json!({"items": ["R-1"], "check": true})));

        if cfg!(debug_assertions) {
            let d = tempfile::tempdir().unwrap();
            let f = d.path().join("f");
            let write = || with(&Flag::default(), || crate::store::replace_atomic(&f, b"x"));
            assert!(catch_unwind(AssertUnwindSafe(write)).is_err());
            assert!(!f.exists());
        }
        for (rel, text) in crate::tests::core_sources() {
            let unwinds = text.contains("resume_unwind") || text.contains("catch_unwind");
            assert_eq!(unwinds, rel == "stop.rs", "{rel}");
        }
    }
}
