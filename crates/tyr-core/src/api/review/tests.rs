//! The tests of the review.

use super::*;
use crate::api::Access;
use std::path::Path;

/// Run git in `dir` without the user's configuration.
pub(super) fn git(dir: &Path, args: &[&str]) {
    let ok = crate::vcs::command_outside_repository("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(ok, "git {args:?}");
}

const MODEL: &str = "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    review: true\n";

fn id(n: usize) -> String {
    format!("{n:08x}-1111-4111-8111-111111111111")
}

/// Item `n` with `text` and links to `targets`.
pub(super) fn item(n: usize, text: &str, targets: &[usize]) -> String {
    let links: String = targets
        .iter()
        .map(|t| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(*t)))
        .collect();
    format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n{text}\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

/// The listed links' targets and the summaries of their reviewed versions.
fn listed(dir: &Path) -> Vec<(String, String)> {
    let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let args = ReviewArgs {
        list: true,
        ..Default::default()
    };
    let r = run(&mut ws, &args).unwrap();
    r.links
        .iter()
        .map(|l| {
            assert_eq!(l.state, "suspect", "{l:?}");
            let v = l.reviewed_version.as_ref().map(|c| c.summary.clone());
            (l.target.key.clone().unwrap(), v.unwrap_or_default())
        })
        .collect()
}

/// <tyr-item id="e0184aa2-4757-41c9-8184-769aa663b8c5" type="unittest">
/// A link is marked only for its target as it was read: with `expected`, the hash `show`
/// gave, a target changed since is refused as a conflict naming it, also one of another
/// project, a snapshot behind the file included, and no file changes; with the hash it has
/// now the link is marked. With what was read of the link's own item too, a change of its text
/// is refused naming it, and another of its links marked is not. `expected` without `to`, with several items or with a list is
/// refused.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn marked_only_as_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ext).unwrap();
    let model = MODEL.replace("vcs: git\n", "");
    let more = "  - name: satisfies\n    from: req\n    to: ext:creq\n    review: true\n\
                    externals:\n  - id: ext\n    path: ../ext\n";
    std::fs::write(
        home.join("tyr-model.yaml"),
        format!("id: home\n{model}{more}"),
    )
    .unwrap();
    let ext_model = model.split("links:").next().unwrap().replace("req", "creq");
    std::fs::write(ext.join("tyr-model.yaml"), format!("id: ext\n{ext_model}")).unwrap();
    let there = |text: &str| {
        let it = item(9, text, &[]).replace("type=\"req\"", "type=\"creq\"");
        std::fs::write(ext.join("e.md"), it).unwrap();
    };
    let targets = |text: &str| {
        std::fs::write(
            home.join("t.md"),
            item(2, text, &[]) + &item(3, "Other.", &[]),
        )
        .unwrap()
    };
    there("Within 5 s.");
    targets("Within 6 s.");
    let sat = format!(
        "<tyr-link type=\"satisfies\" project=\"ext\" target=\"{}\"/>\n</tyr-item>",
        id(9)
    );
    let source = item(1, "Source.", &[2, 3]).replace("</tyr-item>", &sat);
    std::fs::write(home.join("s.md"), &source).unwrap();
    let source_now = || std::fs::read_to_string(home.join("s.md")).unwrap();

    let open = || Workspace::open(&home, Access::ReadWrite).unwrap();
    let hash = |name: &str| {
        let ws = open();
        ws.item_ref(ws.resolve_any(name).unwrap()).hash()
    };
    let args = |to: &str, expected: &str| ReviewArgs {
        items: vec!["R-1".into()],
        to: Some(to.into()),
        expected: Some(expected.into()),
        ..Default::default()
    };
    for (name, said) in [("R-2", "R-2"), ("ext:R-9", "ext:R-9")] {
        let read = hash(name);
        let mut behind = open();
        match name {
            "R-2" => targets("Within 60 s, or never."),
            _ => there("Within 50 s, or never."),
        }
        for ws in [&mut open(), &mut behind] {
            let e = run(ws, &args(name, &read)).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
            let start = format!("{said} changed since it was read (its hash is ");
            assert!(e.message.starts_with(&start), "{e}");
            let end = format!("read it again with `tyr show {said}`");
            assert!(e.message.ends_with(&end), "{e}");
            let ui = changed_while_read("R-2", e.kind.name(), &e.message);
            assert_eq!(
                ui.as_deref(),
                Some("R-2 changed while you read it: look again, then R")
            );
        }
        assert_eq!(source_now(), source);
    }
    // What was not read is not confirmed by a snapshot behind the file either: read as
    // the file is now, with the snapshot of before.
    let mut behind = open();
    targets("Within 7 s.");
    let e = run(&mut behind, &args("R-2", &hash("R-2"))).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
    assert_eq!(source_now(), source);

    // Of both ends, as a UI reads them at once: the item's text, not its other links. A
    // workspace that has not read the change yet does not mark it either.
    let shown = |to: &str| {
        let j = card::judged(&open(), "R-1", "refines", to).unwrap();
        ReviewArgs {
            expected_item: Some(j.item_read),
            ..args(to, &j.hash)
        }
    };
    let read = shown("R-2");
    let mut behind = open();
    let reworded = source.replace("Source.", "Another source.");
    std::fs::write(home.join("s.md"), &reworded).unwrap();
    for ws in [&mut open(), &mut behind] {
        let e = run(ws, &read).unwrap_err();
        let ui = changed_while_read("R-2", e.kind.name(), &e.message);
        assert_eq!(
            ui.as_deref(),
            Some("R-1 changed while you read it: look again, then R"),
            "{e}"
        );
        assert_eq!(source_now(), reworded);
    }
    let two = ReviewArgs {
        items: vec!["R-1".into(), "R-2".into()],
        expected: None,
        ..read.clone()
    };
    let e = run(&mut open(), &two).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{e}");
    std::fs::write(home.join("s.md"), &source).unwrap();

    let args = |to: &str, hash: &str| ReviewArgs {
        expected: Some(hash.into()),
        to: Some(to.into()),
        ..read.clone()
    };
    for name in ["R-2", "ext:R-9"] {
        let r = run(&mut open(), &args(name, &hash(name))).unwrap();
        assert_eq!((r.links.len(), r.reviewed), (1, true));
    }
    let left = open();
    let w = left.snapshot().world();
    let at = |n: &str| left.resolve_any(n).unwrap();
    let state = |ty: &str, to: &str| waits(&w, at("R-1"), ty, at(to));
    assert_eq!(state("refines", "R-2"), Some(false));
    assert_eq!(state("satisfies", "ext:R-9"), Some(false));
    assert_eq!(state("refines", "R-3"), Some(true));
    assert_eq!(state("satisfies", "R-3"), None);

    // One target read, one link marked.
    let h = hash("R-3");
    for bad in [
        ReviewArgs {
            to: None,
            ..args("R-3", &h)
        },
        ReviewArgs {
            items: vec!["R-1".into(), "R-2".into()],
            ..args("R-3", &h)
        },
        ReviewArgs {
            list: true,
            ..args("R-3", &h)
        },
    ] {
        let e = run(&mut open(), &bad).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{e}");
        assert!(e.message.contains("with `to`"), "{e}");
    }
    // Another refusal is said as it comes.
    assert_eq!(
        changed_while_read("R-2", "conflict", "a.md changed meanwhile"),
        None
    );
    assert_eq!(
        changed_while_read("R-2", "io", "R-2 changed since it was read (its hash is x"),
        None
    );
}

