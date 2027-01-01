//! Which items a run's passes are about read otherwise in the working tree than in the last
//! commit, which the run names: whether it saw them so, nobody can tell. Of the files that
//! differ, which `outdated` asked version control for, the texts of that commit are read in one
//! go, and only where an item that a pass is about stands in one of them. A test whose link to
//! such an item is not in that commit is named too: with it, the pass says more than the run.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use super::outdated::{Head, Run, reads_the_same};
use super::younger::{Had, had};
use super::{Judged, TypeSection, Verdict, view};
use crate::graph::{Graph, ItemRef};
use crate::model::split_qualified;
use crate::review;
use crate::scan::{Item, Project};
use crate::vcs::{FileChange, FileStatus};

impl Judged<'_> {
    /// The names of the items of project `k` that a pass of a run at `h`, its last commit, is
    /// about (a test that passed, an item it links to) and that `changes`, the files that differ
    /// from that commit, hold otherwise than it does, or that it does not hold; also the tests
    /// whose link to the item it does not hold.
    pub(super) fn reworded(
        &self,
        k: usize,
        h: &Head,
        changes: &[FileChange],
        types: &[TypeSection],
    ) -> Vec<String> {
        let Some(m) = self.world.member(k) else {
            return Vec::new();
        };
        let files: HashSet<&str> = changes.iter().map(|c| c.path.as_str()).collect();
        let (mut about, links) = self.passes_at_last(k, types);
        about.retain(|r| r.project == k && files.contains(self.world.item(*r).file.as_str()));
        if about.is_empty() {
            return Vec::new();
        }
        let model = &m.project.model;
        let mut texts: Vec<(&str, String)> = Vec::new();
        // Whether every file of the commit that differs now could be read.
        let mut all = true;
        for c in changes.iter().filter(|c| c.status != FileStatus::Added) {
            let scanned = (model.file_type_for(Path::new(&c.path)))
                .is_some_and(|t| model.scanned_file_types().iter().any(|s| s.name == t.name));
            if !scanned || !crate::api::history::in_project(model, &c.path) {
                continue;
            }
            crate::stop::here();
            let text = match c.old.as_deref() {
                Some(handle) => h.vcs.read_content(handle),
                None => h.vcs.read_at(Some(&h.commit), &c.path),
            };
            match text {
                Ok(Some(t)) if !review::stands_for_a_file(&t) => texts.push((&c.path, t)),
                _ => all = false,
            }
        }
        let given = texts.iter().map(|(path, text)| (*path, text.as_str()));
        let then = Project::of_texts(model.clone(), given);
        let mut held: HashMap<String, Vec<Item>> = HashMap::new();
        for mut it in then.items {
            name_targets(&mut it, m.graph, &m.project.items);
            held.entry(it.id.clone()).or_default().push(it);
        }
        let differs = |r: &ItemRef| {
            let now = self.world.item(*r);
            match held.get(&now.id) {
                Some(copies) => !copies.iter().any(|it| reads_the_same(model, it, now)),
                // It may stand in a file that could not be read.
                None => all,
            }
        };
        // The tests in these files with a link that the commit does not have.
        let linked: HashSet<ItemRef> = (links.into_iter())
            .filter(|(t, x, link)| {
                about.contains(t)
                    && held.get(&self.world.item(*t).id).is_some_and(|copies| {
                        let of = copies.iter().flat_map(|it| &it.links);
                        let had = had(of, None, &self.world.item(*x).id, link, model);
                        matches!(had, Had::As(_) | Had::Nothing)
                    })
            })
            .map(|(t, _, _)| t)
            .collect();
        let mut names: Vec<String> = (about.iter())
            .filter(|r| linked.contains(r) || differs(r))
            .map(|r| self.name(*r))
            .collect();
        names.sort();
        names
    }

    /// The targets that passed in a run at the last commit of project `k`, and the items they
    /// link to; and each such link, by its type.
    fn passes_at_last<'t>(
        &self,
        k: usize,
        types: &'t [TypeSection],
    ) -> (BTreeSet<ItemRef>, Vec<(ItemRef, ItemRef, &'t str)>) {
        let at_last: HashSet<ItemRef> = (self.events.iter())
            .filter(|e| e.outcome == Some(Verdict::Pass))
            .filter(|e| (e.source).is_some_and(|s| self.sources[s].run == Run::Last(k)))
            .map(|e| e.target)
            .collect();
        let (mut out, mut links) = (BTreeSet::new(), Vec::new());
        for t in types {
            let passed = t
                .targets
                .iter()
                .filter(|r| r.outcome == Some(Verdict::Pass));
            out.extend(
                passed
                    .filter_map(|r| view::place(&self.world, &r.item))
                    .filter(|r| at_last.contains(r)),
            );
            for (x, i) in (t.through.iter()).flat_map(|x| x.items.iter().map(move |i| (x, i))) {
                let link = split_qualified(&x.link).map_or(x.link.as_str(), |l| l.1);
                let passed =
                    |l: &&super::Linking| l.outcome == Verdict::Pass && at_last.contains(&l.at);
                let mut tests = i.targets.iter().filter(passed).map(|l| l.at).peekable();
                if tests.peek().is_some() {
                    out.extend(view::place(&self.world, &i.item));
                    for t in tests {
                        out.insert(t);
                        links.push((t, i.at, link));
                    }
                }
            }
        }
        (out, links)
    }
}

