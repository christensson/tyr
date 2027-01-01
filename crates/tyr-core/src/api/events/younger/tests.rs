//! Links younger than the run: when they are told, and above all when not. Each test judges the
//! results of T-1 on R-1 and R-2 in a small repository of its own.

use std::path::{Path, PathBuf};

use super::super::results::{self, ResultsArgs};
use super::super::words::{linked_since_line, linking_words, section_counts};
use super::super::{EventsArgs, EventsResult, Linking, Status, judge_with};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{file_url, git, has_git};

const MODEL: &str = concat!(
    "id: x/app\nvcs: git\n",
    "files:\n  - {name: markdown, tags: hidden}\n",
    "externals:\n  - {id: x/lib, path: lib}\n",
    "items:\n  - name: test\n    fields:\n      - {name: key, type: string, unique: true}\n",
    "  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
    "links:\n  - {name: verifies, from: test, to: [req, 'x/lib:req']}\n",
    "  - {name: verifies_part, from: test, to: req}\n",
    "event_sources:\n  - name: run\n    default_event: result\n",
    "    fields:\n      - {name: commit, type: string, role: commit}\n",
    "      - {name: rig, type: {type: enum, values: [a, b]}}\n",
    "events:\n  - name: result\n    targets: test\n",
    "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
    "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
);

const LIB: &str = concat!(
    "id: x/lib\nvcs: git\nfiles:\n  - {name: markdown, tags: hidden}\n",
    "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
);

const T1: &str = "bbbbbbbb-0000-4000-8000-000000000001";
const R1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const R2: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const LIB_R: &str = "cccccccc-0000-4000-8000-000000000001";

fn req(id: &str, key: &str) -> String {
    format!("<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\">\nWithin 5 s.\n</tyr-item>\n\n")
}

/// T-1 with links, each its type and target as it is written.
fn linked_test(links: &[(&str, &str)]) -> String {
    let links: String = (links.iter())
        .map(|(ty, to)| format!("<tyr-link type=\"{ty}\" target=\"{to}\"/>\n"))
        .collect();
    format!("<tyr-item id=\"{T1}\" type=\"test\" key=\"T-1\">\nMeasured.\n{links}</tyr-item>\n")
}

struct Repo {
    _d: tempfile::TempDir,
    dir: PathBuf,
    /// Seconds since the first commit: each is made a minute after the one before.
    at: std::cell::Cell<u64>,
}

