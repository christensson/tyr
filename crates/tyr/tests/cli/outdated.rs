//! `tyr events` on passes from before an item was changed (ADR 0054).

use super::*;

/// The validation case `name`, copied.
fn case(name: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    common::copy_dir(&cases.join(name), &real_path(d.path()));
    d
}

/// <tyr-item id="f43257c2-1a08-4386-b252-d32d0f0e6e7d" type="integrationtest">
/// A requirement that every test passed is an `outdated pass` when the link of one is
/// suspect: the text marks that test, counts the status and gives the command that reviews
/// the link; `--strict` exits 1, `--summary` lists it, and `tyr report --events` has the
/// same words and is `not all pass`; how many of the tests that pass are outdated stands beside
/// them in both, and their rows name the requirement. After the review the requirement passes.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// <tyr-link type="verifies" target="6da6b174-017f-439c-ba38-9b5de7eec5a1"></tyr-link>
/// </tyr-item>
#[test]
fn a_pass_over_a_suspect_link() {
    let d = case("events-outdated-strict");
    let p = &real_path(d.path());
    let said = "← T-1 pass, T-2 pass (link suspect)\n";
    let r = tyr(p, &["events", "run.log"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        "    outdated pass  R-1 ",
        said,
        "    pass  T-2 ",
        "  (outdated for R-1)\n",
        "5 targets: 5 pass, 1 of them outdated; 1 without a result; 5 items through verifies: 1 outdated pass, 1 out of scope, 3 pass (1 of them over a link with no review recorded)\n",
        "  outdated: judge T-2 against R-1 again (`tyr review T-2 --to R-1`), then run it again if it changed\n",
        "not all pass: 5 events in 1 file; 0 errors, 0 warnings; --strict fails on it\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    let strict = tyr(p, &["events", "run.log", "--strict", "--summary"]);
    assert_eq!(strict.code, 1);
    let short = "← T-2 pass (link suspect); 1 other passes\n";
    assert!(strict.stdout.contains(short), "{}", strict.stdout);
    assert!(!strict.stdout.contains("  R-2 "), "{}", strict.stdout);
    let report = tyr(p, &["report", "--events", "run.log"]).stdout;
    for want in [
        "| outdated pass | T-1 pass, T-2 pass (link suspect) |",
        "| pass (outdated for R-1) |",
        "5 pass, 1 of them outdated, 1 without a result",
        "\nnot all pass: ",
    ] {
        assert!(report.contains(want), "{want}\n{report}");
    }
    assert_eq!(tyr(p, &["review", "T-2", "--to", "R-1"]).code, 0);
    let after = tyr(p, &["events", "run.log", "--strict"]);
    assert_eq!(after.code, 0, "{}", after.stdout);
}

/// A project in git with two requirements and a test of each: what it returns writes them,
/// given the texts of `R-1`, `R-2` and `T-1`; with `crlf`, in CRLF.
pub(super) fn versioned(p: &std::path::Path, crlf: bool) -> impl Fn(&str, &str, &str) {
    let model = concat!(
        "vcs: git\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n",
        "  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: notes, type: text}\n",
        "  - name: test\n    fields:\n      - {name: key, type: string, unique: true}\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "event_sources:\n  - name: run\n    default_event: result\n",
        "    fields: [{name: commit, type: string, role: commit}]\n",
        "events:\n  - name: result\n    label: Results\n    targets: [test]\n",
        "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}\n",
    );
    write_file(p, "tyr-model.yaml", model);
    let p = p.to_path_buf();
    move |r1: &str, r2: &str, t1: &str| {
        let text = format!(
            concat!(
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\n{}\n",
                "<tyr-field name=\"notes\">\nFirst line.\n\nLast line.\n</tyr-field>\n</tyr-item>\n\n",
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002\" type=\"req\" key=\"R-2\">\n{}\n</tyr-item>\n\n",
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000a\" type=\"test\" key=\"T-1\">\n{}\n",
                "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"/>\n</tyr-item>\n\n",
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000b\" type=\"test\" key=\"T-2\">\nThe other test.\n",
                "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000002\"/>\n</tyr-item>\n",
            ),
            r1, r2, t1
        );
        let text = if crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        };
        write_file(&p, "r.md", &text);
    }
}

/// Everything here in a commit, and its id.
pub(super) fn commit(p: &std::path::Path) -> String {
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "c"]));
    git_out(p, &["rev-parse", "HEAD"]).trim().to_string()
}

