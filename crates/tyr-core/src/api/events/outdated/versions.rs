//! Tests of a run compared with the version that a model names of another project (ADR 0058),
//! and of what is said to differ: two projects, each in a repository of its own.

use std::path::{Path, PathBuf};

use super::super::{EventsArgs, EventsResult, judge_with};
use crate::api::{Access, Workspace};
use crate::diagnostic::Code;
use crate::vcs::testing::{file_url, git, has_git};

const LIB: &str = concat!(
    "id: x/lib\nvcs: git\n",
    "files:\n  - {name: markdown, tags: hidden}\n",
    "items:\n  - name: test\n  - name: req\n",
    "links:\n  - {name: verifies, from: test, to: req}\n",
);

const APP: &str = concat!(
    "id: x/app\nvcs: git\n",
    "files:\n  - {name: markdown, tags: hidden}\n",
    "externals:\n  - {id: x/lib, path: ../lib, version: v1.0}\n",
    "items:\n  - name: need\n",
    "event_sources:\n  - name: run\n    default_event: result\n",
    "    fields: [{name: commit, type: string, role: commit}]\n",
    "events:\n  - name: result\n    targets: ['x/lib:test']\n",
    "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
    "    outcome: {field: status, pass: [passed], fail: [failed], through: ['x/lib:verifies']}\n",
);

fn id(kind: char, n: usize) -> String {
    format!("{kind}{n:07x}-0000-4000-8000-000000000000")
}

/// `n` requirements, each with `text`, and a test of each.
fn items(n: usize, text: &str) -> String {
    (0..n)
        .map(|k| {
            let (req, test) = (id('a', k), id('b', k));
            format!(
                "<tyr-item id=\"{req}\" type=\"req\">\n{text}\n</tyr-item>\n\n\
                 <tyr-item id=\"{test}\" type=\"test\">\nT\n\
                 <tyr-link type=\"verifies\" target=\"{req}\"/>\n</tyr-item>\n\n"
            )
        })
        .collect()
}

/// A run in which the `n` tests passed at `commit`.
fn run(n: usize, commit: &str) -> String {
    let mut log = format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n");
    for k in 0..n {
        log += &format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", id('b', k));
    }
    log
}

/// The library in `lib`, its first commit tagged `v1.0`, and `app`, which needs that version.
struct Two {
    _d: tempfile::TempDir,
    top: PathBuf,
    n: usize,
    one: String,
}

impl Two {
    fn new(n: usize) -> Two {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let mut t = Two {
            _d: d,
            top,
            n,
            one: String::new(),
        };
        for dir in ["lib", "app"] {
            std::fs::create_dir(t.top.join(dir)).unwrap();
        }
        t.write("lib/tyr-model.yaml", LIB);
        t.write("lib/r.md", &items(n, "Within 5 s."));
        t.write("lib/f.c", "int limit = 5;\n");
        t.write("app/tyr-model.yaml", APP);
        git(&t.lib(), &["init", "-q", "-b", "main"]);
        t.one = t.commit("lib");
        git(&t.lib(), &["tag", "v1.0"]);
        git(&t.top.join("app"), &["init", "-q"]);
        t.commit("app");
        t
    }

    fn lib(&self) -> PathBuf {
        self.top.join("lib")
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.top.join(file), text).unwrap();
    }

    fn commit(&self, dir: &str) -> String {
        let dir = self.top.join(dir);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "c"]);
        git(&dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// A later commit of the library that changes only code.
    fn code(&self, text: &str) -> String {
        self.write("lib/f.c", text);
        self.commit("lib")
    }

    /// The library with event types of its own, to be judged as the opened project; its commit.
    fn with_events(&self) -> String {
        let model = APP.split_once("event_sources:").unwrap().1;
        let model = format!("{LIB}event_sources:{}", model.replace("x/lib:", ""));
        self.write("lib/tyr-model.yaml", &model);
        self.commit("lib")
    }

    /// The runs at `commits`, judged with `--strict`, and at `head`.
    fn judged_at(&self, commits: &[&str], head: Option<&str>) -> EventsResult {
        // Not in the project's history: no change of it.
        let files: Vec<String> = (commits.iter().enumerate())
            .map(|(k, c)| {
                self.write(&format!("app/.git/{k}.log"), &run(self.n, c));
                format!(".git/{k}.log")
            })
            .collect();
        judge(&self.top.join("app"), files, head)
    }

    fn judged(&self, commit: &str) -> EventsResult {
        self.judged_at(&[commit], None)
    }
}