/// <tyr-item id="a71d14de-0fa1-4886-b881-b92dbc07a03e" type="unittest">
/// A listed link says whether its target's history can be read (a marked one does
/// not), and the reason its target is shown as it is now follows: no version control
/// for a target of another project that is in no repository; the reviewed version
/// not among the commits for a target at home, with version control, reviewed before
/// it was committed.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn reason_follows_the_targets_history() {
    if crate::vcs::command_outside_repository("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ext).unwrap();
    let model = format!(
        "id: home\n{MODEL}  - name: satisfies\n    from: req\n    to: ext:creq\n    review: true\n\
             externals:\n  - id: ext\n    path: ../ext\n"
    );
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
        ext.join("tyr-model.yaml"),
        "id: ext\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n",
    )
    .unwrap();
    let ext_item = |text: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"creq\" key=\"E-1\">\n\n{text}\n\n</tyr-item>\n",
            id(9)
        )
    };
    let home_items = |text: &str| {
        let sat = format!(
            "<tyr-link type=\"satisfies\" project=\"ext\" target=\"{}\"/>\n",
            id(9)
        );
        format!(
            "{}{}<tyr-item id=\"{}\" type=\"req\" key=\"R-3\">\n\nOuter.\n\n{sat}</tyr-item>\n",
            item(1, "Source.", &[2]),
            item(2, text, &[]),
            id(3)
        )
    };
    std::fs::write(ext.join("e.md"), ext_item("First.")).unwrap();
    std::fs::write(home.join("a.md"), home_items("First.")).unwrap();
    // Reviewed before anything was committed, then both targets changed.
    let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    let marked = run(&mut ws, &all).unwrap();
    assert_eq!(marked.links.len(), 2, "{marked:?}");
    // Marking does not open any history.
    assert!(marked.links.iter().all(|l| l.history.is_none()));
    let reviewed = std::fs::read_to_string(home.join("a.md")).unwrap();
    std::fs::write(home.join("a.md"), reviewed.replace("First.", "Second.")).unwrap();
    std::fs::write(ext.join("e.md"), ext_item("Second.")).unwrap();
    git(&home, &["init", "-q"]);
    git(&home, &["add", "-A"]);
    git(&home, &["commit", "-qm", "First"]);

    let mut ws = Workspace::open(&home, Access::ReadOnly).unwrap();
    let list = ReviewArgs {
        list: true,
        ..Default::default()
    };
    let r = run(&mut ws, &list).unwrap();
    let link = |key: &str| {
        r.links
            .iter()
            .find(|l| l.target.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} in {:?}", r.links))
    };
    let (at_home, outside) = (link("R-2"), link("E-1"));
    assert_eq!(
        (at_home.state.as_str(), outside.state.as_str()),
        ("suspect", "suspect")
    );
    assert!(at_home.reviewed_version.is_none() && outside.reviewed_version.is_none());
    assert_eq!(
        (at_home.history, outside.history),
        (Some(true), Some(false))
    );
    assert_eq!(at_home.no_diff_reason(), Some(NOT_IN_HISTORY));
    assert_eq!(outside.no_diff_reason(), Some(NO_VCS));
    let json = serde_json::to_value(outside).unwrap();
    assert_eq!(json["history"], false, "{json}");
    assert_eq!(no_diff_reason("unreviewed", false, true), Some(NEVER));
    assert_eq!(no_diff_reason("suspect", true, false), None);
}

/// <tyr-item id="b62bd059-6eeb-418d-9bb5-ac87d5a53f4b" type="unittest">
/// Listing suspect links reads only the target's file at the commit that wrote their
/// fingerprints, each version once for all the targets in it, even when the target's
/// last change touched twenty files; a target whose file was renamed since is looked
/// for from the last commit and followed to its old name.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn listing_reads_each_commit_once() {
    if crate::vcs::command_outside_repository("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    // Targets 1–3 in a.md, 4–5 in b.md, their sources in s.md; 18 other files.
    let write = |word: &str| {
        let file = |items: &[usize]| -> String {
            items
                .iter()
                .map(|&n| item(n, &format!("Req {n} {word}."), &[]))
                .collect()
        };
        std::fs::write(dir.join("a.md"), file(&[1, 2, 3])).unwrap();
        std::fs::write(dir.join("b.md"), file(&[4, 5])).unwrap();
        for n in 0..18 {
            std::fs::write(dir.join(format!("f{n}.md")), file(&[100 + n])).unwrap();
        }
    };
    std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
    write("first");
    let sources: String = (1..=5).map(|t| item(10 + t, "Source.", &[t])).collect();
    std::fs::write(dir.join("s.md"), sources).unwrap();
    git(dir, &["init", "-q"]);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "First"]);
    let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    assert_eq!(run(&mut ws, &all).unwrap().links.len(), 5);
    git(dir, &["commit", "-qam", "Reviewed"]);
    // One commit changes the 20 item files, the 5 targets among them.
    write("second");
    git(dir, &["commit", "-qam", "Second"]);

    let want: Vec<(String, String)> = (1..=5)
        .map(|t| (format!("R-{t}"), "First".to_string()))
        .collect();
    let _ = crate::api::history::take_parsed();
    assert_eq!(listed(dir), want);
    // Each target file at Reviewed, which wrote the fingerprints (First's version
    // of it), once: nothing else.
    let mut parsed = crate::api::history::take_parsed();
    parsed.sort();
    assert_eq!(parsed, ["a.md", "b.md"]);

    // Renamed: the targets in it are followed to the old name, found in the commit that
    // renamed it; every version is still read once.
    git(dir, &["mv", "b.md", "z.md"]);
    git(dir, &["commit", "-qm", "Rename"]);
    assert_eq!(listed(dir), want);
    let mut parsed = crate::api::history::take_parsed();
    parsed.sort();
    // b.md as it was reviewed and as it was renamed, which z.md still is.
    assert_eq!(parsed, ["a.md", "b.md", "b.md", "z.md"]);
}