impl Repo {
    /// R-1 and R-2, and T-1 with `links`, committed.
    fn new(links: &[(&str, &str)]) -> (Repo, String) {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        let r = Repo {
            _d: d,
            dir,
            at: Default::default(),
        };
        r.write("tyr-model.yaml", MODEL);
        r.write("r.md", &format!("{}{}", req(R1, "R-1"), req(R2, "R-2")));
        r.write("t.md", &linked_test(links));
        git(&r.dir, &["init", "-q", "-b", "main"]);
        r.write(".git/info/exclude", "*.log\nlib\n");
        let first = r.commit();
        (r, first)
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), text).unwrap();
    }

    fn at(&self, minutes: u64, args: &[&str]) {
        let when = format!("{} +0000", 1_800_000_000 + minutes * 60);
        let done = crate::vcs::command_outside_repository("git")
            .current_dir(&self.dir)
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_COMMITTER_DATE", &when)
            .env("GIT_AUTHOR_DATE", &when)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    fn commit(&self) -> String {
        self.at.set(self.at.get() + 1);
        self.commit_at(self.at.get())
    }

    fn commit_at(&self, minutes: u64) -> String {
        git(&self.dir, &["add", "-A"]);
        self.at(minutes, &["commit", "-qm", "c"]);
        git(&self.dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// T-1 written with `links`, and committed.
    fn link(&self, links: &[(&str, &str)]) -> String {
        self.write("t.md", &linked_test(links));
        self.commit()
    }

    /// T-1 passed on each of `runs`: a commit ("" for a source that names none), and its rig.
    fn judged_on(&self, runs: &[(&str, &str)], head: Option<&str>) -> EventsResult {
        let log: String = (runs.iter())
            .map(|(commit, rig)| {
                let field = |name, v: &str| match v {
                    "" => String::new(),
                    v => format!(" {name}=\"{v}\""),
                };
                format!(
                    "<tyr-event-source type=\"run\"{}{}/>\n<tyr-event target=\"{T1}\" status=\"passed\"/>\n",
                    field("commit", commit),
                    field("rig", rig)
                )
            })
            .collect();
        self.write("run.log", &log);
        judge(&self.dir, head)
    }

    fn judged(&self, runs: &[&str]) -> EventsResult {
        let runs: Vec<(&str, &str)> = runs.iter().map(|c| (*c, "")).collect();
        self.judged_on(&runs, None)
    }
}

fn judge(dir: &Path, head: Option<&str>) -> EventsResult {
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let args = EventsArgs {
        paths: vec!["run.log".into()],
        head: head.map(str::to_string),
        ..Default::default()
    };
    judge_with(&ws, &args, &mut Default::default()).unwrap()
}

/// How T-1 stands at the item called `name`, and the item's status.
fn row<'a>(r: &'a EventsResult, name: &str) -> (Status, &'a Linking) {
    let items = &r.types[0].through[0].items;
    let i = (items.iter().find(|i| i.item.name() == name)).expect(name);
    (i.status, &i.targets[0])
}

/// What is said of T-1 at `name`, which passes all the same; "" for nothing. Every count
/// agrees with it.
fn said(r: &EventsResult, name: &str) -> String {
    let (status, l) = row(r, name);
    assert_eq!(status, Status::Pass, "{name}: {l:?}");
    assert_eq!(r.errors, 0, "{:?}", r.diagnostics);
    let of = &r.types[0];
    let told: Vec<&Linking> = (of.through[0].items.iter())
        .flat_map(|i| &i.targets)
        .filter(|l| !l.linked_since.is_empty())
        .collect();
    assert_eq!(of.through[0].pass_younger, told.len());
    assert_eq!(of.linked_since.as_ref().map_or(0, |s| s.count), told.len());
    assert_eq!(
        section_counts(of).contains("linked since the run"),
        !told.is_empty()
    );
    let words = linking_words(l, "T-1");
    let words = words.strip_prefix("T-1 pass").unwrap();
    assert_eq!(words.is_empty(), l.linked_since.is_empty());
    words.trim_start().to_string()
}

fn short(commit: &str) -> &str {
    &commit[..7]
}

/// <tyr-item id="e4b4725d-2445-4e1d-890a-ddd0646b667b" type="unittest">
/// A test passed, and was linked to a second requirement afterwards, or its link got another
/// type: both pass, and the later link is told with the run's commit, in the count and in a line, and
/// the one the run had is not. Also where the link is not committed yet, at an earlier version
/// judged, and to another project's item.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn a_later_link_is_told() {
    if !has_git() {
        return;
    }
    let (repo, a) = Repo::new(&[("verifies", R1)]);
    let both = [("verifies", R1), ("verifies", R2)];
    let words = format!("(linked since the run, {})", short(&a));
    repo.write("t.md", &linked_test(&both));
    let r = repo.judged(&[&a]);
    // On the last commit nothing is compared: the note names the test.
    assert_eq!(said(&r, "R-2"), "");
    let b = repo.commit();
    let r = repo.judged(&[&a]);
    assert_eq!(said(&r, "R-2"), words);
    assert_eq!(said(&r, "R-1"), "");
    assert_eq!(
        linked_since_line(&r.types[0]).unwrap(),
        "linked since the run: R-2 ← T-1: read whether that run tested it, or run T-1 again on a later commit"
    );
    let of = section_counts(&r.types[0]);
    assert!(
        of.ends_with("2 items through verifies: 2 pass (1 of them linked since the run)"),
        "{of}"
    );
    // Run again with the link, also beside the old run.
    assert_eq!(said(&repo.judged(&[&b]), "R-2"), "");
    assert_eq!(said(&repo.judged(&[&a, &b]), "R-2"), "");
    // A later commit, and a link that none holds yet.
    repo.write("code.c", "int x;\n");
    let c = repo.commit();
    assert_eq!(said(&repo.judged_on(&[(&a, "")], Some(&b)), "R-2"), words);
    repo.write("t.md", &linked_test(&[("verifies", R1)]));
    let out = repo.commit();
    repo.write("code.c", "int y;\n");
    repo.commit();
    repo.write("t.md", &linked_test(&both));
    let r = repo.judged(&[&a, &out]);
    assert_eq!(
        said(&r, "R-2"),
        format!("(linked since the runs, {}, {})", short(&a), short(&out))
    );
    assert_eq!(
        linked_since_line(&r.types[0]).unwrap(),
        "linked since the runs: R-2 ← T-1: read whether those runs tested it, or run T-1 again on a later commit"
    );
    let of = format!("(linked since the run, {})", short(&a));
    assert_eq!(said(&repo.judged(&[&a]), "R-2"), of);
    assert_eq!(said(&repo.judged(&[&a, &c]), "R-2"), "");
    // To an item of another project: the link is the test's.
    std::fs::create_dir(repo.dir.join("lib")).unwrap();
    repo.write("lib/tyr-model.yaml", LIB);
    repo.write("lib/l.md", &req(LIB_R, "L-1"));
    let other = format!("{LIB_R}\" project=\"x/lib");
    repo.link(&[("verifies", R1), ("verifies", R2), ("verifies", &other)]);
    let r = repo.judged(&[&a]);
    assert_eq!(said(&r, "L-1"), of);
}