/// The notes under the verdict.
fn notes(r: &EventsResult) -> String {
    r.notes.join("\n")
}

fn judge(dir: &Path, paths: Vec<String>, head: Option<&str>) -> EventsResult {
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let args = EventsArgs {
        paths,
        strict: true,
        head: head.map(str::to_string),
        ..Default::default()
    };
    judge_with(&ws, &args, &mut Default::default()).unwrap()
}

/// The codes of the problems, and their words.
fn said(r: &EventsResult) -> (Vec<Code>, String) {
    let codes = r.diagnostics.iter().map(|d| d.code).collect();
    let words = r.diagnostics.iter().map(|d| d.message.as_str());
    (codes, words.collect::<Vec<_>>().join("\n"))
}

const OTHER: Code = Code::EventsOtherCommit;
const DIFFERS: Code = Code::ExternalVersionDiffers;

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e01" type="unittest">
/// While the copy of another project has the items and model of the version named, a run is
/// compared with that version's commit: one on it passes `--strict` wherever the copy is, also
/// with code changed there, and one on the copy's own commit fails, naming the version, where
/// only code differs. The copy at the version itself with a change says that it is not known
/// whether the run saw it. Without a version named, the copy's last commit counts as before.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_is_compared_with_the_version_named() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    let later = t.code("int limit = 6;\n");
    let r = t.judged(&later);
    let (codes, words) = said(&r);
    assert_eq!((r.ok, codes), (false, vec![OTHER]), "{words}");
    let whose = format!("not version v1.0 of x/lib ({}), which", &t.one[..12]);
    assert!(words.contains(&whose), "{words}");
    let r = t.judged(&t.one);
    assert!(r.ok && r.notes.is_empty(), "{:?} {:?}", said(&r), r.notes);
    // Both in one judgement: each by itself.
    let r = t.judged_at(&[&t.one, &later], None);
    assert_eq!(said(&r).0, [OTHER]);

    t.write("lib/f.c", "int limit = 7;\n");
    let r = t.judged(&t.one);
    assert!(r.ok && r.notes.is_empty(), "{:?} {:?}", said(&r), r.notes);
    assert!(!t.judged(&later).ok, "the copy's commit, changed since");
    git(&t.lib(), &["checkout", "-q", "-f", "v1.0"]);
    t.write("lib/f.c", "int limit = 7;\n");
    let r = t.judged(&t.one);
    let note = r.notes.iter().any(|n| n.contains("uncommitted changes"));
    assert!(note, "at the version, changed: {:?}", r.notes);

    git(&t.lib(), &["checkout", "-q", "-f", "main"]);
    t.write("app/tyr-model.yaml", &APP.replace(", version: v1.0", ""));
    assert!(t.judged(&later).ok);
    let words = said(&t.judged(&t.one)).1;
    assert!(words.contains("not the last commit"), "{words}");
}