/// <tyr-item id="27fecab0-6f12-4a62-bf17-cf58e0f360f4" type="unittest">
/// Listing suspect links finds each reviewed version from the commit that wrote the
/// fingerprints: one search for all the fingerprints of a file, and the target's
/// history read from there (its last change at or before it, also when that commit
/// changed it); a link whose fingerprint no commit wrote is looked up from the last
/// commit, however many changes back. The commits of a file are listed once per start,
/// for all the targets in it, and what is not committed yet is asked of git once.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// </tyr-item>
#[test]
fn listing_starts_at_the_review_commit() {
    use crate::vcs::testing::{commit_all, git, has_git};
    if !has_git() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q"]);
    let targets = |t: [&str; 4]| -> (String, String) {
        let text = (t.iter().enumerate())
            .map(|(n, x)| item(n + 1, x, &[]))
            .collect();
        ("t.md".to_string(), text)
    };
    // R-1 has two links in s.md; R-4's link is in s2.md, never committed.
    let sources = item(11, "One.", &[1]) + &item(12, "Two.", &[1]);
    let sources = sources + &item(13, "Three.", &[2]) + &item(14, "Four.", &[3]);
    let mut commits = vec![(
        "First".to_string(),
        vec![
            ("tyr-model.yaml".to_string(), MODEL.to_string()),
            targets(["V1.", "A.", "X1.", "W0."]),
            ("s.md".to_string(), sources),
        ],
    )];
    for k in 2..=37 {
        let v = format!("V{k}.");
        commits.push((
            format!("Change {k}"),
            vec![targets([&v, "A.", "X1.", "W0."])],
        ));
    }
    commit_all(dir, &commits);
    std::fs::write(dir.join("s2.md"), item(15, "Five.", &[4])).unwrap();
    // R-2 changed and reviewed in one commit.
    std::fs::write(dir.join("t.md"), targets(["V37.", "B.", "X1.", "W0."]).1).unwrap();
    let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    assert_eq!(run(&mut ws, &all).unwrap().links.len(), 5);
    git(dir, &["commit", "-qam", "Review"]);
    let review = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
    // Since: R-1 three changes, R-2 one, R-4 six hundred.
    let mut commits = Vec::new();
    for k in 38..=40 {
        let v = format!("V{k}.");
        commits.push((
            format!("Change {k}"),
            vec![targets([&v, "B.", "X1.", "W0."])],
        ));
    }
    commits.push(("B2".into(), vec![targets(["V40.", "B2.", "X1.", "W0."])]));
    for k in 1..=600 {
        let w = format!("W{k}.");
        commits.push((format!("W{k}"), vec![targets(["V40.", "B2.", "X1.", &w])]));
    }
    commit_all(dir, &commits);
    // R-3: changed, its link reviewed without committing it, then changed again.
    let now = |x: &str| targets(["V40.", "B2.", x, "W600."]).1;
    std::fs::write(dir.join("t.md"), now("X2.")).unwrap();
    git(dir, &["commit", "-qam", "X2"]);
    let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
    let one = ReviewArgs {
        items: vec!["R-14".into()],
        ..Default::default()
    };
    assert_eq!(run(&mut ws, &one).unwrap().links.len(), 1);
    std::fs::write(dir.join("t.md"), now("X3.")).unwrap();
    git(dir, &["commit", "-qm", "X3", "--", "t.md"]);

    let _ = crate::vcs::take_runs();
    let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let list = ReviewArgs {
        list: true,
        ..Default::default()
    };
    let r = run(&mut ws, &list).unwrap();
    let got: Vec<(String, String, String)> = (r.links.iter())
        .map(|l| {
            assert_eq!(l.state, "suspect", "{l:?}");
            let v = l.reviewed_version.as_ref().map(|c| c.summary.clone());
            let key = |s: &ItemSummary| s.key.clone().unwrap();
            (key(&l.item), key(&l.target), v.unwrap_or_default())
        })
        .collect();
    let want = [
        ("R-11", "R-1", "Change 37"),
        ("R-12", "R-1", "Change 37"),
        ("R-13", "R-2", "Review"),
        ("R-14", "R-3", "X2"),
        ("R-15", "R-4", "First"),
    ]
    .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()));
    assert_eq!(got, want);
    let runs = crate::vcs::take_runs();
    let has = |r: &Vec<String>, a: &str| r.iter().any(|x| x.starts_with(a));
    // s.md: Review wrote three of its four, the fourth is in no commit; s2.md in none.
    assert_eq!(runs.iter().filter(|r| has(r, "-S")).count(), 3);
    // The commits of t.md from Review, for R-1 (both its links) and R-2, and from the
    // last commit, for R-3 and R-4; then all that First changed, which made R-4.
    let lists: Vec<(&str, &str)> = (runs.iter())
        .filter(|r| has(r, "--raw"))
        .map(|r| (r[1].as_str(), r.last().unwrap().as_str()))
        .collect();
    let head = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
    let first = git(dir, &["rev-list", "--max-parents=0", "HEAD"]);
    assert_eq!(
        lists,
        [
            (&*review, "./t.md"),
            (&*head, "./t.md"),
            (first.trim(), ".")
        ]
    );
    // Not committed yet in another file: what git says of that is read once too.
    std::fs::rename(dir.join("t.md"), dir.join("u.md")).unwrap();
    let _ = crate::vcs::take_runs();
    let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let r = run(&mut ws, &list).unwrap();
    let versions: Vec<String> = (r.links.iter())
        .filter_map(|l| Some(l.reviewed_version.as_ref()?.summary.clone()))
        .collect();
    assert_eq!(versions, want.map(|(_, _, v)| v));
    let runs = crate::vcs::take_runs();
    assert_eq!(runs.iter().filter(|r| r[0] == "diff").count(), 1);
}