/// <tyr-item id="2f8cdc23-8a87-4bee-93a2-b00809e8c199" type="unittest">
/// A link that tested a part at the run and tests all of it now is told with what it was. A type
/// renamed in the model is the same link; one taken out of it, whose links got a type that was there,
/// is not. A link of the other type that is still there is not the one that changed.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn a_type_changed_since_is_told() {
    if !has_git() {
        return;
    }
    let (repo, a) = Repo::new(&[("verifies_part", R1), ("verifies", R2)]);
    repo.link(&[("verifies", R1), ("verifies", R2)]);
    let was = format!("(its link was verifies_part at the run, {})", short(&a));
    let r = repo.judged(&[&a]);
    assert_eq!(said(&r, "R-1"), was);
    assert_eq!(
        linked_since_line(&r.types[0]).unwrap(),
        "linked since the run: R-1 ← T-1 (verifies_part before): read whether that run tested it, or run T-1 again on a later commit"
    );
    assert_eq!(said(&r, "R-2"), "");
    // The type is gone from the model, where the other one was before.
    let part = "  - {name: verifies_part, from: test, to: req}\n";
    repo.write("tyr-model.yaml", &MODEL.replace(part, ""));
    repo.commit();
    assert_eq!(said(&repo.judged(&[&a]), "R-1"), was);
    // Renamed, in the model and at the test.
    repo.write(
        "tyr-model.yaml",
        &MODEL
            .replace("verifies_part", "covers")
            .replace("verifies", "tests"),
    );
    repo.link(&[("tests", R2)]);
    assert_eq!(said(&repo.judged(&[&a]), "R-2"), "");
    repo.write("tyr-model.yaml", MODEL);
    repo.link(&[("verifies_part", R1), ("verifies", R1)]);
    assert_eq!(
        said(&repo.judged(&[&a]), "R-1"),
        format!("(linked since the run, {})", short(&a))
    );
}

