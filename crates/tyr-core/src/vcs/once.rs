//! Each question once ([`once`], ADR 0007): what git answered is kept for the length of one
//! command or request, whose parts then speak of one state. What is kept is git's own output;
//! what tyr looks at itself (ADR 0061) is looked at each time.
//!
//! The dangerous error is an answer kept too long: a commit, a moved tag or an edited file
//! that a report does not see. So nothing is kept without a [`Once`], which lives on the stack
//! of what it is for; a write ends what it may change ([`forget_work_tree`]), and a write lock
//! gained ends all ([`forget`]), since another writer may have been there while it was waited
//! for, and so does a pipe read to its end. A caller without a [`Once`] is slow, never wrong.

use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::rc::Rc;

use super::git::Cat;

/// The most bytes of answers kept: what is more is asked again.
const MOST_BYTES: usize = 32 * 1024 * 1024;

/// The most running `git cat-file` kept, one per folder: each is a process.
const MOST_CATS: usize = 16;

/// The questions whose answer is of the history alone, by git's subcommand: they stay when a
/// file is written. Any other may be of the work tree.
const OF_HISTORY: [&str; 9] = [
    "rev-parse",
    "cat-file",
    "log",
    "ls-tree",
    "describe",
    "for-each-ref",
    "merge-base",
    "grep",
    "rev-list",
];

/// What git answered in a folder, by its arguments.
type Answers = HashMap<Vec<String>, Rc<Output>>;

#[derive(Default)]
struct Asked {
    answers: HashMap<PathBuf, Answers>,
    bytes: usize,
    cats: HashMap<PathBuf, Cat>,
}