/// A project for the models of then and now: two requirements and two links to each,
/// reviewed in commit "Reviewed", which `later` commits follow.
struct Then {
    tmp: tempfile::TempDir,
    /// The project's directory in the repository, with a `/` at its end.
    at: &'static str,
}

impl Then {
    /// `models` are the files of the models, `first` what the requirements are at first,
    /// `reviewed` in the commit of the review.
    fn new(at: &'static str, models: &[(&str, &str)], first: &str, reviewed: &str) -> Then {
        use crate::vcs::testing::{commit_all, git};
        let tmp = tempfile::tempdir().unwrap();
        let t = Then { tmp, at };
        let source = |n: usize| item(n, "Tests it.", &[1, 2]).replace("\"req\"", "\"test\"");
        let mut files = t.files(models, Some(first));
        files.push((format!("{at}s.md"), source(11) + &source(12)));
        git(t.dir(), &["init", "-q"]);
        commit_all(t.dir(), &[("First".into(), files)]);
        if reviewed != first {
            commit_all(t.dir(), &[("Changed".into(), t.files(&[], Some(reviewed)))]);
        }
        let mut ws = Workspace::open(&t.dir().join(at), Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
        git(t.dir(), &["commit", "-qam", "Reviewed"]);
        t
    }

    fn dir(&self) -> &Path {
        self.tmp.path()
    }

    /// The models and the requirements, both as `tag` says, to commit.
    fn files(&self, models: &[(&str, &str)], tag: Option<&str>) -> Vec<(String, String)> {
        let models = models.iter().map(|(f, m)| (f.to_string(), m.to_string()));
        let reqs = tag.map(|tag| {
            let one = |n| {
                format!(
                    "<tyr-item id=\"{}\" {tag}>\nIt holds.\n</tyr-item>\n\n",
                    id(n)
                )
            };
            (format!("{}t.md", self.at), one(1) + &one(2))
        });
        models.chain(reqs).collect()
    }

    fn commit(&self, summary: &str, models: &[(&str, &str)], tag: Option<&str>) {
        let commit = (summary.to_string(), self.files(models, tag));
        crate::vcs::testing::commit_all(self.dir(), &[commit]);
    }

    /// The version each suspect link was reviewed against (`-`: why there is none), and
    /// the commits whose model was parsed.
    fn found(&self) -> (Vec<String>, Vec<String>) {
        let mut ws = Workspace::open(&self.dir().join(self.at), Access::ReadOnly).unwrap();
        let list = ReviewArgs {
            list: true,
            ..Default::default()
        };
        crate::api::history::take_models();
        let links = run(&mut ws, &list).unwrap().links;
        let of = |l: &ReviewLink| match &l.reviewed_version {
            Some(c) => c.summary.clone(),
            None => format!("- {}", l.no_diff_reason().unwrap()),
        };
        let models = (crate::api::history::take_models().iter())
            .map(|c| crate::vcs::testing::git(self.dir(), &["log", "-1", "--format=%s", c]))
            .map(|s| s.trim().to_string())
            .collect();
        (links.iter().map(of).collect(), models)
    }
}

/// The model of [`Then`]'s projects: `req` with its `fields`, and what tests it.
fn model_of(req: &str, fields: &str) -> String {
    format!(
        "vcs: git\nitems:\n  - name: {req}\n    fields:\n{fields}  - name: test\n    fields:\n      - {{name: key, type: string, unique: true}}\nlinks:\n  - {{name: refines, from: test, to: {req}, review: true}}\n"
    )
}

/// <tyr-item id="11655700-83c9-4ee6-a512-f5704023bd01" type="unittest">
/// A suspect link's reviewed version is found though the model changed since what makes
/// the fingerprint: a value of a field with several values renamed; a number field
/// renamed; an item type renamed that has a field with `suspect: false`; a field that
/// counts only since; and a field given several values in a commit that left the item as it
/// was, the review after it. The version named is the target's last change before the
/// review, and each earlier model is parsed once for all the links.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// </tyr-item>
#[test]
fn reviewed_version_by_its_own_model() {
    if !crate::vcs::testing::has_git() {
        return;
    }
    let on = |values: &str| {
        format!("      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n")
    };
    let int = |name: &str| format!("      - {{name: {name}, type: int}}\n");
    let status = "      - {name: status, type: string, suspect: false}\n";
    let cases = [
        (
            "a value",
            model_of("req", &on("high, low")),
            r#"type="req" on="high, low""#,
            model_of("req", &on("essential, low")),
            r#"type="req" on="essential, low""#,
        ),
        (
            "a field",
            model_of("req", &int("limit")),
            r#"type="req" limit="5""#,
            model_of("req", &int("most")),
            r#"type="req" most="5""#,
        ),
        (
            "a type",
            model_of("req", status),
            r#"type="req" status="draft""#,
            model_of("sw_req", status),
            r#"type="sw_req" status="draft""#,
        ),
        (
            "what counts",
            model_of("req", status),
            r#"type="req" status="draft""#,
            model_of("req", &status.replace(", suspect: false", "")),
            r#"type="req" status="draft""#,
        ),
    ];
    for (name, then, was, now, is) in &cases {
        let t = Then::new("", &[("tyr-model.yaml", then)], &was.replace('5', "4"), was);
        let wanted = match was.contains('5') {
            true => "Changed",
            false => "First",
        };
        t.commit("Renamed", &[("tyr-model.yaml", now)], Some(is));
        let (found, models) = t.found();
        assert_eq!(found, [wanted; 4], "{name}");
        assert_eq!(models.len(), 1, "{name}: {models:?}");
        // Another model since, which is not asked for to find the version.
        let more = format!("{now}  - {{name: relates}}\n");
        t.commit(
            "More",
            &[("tyr-model.yaml", &more)],
            Some(&is.replace("5", "6")),
        );
        let (found, models) = t.found();
        assert_eq!(found, [wanted; 4], "{name}");
        // When a name alone changed, every model is asked whether it had both names.
        let read: &[&str] = match *name {
            "a value" | "a type" => &["Reviewed", "Renamed"],
            _ => &["Reviewed"],
        };
        assert_eq!(models, read, "{name}");
        // The links in a file no commit has: the walk begins at the last commit and
        // passes "Renamed" on its way, if that changed the items; its model and that
        // of then are read once each.
        std::fs::rename(t.dir().join("s.md"), t.dir().join("s2.md")).unwrap();
        let (found, models) = t.found();
        assert_eq!(found, [wanted; 4], "{name}");
        let read = &["Renamed", wanted][usize::from(was == is)..];
        assert_eq!(models, read, "{name}");
    }

    // The model alone changed before the review: the model of the review tells.
    let one = "      - {name: on, type: string}\n";
    let t = Then::new(
        "",
        &[("tyr-model.yaml", &model_of("req", one))],
        r#"type="req" on="high, low""#,
        r#"type="req" on="high, low""#,
    );
    t.commit(
        "Several",
        &[("tyr-model.yaml", &model_of("req", &on("high, low")))],
        None,
    );
    let mut ws = Workspace::open(t.dir(), Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
    crate::vcs::testing::git(t.dir(), &["commit", "-qam", "Again"]);
    let now = model_of("req", &on("essential, low"));
    t.commit(
        "Renamed",
        &[("tyr-model.yaml", &now)],
        Some(r#"type="req" on="essential, low""#),
    );
    assert_eq!(t.found().0, ["First"; 4]);
}

/// <tyr-item id="eb6a4210-8457-41d7-8c26-9361491e2950" type="unittest">
/// The version is found by a model that neither the target's commit nor the last one
/// has, also when the links moved to another file since, so that the commit of their
/// review is not known; and by the model of a commit where its file had the other name.
/// Each model is parsed once.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// </tyr-item>
#[test]
fn reviewed_version_by_a_model_in_between() {
    use crate::vcs::testing::git;
    if !crate::vcs::testing::has_git() {
        return;
    }
    let on = |values: &str| {
        let on = format!(
            "      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n"
        );
        model_of("req", &on)
    };
    let one = model_of("req", "      - {name: on, type: string}\n");
    let (then, now) = (on("high, low"), on("essential, low"));
    let (was, is) = (
        r#"type="req" on="high, low""#,
        r#"type="req" on="essential, low""#,
    );
    let t = Then::new("", &[("tyr-model.yaml", &one)], was, was);
    t.commit("Several", &[("tyr-model.yaml", &then)], None);
    let mut ws = Workspace::open(t.dir(), Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
    git(t.dir(), &["commit", "-qam", "Again"]);
    t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
    git(t.dir(), &["mv", "s.md", "s2.md"]);
    git(t.dir(), &["commit", "-qm", "Moved"]);
    let (found, models) = t.found();
    assert_eq!(found, ["First"; 4]);
    assert_eq!(models, ["First", "Several"]);

    // The model's file renamed with the value.
    let t = Then::new("", &[(".tyr-model.yaml", &then)], was, was);
    git(t.dir(), &["mv", ".tyr-model.yaml", "tyr-model.yaml"]);
    git(t.dir(), &["commit", "-qm", "Moved"]);
    t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
    assert_eq!(t.found().0, ["First"; 4]);
}

/// <tyr-item id="e010fe81-faa0-4ea2-8b95-677fbd8800dd" type="unittest">
/// Where the model of a commit does not load, the versions before it are still found,
/// and a link reviewed with that model says that its version was not found and that the
/// model of that time may be why, never that it is not among the commits.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// </tyr-item>
#[test]
fn a_model_of_then_that_does_not_load() {
    use crate::vcs::testing::git;
    if !crate::vcs::testing::has_git() {
        return;
    }
    let on = |values: &str| {
        let on = format!(
            "      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n"
        );
        model_of("req", &on)
    };
    let (then, now) = (on("high, low"), on("essential, low"));
    let (was, is) = (
        r#"type="req" on="high, low""#,
        r#"type="req" on="essential, low""#,
    );
    let t = Then::new("", &[("tyr-model.yaml", &then)], was, was);
    t.commit(
        "Broken",
        &[("tyr-model.yaml", "items: [")],
        Some(&was.replace("high, ", "")),
    );
    t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
    assert_eq!(t.found().0, ["First"; 4]);

    // The same history with a model at the review that does not load.
    git(t.dir(), &["checkout", "-q", "--orphan", "other", "main~2"]);
    std::fs::write(t.dir().join("tyr-model.yaml"), "items: [").unwrap();
    git(t.dir(), &["commit", "-qam", "Unread"]);
    std::fs::write(t.dir().join("tyr-model.yaml"), &now).unwrap();
    let reqs = t.files(&[], Some(is)).remove(0);
    std::fs::write(t.dir().join(reqs.0), reqs.1).unwrap();
    git(t.dir(), &["commit", "-qam", "Renamed"]);
    let (found, _) = t.found();
    assert_eq!(found, vec![format!("- {NOT_IN_HISTORY}"); 4]);
    assert!(NOT_IN_HISTORY.contains("the model of that time not found"));
}

/// <tyr-item id="090048f3-e6f1-4ab6-ba3b-222b0ae147f9" type="unittest">
/// A value renamed in a definition that another project gives, in the same repository,
/// is read as that project had it at the commit, though the project's own model file
/// never changed: the reviewed version is found, and the model is parsed once for each
/// state of what it takes, not once for each commit.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// </tyr-item>
#[test]
fn reviewed_version_by_definitions_taken_then() {
    if !crate::vcs::testing::has_git() {
        return;
    }
    let lib = |values: &str| {
        format!("id: tyr/lib\nfield_types:\n  - {{name: level, type: enum, values: [{values}]}}\n")
    };
    let own = "id: tyr/home\n".to_string()
        + &model_of("req", "      - {name: on, type: level, multiple: true}\n")
        + "externals:\n  - {id: tyr/lib, path: ../lib, uses: {field_types: [level]}}\n";
    let was = r#"type="req" on="high, low""#;
    let models: [(&str, &str); 2] = [
        ("home/tyr-model.yaml", &own),
        ("lib/tyr-model.yaml", &lib("high, low")),
    ];
    let t = Then::new("home/", &models, was, was);
    let now = lib("essential, low");
    let is = was.replace("high", "essential");
    for n in 0..4 {
        let other = was.replace("low", ["low, low", "low"][n % 2]);
        t.commit(&format!("Then {n}"), &[], Some(&other));
    }
    t.commit("Renamed", &[("lib/tyr-model.yaml", &now)], Some(&is));
    // In a file no commit has, so that the walk begins at the last commit.
    let s = t.dir().join("home/s.md");
    std::fs::rename(&s, t.dir().join("home/s2.md")).unwrap();
    let (found, models) = t.found();
    assert_eq!(found, ["Then 3"; 4]);
    assert_eq!(models, ["Renamed", "Then 3"]);
    std::fs::rename(t.dir().join("home/s2.md"), &s).unwrap();
    assert_eq!(t.found().0, ["First"; 4]);
}

/// <tyr-item id="6a7ef424-6f14-452e-8afb-84bad2d7503d" type="unittest">
/// Listing with `reviewed_version: false` gives no suspect link its reviewed version
/// and runs no `git log`, though it still says that the target's history can be read;
/// the same link listed alone, with its version, names it.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn listing_without_versions_reads_no_history() {
    use crate::vcs::testing::{commit_all, git, has_git};
    if !has_git() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q"]);
    let files = |target: &str| {
        vec![
            ("tyr-model.yaml".to_string(), MODEL.to_string()),
            ("t.md".to_string(), item(1, target, &[])),
        ]
    };
    let mut first = files("First.");
    first.push((
        "s.md".into(),
        item(11, "Source.", &[1]) + &item(12, "Other.", &[1]),
    ));
    commit_all(dir, &[("First".into(), first)]);
    let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    run(&mut ws, &all).unwrap();
    git(dir, &["commit", "-qam", "Review"]);
    commit_all(dir, &[("Second".into(), files("Second."))]);

    let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let _ = crate::vcs::take_runs();
    let bare = ReviewArgs {
        list: true,
        reviewed_version: false,
        ..Default::default()
    };
    let r = run(&mut ws, &bare).unwrap();
    assert_eq!(r.links.len(), 2);
    for l in &r.links {
        assert_eq!(l.state, "suspect");
        assert!(
            l.reviewed_version.is_none() && l.history == Some(true),
            "{l:?}"
        );
        assert_eq!(l.no_diff_reason(), Some(NOT_IN_HISTORY));
    }
    let runs = crate::vcs::take_runs();
    assert!(!runs.iter().any(|r| r[0] == "log"), "{runs:?}");
    let one = ReviewArgs {
        list: true,
        items: vec!["R-12".into()],
        to: Some("R-1".into()),
        link_type: Some("refines".into()),
        ..Default::default()
    };
    let r = run(&mut ws, &one).unwrap();
    let [l] = r.links.as_slice() else {
        panic!("{r:?}")
    };
    assert_eq!(l.reviewed_version.as_ref().unwrap().summary, "First");
}

/// <tyr-item id="062a90b9-d574-41f7-b0f7-1ec18d5eb073" type="unittest">
/// When an item cannot be marked after another one was (here: gone from its file
/// since the workspace read it), every file the review wrote is put back as it was,
/// byte for byte, in the same file and across files, the error says that nothing
/// was changed, and the workspace shows the links as they were.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn a_failed_item_puts_the_files_back() {
    // `gone`: the file and item that another program removes after the workspace
    // read the files; the items before it are written first.
    for (files, gone) in [
        (vec![("a.md", vec![1, 2])], ("a.md", 2)),
        (vec![("a.md", vec![1]), ("b.md", vec![2])], ("b.md", 2)),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
        std::fs::write(dir.join("t.md"), item(9, "Target.", &[])).unwrap();
        let text = |items: &[usize]| -> String {
            (items.iter().map(|&n| item(n, "Source.", &[9]))).collect()
        };
        for (f, items) in &files {
            std::fs::write(dir.join(f), text(items)).unwrap();
        }
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let (f, n) = gone;
        let left = text(&[1, 2]).replace(&item(n, "Source.", &[9]), "");
        let left = if f == "a.md" { left } else { String::new() };
        std::fs::write(dir.join(f), &left).unwrap();
        let before: Vec<Vec<u8>> = (files.iter())
            .map(|(f, _)| std::fs::read(dir.join(f)).unwrap())
            .collect();
        let args = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        let e = run(&mut ws, &args).unwrap_err();
        assert!(e.message.ends_with("; nothing was changed"), "{e}");
        for ((f, _), was) in files.iter().zip(&before) {
            assert_eq!(&std::fs::read(dir.join(f)).unwrap(), was, "{f}");
        }
        // The workspace reads the files as they are: item 1 still unreviewed.
        let one = ws.resolve("R-1").unwrap();
        assert!(ws.item(one).links[0].reviewed.is_none(), "{files:?}");
    }
}

/// <tyr-item id="1da5dc2f-84b4-49c9-afa0-4a2715418169" type="unittest">
/// A suspect link written in an external project is reviewed there: a write's findings
/// in the opened project name it with `tyr --project ID review ITEM --to HOME:TARGET`,
/// and reviewing it from here is refused with that exact command, its `--to` named as
/// the external names it, also when the external has a key of its own alike; for an
/// external this model marks `readonly: true`, both give `tyr -C DIR review …` instead.
/// <tyr-link type="verifies" target="16d03173-d21a-4723-abe2-a1e78acc641a"></tyr-link>
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn an_externals_link_is_reviewed_there() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ext).unwrap();
    let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
        ext.join("tyr-model.yaml"),
        "id: ext\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n\
             links:\n  - name: satisfies\n    from: creq\n    to: home:req\n    review: true\n\
             externals:\n  - id: home\n    path: ../home\n",
    )
    .unwrap();
    std::fs::write(home.join("a.md"), item(1, "First.", &[])).unwrap();
    let sat = format!(
        "<tyr-link type=\"satisfies\" project=\"home\" target=\"{}\"/>\n",
        id(1)
    );
    let e1 = format!(
        "<tyr-item id=\"{}\" type=\"creq\" key=\"E-1\">\n\nOuter.\n\n{sat}</tyr-item>\n",
        id(9)
    );
    // A key of the external's own that is also one here: the hints name home's.
    let same = format!(
        "<tyr-item id=\"{}\" type=\"creq\" key=\"R-1\">\n\nSame key.\n\n</tyr-item>\n",
        id(8)
    );
    std::fs::write(ext.join("e.md"), e1 + &same).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    let marked = run(&mut Workspace::open(&ext, Access::ReadWrite).unwrap(), &all).unwrap();
    assert_eq!(marked.links.len(), 1, "{marked:?}");
    std::fs::write(home.join("a.md"), item(1, "Second.", &[])).unwrap();

    let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
    let findings = ws.findings(&[&id(1)], true, false).unwrap();
    assert!(
        findings.contains(
            &"warning[suspect-link]: the link from ext:E-1 to R-1 is suspect now \
                  (`tyr --project ext review E-1 --to home:R-1` once it is checked)"
                .to_string()
        ),
        "{findings:?}"
    );
    let here = ReviewArgs {
        items: vec!["E-1".into()],
        to: Some("R-1".into()),
        link_type: Some("refines".into()),
        ..Default::default()
    };
    let e = run(&mut ws, &here).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
    assert_eq!(
        e.message,
        "cannot review the links of E-1: it belongs to project 'ext'; review it there \
             (`tyr --project ext review E-1 --to home:R-1`)"
    );
    // The command given works there; `--to R-1` alone would name the external's own.
    let mut there = ReviewArgs {
        items: vec!["E-1".into()],
        to: Some("R-1".into()),
        ..Default::default()
    };
    let mut ext_ws = Workspace::open(&ext, Access::ReadWrite).unwrap();
    assert!(run(&mut ext_ws, &there).unwrap().links.is_empty());
    there.to = Some("home:R-1".into());
    let r = run(&mut ext_ws, &there).unwrap();
    assert_eq!(r.links.len(), 1, "{r:?}");

    // Marked `readonly: true` here: the hints run it in its own directory, where
    // `--project` would refuse the review.
    let model =
        format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n    readonly: true\n");
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(home.join("a.md"), item(1, "Third.", &[])).unwrap();
    let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
    let dir = (ws.snapshot().external("ext").unwrap().location.clone())
        .unwrap()
        .path;
    let own = crate::api::projects::in_own_directory(&dir, &"".into());
    assert_eq!(ws.tyr_in("ext"), own);
    let own = own.or_why();
    let findings = ws.findings(&[&id(1)], true, false).unwrap();
    assert!(
        findings.contains(&format!(
            "warning[suspect-link]: the link from ext:E-1 to R-1 is suspect now \
                 (`{own} review E-1 --to home:R-1` once it is checked)"
        )),
        "{findings:?}"
    );
    let e = run(&mut ws, &here).unwrap_err();
    assert!(
        e.message
            .ends_with(&format!("(`{own} review E-1 --to home:R-1`)")),
        "{e}"
    );
}