/// Name what the references of `it`, read among a few files only, lead to as the whole project
/// does: by id, where one is written by key or short id and its item stands in another file.
fn name_targets(it: &mut Item, graph: &Graph, items: &[Item]) {
    for t in &mut it.ref_targets {
        let Some((target, show)) = t.strip_prefix(':').and_then(|t| t.rsplit_once(':')) else {
            continue;
        };
        if let Some((n, true)) = crate::refs::resolve(graph, target) {
            *t = format!(":{}:{show}", items[n].id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, EventsResult, judge_with};
    use crate::api::{Access, Workspace};
    use crate::vcs::take_runs;
    use crate::vcs::testing::{git, has_git};

    const MODEL: &str = concat!(
        "vcs: git\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n",
        "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        "  - {name: test, fields: [{name: key, type: string, unique: true}]}\n",
        "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
        "event_sources:\n  - name: run\n    default_event: result\n",
        "    fields: [{name: commit, type: string, role: commit}]\n",
        "events:\n  - name: result\n    targets: test\n",
        "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
    );

    fn id(kind: char, n: usize) -> String {
        format!("{kind}{n:07x}-0000-4000-8000-000000000000")
    }

    fn req(n: usize, text: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n### Requirement {n}\n\n{text}\n</tyr-item>\n\n",
            id('a', n)
        )
    }

    fn test(n: usize, text: &str) -> String {
        format!(
            concat!(
                "<tyr-item id=\"{}\" type=\"test\" key=\"T-{}\">\n### Test {}\n\n{}\n",
                "<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n\n"
            ),
            id('b', n),
            n,
            n,
            text,
            id('a', n)
        )
    }

    fn write(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
    }

    fn all(n: usize, of: fn(usize, &str) -> String, text: &str) -> String {
        (0..n).map(|k| of(k, text)).collect()
    }

    /// `n` requirements in `reqs.md` and a test of each in `tests.md`, committed: the commit.
    fn repository(dir: &Path, n: usize) -> String {
        write(dir, "tyr-model.yaml", MODEL);
        write(dir, "reqs.md", &all(n, req, "Within 5 s."));
        write(dir, "tests.md", &all(n, test, "Measured."));
        write(dir, "code.c", "int limit = 5;\n");
        git(dir, &["init", "-q"]);
        commit(dir)
    }

    fn commit(dir: &Path) -> String {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "c"]);
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// A run on `commit` with the results of `tests`, judged with `head`.
    fn judged(
        dir: &Path,
        commit: &str,
        tests: &[(usize, &str)],
        head: Option<&str>,
    ) -> EventsResult {
        let mut log = format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n");
        for (n, status) in tests {
            log += &format!(
                "<tyr-event target=\"{}\" status=\"{status}\"/>\n",
                id('b', *n)
            );
        }
        write(dir, "run.log", &log);
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            strict: true,
            head: head.map(str::to_string),
            ..Default::default()
        };
        judge_with(&ws, &args, &mut Default::default()).unwrap()
    }

    /// The note about uncommitted changes, or "".
    fn note(r: &EventsResult) -> String {
        let mut of = r.notes.iter().filter(|n| n.contains("uncommitted"));
        let first = of.next().cloned().unwrap_or_default();
        assert_eq!(of.next(), None, "{:?}", r.notes);
        first
    }

    fn among(names: &str) -> String {
        format!(
            "the project has uncommitted changes, {names} among them; whether the runs saw them is not known"
        )
    }

    const UNNAMED: &str =
        "the project has uncommitted changes; whether the runs saw them is not known";

    /// <tyr-item id="f7a3c1e9-58b2-4d06-8e7f-2b94d0c6a135" type="unittest">
    /// The note about uncommitted changes names the requirements and tests that a pass of the run
    /// is about and that read otherwise than in the commit, or are not in it: at most five, then
    /// how many more. It names none that only moved, within its file or into another, whose line
    /// ends or review changed, that names an item of a file that did not change, that
    /// failed, or that the run has no result of; then it stands as without names, as for a change
    /// of code alone. Without uncommitted changes, at `--head`, for a run on another commit and
    /// for the run's own file there is no such note or no name in it. It fails no `--strict`.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_was_reworded_since_the_commit() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = &crate::store::canonical(d.path()).unwrap();
        repository(dir, 9);
        // One that names another by its key, which stands in a file of its own.
        write(dir, "other.md", &req(20, "Alone."));
        let by_key = "As <tyr-ref target=\"R-20\"/> says.";
        write(dir, "ref.md", &(req(10, by_key) + &test(10, "Reads it.")));
        let last = &commit(dir);
        let passed = |ns: &[usize]| ns.iter().map(|n| (*n, "passed")).collect::<Vec<_>>();
        let run = |ns: &[usize]| judged(dir, last, &passed(ns), None);
        let clean = run(&[0, 1, 10]);
        assert_eq!(note(&clean), "");
        assert!(clean.notes.is_empty(), "{:?}", clean.notes);

        // Nothing that is said otherwise.
        write(dir, "code.c", "int limit = 6;\n");
        assert_eq!(note(&run(&[0])), UNNAMED);
        let mut turned: Vec<String> = (0..8).map(|k| req(k, "Within 5 s.")).collect();
        turned.reverse();
        write(dir, "reqs.md", &turned.concat().replace('\n', "\r\n"));
        write(dir, "moved.md", &req(8, "Within 5 s."));
        write(dir, "ref.md", &(test(10, "Reads it.") + &req(10, by_key)));
        let at = "\"/>\n</tyr-item>";
        let marked = all(9, test, "Measured.");
        let marked = marked.replace(
            at,
            "\" reviewed=\"v2:sha256:0000000000000000\"/>\n</tyr-item>",
        );
        write(dir, "tests.md", &marked);
        assert_eq!(note(&run(&[0, 7, 8, 10])), UNNAMED);
        write(dir, "tests.md", &all(9, test, "Measured."));

        // Another requirement and another test, one new, and those no pass is about.
        let some =
            req(0, "Within 3 s.") + &all(9, req, "Within 5 s.")[req(0, "Within 5 s.").len()..];
        write(dir, "reqs.md", &some);
        std::fs::remove_file(dir.join("moved.md")).unwrap();
        assert_eq!(note(&run(&[0, 1])), among("R-0"));
        assert_eq!(note(&run(&[1, 2])), UNNAMED, "not in this run");
        let r = judged(dir, last, &[(0, "failed"), (1, "passed")], None);
        assert_eq!(note(&r), UNNAMED, "it failed");
        write(dir, "new.md", &(req(30, "New.") + &test(30, "New.")));
        assert_eq!(note(&run(&[0, 30])), among("R-0, R-30, T-30"));
        write(
            dir,
            "ref.md",
            &(req(10, "As R-20 says.") + &test(10, "Reads it.")),
        );
        assert_eq!(note(&run(&[10])), among("R-10"));
        let r = run(&[0, 1]);
        assert_eq!((r.errors, r.warnings), (0, 0));
        assert_eq!(note(&judged(dir, last, &passed(&[0]), Some("HEAD"))), "");

        // More than are named.
        write(dir, "tests.md", &all(9, test, "Measured twice."));
        let many = note(&run(&[0, 1, 2, 3, 4, 5]));
        assert_eq!(many, among("R-0, T-0, T-1, T-2, T-3 and 2 more"));

        // Of an earlier commit, that the item changed is known: it is no doubt.
        let later = &commit(dir);
        write(dir, "tests.md", &all(9, test, "Measured three times."));
        assert_eq!(note(&judged(dir, last, &passed(&[1]), None)), UNNAMED);
        assert_eq!(note(&judged(dir, later, &passed(&[1]), None)), among("T-1"));
        // Without version control there is no commit to compare with.
        write(dir, "tyr-model.yaml", &MODEL.replace("vcs: git\n", ""));
        assert_eq!(note(&judged(dir, later, &passed(&[1]), None)), "");
    }

    /// <tyr-item id="15bc238c-27ad-49f2-8490-f3f03b8f397e" type="unittest">
    /// The note names a test with a link to a requirement that the commit does not have, right after
    /// `tyr link`, though both read as they did; not one whose link the commit has by key, that stands in
    /// another file, or that failed. Once the link is committed a run of that commit says nothing.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_linked_since_the_commit() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = &crate::store::canonical(d.path()).unwrap();
        repository(dir, 3);
        let link = |to: &str| format!("<tyr-link type=\"verifies\" target=\"{to}\"/>\n");
        let tests = all(3, test, "Measured.");
        let with =
            |to: &str| tests.replacen(&link(&id('a', 0)), &(link(&id('a', 0)) + &link(to)), 1);
        let key = tests.replace(&link(&id('a', 2)), &link("R-2"));
        write(dir, "tests.md", &key);
        let last = &commit(dir);
        write(dir, "tests.md", &tests);
        assert_eq!(note(&judged(dir, last, &[(2, "passed")], None)), UNNAMED);
        write(dir, "tests.md", &with(&id('a', 1)));
        let run = |tests: &[(usize, &str)]| note(&judged(dir, last, tests, None));
        assert_eq!(run(&[(0, "passed"), (1, "passed")]), among("T-0"));
        assert_eq!(run(&[(0, "failed"), (1, "passed")]), UNNAMED);
        std::fs::rename(dir.join("tests.md"), dir.join("moved.md")).unwrap();
        assert_eq!(run(&[(0, "passed"), (1, "passed")]), among("T-0"));
        let now = &commit(dir);
        write(dir, "code.c", "int limit = 6;\n");
        assert_eq!(note(&judged(dir, now, &[(0, "passed")], None)), UNNAMED);
    }

    /// <tyr-item id="0c5e8d72-b1f4-4a39-96d8-e7302f5b9c14" type="unittest">
    /// Naming the items reworded since the commit starts one git process, which gives every file's
    /// text, whether 3 items in one file or 300 in 100 are: none where no file with an item of
    /// the run changed, and nothing at all is asked of a project without uncommitted changes.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_was_reworded_costs_one_process() {
        if !has_git() {
            return;
        }
        let starts = |files: usize, of_each: usize| {
            let d = tempfile::tempdir().unwrap();
            let dir = &crate::store::canonical(d.path()).unwrap();
            repository(dir, 0);
            // Else the run itself is a file not committed, and git is asked what else is.
            write(dir, ".git/info/exclude", "run.log\n");
            let write_all = |text: &str| {
                for f in 0..files {
                    let items = (0..of_each).map(|k| f * of_each + k);
                    let text: String = items
                        .map(|n| req(n, text) + &test(n, "Measured."))
                        .collect();
                    write(dir, &format!("f{f}.md"), &text);
                }
            };
            write_all("Within 5 s.");
            let last = &commit(dir);
            let tests: Vec<(usize, &str)> = (0..files * of_each).map(|n| (n, "passed")).collect();
            let asked = || {
                let _ = take_runs();
                let said = note(&judged(dir, last, &tests, None));
                let runs = take_runs();
                let reads = runs.iter().filter(|r| r[0] == "cat-file").count();
                let changed = runs.iter().filter(|r| r[0] == "diff").count();
                (said, runs.len(), reads, changed)
            };
            let clean = asked();
            assert_eq!((clean.0.as_str(), clean.2, clean.3), ("", 0, 0));
            write(dir, "code.c", "int limit = 6;\n");
            let code = asked();
            assert_eq!((code.0.as_str(), code.2), (UNNAMED, 0));
            write_all("Within 3 s.");
            let reworded = asked();
            assert!(reworded.0.contains("R-0, "), "{}", reworded.0);
            assert_eq!(reworded.2, 1, "one process for every text");
            assert_eq!(reworded.1, code.1 + 1, "and nothing else more");
            (clean.1, code.1, reworded.1)
        };
        assert_eq!(starts(1, 3), starts(100, 3));
    }
}