/// <tyr-item id="a256fbf5-ac47-46be-b982-c733bc9ac8ab" type="unittest">
/// Nothing is said of a link that is as old as the run: its test, its file or the requirement
/// moved, a new key, the tag written another way, a review recorded, the link taken out and written
/// again, and a target that the run's commit has by key. Where a run's commit is not known or does
/// not hold the test, nothing either.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn an_old_link_is_not_told() {
    if !has_git() {
        return;
    }
    let (repo, a) = Repo::new(&[("verifies", R1)]);
    let quiet = |what: &str| assert_eq!(said(&repo.judged(&[&a]), "R-1"), "", "{what}");
    std::fs::rename(repo.dir.join("t.md"), repo.dir.join("moved.md")).unwrap();
    repo.commit();
    quiet("the test's file renamed");
    let moved = format!("{}{}", req(R2, "R-2"), linked_test(&[("verifies", R1)]));
    std::fs::remove_file(repo.dir.join("moved.md")).unwrap();
    repo.write("r.md", &moved);
    repo.write("one.md", &req(R1, "R-1"));
    repo.commit();
    quiet("the test and the requirement moved");
    let with = |attrs: &str| {
        format!(
            "{}<tyr-item  type='test' key=\"T-1\"\n  id='{T1}'>\nMeasured.\n<tyr-link {attrs}></tyr-link>\n</tyr-item>\n",
            req(R2, "R-2")
        )
    };
    repo.write("r.md", &with(&format!("target='{R1}'   type='verifies'")));
    repo.commit();
    quiet("written another way");
    let hash = "0".repeat(64);
    let reviewed = format!("type=\"verifies\" target=\"{R1}\" reviewed=\"v2:sha256:{hash}\"");
    repo.write("r.md", &with(&reviewed));
    repo.commit();
    quiet("reviewed");
    repo.write("r.md", &req(R2, "R-2"));
    repo.link(&[]);
    repo.link(&[("verifies", R1)]);
    quiet("taken out and written again");

    // By key and by short id at the run.
    for target in ["R-1", &R1[..8]] {
        let then = repo.link(&[("verifies", target)]);
        repo.link(&[("verifies", R1)]);
        assert_eq!(said(&repo.judged(&[&then]), "R-1"), "", "{target}");
    }

    // Not known: no commit, none that is here, more than a hash, a run of which that holds.
    repo.link(&[("verifies", R1), ("verifies", R2)]);
    assert_ne!(said(&repo.judged(&[&a]), "R-2"), "");
    for other in ["", "1234567890abcdef", &format!("{a}-dirty")] {
        assert_eq!(said(&repo.judged(&[other]), "R-2"), "", "{other}");
        assert_eq!(said(&repo.judged(&[&a, other]), "R-2"), "", "{other}");
    }
    // A commit before the test.
    std::fs::remove_file(repo.dir.join("t.md")).unwrap();
    let none = repo.commit();
    repo.link(&[("verifies", R1), ("verifies", R2)]);
    assert_eq!(said(&repo.judged(&[&none]), "R-2"), "");

    // A shallow clone does not have the run's commit.
    let (inside, from) = (repo.dir.join(".git"), file_url(&repo.dir));
    git(&inside, &["clone", "-q", "--depth", "1", &from, "clone"]);
    let clone = inside.join("clone");
    std::fs::copy(repo.dir.join("run.log"), clone.join("run.log")).unwrap();
    let log = std::fs::read_to_string(clone.join("run.log")).unwrap();
    std::fs::write(clone.join("run.log"), log.replace(&none, &a)).unwrap();
    assert_eq!(said(&judge(&clone, None), "R-2"), "");
}

/// <tyr-item id="14220c93-2777-4543-a3d9-4c048e17b6ed" type="unittest">
/// A link made on a branch before the run's commit, and joined after it, is as old as the run:
/// nothing is said, also where the test's file was moved on the branch and again later. One made on
/// that branch later than the run's commit, and one in the merge itself, are told. Nor is a link
/// younger that the run's commit took out, where an older version is judged or a branch that kept it.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_a_merge_brought() {
    if !has_git() {
        return;
    }
    let linked = [("verifies", R1), ("verifies", R2)];
    for (made, later, told) in [(5, false, false), (15, false, true), (5, true, true)] {
        let (repo, _) = Repo::new(&[("verifies", R1)]);
        git(&repo.dir, &["switch", "-q", "-c", "side"]);
        match later {
            true => repo.write("side.c", "int s;\n"),
            false => repo.write("t.md", &linked_test(&linked)),
        }
        let side = repo.commit_at(made);
        // The branch goes on, without a word of it.
        repo.write("more.c", "int m;\n");
        repo.commit_at(20);
        git(&repo.dir, &["switch", "-q", "main"]);
        repo.write("code.c", "int x;\n");
        let run = repo.commit_at(10);
        repo.at(30, &["merge", "-q", "--no-commit", "--no-ff", "side"]);
        if later {
            repo.write("t.md", &linked_test(&linked));
        }
        repo.commit_at(30);
        let r = repo.judged(&[&run]);
        assert_eq!(!said(&r, "R-2").is_empty(), told, "{made} {later}");
        // A run on the branch had it, where the link was made there.
        let r = repo.judged(&[&side, &run]);
        assert_eq!(said(&r, "R-2").is_empty(), !later, "{made}");
    }

    // The branch moved the test's file, and so did a later commit: in neither does the test stand
    // where the branch had it.
    let (repo, _) = Repo::new(&[("verifies", R1)]);
    let to = |file: &str, links: &[(&str, &str)]| {
        std::fs::remove_file(repo.dir.join("t.md")).ok();
        std::fs::remove_file(repo.dir.join("s.md")).ok();
        repo.write(file, &linked_test(links));
    };
    git(&repo.dir, &["switch", "-q", "-c", "side"]);
    to("s.md", &linked);
    repo.commit_at(5);
    git(&repo.dir, &["switch", "-q", "main"]);
    repo.write("code.c", "int x;\n");
    let run = repo.commit_at(10);
    repo.at(30, &["merge", "-q", "--no-ff", "-m", "m", "side"]);
    to("u.md", &linked);
    repo.commit_at(40);
    assert_eq!(said(&repo.judged(&[&run]), "R-2"), "");

    // Taken out: judged before that, and on a branch that has it still.
    let (repo, first) = Repo::new(&linked);
    git(&repo.dir, &["switch", "-q", "-c", "side"]);
    let run = repo.link(&[("verifies", R1)]);
    let r = repo.judged_on(&[(&run, "")], Some(&first));
    assert_eq!(said(&r, "R-2"), "");
    git(&repo.dir, &["switch", "-q", "main"]);
    repo.write("code.c", "int x;\n");
    repo.commit();
    assert_eq!(said(&repo.judged(&[&run]), "R-2"), "");
}