/// <tyr-item id="45625371-b479-4b62-b38d-3b0dd8909243" type="unittest">
/// Listing the links to review counts, per external project, the suspect and
/// unreviewed links it writes to this project's items, with the command that lists
/// them there, apart from this project's links; an obsolete source is left out, `--to`
/// narrows them, `--link` and marking leave them out; a model that reviews no link type
/// of its own still lists them.
/// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
/// </tyr-item>
#[test]
fn an_externals_links_here_are_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ext).unwrap();
    let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
        ext.join("tyr-model.yaml"),
        "id: ext\nname: Outer\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n\
             links:\n  - name: satisfies\n    from: creq\n    to: home:req\n    review: true\n\
             externals:\n  - id: home\n    path: ../home\n",
    )
    .unwrap();
    std::fs::write(
        home.join("a.md"),
        item(1, "First.", &[]) + &item(2, "Two.", &[1]),
    )
    .unwrap();
    let creq = |n: usize, key: &str, target: usize, extra: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"creq\" key=\"{key}\"{extra}>\n\nOuter.\n\n\
                 <tyr-link type=\"satisfies\" project=\"home\" target=\"{}\"/>\n</tyr-item>\n\n",
            id(n),
            id(target)
        )
    };
    let reviewed = creq(9, "E-1", 1, "") + &creq(7, "E-3", 1, " obsolete=\"true\"");
    std::fs::write(ext.join("e.md"), &reviewed).unwrap();
    let all = ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    run(&mut Workspace::open(&ext, Access::ReadWrite).unwrap(), &all).unwrap();
    // E-2's link is unreviewed; R-1 changes, so E-1's is suspect.
    let marked = std::fs::read_to_string(ext.join("e.md")).unwrap();
    std::fs::write(ext.join("e.md"), marked + &creq(8, "E-2", 2, "")).unwrap();
    std::fs::write(
        home.join("a.md"),
        item(1, "Changed.", &[]) + &item(2, "Two.", &[1]),
    )
    .unwrap();

    let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
    let list = ReviewArgs {
        list: true,
        ..Default::default()
    };
    let r = run(&mut ws, &list).unwrap();
    let here: Vec<_> = r
        .links
        .iter()
        .map(|l| l.item.key.clone().unwrap())
        .collect();
    assert_eq!(here, ["R-2"], "{r:?}");
    let [e] = r.elsewhere.as_slice() else {
        panic!("{r:?}")
    };
    assert_eq!(
        (
            e.project.as_str(),
            e.name.as_deref(),
            e.command.text().unwrap()
        ),
        ("ext", Some("Outer"), "tyr --project ext review --list")
    );
    let links: Vec<_> = (e.links.iter())
        .map(|l| {
            let item = l.item.key.clone().unwrap();
            let target = l.target.key.clone().unwrap();
            (item, l.link_type.as_str(), target, l.state.as_str())
        })
        .collect();
    assert_eq!(
        links,
        [
            ("E-1".to_string(), "satisfies", "R-1".to_string(), "suspect"),
            (
                "E-2".to_string(),
                "satisfies",
                "R-2".to_string(),
                "unreviewed"
            ),
        ]
    );
    assert_eq!(e.links[0].item.project.as_deref(), Some("ext"));
    assert_eq!(e.waiting("ext"), "2 links from ext wait for review there");
    let to = ReviewArgs {
        to: Some("R-1".into()),
        ..list.clone()
    };
    let r = run(&mut ws, &to).unwrap();
    assert_eq!(r.elsewhere[0].links.len(), 1, "{r:?}");
    assert_eq!(
        r.elsewhere[0].waiting("ext"),
        "1 link from ext waits for review there"
    );
    let typed = ReviewArgs {
        link_type: Some("refines".into()),
        ..list.clone()
    };
    assert!(run(&mut ws, &typed).unwrap().elsewhere.is_empty());
    let r = run(&mut ws, &all).unwrap();
    assert!(r.reviewed && r.elsewhere.is_empty(), "{r:?}");

    // A model that reviews no link type of its own lists them still, with the note;
    // marking refuses.
    let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
    let model = model.replace("review: true", "review: false");
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
    let r = run(&mut ws, &list).unwrap();
    assert!(
        r.links.is_empty() && r.elsewhere[0].links.len() == 2,
        "{r:?}"
    );
    assert_eq!(r.note.as_deref(), Some(OPT_IN));
    let e = run(&mut ws, &all).unwrap_err();
    assert_eq!(e.message, OPT_IN);
}

