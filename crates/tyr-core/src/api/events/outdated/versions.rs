//! Tests of a run compared with the version that a model names of another project (ADR 0058):
//! two projects, each in a repository of its own.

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
        let model = APP.split_once("event_sources:").unwrap().1;
        let model = model.replace("x/lib:", "");
        t.write("lib/tyr-model.yaml", &format!("{LIB}event_sources:{model}"));
        let base = t.commit("lib");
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