/// <tyr-item id="d5e60a85-fee2-4362-a140-494ae8bb75c9" type="unittest">
/// Where a result is expected of each rig, a rig whose run is without the link is told though the
/// other one's had it, and a commit that both ran on is named once. A test or a requirement that reads otherwise since makes an outdated pass and
/// nothing else is said, and the run that read both as they are decides, not an older one that had
/// the link.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn runs_by_themselves_and_an_outdated_pass() {
    if !has_git() {
        return;
    }
    let (repo, _) = Repo::new(&[("verifies", R1)]);
    let each = MODEL.replace("  - name: run\n", "  - name: run\n    expect_each: [rig]\n");
    repo.write("tyr-model.yaml", &each);
    let a = repo.commit();
    let b = repo.link(&[("verifies", R1), ("verifies", R2)]);
    let r = repo.judged_on(&[(&a, "a"), (&b, "b")], None);
    let of = format!("(linked since the run, {})", short(&a));
    assert_eq!(said(&r, "R-2"), of);
    let r = repo.judged_on(&[(&a, "a"), (&a, "b")], None);
    assert_eq!(said(&r, "R-2"), of);
    assert_eq!(
        said(&repo.judged_on(&[(&b, "a"), (&b, "b")], None), "R-2"),
        ""
    );
    assert_eq!(
        said(
            &repo.judged_on(&[(&a, "a"), (&b, "a"), (&b, "b")], None),
            "R-2"
        ),
        ""
    );

    repo.write("tyr-model.yaml", MODEL);
    let changed = linked_test(&[("verifies", R1), ("verifies", R2)]).replace("Measured", "Counted");
    repo.write("t.md", &changed);
    repo.commit();
    let r = repo.judged(&[&a]);
    let (status, l) = row(&r, "R-2");
    assert_eq!(status, Status::OutdatedPass);
    assert!(l.linked_since.is_empty());
    assert_eq!(r.types[0].linked_since, None);
    assert_eq!(r.types[0].through[0].pass_younger, 0);

    // `b` has the link and another test; a later run read the test as it is, without the link.
    repo.write(
        "t.md",
        &changed.replace(&format!("target=\"{R2}\""), &format!("target=\"{R1}\"")),
    );
    let c = repo.commit();
    repo.write("t.md", &changed);
    repo.commit();
    let of = format!("(linked since the run, {})", short(&c));
    assert_eq!(said(&repo.judged(&[&b, &c]), "R-2"), of);
}