/// <tyr-item id="2e9d4b70-c3a8-4f15-b6e2-81f7a05c3d49" type="unittest">
/// Of another project whose last commit a run names, the note about its uncommitted changes
/// names the items there that read otherwise, with the project; of a change of code alone none.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// </tyr-item>
#[test]
fn the_items_reworded_in_another_project() {
    if !has_git() {
        return;
    }
    let t = Two::new(2);
    t.write("app/tyr-model.yaml", &APP.replace(", version: v1.0", ""));
    t.write("lib/f.c", "int limit = 7;\n");
    let said = notes(&t.judged(&t.one));
    let plain = "project x/lib has uncommitted changes; whether";
    assert!(said.contains(plain), "{said}");
    let some = items(2, "Within 5 s.").replacen("Within 5 s.", "Within 4 s.", 1);
    t.write("lib/r.md", &some);
    let said = notes(&t.judged(&t.one));
    let named = "project x/lib has uncommitted changes, x/lib:a0000000 among them; whether";
    assert!(said.contains(named), "{said}");
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e02" type="unittest">
/// Where the copy is not the version named, or this is not known, `events` warns as `check`
/// does and `--strict` fails, whichever commit the run names: other items, committed or not; a
/// tag that is missing or was moved; a branch; a shallow clone; a submodule not checked out; no
/// repository. The way to judge by the version from the same copy is offered where it works.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_copy_not_known_to_be_the_version_never_passes() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    let fails = |what: &str, commit: &str, reason: &str| -> String {
        let r = t.judged(commit);
        let (codes, words) = said(&r);
        assert!(!r.ok && codes.contains(&DIFFERS), "{what}: {words}");
        assert!(words.contains(reason), "{what}: {words}");
        words
    };
    let way = "`tyr events .git/0.log --head HEAD`";
    t.write("lib/r.md", &items(1, "Within 3 s."));
    let words = fails("not committed", &t.one, "uncommitted changes");
    assert!(words.contains(way), "{words}");
    let other = t.commit("lib");
    for commit in [&other, &t.one] {
        let words = fails("other items", commit, "is not version v1.0");
        assert!(words.contains(way), "{words}");
    }
    assert!(t.judged_at(&[&t.one], Some("HEAD")).ok);
    assert!(!t.judged_at(&[&other], Some("HEAD")).ok);
    // The last commit names no version: judged there, the copy is taken as it is.
    let app = |version: &str| APP.replace("v1.0", version);
    t.write("app/tyr-model.yaml", &APP.replace(", version: v1.0", ""));
    t.commit("app");
    t.write("app/tyr-model.yaml", APP);
    let words = fails("named since", &other, "is not version v1.0");
    assert!(!words.contains("--head"), "{words}");
    t.commit("app");

    t.write("app/tyr-model.yaml", &app("v9"));
    fails("a tag that is not there", &other, "has no version v9");
    t.write("app/tyr-model.yaml", &app("main"));
    fails("a branch", &other, "'main' can move");
    t.write("app/tyr-model.yaml", APP);

    // The tag moved to the copy's commit: that is the version now.
    git(&t.lib(), &["tag", "-f", "v1.0"]);
    assert!(t.judged(&other).ok);
    assert_eq!(said(&t.judged(&t.one)).0, [OTHER]);
    git(&t.lib(), &["tag", "-f", "v1.0", &t.one]);

    let path = |to: &str| APP.replace("../lib", to);
    let url = file_url(&t.lib());
    git(
        &t.top,
        &["clone", "-q", "--depth", "1", "-b", "main", &url, "part"],
    );
    t.write("app/tyr-model.yaml", &path("../part"));
    fails("a shallow clone", &other, "shallow clone");

    std::fs::create_dir(t.top.join("bare")).unwrap();
    t.write("bare/tyr-model.yaml", &LIB.replace("vcs: git\n", ""));
    t.write("bare/r.md", &items(1, "Within 5 s."));
    t.write("app/tyr-model.yaml", &path("../bare"));
    fails("no repository", &t.one, "not in a git repository");
    t.write("app/tyr-model.yaml", APP);

    // A submodule the version records, not checked out.
    git(&t.lib(), &["checkout", "-q", "-f", "v1.0"]);
    std::fs::create_dir(t.lib().join("sub")).unwrap();
    let link = format!("160000,{},sub", t.one);
    git(&t.lib(), &["update-index", "--add", "--cacheinfo", &link]);
    git(&t.lib(), &["commit", "-qm", "sub"]);
    git(&t.lib(), &["tag", "-f", "v1.0"]);
    let with = git(&t.lib(), &["rev-parse", "HEAD"]).trim().to_string();
    fails("a submodule", &with, "submodule 'sub' is not checked out");
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e03" type="unittest">
/// A commit that only adds results read here is the version tested in either direction: the
/// run's commit adds those of another machine to the version named, or to the last commit of
/// the project; the version adds those of the run to its commit. With one other byte, also in a
/// folder beside the project, it is another version in both.
/// <tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"></tyr-link>
/// </tyr-item>
#[test]
fn results_are_added_in_either_direction() {
    if !has_git() {
        return;
    }
    let told = |r: &EventsResult| {
        let said = r.notes.iter().find(|n| n.contains("the version tested"));
        said.cloned().unwrap_or_default()
    };
    for code in [false, true] {
        let t = Two::new(1);
        t.write("lib/a.log", &run(1, &t.one));
        if code {
            t.write("lib/f.c", "int limit = 6;\n");
        }
        let results = t.commit("lib");
        let judged = |commit: &str| {
            t.write("app/.git/b.log", &run(1, commit));
            let paths = vec!["../lib/a.log".into(), ".git/b.log".into()];
            judge(&t.top.join("app"), paths, None)
        };
        // The version is before the results, and the second run after them.
        let r = judged(&results);
        assert_eq!(r.ok, !code, "{:?}", said(&r));
        let says = format!(
            "version v1.0 of x/lib ({}) and commit {}",
            &t.one[..12],
            &results[..12]
        );
        assert_eq!(told(&r).starts_with(&says), !code, "{:?}", r.notes);
        // The version is the one with the results.
        git(&t.lib(), &["tag", "-f", "v1.0"]);
        let r = judged(&t.one);
        assert_eq!(r.ok, !code, "{:?}", said(&r));
        // The project itself, checked out before the results.
        let base = t.with_events();
        t.write("lib/b.log", &run(1, &base));
        if code {
            t.write("lib/f.c", "int limit = 7;\n");
        }
        let after = t.commit("lib");
        git(&t.lib(), &["checkout", "-q", &base]);
        t.write("lib/b.log", &run(1, &after));
        let r = judge(&t.lib(), vec!["b.log".into()], None);
        assert_eq!(r.ok, !code, "{:?}", said(&r));
        assert_eq!(told(&r).contains("only adds results"), !code);
    }
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e04" type="unittest">
/// Comparing with the version named starts git as often for 300 results as for 3, and as often
/// with six other projects listed as with none, also where the copies are other versions.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_version_named_costs_no_process_per_result() {
    if !has_git() {
        return;
    }
    let runs = |n: usize, listed: usize, differs: bool| {
        let t = Two::new(n);
        let more: String = (0..listed)
            .map(|k| format!("  - {{id: x/l{k}, path: ../l{k}, version: v1.0}}\n"))
            .collect();
        t.write(
            "app/tyr-model.yaml",
            &APP.replace("items:\n", &format!("{more}items:\n")),
        );
        if listed > 0 {
            t.commit("app");
        }
        if differs {
            t.write("lib/r.md", &items(n, "Within 3 s."));
        }
        let later = t.code("int limit = 6;\n");
        for k in 0..listed {
            let url = file_url(&t.lib());
            git(&t.top, &["clone", "-q", &url, &format!("l{k}")]);
            let model = LIB.replace("x/lib", &format!("x/l{k}"));
            t.write(&format!("l{k}/tyr-model.yaml"), &model);
        }
        t.write("app/.git/0.log", &run(n, &later));
        let ws = Workspace::open(&t.top.join("app"), Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec![".git/0.log".into()],
            ..Default::default()
        };
        let _ = crate::vcs::take_runs();
        let r = judge_with(&ws, &args, &mut Default::default()).unwrap();
        let count = crate::vcs::take_runs().len();
        let code = if differs { DIFFERS } else { OTHER };
        assert_eq!(said(&r).0, [code], "{:?}", said(&r));
        count
    };
    for differs in [false, true] {
        let few = runs(3, 0, differs);
        assert_eq!(few, runs(300, 0, differs), "with the results");
        assert_eq!(few, runs(3, 6, differs), "with the projects listed");
    }
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e05" type="unittest">
/// A submodule recorded at another version than the one named is told where a run is judged at
/// a commit too, as in a checkout of it, and judging there is not offered as the way to the
/// version named.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_submodule_recorded_at_another_version_is_told() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    t.write("lib/r.md", &items(1, "Within 3 s."));
    let other = t.commit("lib");
    let url = file_url(&t.lib());
    let app = t.top.join("app");
    git(&app, &["clone", "-q", &url, "lib"]);
    t.write("app/tyr-model.yaml", &APP.replace("../lib", "lib"));
    let link = format!("160000,{other},lib");
    git(&app, &["update-index", "--add", "--cacheinfo", &link]);
    t.commit("app");
    let r = t.judged(&other);
    let (codes, words) = said(&r);
    assert_eq!((r.ok, codes), (false, vec![DIFFERS]), "{words}");
    assert!(!words.contains("--head"), "{words}");
    let r = t.judged_at(&[&other], Some("HEAD"));
    let (codes, words) = said(&r);
    assert_eq!((r.ok, codes), (false, vec![DIFFERS]), "{words}");
    let which = format!("at commit {}, which is not version v1.0", &other[..12]);
    assert!(words.contains(&which), "{words}");
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e0a" type="unittest">
/// Judged at a commit that records a later commit of the other project, in a submodule or in the
/// same repository, where only code differs from the version named: a run on the version counts,
/// one on the later commit does not, as without `--head`.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_recorded_commit_with_other_code_is_not_the_version() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    let later = t.code("int limit = 6;\n");
    let url = file_url(&t.lib());
    let app = t.top.join("app");
    git(&app, &["clone", "-q", &url, "lib"]);
    t.write("app/tyr-model.yaml", &APP.replace("../lib", "lib"));
    let link = format!("160000,{later},lib");
    git(&app, &["update-index", "--add", "--cacheinfo", &link]);
    t.commit("app");
    // One repository for both.
    let one = Two::new(1);
    let app = one.top.join("app");
    std::fs::create_dir(app.join("lib")).unwrap();
    for f in ["tyr-model.yaml", "r.md", "f.c"] {
        std::fs::copy(one.lib().join(f), app.join("lib").join(f)).unwrap();
    }
    one.write("app/tyr-model.yaml", &APP.replace("../lib", "lib"));
    let version = one.commit("app");
    git(&app, &["tag", "v1.0"]);
    one.write("app/lib/f.c", "int limit = 7;\n");
    let after = one.commit("app");
    for (t, version, later) in [(&t, &t.one, &later), (&one, &version, &after)] {
        for head in [None, Some("HEAD")] {
            let r = t.judged_at(&[version], head);
            assert!(r.ok, "{head:?} {:?}", said(&r));
            let r = t.judged_at(&[later], head);
            let (codes, words) = said(&r);
            assert_eq!((r.ok, codes), (false, vec![OTHER]), "{head:?} {words}");
            assert!(words.contains("not version v1.0 of x/lib"), "{words}");
        }
    }
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e0b" type="unittest">
/// A change that is not committed, of a file of the other project's repository outside the
/// project's folder, is told beside a run on the version named, and the copy is not called that
/// version in a manifest; changes of the opened project in the same repository are its own.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_outside_the_folder_counts() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    std::fs::create_dir(t.lib().join("reqs")).unwrap();
    for f in ["tyr-model.yaml", "r.md"] {
        std::fs::rename(t.lib().join(f), t.lib().join("reqs").join(f)).unwrap();
    }
    let one = t.commit("lib");
    git(&t.lib(), &["tag", "-f", "v1.0"]);
    t.write("app/tyr-model.yaml", &APP.replace("../lib", "../lib/reqs"));
    let words = |app: &Path| {
        let ws = Workspace::open(app, Access::ReadOnly).unwrap();
        let stamp = crate::api::stamp::stamp(&ws).unwrap();
        stamp.externals[0].version_words().unwrap()
    };
    let app = t.top.join("app");
    assert_eq!(words(&app), "version v1.0");
    assert!(!notes(&t.judged(&one)).contains("uncommitted"));
    t.write("lib/f.c", "int limit = 6;\n");
    assert!(words(&app).starts_with("with the items and model of version v1.0"));
    let said = notes(&t.judged(&one));
    assert!(
        said.contains("project x/lib has uncommitted changes"),
        "{said}"
    );

    // The opened project beside it in its repository.
    git(&t.lib(), &["checkout", "-q", "f.c"]);
    let own = t.lib().join("app");
    std::fs::create_dir(&own).unwrap();
    std::fs::write(own.join("tyr-model.yaml"), APP.replace("../lib", "../reqs")).unwrap();
    assert_eq!(words(&own), "version v1.0");
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e06" type="unittest">
/// The warning about a run on another commit says whether items or the model differ and how many
/// other files do, in the opened project with the first three names, of another project, also
/// one in the same repository, the number alone. A file with other line ends, and a file that no longer is read, are no item that
/// differs; an ignore file or a submodule that differs leaves it open whether items do.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn what_differs_is_said() {
    if !has_git() {
        return;
    }
    type Step<'a> = &'a dyn Fn(&Two);
    let code: Step = &|t| t.write("lib/f.c", "int limit = 6;\n");
    let names: Step = &|t| {
        for f in ["g.c", "h.c", "i.c", "j.c"] {
            t.write(&format!("lib/{f}"), "x\n");
        }
    };
    let reworded: Step = &|t| t.write("lib/r.md", &items(1, "Within 3 s."));
    let ends: Step = &|t| t.write("lib/r.md", &items(1, "Within 5 s.").replace('\n', "\r\n"));
    let model: Step = &|t| {
        let file = t.lib().join("tyr-model.yaml");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(file, text + "# More.\n").unwrap();
    };
    let ignore: Step = &|t| t.write("lib/.gitignore", "*.o\n");
    let sub: Step = &|t| {
        let link = format!("160000,{},sub", t.one);
        std::fs::create_dir(t.lib().join("sub")).unwrap();
        git(&t.lib(), &["update-index", "--add", "--cacheinfo", &link]);
    };
    let same = "its items and model are the same, ";
    let rows: &[(&[Step], String, String)] = &[
        (
            &[code],
            format!("{same}1 other file differs"),
            " (f.c)".into(),
        ),
        (
            &[code, names],
            format!("{same}5 other files differ"),
            " (f.c, g.c, h.c and 2 more)".into(),
        ),
        (
            &[ends],
            format!("{same}1 other file differs"),
            " (r.md)".into(),
        ),
        (
            &[reworded],
            "1 file with items differs".into(),
            " (r.md)".into(),
        ),
        (&[model], "its model differs".into(), String::new()),
        (
            &[model, reworded],
            "its model and 1 file with items differ".into(),
            " (r.md)".into(),
        ),
        (&[ignore], "1 file differs".into(), " (.gitignore)".into()),
        (&[sub], "1 file differs".into(), " (sub)".into()),
    ];
    for (steps, says, named) in rows {
        let t = Two::new(1);
        let first = t.with_events();
        steps.iter().for_each(|s| s(&t));
        let last = t.commit("lib");
        t.write("app/.git/0.log", &run(1, &first));
        // The project itself: the names too.
        let own = said(&judge(&t.lib(), vec!["../app/.git/0.log".into()], None)).1;
        let want = format!("another version; {says}{named}; to judge");
        assert!(own.contains(&want), "{want}\n{own}");
        // From the other project, without a version named: the same, and no name.
        t.write("app/tyr-model.yaml", &APP.replace(", version: v1.0", ""));
        let other = said(&t.judged(&first)).1;
        assert!(other.ends_with(&format!("version; {says}")), "{other}");
        // And at the version named, with the run on the later commit.
        git(&t.lib(), &["tag", "-f", "v1.0", &first]);
        t.write("app/tyr-model.yaml", APP);
        let at = said(&t.judged_at(&[&last], Some("HEAD"))).1;
        assert!(at.ends_with(&format!("version; {says}")), "{at}");
    }
    // A file beside the project by name, one of another project not, whose items are another's.
    let t = Two::new(1);
    let sub = |f: &str| format!("lib/part/{f}");
    let model = std::fs::read_to_string(t.lib().join("tyr-model.yaml")).unwrap();
    let _ = t.with_events();
    std::fs::create_dir_all(t.lib().join("part")).unwrap();
    std::fs::create_dir_all(t.lib().join("acme")).unwrap();
    std::fs::rename(
        t.lib().join("tyr-model.yaml"),
        t.lib().join("part/tyr-model.yaml"),
    )
    .unwrap();
    std::fs::rename(t.lib().join("r.md"), t.lib().join("part/r.md")).unwrap();
    t.write("lib/acme/tyr-model.yaml", &model.replace("x/lib", "x/acme"));
    let base = t.commit("lib");
    t.write("lib/acme/secret.c", "x\n");
    t.write("lib/acme/more.c", "x\n");
    t.write("lib/report.html", "x\n");
    t.write(&sub("g.c"), "x\n");
    t.commit("lib");
    t.write("app/.git/0.log", &run(1, &base));
    let part = t.lib().join("part");
    let words = said(&judge(&part, vec!["../../app/.git/0.log".into()], None)).1;
    let want = format!("{same}4 other files differ (g.c, ../report.html and 2 more);");
    assert!(words.contains(&want), "{words}");
    assert!(!words.contains("acme"), "{words}");
    // Not known: a result that holds items too, an item in a folder that has a model by now, and
    // a model that is a link.
    let t = Two::new(1);
    let first = t.with_events();
    let log = run(1, &first);
    t.write("lib/r.md", &(items(1, "Within 3 s.") + &log));
    t.commit("lib");
    let words = said(&judge(&t.lib(), vec!["r.md".into()], None)).1;
    assert!(
        words.contains("; 1 file with items differs (r.md);"),
        "{words}"
    );
    let t = Two::new(1);
    std::fs::create_dir(t.lib().join("p")).unwrap();
    t.write(
        "lib/p/x.md",
        &items(1, "Within 5 s.").replace("0000-4000", "0001-4000"),
    );
    let first = t.with_events();
    t.write(
        "lib/p/x.md",
        &items(1, "Within 3 s.").replace("0000-4000", "0001-4000"),
    );
    let later = t.commit("lib");
    t.write("lib/p/tyr-model.yaml", &model.replace("x/lib", "x/p"));
    t.commit("lib");
    t.write("app/.git/0.log", &run(1, &first));
    let paths = vec!["../app/.git/0.log".to_string()];
    let words = said(&judge(&t.lib(), paths.clone(), Some(&later))).1;
    assert!(words.contains("another version; 1 file differs"), "{words}");
    #[cfg(unix)]
    {
        let t = Two::new(1);
        t.with_events();
        let file = t.lib().join("tyr-model.yaml");
        std::fs::rename(&file, t.lib().join("real.yaml")).unwrap();
        std::os::unix::fs::symlink("real.yaml", &file).unwrap();
        let first = t.commit("lib");
        let text = std::fs::read_to_string(t.lib().join("real.yaml")).unwrap();
        t.write("lib/real.yaml", &(text + "# More.\n"));
        t.commit("lib");
        t.write("app/.git/0.log", &run(1, &first));
        let words = said(&judge(&t.lib(), paths, None)).1;
        assert!(words.contains("; 1 file differs (real.yaml)"), "{words}");
    }
    let t = Two::new(1);
    t.write("lib/f.c", "int limit = 6;\n");
    t.write("lib/r.md", &items(1, "Within 3 s."));
    let both = t.commit("lib");
    t.write("app/tyr-model.yaml", &APP.replace(", version: v1.0", ""));
    let words = said(&t.judged(&t.one)).1;
    let want = "1 file with items differs, and 1 other file";
    assert!(words.ends_with(want), "{words}");
    // Changed and changed back: nothing differs, and it is another version all the same.
    t.code("int limit = 7;\n");
    t.code("int limit = 6;\n");
    let words = said(&t.judged(&both)).1;
    assert!(
        words.ends_with("no file differs between the two"),
        "{words}"
    );
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e07" type="unittest">
/// A file that a commit added counts as a result read here when its text is that of one, line
/// ends aside: the results of a release judged from a copy of them elsewhere. Not with one byte
/// changed, not beside one that was not given (it may hold a failure), and not where the
/// text stands in a file that held something else before, or in one that the project reads.
/// <tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"></tyr-link>
/// </tyr-item>
#[test]
fn results_are_known_by_their_text() {
    if !has_git() {
        return;
    }
    // What the release adds to the tested commit, and the copy judged.
    type Text<'a> = &'a dyn Fn(&str) -> String;
    let counts = |added: &[(&str, Text)], copy: Text| {
        let t = Two::new(1);
        let log = run(1, &t.one);
        for (file, text) in added {
            t.write(file, &text(&log));
        }
        t.commit("lib");
        git(&t.lib(), &["tag", "-f", "v1.0"]);
        for (file, _) in added {
            let _ = std::fs::remove_file(t.top.join(file));
        }
        git(&t.lib(), &["checkout", "-q", "-f", "HEAD~1"]);
        t.write("app/.git/0.log", &copy(&log));
        let r = judge(&t.top.join("app"), vec![".git/0.log".into()], None);
        let (codes, words) = said(&r);
        let why = codes.contains(&OTHER) || codes.contains(&DIFFERS);
        assert!(r.ok || why, "{words}");
        r.ok
    };
    let same = |t: &str| t.to_string();
    assert!(counts(&[("lib/run.log", &same)], &same));
    let ends = |t: &str| t.replace('\n', "\r\n");
    assert!(counts(&[("lib/run.log", &same)], &ends), "line ends");
    assert!(counts(&[("lib/run.log", &ends)], &same), "line ends there");
    let failed = |t: &str| t.replace("passed", "failed");
    assert!(!counts(&[("lib/run.log", &same)], &|t| format!("{t} ")));
    assert!(
        !counts(&[("lib/run.log", &same), ("lib/two.log", &failed)], &same),
        "a failure that was not given"
    );
    assert!(!counts(&[("lib/f.c", &same)], &same), "over the code");
    assert!(!counts(&[("lib/run.md", &same)], &same), "read as items");
    assert!(!counts(&[("lib/.run", &same)], &same), "a hidden file");
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e08" type="unittest">
/// The command that judges a run at its own commit is given only where it is not refused: not
/// for a commit without a model, or whose model has no event types.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_version_that_judges_no_run_is_not_offered() {
    if !has_git() {
        return;
    }
    let t = Two::new(1);
    git(&t.lib(), &["rm", "-q", "--cached", "tyr-model.yaml"]);
    git(&t.lib(), &["commit", "-qm", "none"]);
    let none = git(&t.lib(), &["rev-parse", "HEAD"]).trim().to_string();
    let first = t.with_events();
    t.code("int limit = 6;\n");
    for (commit, offered) in [(&t.one, false), (&none, false), (&first, true)] {
        // Also of a run without a pass, whose items are not read there.
        for status in ["passed", "failed"] {
            let log = run(1, commit).replace("passed", status);
            t.write("app/.git/0.log", &log);
            let paths = vec!["../app/.git/0.log".to_string()];
            let words = said(&judge(&t.lib(), paths.clone(), None)).1;
            let way = format!("--head {}`", &commit[..12]);
            assert_eq!(words.contains(&way), offered, "{status}: {words}");
            let ws = Workspace::open(&t.lib(), Access::ReadOnly).unwrap();
            let args = EventsArgs {
                paths,
                head: Some(commit.clone()),
                ..Default::default()
            };
            let taken = judge_with(&ws, &args, &mut Default::default());
            assert_eq!(taken.is_ok(), offered);
        }
    }
    // Of the version named of another project: only where the last commit has event types.
    let t = Two::new(1);
    let (without, _) = APP.split_once("event_sources:").unwrap();
    t.write("lib/r.md", &items(1, "Within 3 s."));
    t.commit("lib");
    for (model, offered) in [(without, false), (APP, true)] {
        t.write("app/tyr-model.yaml", model);
        t.commit("app");
        t.write("app/tyr-model.yaml", APP);
        let words = said(&t.judged(&t.one)).1;
        assert_eq!(words.contains("--head HEAD"), offered, "{words}");
    }
}

/// <tyr-item id="7d0b61f4-3f0e-4b43-9a5e-0c1f6b7a2e09" type="unittest">
/// Saying what differs starts git as often for 300 files as for 3, once more for the commits
/// between only where results are all that differ, and as often for 300 results committed as
/// for 3.
/// <tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"></tyr-link>
/// </tyr-item>
#[test]
fn what_differs_costs_no_process_per_file() {
    if !has_git() {
        return;
    }
    let runs = |n: usize, code: bool| {
        let t = Two::new(1);
        let mut paths = Vec::new();
        std::fs::create_dir(t.top.join("kept")).unwrap();
        for k in 0..n {
            let log = run(1, &t.one) + &format!("run {k}\n");
            // Judged from a copy, so that each is known by its text.
            t.write(&format!("kept/{k}.log"), &log);
            paths.push(format!("../kept/{k}.log"));
            t.write(&format!("lib/{k}.log"), &log);
            if code {
                t.write(&format!("lib/{k}.c"), "x\n");
                t.write(&format!("lib/{k}.md"), "x\n");
            }
        }
        t.commit("lib");
        git(&t.lib(), &["tag", "-f", "v1.0"]);
        git(&t.lib(), &["checkout", "-q", "-f", "HEAD"]);
        let ws = Workspace::open(&t.top.join("app"), Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths,
            ..Default::default()
        };
        let _ = crate::vcs::take_runs();
        let r = judge_with(&ws, &args, &mut Default::default()).unwrap();
        let runs = crate::vcs::take_runs();
        assert_eq!(r.warnings == 0, !code, "{:?}", said(&r));
        let of = |what: &str| runs.iter().filter(|r| r.iter().any(|a| a == what)).count();
        assert_eq!(
            (of("diff-tree"), of("--topo-order")),
            (1, usize::from(!code))
        );
        runs.len()
    };
    for code in [false, true] {
        assert_eq!(runs(3, code), runs(300, code));
    }
}