/// A run at commit `c` in which `tests` (`a`: T-1, `b`: T-2) passed, as `file`.
pub(super) fn passed(p: &std::path::Path, file: &str, c: &str, tests: &str) {
    let mut log = match c {
        "" => "<tyr-event-source type=\"run\"/>\n".to_string(),
        c => format!("<tyr-event-source type=\"run\" commit=\"{c}\"/>\n"),
    };
    for t in tests.chars() {
        let id = format!("aaaaaaaa-0000-4000-8000-00000000000{t}");
        log += &format!("<tyr-event target=\"{id}\" status=\"passed\"/>\n");
    }
    write_file(p, file, &log);
}

const ONE: &str = "Within 9 s.";
const TWO: &str = "Always.";
const TEST: &str = "Measures the time.";

/// <tyr-item id="735c01ff-302c-4662-995a-d683011fa823" type="integrationtest">
/// With a run on an earlier commit, a requirement reworded since is an `outdated pass`,
/// though its link type is not reviewed, and so is one whose test was reworded; the text
/// names what changed and the commit, says to run the test again, and marks the source and
/// the test; a requirement that reads as it did passes. The commit is reported once for the
/// two sources that name it. After a run on the last commit both pass, beside the old one.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_since_the_run() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    let items = versioned(p, false);
    items(ONE, TWO, TEST);
    if !git(p, &["init", "-q"]) {
        return;
    }
    write_file(p, ".gitignore", "*.log\n");
    let first = commit(p);
    let short = &first[..7];
    items("Within 5 s.", TWO, TEST);
    let last = commit(p);
    passed(p, "a.log", &first, "ab");
    passed(p, "b.log", &first[..12], "b");
    let r = tyr(p, &["events", "*.log"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        "a.log:1  2 events on 2 targets (another commit)\n",
        &format!("← T-1 pass (R-1 changed since the run, {short})\n"),
        "    outdated pass  R-1 ",
        "    pass  R-2 ",
        "1 outdated pass, 1 pass\n  outdated: run T-1 again on a later commit: R-1 changed since it passed\n",
        "not all pass: ",
        "these events were made on another version (this source and 1 more); 1 file with items differs (r.md); to judge them at that version: `tyr events ",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    assert_eq!(
        r.stdout.matches("events-other-commit").count(),
        1,
        "{}",
        r.stdout
    );
    let report = tyr(p, &["report", "--events", "*.log"]).stdout;
    let want = format!("| outdated pass | T-1 pass (R-1 changed since the run, {short}) |");
    assert!(report.contains(&want), "{report}");
    // The test reads otherwise than in its run: said at the test too.
    items("Within 5 s.", TWO, "Measures the time twice.");
    let last_two = commit(p);
    let r = tyr(p, &["events", "*.log"]);
    for want in [
        format!("  Measures the time twice.  (changed since the run, {short})\n"),
        format!("← T-1 pass (T-1 and R-1 changed since the run, {short})\n"),
    ] {
        assert!(r.stdout.contains(&want), "{want}\n{}", r.stdout);
    }
    let j = tyr(p, &["events", "a.log", "--format", "json"]).json();
    let row = &j["types"][0]["through"][0]["items"][0];
    assert_eq!(row["status"], "outdated_pass");
    assert_eq!(row["targets"][0]["changed_since"], json!([first]));
    assert_eq!(row["targets"][0]["changed"], json!(["T-1", "R-1"]));
    assert_eq!(row["targets"][0]["outcome"], "pass");
    // Another run in between, as outdated: both are named.
    passed(p, "b.log", &last, "a");
    let r = tyr(p, &["events", "*.log"]);
    let both = format!("since the runs, {short}, {})", &last[..7]);
    assert!(r.stdout.contains(&both), "{both}\n{}", r.stdout);
    // One run that read both as they are is enough.
    passed(p, "b.log", &last_two, "a");
    let r = tyr(p, &["events", "*.log"]);
    assert!(
        r.stdout.contains("2 items through verifies: 2 pass\n"),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &["events", "b.log", "--strict", "--query", "key == \"R-1\""],
    );
    assert!(!r.stdout.contains("outdated"), "{}", r.stdout);
}

/// <tyr-item id="d35adf39-0048-40b2-9af3-d0940ccda2c3" type="integrationtest">
/// A requirement whose test was linked to it after the run, or whose link tested only a part then,
/// passes in `events`, with `--summary` and `--strict` too, `report` and `info` as before, and each
/// says so beside its count in one number; the test names the run's commit, `events` what to do,
/// and JSON the links, with `--summary` too. A query counts those it matches.
/// <tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_younger_than_the_run() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    let case = cases.join("events-change-linked-later");
    common::copy_dir(&case.join("base"), p);
    if !git(p, &["init", "-q"]) {
        return;
    }
    write_file(p, ".gitignore", "*.log\n");
    let first = commit(p);
    let short = &first[..7];
    std::fs::copy(case.join("r.md"), p.join("r.md")).unwrap();
    let last = commit(p);
    for (log, of) in [("run.log", &first), ("again.log", &last)] {
        let text = std::fs::read_to_string(case.join(log)).unwrap();
        let text = text.replace("<base>", of).replace("<head>", of);
        write_file(p, log, &text);
    }
    let said = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    let count = "3 pass (1 of them linked since the run)\n";
    let line = "\n  linked since the run: R-2 ← T-1: read whether that run tested it, or run T-1 again on a later commit\n";
    let row = format!("← T-1 pass (linked since the run, {short})\n");
    let out = said(&["events", "*.log"]);
    for want in [count, line, row.as_str(), "\nok: "] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert_eq!(out.matches("(linked since").count(), 1, "{out}");
    let out = said(&["events", "*.log", "--summary"]);
    for want in [count, line] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    let out = said(&["report", "--events", "*.log"]);
    for want in [
        "through verifies: 3 pass (1 of them linked since the run)",
        &format!("| pass | T-1 pass (linked since the run, {short}) |"),
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    let out = said(&["info", "--events", "*.log"]);
    assert!(
        out.contains("3 pass, 1 of them linked since the run"),
        "{out}"
    );
    let out = said(&["events", "*.log", "--query", "key == \"R-1\""]);
    for want in [
        "1 item through verifies: 1 pass\n",
        "2 pass (1 of them linked since the run)\n",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert!(!out.contains("read whether"), "{out}");
    let j = tyr(p, &["events", "*.log", "--summary", "--format", "json"]).json();
    let t = &j["types"][0];
    assert_eq!(
        t["linked_since"],
        json!({"count": 1, "links": ["R-2 ← T-1"]})
    );
    assert_eq!(t["through"][0]["pass_younger"], 1);
    // Only the other commit fails `--strict`, as it does without such a link.
    let r = tyr(p, &["events", "*.log", "--strict"]);
    assert!(r.stdout.contains("0 errors, 1 warning"), "{}", r.stdout);
    assert!(!r.stdout.contains("not all pass"), "{}", r.stdout);
}

/// <tyr-item id="f9070936-a9df-4df6-bba8-56962299b32b" type="integrationtest">
/// How files are checked out makes no pass outdated: a run on the last commit passes with
/// `--strict` in the repository, in a shallow clone, in a clone with CRLF line endings and on
/// a merge commit; and a run on an earlier commit marks nothing in a clone with CRLF, nor
/// where CRLF was committed since, where only the line endings differ, but does mark what
/// was reworded. In a shallow clone, where that commit is not there, the warning says that it
/// is not known and nothing is marked.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// </tyr-item>
#[test]
fn a_checkout_is_no_change() {
    let d = tempfile::tempdir().unwrap();
    let top = &real_path(d.path());
    let p = &top.join("p");
    std::fs::create_dir(p).unwrap();
    let items = versioned(p, false);
    items(ONE, TWO, TEST);
    if !git(p, &["init", "-q", "-b", "main"]) {
        return;
    }
    write_file(p, ".gitignore", "*.log\n");
    let first = commit(p);
    items(ONE, "Often.", TEST);
    commit(p);
    assert!(git(p, &["switch", "-qc", "side", &first]));
    write_file(p, "code.txt", "x\n");
    commit(p);
    assert!(git(p, &["switch", "-q", "main"]));
    assert!(git(p, &["merge", "-q", "--no-ff", "-m", "m", "side"]));
    let last = git_out(p, &["rev-parse", "HEAD"]).trim().to_string();
    // `file://` for a shallow clone of a local repository.
    let url = file_url(p);
    let clone = |name: &str, options: &[&str]| {
        let to = top.join(name);
        let args = [
            &["clone", "-q"],
            options,
            &[url.as_str(), to.to_str().unwrap()],
        ]
        .concat();
        assert!(git(top, &args), "{name}");
        to
    };
    let shallow = clone("shallow", &["--depth", "1"]);
    let crlf = clone("crlf", &["-c", "core.autocrlf=true"]);
    assert!(read(&crlf, "r.md").contains("\r\n"));
    for at in [p, &shallow, &crlf] {
        passed(at, "now.log", &last, "ab");
        let r = tyr(at, &["events", "now.log", "--strict"]);
        assert_eq!(r.code, 0, "{}\n{}", at.display(), r.stdout);
        assert!(r.stdout.contains(": 2 pass\nok: "), "{}", r.stdout);
        passed(at, "old.log", &first, "ab");
    }
    for at in [p, &crlf] {
        let r = tyr(at, &["events", "old.log"]);
        assert!(r.stdout.contains("    outdated pass  R-2 "), "{}", r.stdout);
        assert!(r.stdout.contains("    pass  R-1 "), "{}", r.stdout);
    }
    let r = tyr(&shallow, &["events", "old.log"]);
    assert!(r.stdout.contains(": 2 pass\n"), "{}", r.stdout);
    let want = "that is no commit of this repository (or this is a shallow clone), so whether the items changed since is not known";
    assert!(r.stdout.contains(want), "{}", r.stdout);
    // CRLF committed: every line of the file differs, and no item.
    let items = versioned(p, true);
    items(ONE, "Often.", TEST);
    assert!(git(p, &["config", "core.autocrlf", "false"]));
    commit(p);
    let r = tyr(p, &["events", "old.log"]);
    assert!(r.stdout.contains("    pass  R-1 "), "{}", r.stdout);
}

/// <tyr-item id="a2163b10-6c6f-4a15-ba9d-bc2fc588f683" type="integrationtest">
/// What is not known is said in one line and marks nothing: without version control, without
/// a commit in the source, with a commit field that names a branch, and with a commit that
/// does not hold the test, whatever changed since; uncommitted changes are a line too, which
/// the run's own files are not, and fail no `--strict`. The baseline report has the lines.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_not_known_marks_nothing() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    let items = versioned(p, false);
    items(ONE, TWO, TEST);
    if !git(p, &["init", "-q", "-b", "main"]) {
        return;
    }
    let first = commit(p);
    let all_pass = |log: &str, notes: usize| {
        let r = tyr(p, &["events", log]);
        assert!(r.stdout.contains(": 2 pass\n"), "{}", r.stdout);
        assert_eq!(r.stdout.matches("note: ").count(), notes, "{}", r.stdout);
        r.stdout
    };
    // The log itself is not committed: no change of the project.
    passed(p, "a.log", &first, "ab");
    all_pass("a.log", 0);
    items("Within 5 s.", TWO, TEST);
    let out = all_pass("a.log", 1);
    let dirty = "note: the project has uncommitted changes, R-1 among them; whether the runs saw them is not known\n";
    assert!(out.contains(dirty), "{out}");
    assert_eq!(tyr(p, &["events", "a.log", "--strict"]).code, 0);
    let report = tyr(p, &["report", "--events", "a.log"]).stdout;
    assert!(
        report.contains("- the project has uncommitted changes, R-1 among them; "),
        "{report}"
    );
    std::fs::remove_file(p.join("a.log")).unwrap();
    commit(p);
    write_file(p, ".git/info/exclude", "*.log\n");
    passed(p, "a.log", "", "ab");
    let out = all_pass("a.log", 1);
    let why = "note: whether an item changed since its result is not known: no source names the commit of its run (a field with `role: commit`)\n";
    assert!(out.contains(why), "{out}");
    passed(p, "b.log", "main", "ab");
    let out = all_pass("b.log", 0);
    assert!(out.contains("that is no commit's hash"), "{out}");
    // A commit from before the test was there: not what the run read.
    assert!(git(p, &["switch", "-q", "--orphan", "other"]));
    write_file(p, "tyr-model.yaml", "vcs: git\nitems:\n  - name: req\n");
    let empty = commit(p);
    assert!(git(p, &["switch", "-q", "main"]));
    passed(p, "c.log", &empty, "ab");
    let out = all_pass("c.log", 1);
    let why = "is not known for T-1, T-2: not in the run's commit, or not readable there\n";
    assert!(out.contains(why), "{out}");
    let model = read(p, "tyr-model.yaml").replace("vcs: git\n", "");
    write_file(p, "tyr-model.yaml", &model);
    passed(p, "a.log", &first, "ab");
    let out = all_pass("a.log", 1);
    let why = "the project has no version to compare with (its model has no `vcs: git`)";
    assert!(
        out.contains(why) && !out.contains("events-other-commit"),
        "{out}"
    );
}

/// <tyr-item id="731f3ee3-454e-43f5-82ff-34ed0167ee51" type="integrationtest">
/// An item that cannot be compared is named in a line and marks nothing: a requirement of
/// another project than the one whose commit the run names; one in a file that git does not
/// hold; one that a file kept elsewhere (Git LFS) may have held; a test newer than the run.
/// The dirty line needs a pass. For a suspect link whose requirement also changed since the
/// run, the text says to run the test again whatever the review finds.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_that_cannot_be_compared() {
    let d = tempfile::tempdir().unwrap();
    let top = &real_path(d.path());
    let p = &top.join("p");
    std::fs::create_dir(p).unwrap();
    let items = versioned(p, false);
    items(ONE, TWO, TEST);
    if !git(p, &["init", "-q", "-b", "main"]) {
        return;
    }
    write_file(p, ".git/info/exclude", "*.log\nkept.md\n");
    let whole = read(p, "r.md");
    let (first, rest) = whole.split_at(
        whole
            .find("<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002")
            .unwrap(),
    );
    let note = "note: whether an item changed since its result is not known for ";
    let unread =
        |name: &str| format!("{note}{name}: not in the run's commit, or not readable there\n");
    let says = |want: &str| {
        let r = tyr(p, &["events", "a.log"]);
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
        assert!(!r.stdout.contains("outdated"), "{}", r.stdout);
        // What git ignores is not committed either: the dirty line too.
        let kept = p.join("kept.md").exists();
        let notes = r.stdout.matches("note: ").count();
        assert_eq!(notes, 1 + usize::from(kept), "{}", r.stdout);
    };
    // `R-1` in a file that git ignores.
    write_file(p, "r.md", rest);
    write_file(p, "kept.md", first);
    let c = commit(p);
    write_file(p, "code.txt", "x\n");
    commit(p);
    passed(p, "a.log", &c, "ab");
    says(&unread("R-1"));
    // Kept elsewhere then, under another name.
    std::fs::remove_file(p.join("kept.md")).unwrap();
    write_file(
        p,
        "old.md",
        "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 9\n",
    );
    let c = commit(p);
    std::fs::remove_file(p.join("old.md")).unwrap();
    write_file(p, "r.md", &whole);
    commit(p);
    passed(p, "a.log", &c, "ab");
    says(&unread("R-1"));
    // The test is newer than the run.
    write_file(p, "r.md", first);
    let c = commit(p);
    write_file(p, "r.md", &whole);
    commit(p);
    passed(p, "a.log", &c, "a");
    says(&unread("T-1"));
    // No pass, so nothing to say of uncommitted changes.
    let last = git_out(p, &["rev-parse", "HEAD"]);
    items("Within 5 s.", TWO, TEST);
    passed(p, "a.log", &last, "a");
    says("note: the project has uncommitted changes");
    let log = read(p, "a.log").replace("passed", "failed");
    write_file(p, "a.log", &log);
    let r = tyr(p, &["events", "a.log"]);
    assert!(!r.stdout.contains("note: "), "{}", r.stdout);
    // Suspect, and changed since the run.
    let model = read(p, "tyr-model.yaml").replace("to: req}", "to: req, review: true}");
    write_file(p, "tyr-model.yaml", &model);
    items(ONE, TWO, TEST);
    assert_eq!(tyr(p, &["review", "T-1", "--to", "R-1"]).code, 0);
    let c = commit(p);
    let reworded = read(p, "r.md").replace(ONE, "Within 5 s.");
    write_file(p, "r.md", &reworded);
    commit(p);
    passed(p, "a.log", &c, "a");
    let r = tyr(p, &["events", "a.log"]);
    let want = "outdated: judge T-1 against R-1 again (`tyr review T-1 --to R-1`), then run it again on a later commit\n";
    assert!(r.stdout.contains(want), "{}", r.stdout);
    // Requirements of a project beside this one.
    let q = &top.join("q");
    std::fs::create_dir(q).unwrap();
    let model = read(p, "tyr-model.yaml").replace("vcs: git\n", "id: demo/req\nvcs: git\n");
    write_file(q, "tyr-model.yaml", &model);
    write_file(q, "r.md", first);
    let model = model
        .replace(
            "id: demo/req\n",
            "id: demo/test\nexternals:\n  - {id: demo/req, path: ../q}\n",
        )
        .replace("to: req,", "to: \"demo/req:req\",");
    write_file(p, "tyr-model.yaml", &model);
    let tests = rest[rest
        .find("<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000a")
        .unwrap()..]
        .replace("target=\"", "project=\"demo/req\" target=\"");
    write_file(p, "r.md", &tests);
    let c = commit(p);
    passed(p, "a.log", &c, "a");
    says(&format!(
        "{note}items of project demo/req: the run names a commit of another project\n"
    ));
}