/// <tyr-item id="c4957993-288e-4177-831a-76d9f2c41a79" type="unittest">
/// The links to review are grouped for both UIs: a group for each target with suspect links,
/// in the order of the targets in the project whatever the order of the links, then the
/// unreviewed ones, of the same targets too; no links, no group. A heading says what
/// changed, of links reviewed against different versions all of it, and a link of a group
/// with the same small change is under none.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn links_are_grouped_by_what_changed() {
    let l = |suspect, target, line| Listed {
        suspect,
        target,
        name: target,
        place: (None, "a.md", line),
        changed: &[],
        grouped: false,
    };
    let links = [
        l(true, "R-2", 9),
        l(false, "R-1", 3),
        l(true, "R-1", 3),
        l(true, "R-2", 9),
    ];
    let head = |t: &str| format!("{t} changed (suspect)");
    assert_eq!(
        groups(&links),
        [
            (head("R-1"), vec![2]),
            (head("R-2"), vec![0, 3]),
            ("Unreviewed".to_string(), vec![1])
        ]
    );
    assert!(groups(&[]).is_empty());

    // What changed since any of the versions reviewed, and nothing of a group's links.
    let (text, both) = (["text".to_string()], ["grade".to_string(), "text".into()]);
    let with = |changed, grouped| Listed {
        changed,
        grouped,
        ..l(true, "R-2", 9)
    };
    let links = [with(&text, false), with(&both, false), with(&text, true)];
    let head = head("R-2") + ": text, grade";
    assert_eq!(groups(&links), [(head, vec![0, 1])]);
    assert!(groups(&[with(&text, true)]).is_empty());
}