/// <tyr-item id="7fe489a9-75cd-446a-9ff2-678af37e8103" type="unittest">
/// Of 40 tests linked later git is asked as often as of one, also where a merge brought an older
/// commit in, and four times more than where no link is younger.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn git_is_not_asked_per_link() {
    if !has_git() {
        return;
    }
    let asked = |n: usize, later: bool| {
        let (repo, _) = Repo::new(&[("verifies", R1)]);
        let id = |k: usize| format!("dddddddd-0000-4000-8000-{k:012}");
        let tests = |to: &str| -> String {
            (0..n)
                .map(|k| {
                    linked_test(&[("verifies", to)])
                        .replace(T1, &id(k))
                        .replace("T-1", &format!("D-{k}"))
                })
                .collect()
        };
        repo.write("d.md", &tests(R1));
        repo.commit();
        git(&repo.dir, &["switch", "-q", "-c", "side"]);
        repo.write("side.c", "int s;\n");
        repo.commit();
        git(&repo.dir, &["switch", "-q", "main"]);
        repo.write("code.c", "int x;\n");
        let run = repo.commit();
        repo.at(9, &["merge", "-q", "--no-ff", "-m", "m", "side"]);
        if later {
            repo.write("d.md", &tests(R2));
        }
        repo.write("code.c", "int y;\n");
        repo.commit();
        let mut log = format!("<tyr-event-source type=\"run\" commit=\"{run}\"/>\n");
        for k in 0..n {
            log += &format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", id(k));
        }
        repo.write("run.log", &log);
        crate::vcs::take_runs();
        let r = judge(&repo.dir, None);
        let of = &r.types[0].linked_since;
        assert_eq!(
            of.as_ref().map_or(0, |s| s.count),
            if later { n } else { 0 }
        );
        crate::vcs::take_runs().len()
    };
    let (none, one, many) = (asked(40, false), asked(1, true), asked(40, true));
    assert_eq!(one, many);
    // What was joined, the time of the run's commit, and the two ids made sure of.
    assert!(many <= none + 4, "{none} {many}");
}

/// <tyr-item id="613c28bb-5f81-4d71-ba52-34bb1e8adb40" type="unittest">
/// Both UIs say a younger link at the test, in the list of what is not open and in the item pane of
/// the requirement, and once among the notes, in the words of `tyr events`. Where the model reviews
/// the link and it has no review, the row says both, and the count only that.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// <tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"></tyr-link>
/// </tyr-item>
#[test]
fn the_uis_say_it_and_no_review_comes_first() {
    if !has_git() {
        return;
    }
    let (repo, a) = Repo::new(&[("verifies", R1)]);
    repo.link(&[("verifies", R1), ("verifies", R2)]);
    repo.judged(&[&a]);
    let ws = Workspace::open(&repo.dir, Access::ReadOnly).unwrap();
    let args = ResultsArgs {
        paths: vec!["run.log".into()],
        head: None,
    };
    let (shown, by_item) = results::judged(&ws, &args, &results::Kept::default());
    let words = format!("linked since the run, {}", short(&a));
    let line = "linked since the run: R-2 ← T-1: read whether that run tested it, or run T-1 again on a later commit";
    let texts = |want: &str| shown.rows.iter().filter(|r| r.text == want).count();
    assert_eq!((texts(&words), texts(line)), (1, 1), "{:?}", shown.rows);
    let of = |id: &str| {
        let pane = by_item.item(&shown, None, id);
        pane.rows.iter().filter(|r| r.text.contains(&words)).count()
    };
    assert_eq!((of(R1), of(R2)), (0, 1));

    let to = "to: [req, 'x/lib:req']}";
    repo.write(
        "tyr-model.yaml",
        &MODEL.replace(to, &to.replace('}', ", review: true}")),
    );
    repo.commit();
    let r = repo.judged(&[&a]);
    let (status, l) = row(&r, "R-2");
    assert_eq!(status, Status::Pass);
    assert_eq!(
        linking_words(l, "T-1"),
        format!("T-1 pass (no review recorded; {words})")
    );
    let through = &r.types[0].through[0];
    assert_eq!((through.pass_unreviewed, through.pass_younger), (2, 0));
    let of = section_counts(&r.types[0]);
    assert!(
        of.ends_with("2 pass (all over a link with no review recorded)"),
        "{of}"
    );
    assert_eq!(linked_since_line(&r.types[0]).unwrap(), line);
}