/// <tyr-item id="17cd8e6b-05aa-4dce-8ba9-bcf5660cd1a6" type="integrationtest">
/// `tyr events` names a test deleted since the run, and the command it gives shows that
/// test: here, and of another project whose commit the run names, whose own history alone
/// is asked. Not said to be deleted where it may be in what is not read: a file that a
/// sparse checkout leaves out, a listed project that is not there.
/// <tyr-link type="verifies" target="549e47d4-5a71-4939-b3b0-430240b7986d"></tyr-link>
/// </tyr-item>
#[test]
fn a_test_deleted_since_the_run() {
    let d = tempfile::tempdir().unwrap();
    let top = &real_path(d.path());
    let q = &top.join("q");
    std::fs::create_dir(q).unwrap();
    let items = versioned(q, false);
    items(ONE, TWO, TEST);
    if !git(q, &["init", "-q"]) {
        return;
    }
    let model = read(q, "tyr-model.yaml").replace("vcs: git\n", "id: demo/req\nvcs: git\n");
    write_file(q, "tyr-model.yaml", &model);
    let first = commit(q);
    let text = read(q, "r.md");
    let at = text
        .find("<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000b")
        .unwrap();
    write_file(q, "r.md", &text[..at]);
    commit(q);
    // A project that judges the tests of `demo/req`, in a repository of its own.
    let p = &top.join("p");
    std::fs::create_dir(p).unwrap();
    let own = model
        .replace(
            "id: demo/req\n",
            "id: demo/runs\nexternals:\n  - {id: demo/req, path: ../q}\n",
        )
        .replace("targets: [test]", "targets: [\"demo/req:test\"]")
        .replace("through: [verifies]", "through: [\"demo/req:verifies\"]");
    write_file(p, "tyr-model.yaml", &own);
    assert!(git(p, &["init", "-q"]));
    commit(p);
    for (dir, project) in [(q, None), (p, Some("demo/req"))] {
        passed(dir, "a.log", &first, "ab");
        let r = tyr(dir, &["events", "a.log"]);
        assert_eq!(r.code, 1, "{}", r.stdout);
        let short = &first[..12];
        let id = "aaaaaaaa-0000-4000-8000-00000000000b";
        let mut args = vec!["diff", id, "--base", short];
        args.extend(project.iter().flat_map(|p| ["--project", p]));
        let want = format!(
            "no item has the id {id}: the run's commit {short} has it, \"The other test.\" (r.md), so it was deleted since (`tyr {}`)\n",
            args.join(" ")
        );
        assert!(r.stdout.contains(&want), "{want}\n{}", r.stdout);
        let shown = tyr(dir, &args);
        assert_eq!(shown.code, 0, "{}", shown.stderr);
        assert!(shown.stdout.contains("removed "), "{}", shown.stdout);
        assert!(shown.stdout.contains("The other test."), "{}", shown.stdout);
    }
    write_file(q, "other.md", "More.\n");
    commit(q);
    std::fs::remove_file(q.join("other.md")).unwrap();
    let unknown = |ok: bool| {
        let r = tyr(q, &["events", "a.log"]);
        let said = r
            .stdout
            .contains("so whether it was deleted is not known (`tyr diff ");
        assert_eq!(said, !ok, "{}", r.stdout);
        assert_eq!(r.stdout.contains("deleted since"), ok, "{}", r.stdout);
    };
    unknown(true);
    assert!(git(q, &["update-index", "--skip-worktree", "other.md"]));
    unknown(false);
    assert!(git(q, &["update-index", "--no-skip-worktree", "other.md"]));
    unknown(true);
    let model = read(q, "tyr-model.yaml") + "externals:\n  - {id: demo/gone, path: ../gone}\n";
    write_file(q, "tyr-model.yaml", &model);
    unknown(false);
}