/// <tyr-item id="563f404c-4dec-4d1e-b367-93285187dcf7" type="unittest">
/// Laying out the links to review, as opening a group in the terminal UI and every list read
/// in the browser do, takes work in proportion to their number: with a target each, all to
/// one target, or half of them in groups with the same small change.
/// <tyr-link type="verifies" target="a83a9c4c-fe7d-4504-b564-0512f58c5bb7"></tyr-link>
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn links_are_laid_out_in_linear_time() {
    let text = ["text".to_string()];
    for (shape, targets, every) in [("a target each", 0, 0), ("one", 1, 0), ("half", 0, 2)] {
        let lay = |n: usize| {
            let ids: Vec<String> = (0..n)
                .map(|i| format!("R-{}", if targets == 0 { i } else { i % targets }))
                .collect();
            let links: Vec<Listed> = (ids.iter().enumerate())
                .map(|(i, id)| Listed {
                    suspect: true,
                    target: id,
                    name: id,
                    place: (None, "a.md", i as u64),
                    changed: &text,
                    grouped: every > 0 && i % every == 0,
                })
                .collect();
            assert!(!groups(&links).is_empty());
        };
        let g = crate::growth::growth(1000, || lay(1000), || lay(16_000));
        assert!(g.ratio() < crate::growth::LIMIT, "{shape}: {g}");
    }
}

/// <tyr-item id="56dccb93-5409-45bd-85a3-eed45a78574c" type="unittest">
/// Which fields a review counts, for the UIs to say: those of the fingerprint, so not
/// one marked `suspect: false` nor a derived one, but a field the model does not
/// have.
/// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
/// </tyr-item>
#[test]
fn counted_fields() {
    let d = tempfile::tempdir().unwrap();
    let model = concat!(
        "items:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: string, suspect: false}\n",
        "      - {name: long, type: bool, derive: 'size(fields.key) > 9'}\n",
    );
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    let p = crate::scan::Project::load(d.path()).unwrap();
    let of = |f| counts(&p.model, "req", f);
    assert!(of("key") && of("unknown") && !of("status") && !of("long"));
    assert_eq!(others("K-7", 2), "Other links to K-7 (2)");
}