thread_local! {
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

/// While it lives, this thread asks git each question once ([`once`]).
#[must_use]
pub struct Once {
    outermost: bool,
    /// Of this thread: not to be sent to another.
    _here: PhantomData<*const ()>,
}

/// Ask git each question once on this thread while what this gives lives: for one command or
/// one request, never for longer, since a kept answer does not see a commit or a moved tag. One
/// inside another ends with the outer one.
pub fn once() -> Once {
    let outermost = ASKED.with_borrow_mut(|a| {
        let none = a.is_none();
        a.get_or_insert_default();
        none
    });
    Once {
        outermost,
        _here: PhantomData,
    }
}

impl Drop for Once {
    fn drop(&mut self) {
        if self.outermost {
            drop(ASKED.take());
        }
    }
}

/// Whether answers are kept on this thread now.
pub(super) fn keeping() -> bool {
    ASKED.with_borrow(Option::is_some)
}

/// Ask everything again: others may have written, or a front end that goes on for long begins,
/// for which nothing is to be kept, also not under a [`Once`] around it.
pub(crate) fn forget() {
    let was = ASKED.with_borrow_mut(|a| a.as_mut().map(std::mem::take));
    drop(was);
}

/// Keep nothing on this thread from here on, whoever holds a [`Once`]: a front end begins that
/// goes on while the history changes.
pub fn keep_nothing() {
    drop(ASKED.take());
}

/// A file was or is about to be written: what git said of the work tree is asked again.
pub(crate) fn forget_work_tree() {
    ASKED.with_borrow_mut(|a| {
        let Some(a) = a else { return };
        let mut bytes = 0;
        for answers in a.answers.values_mut() {
            answers.retain(|args, out| {
                let stays = args.first().is_some_and(|q| OF_HISTORY.contains(&&**q));
                bytes += if stays { size(out) } else { 0 };
                stays
            });
        }
        a.bytes = bytes;
    });
}

fn size(out: &Output) -> usize {
    out.stdout.len() + out.stderr.len()
}

/// What git answered to `args` in `root` already.
pub(super) fn kept(root: &Path, args: &[&str]) -> Option<Rc<Output>> {
    ASKED.with_borrow(|a| {
        let answers = a.as_ref()?.answers.get(root)?;
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        answers.get(&args).cloned()
    })
}

/// Keep what git answered to `args` in `root`, a refusal too.
pub(super) fn keep(root: &Path, args: &[&str], out: &Rc<Output>) {
    ASKED.with_borrow_mut(|a| {
        let Some(a) = a else { return };
        if a.bytes + size(out) > MOST_BYTES {
            return;
        }
        a.bytes += size(out);
        let args = args.iter().map(|a| a.to_string()).collect();
        let answers = a.answers.entry(root.to_path_buf()).or_default();
        answers.insert(args, out.clone());
    });
}

/// The running `git cat-file` of `root`, shared by all who read there meanwhile; one of the
/// caller's own when nothing is kept, or enough of them run.
pub(super) fn cat(root: &Path) -> Cat {
    ASKED.with_borrow_mut(|a| match a {
        Some(a) if a.cats.len() < MOST_CATS || a.cats.contains_key(root) => {
            a.cats.entry(root.to_path_buf()).or_default().clone()
        }
        _ => Cat::default(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Value, json};

    use super::*;
    use crate::api::events::{EventsArgs, Status, judge_with};
    use crate::api::report::{ReportArgs, report};
    use crate::api::{Access, Workspace, ops};
    use crate::vcs::testing::{git, has_git};
    use crate::vcs::{Git, Reads, Vcs, take_runs, take_runs_in};

    fn id(kind: char, n: usize) -> String {
        format!("{kind}{n:07x}-0000-4000-8000-000000000000")
    }

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: test\n  - name: req\n",
        "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
        "event_sources:\n  - name: run\n    default_event: result\n",
        "    fields: [{name: commit, type: string, role: commit}]\n",
        "events:\n  - name: result\n    targets: test\n",
        "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
    );

    /// `n` requirements, each with `text`, in `reqs.md` of the project in `dir`.
    fn requirements(dir: &Path, n: usize, text: &str) {
        let all: String = (0..n)
            .map(|k| {
                let id = id('a', k);
                format!("<tyr-item id=\"{id}\" type=\"req\">\nR {k}\n\n{text}\n</tyr-item>\n\n")
            })
            .collect();
        std::fs::write(dir.join("reqs.md"), all).unwrap();
    }

    /// A project of `n` requirements and a test of each in `dir`, with `more` in its model.
    fn project(dir: &Path, n: usize, more: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), format!("{MODEL}{more}")).unwrap();
        requirements(dir, n, "Within 9 s.");
        let tests: String = (0..n)
            .map(|k| {
                let (test, req) = (id('b', k), id('a', k));
                format!(
                    "<tyr-item id=\"{test}\" type=\"test\">\nT {k}\n\
                     <tyr-link type=\"verifies\" target=\"{req}\"/>\n</tyr-item>\n\n"
                )
            })
            .collect();
        std::fs::write(dir.join("tests.md"), tests).unwrap();
    }

    fn commit(dir: &Path) -> String {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn top(d: &tempfile::TempDir) -> PathBuf {
        crate::store::canonical(d.path()).unwrap()
    }

    /// Of the runs since the last call, how many; none was asked twice in one folder.
    fn asked(what: &str) -> usize {
        let runs = take_runs_in();
        let mut seen = std::collections::HashSet::new();
        for r in &runs {
            assert!(seen.insert(r), "{what}: asked twice: {r:?}\n{runs:#?}");
        }
        runs.len()
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a01" type="unittest">
    /// `report --base` and `--since` of a product with linked projects in its repository ask git
    /// nothing twice in one folder. They start it as often for 3 items as for 300, and each
    /// linked project adds the same number of starts.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_report_asks_each_question_once() {
        if !has_git() {
            return;
        }
        let starts = |linked: usize, n: usize, since: bool| {
            let d = tempfile::tempdir().unwrap();
            let top = top(&d);
            let listed: String = (0..linked)
                .map(|k| format!("  - {{id: x/l{k}, path: ../l{k}}}\n"))
                .collect();
            let listed = match linked {
                0 => String::new(),
                _ => format!("id: x/p\nexternals:\n{listed}"),
            };
            project(&top.join("p"), n, &format!("vcs: git\n{listed}"));
            (0..linked).for_each(|k| {
                project(
                    &top.join(format!("l{k}")),
                    n,
                    &format!("id: x/l{k}\nvcs: git\n"),
                )
            });
            git(&top, &["init", "-q"]);
            commit(&top);
            requirements(&top.join("p"), n, "Within 5 s.");
            commit(&top);
            let _ = take_runs_in();
            let _once = once();
            let ws = Workspace::open(&top.join("p"), Access::ReadOnly).unwrap();
            let rev = Some("HEAD~1".to_string());
            let (base, since) = if since { (None, rev) } else { (rev, None) };
            let args = ReportArgs {
                base,
                since,
                ..Default::default()
            };
            let r = serde_json::to_value(report(&ws, &args).unwrap()).unwrap();
            let said = r.to_string();
            assert!(
                said.contains(&id('a', 0)) && said.contains("modified"),
                "{r:#}"
            );
            asked("report")
        };
        for since in [false, true] {
            let few = starts(1, 3, since);
            assert_eq!(few, starts(1, 300, since), "with the items");
            let (two, three) = (starts(2, 3, since), starts(3, 3, since));
            assert_eq!(two - few, three - two, "each linked project the same");
        }
    }

    /// The results of a run whose tests passed at each of `commits`.
    fn run(dir: &Path, n: usize, commits: &[&str]) {
        let mut log = String::new();
        for c in commits {
            log += &format!("<tyr-event-source type=\"run\" commit=\"{c}\"/>\n");
            for k in 0..n {
                let test = id('b', k);
                log += &format!("<tyr-event target=\"{test}\" status=\"passed\"/>\n");
            }
        }
        std::fs::write(dir.join(".git/run.log"), log).unwrap();
    }

    /// How many passes `events` calls out of date, and whether it says that files changed since the
    /// commit of the run.
    fn judged(ws: &Workspace) -> (usize, bool) {
        let args = EventsArgs {
            paths: vec![".git/run.log".into()],
            ..Default::default()
        };
        let r = judge_with(ws, &args, &mut Default::default()).unwrap();
        let counts = &r.types[0].through[0].counts;
        let noted = r.notes.iter().any(|n| n.contains("uncommitted changes"));
        let outdated = counts.get(&Status::OutdatedPass).copied().unwrap_or(0);
        (outdated, noted)
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a02" type="unittest">
    /// `events` of runs on 1, 2 and 3 earlier commits asks git nothing twice, lists the files of
    /// the work tree once, and starts git the same small number of times more for each commit.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_run_asks_each_question_once() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = top(&d);
        project(&dir, 2, "vcs: git\n");
        git(&dir, &["init", "-q"]);
        let mut commits = Vec::new();
        for k in 0..4 {
            requirements(&dir, 2, &format!("Within {k} s."));
            commits.push(commit(&dir));
        }
        let starts: Vec<usize> = (1..4)
            .map(|n| {
                let named: Vec<&str> = commits[..n].iter().map(String::as_str).collect();
                run(&dir, 2, &named);
                let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
                let _ = take_runs_in();
                let _once = once();
                assert_eq!(judged(&ws).0, 2);
                let listed = |r: &&crate::vcs::Run| r.1[0] == "ls-files";
                let runs = take_runs_in();
                assert_eq!(runs.iter().filter(listed).count(), 1, "{runs:#?}");
                let all = runs.iter().collect::<std::collections::HashSet<_>>().len();
                assert_eq!(all, runs.len(), "{runs:#?}");
                runs.len()
            })
            .collect();
        assert_eq!(starts[1] - starts[0], starts[2] - starts[1], "{starts:?}");
        assert!(starts[1] - starts[0] <= 6, "{starts:?}");
    }

    /// The items that operation `name` lists as changed, by their short ids, with `args`.
    fn changed(ws: &mut Workspace, name: &str, args: Value) -> usize {
        let r = ops::find(name).unwrap().run(ws, args).unwrap().to_json();
        let key = if name == "diff" { "items" } else { "changed" };
        r[key].as_array().unwrap_or_else(|| panic!("{r:#}")).len()
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a03" type="unittest">
    /// Of two operations on one workspace the second sees what happened between them: an edited
    /// file, `git add`, a commit, a moved tag, a switched branch, and a file marked
    /// `assume-unchanged` and then edited; and a pass that was current is out of date once its
    /// requirement changed. Without `vcs:` each says what to set, and git is not started.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_next_operation_sees_what_changed() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = top(&d);
        project(&dir, 2, "vcs: git\n");
        git(&dir, &["init", "-q"]);
        let first = commit(&dir);
        git(&dir, &["tag", "v1"]);
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let both = |ws: &mut Workspace, base: Option<&str>| {
            ws.refresh().unwrap();
            let args = json!({ "base": base });
            let n = changed(ws, "impact", args.clone());
            assert_eq!(changed(ws, "diff", args), n);
            n
        };
        let commits = |ws: &mut Workspace| {
            let r = ops::find("log").unwrap().run(ws, json!({})).unwrap();
            r.to_json()["commits"].as_array().unwrap().len()
        };
        let work_tree = |ws: &mut Workspace| {
            let args = json!({});
            let r = ops::find("log").unwrap().run(ws, args).unwrap().to_json();
            r["working_tree"].as_array().is_some_and(|a| !a.is_empty())
        };
        run(&dir, 2, &[&first]);
        assert_eq!((both(&mut ws, None), commits(&mut ws)), (0, 1));
        assert_eq!(judged(&ws), (0, false));
        // A file edited, then added to the index: against the last commit the same change.
        requirements(&dir, 2, "Within 5 s.");
        assert_eq!(both(&mut ws, None), 2);
        assert!(work_tree(&mut ws));
        assert_eq!(judged(&ws), (0, true));
        git(&dir, &["add", "-A"]);
        assert_eq!(both(&mut ws, None), 2);
        // Committed.
        commit(&dir);
        assert_eq!((both(&mut ws, None), commits(&mut ws)), (0, 2));
        assert_eq!(judged(&ws), (2, false), "the passes are out of date");
        // A tag moved.
        assert_eq!(both(&mut ws, Some("v1")), 2);
        git(&dir, &["tag", "-f", "v1"]);
        assert_eq!(both(&mut ws, Some("v1")), 0);
        // Another branch.
        git(&dir, &["checkout", "-q", "-b", "old", &first]);
        assert_eq!((both(&mut ws, Some("v1")), commits(&mut ws)), (2, 1));
        assert_eq!(judged(&ws), (0, false));
        // Marked, and edited.
        git(&dir, &["update-index", "--assume-unchanged", "reqs.md"]);
        assert_eq!(both(&mut ws, None), 0);
        requirements(&dir, 2, "Within 7 s.");
        assert_eq!(both(&mut ws, None), 2);
        assert_eq!(judged(&ws), (0, true));

        project(&dir, 2, "");
        ws.refresh().unwrap();
        let _ = take_runs();
        for name in ["impact", "diff", "log"] {
            let e = ops::find(name).unwrap().run(&mut ws, json!({}));
            assert!(
                e.err().unwrap().message.contains("add `vcs: git`"),
                "{name}"
            );
        }
        assert_eq!(take_runs().len(), 0);
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a13" type="unittest">
    /// A commit that lands between two questions of one command: a pass of a requirement that was
    /// changed and not committed at the first is not counted as current by it, and `HEAD~1` and
    /// `@~1` are counted from the commit that `HEAD` was first.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_between_two_questions_hides_no_change() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = top(&d);
        project(&dir, 2, "vcs: git\n");
        git(&dir, &["init", "-q"]);
        let first = commit(&dir);
        let second = commit(&dir);
        requirements(&dir, 2, "Within 5 s.");
        run(&dir, 2, &[&second]);
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let git_of = Git::open(&dir).unwrap();
        let _once = once();
        assert_eq!(git_of.last_commit().unwrap(), Some(second.clone()));
        let third = commit(&dir);
        let r = git_of
            .revision(&Reads::new(&ws.project().model, &ws.project().known_files))
            .unwrap();
        assert_eq!((r.commit, r.dirty), (Some(second.clone()), true));
        let (outdated, noted) = judged(&ws);
        assert!(outdated == 2 || noted, "a pass of what it was before");
        for rev in ["HEAD~1", "@~1", "HEAD^", "@^"] {
            assert_eq!(git_of.commit(rev).unwrap(), first, "{rev}");
        }
        forget();
        assert_eq!(git_of.commit("HEAD~1").unwrap(), second);
        assert_eq!(git_of.commit("@").unwrap(), third);
        assert!(git_of.commit("nothing~1").is_err());
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a14" type="unittest" runs_on="linux, macos">
    /// Results read from a pipe, whose tests run for long: a requirement changed at the start and
    /// committed before the pipe ends makes the passes of the commit before out of date, although
    /// git was asked for the last commit before the read.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn what_waits_for_a_pipe_asks_again() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = top(&d);
        project(&dir, 2, "vcs: git\n");
        git(&dir, &["init", "-q"]);
        let first = commit(&dir);
        requirements(&dir, 2, "Within 5 s.");
        run(&dir, 2, &[&first]);
        let (log, pipe) = (dir.join(".git/run.log"), dir.join(".git/pipe"));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let _once = once();
        assert_eq!(Git::open(&dir).unwrap().last_commit().unwrap(), Some(first));
        let (repo, to) = (dir.clone(), pipe.clone());
        let tests = std::thread::spawn(move || {
            commit(&repo);
            std::fs::write(to, std::fs::read(log).unwrap()).unwrap();
        });
        let args = EventsArgs {
            paths: vec![".git/pipe".into()],
            ..Default::default()
        };
        let r = judge_with(&ws, &args, &mut Default::default()).unwrap();
        tests.join().unwrap();
        let counts = &r.types[0].through[0].counts;
        assert_eq!(counts.get(&Status::OutdatedPass), Some(&2), "{counts:?}");
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a04" type="unittest">
    /// While answers are kept, all speak of the commit that `HEAD` or a tag was first, also a
    /// file read later by that name; a file tyr writes shows in the next comparison; a write
    /// lock gained has everything asked again; one inside another ends with the outer one, also
    /// where a read is stopped by unwinding, and then nothing is kept, nor for a front end that
    /// goes on; what git says in one folder is not taken for another.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn answers_are_kept_and_end() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let (dir, other) = (top(&d).join("one"), top(&d).join("two"));
        for (dir, text) in [(&dir, "one"), (&other, "other")] {
            std::fs::create_dir(dir).unwrap();
            std::fs::write(dir.join("tyr-model.yaml"), format!("{MODEL}vcs: git\n")).unwrap();
            std::fs::write(dir.join("a.md"), text).unwrap();
            git(dir, &["init", "-q"]);
        }
        let model = crate::model::Model::load(&dir.join("tyr-model.yaml")).unwrap();
        let (first, elsewhere) = (commit(&dir), commit(&other));
        git(&dir, &["tag", "v1"]);
        let head = |dir: &Path| Git::open(dir).unwrap().last_commit().unwrap().unwrap();
        let read = |rev: &str| {
            Git::open(&dir)
                .unwrap()
                .read_at(Some(rev), "a.md")
                .unwrap()
                .unwrap()
        };
        let changes = || {
            let files = ["a.md".to_string()];
            let g = Git::open(&dir).unwrap();
            g.changed("HEAD", None, &Reads::new(&model, &files))
                .unwrap()
                .len()
        };
        let next = |text: &str| {
            std::fs::write(dir.join("a.md"), text).unwrap();
            let id = commit(&dir);
            git(&dir, &["tag", "-f", "v1"]);
            id
        };

        let outer = once();
        assert_eq!((head(&dir), head(&other)), (first.clone(), elsewhere));
        assert_eq!((read("v1"), changes()), ("one".to_string(), 0));
        let second = next("two");
        assert_eq!(
            (head(&dir), read("HEAD"), read("v1")),
            (first, "one".into(), "one".into())
        );
        assert_eq!(changes(), 0, "as it was at the start");
        {
            let _inner = once();
        }
        assert_eq!(read("HEAD"), "one", "the outer one goes on");
        // Written by tyr: the work tree is looked at again, against the same commit.
        let was = crate::edit::Was::Text(b"two");
        crate::edit::write_atomic(&model, &dir.join("a.md"), was, b"three").unwrap();
        assert_eq!((changes(), read("HEAD")), (1, "one".into()));
        // The lock: another may have written while it was waited for.
        let lock = crate::lock::WriteLock::acquire(&dir).unwrap();
        assert_eq!((head(&dir), read("v1")), (second, "two".into()));
        drop(lock);
        let third = next("four");
        let stopped = std::panic::catch_unwind(|| {
            let _inner = once();
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(stopped.is_err() && read("HEAD") == "two");
        keep_nothing();
        assert_eq!((head(&dir), read("v1")), (third, "four".into()));
        let _ = next("five");
        assert_eq!(read("HEAD"), "five", "nothing is kept");
        drop(outer);
        let stopped = std::panic::catch_unwind(|| {
            let _once = once();
            assert_eq!(read("HEAD"), "five");
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(stopped.is_err() && !keeping());
        next("six");
        assert_eq!(read("HEAD"), "six");
    }

    /// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a05" type="unittest">
    /// At most 32 MB of answers are kept, and at most 16 running `git cat-file`; a write lets
    /// what git said of the work tree go and keeps what it said of the history.
    /// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_kept_is_bounded() {
        let answer = |bytes: usize| {
            Rc::new(Output {
                status: Default::default(),
                stdout: vec![b'x'; bytes],
                stderr: Vec::new(),
            })
        };
        let root = Path::new("p");
        keep(root, &["log"], &answer(1));
        assert!(kept(root, &["log"]).is_none(), "nobody asked to keep it");
        let _once = once();
        keep(root, &["diff", "x"], &answer(MOST_BYTES - 1));
        keep(root, &["log"], &answer(1));
        keep(root, &["ls-files"], &answer(1));
        let has = |args: &[&str]| kept(root, args).is_some();
        assert!(has(&["diff", "x"]) && has(&["log"]) && !has(&["ls-files"]));
        assert!(kept(Path::new("q"), &["log"]).is_none());
        forget_work_tree();
        assert!(!has(&["diff", "x"]) && has(&["log"]));
        keep(root, &["status"], &answer(MOST_BYTES - 1));
        assert!(has(&["status"]), "its room is free again");
        for n in 0..MOST_CATS {
            let _ = cat(&PathBuf::from(n.to_string()));
        }
        assert!(Rc::ptr_eq(&cat(Path::new("0")), &cat(Path::new("0"))));
        assert!(!Rc::ptr_eq(&cat(Path::new("no")), &cat(Path::new("no"))));
    }
}
