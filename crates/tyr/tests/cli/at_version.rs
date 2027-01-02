//! `tyr events` and `tyr report` at a version of the project (`--head`, ADR 0059).

use super::*;
use std::path::{Path, PathBuf};

const EVENTS: &str = concat!(
    "event_sources:\n  - name: run\n    default_event: result\n",
    "    fields: [{name: commit, type: string, role: commit}]\n",
);

const OUTCOME: &str =
    "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n";

fn item(id: u32, ty: &str, key: &str, text: &str, link: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n{text}\n{link}</tyr-item>\n\n",
        uuid(id)
    )
}

fn uuid(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

fn verifies(n: u32, project: &str) -> String {
    let project = match project {
        "" => String::new(),
        p => format!(" project=\"{p}\""),
    };
    format!(
        "<tyr-link type=\"verifies\" target=\"{}\"{project}/>\n",
        uuid(n)
    )
}

/// Everything in `dir` in a commit, with a tag, and its id.
fn release(dir: &Path, tag: &str) -> String {
    assert!(git(dir, &["add", "-A"]) && git(dir, &["commit", "-qm", tag]));
    assert!(git(dir, &["tag", tag]));
    git_out(dir, &["rev-parse", "HEAD"]).trim().to_string()
}

/// A run at `commit` in which the tests `passed` passed, as `file`.
fn run(dir: &Path, file: &str, commit: &str, passed: &[u32]) {
    let events: String = (passed.iter())
        .map(|&n| format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", uuid(n)))
        .collect();
    let source = format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n");
    write_file(dir, file, &(source + &events));
}

/// The run of the product's own checks at its commit `commit`, in the variant's words.
fn product_run(app: &Path, commit: &str) {
    run(app, "product.log", commit, &[21, 22]);
    let text = read(app, "product.log").replace("type=\"run\"", "type=\"check\"");
    write_file(app, "product.log", &text);
}

/// A project whose `v1` has R-1, verified by T-1, and since then R-1 reworded, R-2 added
/// without a test; its run on `v1` passed.
fn one() -> Option<(tempfile::TempDir, PathBuf, String)> {
    let d = tempfile::tempdir().unwrap();
    let p = common::real_path(d.path()).join("app");
    let model = format!(
        "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n    \
         fields:\n      - {{name: key, type: string, unique: true}}\n  - name: test\n    \
         fields:\n      - {{name: key, type: string, unique: true}}\nlinks:\n  \
         - {{name: verifies, from: test, to: req}}\n{EVENTS}events:\n  \
         - name: result\n    label: Results\n    targets: [test]\n{OUTCOME}    \
         outcome: {{field: status, pass: [passed], fail: [failed], through: [verifies]}}\n"
    );
    write_file(&p, "tyr-model.yaml", &model);
    write_file(&p, ".gitignore", "*.log\n");
    write_file(&p, "r.md", &item(1, "req", "R-1", "Within 9 s.", ""));
    write_file(
        &p,
        "t.md",
        &item(11, "test", "T-1", "Measures.", &verifies(1, "")),
    );
    if !git(&p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let v1 = release(&p, "v1");
    let now = item(1, "req", "R-1", "Within 5 s.", "") + &item(2, "req", "R-2", "Beep.", "");
    write_file(&p, "r.md", &now);
    release(&p, "v2");
    run(&p, "run.log", &v1, &[11]);
    Some((d, p, v1))
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d01" type="integrationtest">
/// `tyr events --head v1` judges a run by the requirements, tests and model of v1: what was reworded or added since is not looked at, and the first and last line name the version; now, the same run is said to be of another version, with the command that judges it there.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_is_judged_at_its_version() {
    let Some((_d, p, v1)) = one() else { return };
    let short = &v1[..12];
    let now = tyr(&p, &["events", "run.log", "--strict"]);
    assert_eq!(now.code, 1);
    for want in [
        "outdated pass  R-1",
        "no link  R-2",
        &format!(
            "another version; 1 file with items differs (r.md); to judge them at that version: `tyr events run.log --head {short}`"
        ),
    ] {
        assert!(now.stdout.contains(want), "{want}\n{}", now.stdout);
    }
    let then = tyr(&p, &["events", "run.log", "--strict", "--head", "v1"]);
    assert_eq!(then.code, 0, "{}{}", then.stdout, then.stderr);
    let first = format!("judged at v1 ({short}): its requirements, tests and model\n");
    assert!(then.stdout.starts_with(&first), "{}", then.stdout);
    let last = "ok: 1 event in 1 file; 0 errors, 0 warnings; judged at v1\n";
    assert!(then.stdout.ends_with(last), "{}", then.stdout);
    assert!(!then.stdout.contains("R-2"), "{}", then.stdout);
    // By the commit the hint gives, and in short.
    let hint = tyr(
        &p,
        &[
            "events",
            "run.log",
            "--strict",
            "--summary",
            "--head",
            short,
        ],
    );
    assert_eq!(hint.code, 0, "{}{}", hint.stdout, hint.stderr);
    // The other way: a run on v1 is no evidence for v2.
    let other = tyr(&p, &["events", "run.log", "--strict", "--head", "v2"]);
    assert_eq!(other.code, 1);
    let said = "of v2, which is judged: these events were made on another version";
    assert!(other.stdout.contains(said), "{}", other.stdout);
    // A requirement in a file added since the run, and gone again after the version judged.
    write_file(&p, "new.md", &item(3, "req", "R-3", "Added.", ""));
    let both = verifies(1, "") + &verifies(3, "");
    write_file(&p, "t.md", &item(11, "test", "T-1", "Measures.", &both));
    release(&p, "v3");
    std::fs::remove_file(p.join("new.md")).unwrap();
    release(&p, "v4");
    let r = tyr(&p, &["events", "run.log", "--head", "v3"]);
    assert!(r.stdout.contains("outdated pass  R-3"), "{}", r.stdout);
    // The working tree does not matter, whatever is in it.
    write_file(&p, "t.md", "nothing\n");
    let r = tyr(&p, &["events", "run.log", "--strict", "--head", "v1"]);
    assert_eq!(r.stdout, then.stdout);
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d21" type="integrationtest">
/// The last line says that no run was made on the version judged where each source names another
/// commit of this project, in short or whole, of several files too, and how many of them were where one
/// was made on it. It says neither where that is not known: of a source without a commit, with a tag or a commit
/// that is not here, of events without a source, of an empty file, and of a run that names another project's
/// commit. A report says it of the commit it is of, beside the verdict and in JSON.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn a_version_that_no_run_was_made_on_is_said() {
    let Some((_d, p, v1)) = one() else { return };
    let v2 = git_out(&p, &["rev-parse", "v2"]).trim().to_string();
    let ends = |files: &[(&str, &str)], more: &[&str]| {
        for f in std::fs::read_dir(&p).unwrap().flatten() {
            if f.path().extension().is_some_and(|e| e == "log") {
                std::fs::remove_file(f.path()).unwrap();
            }
        }
        for (name, commit) in files {
            run(&p, name, commit, &[11]);
        }
        let r = tyr(&p, &[&["events", "*.log"][..], more].concat());
        let last = r.stdout.lines().last().unwrap_or_default().to_string();
        (last.split("; judged at ").nth(1).unwrap_or_default()).to_string()
    };
    let at = ["--head", "v2"];
    let none = "v2, on which no run was made";
    assert_eq!(ends(&[("a.log", &v1)], &at), none);
    assert_eq!(ends(&[("a.log", &v1), ("b.log", &v1[..8])], &at), none);
    let part = "v2, 1 of 2 sources made on another commit";
    assert_eq!(ends(&[("a.log", &v1), ("b.log", &v2[..8])], &at), part);
    assert_eq!(ends(&[("a.log", &v1), ("b.log", "")], &at), part);
    assert_eq!(
        ends(&[("a.log", &v2), ("b.log", &v2.to_uppercase()[..9])], &at),
        "v2"
    );
    let known = "v2, 1 of 2 sources known to be made on another commit";
    assert_eq!(ends(&[("a.log", &v1), ("b.log", "0123456789")], &at), known);
    for unknown in ["", "v1", "v2", "0123456789", &format!("{v1}-dirty")] {
        assert_eq!(ends(&[("a.log", unknown)], &at), "v2", "{unknown}");
    }
    assert_eq!(ends(&[("a.log", &v1)], &[]), "");

    let report =
        |more: &[&str]| tyr(&p, &[&["report", "--events", "*.log"][..], more].concat()).stdout;
    let said = ", the run was not made on this commit · **Results:** ";
    assert!(report(&[]).contains(said) && report(&at).contains(said));
    assert!(!report(&["--head", "v1"]).contains("on this commit"));
    run(&p, "b.log", &v1, &[11]);
    let said = ", none of the runs was made on this commit · **Results:** ";
    assert!(report(&at).contains(said), "{}", report(&at));
    let v: serde_json::Value = serde_json::from_str(&report(&["--format", "json"])).unwrap();
    assert_eq!(v["verdict"]["events"]["other_commit"], 2);

    // A commit whose model cannot be read is another one all the same.
    let good = read(&p, "tyr-model.yaml");
    write_file(&p, "tyr-model.yaml", "vcs: git\nitems: 5\n");
    let broken = release(&p, "broken");
    write_file(&p, "tyr-model.yaml", &good);
    release(&p, "mended");
    assert_eq!(
        ends(&[("a.log", &broken)], &["--head", "mended"]),
        "mended, on which no run was made"
    );
    run(&p, "a.log", &v1, &[11]);
    run(&p, "b.log", &v1, &[11]);

    // Beside that run, a file that holds nothing, and a result outside of any source.
    let counted = "v2, 2 sources made on another commit";
    let last = || {
        let r = tyr(&p, &["events", "*.log", "--head", "v2"]).stdout;
        r.trim_end()
            .rsplit("judged at ")
            .next()
            .unwrap()
            .to_string()
    };
    write_file(&p, "c.log", "");
    assert_eq!(last(), counted);
    let bare = format!(
        "<tyr-event type=\"result\" target=\"{}\" status=\"passed\"/>\n",
        uuid(11)
    );
    write_file(&p, "c.log", &bare);
    assert_eq!(last(), counted);

    // The product's run names a commit of the product.
    let Some((_d, _, app, [one, _])) = product(", version: v1.0") else {
        return;
    };
    product_run(&app, &one);
    write_file(&app, "more.md", "More.\n");
    release(&app, "r2");
    let r = tyr(&app, &["events", "product.log", "--head", "r2"]);
    assert!(r.stdout.ends_with("; judged at r2\n"), "{}", r.stdout);
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d02" type="integrationtest">
/// Results committed after the tag they are of, or tagged with it, are judged at either: the commit that only adds them is no other version, also with a change after it.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"></tyr-link>
/// </tyr-item>
#[test]
fn results_committed_with_the_version() {
    let Some((_d, p, v1)) = one() else { return };
    assert!(git(&p, &["checkout", "-qf", "v1"]));
    run(&p, "results/run.xml", &v1, &[11]);
    let tagged = release(&p, "v1-results");
    write_file(&p, "r.md", &item(1, "req", "R-1", "Within 5 s.", ""));
    release(&p, "v3");
    for rev in ["v1", "v1-results"] {
        let r = tyr(
            &p,
            &["events", "results/run.xml", "--strict", "--head", rev],
        );
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        let note = format!(
            "note: commit {} only adds results read here to commit {}, on which they were made",
            &tagged[..12],
            &v1[..12]
        );
        assert_eq!(r.stdout.contains(&note), rev != "v1", "{}", r.stdout);
    }
    // Near miss: one more change in the version judged.
    let r = tyr(
        &p,
        &["events", "results/run.xml", "--strict", "--head", "v3"],
    );
    assert_eq!(r.code, 1, "{}", r.stdout);
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d03" type="integrationtest">
/// A version that cannot be read is refused, never judged as another: no version control, an unknown revision, a shallow clone without it, a model that does not load or has no event types there, a file that version control keeps elsewhere, and a submodule at another commit.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn a_version_that_cannot_be_read_is_refused() {
    let Some((d, p, v1)) = one() else { return };
    let refused = |dir: &Path, rev: &str, why: &str| {
        for args in [
            vec!["events", "run.log"],
            vec!["report", "--events", "run.log"],
        ] {
            let r = tyr(dir, &[&args[..], &["--head", rev]].concat());
            assert_eq!(r.code, 2, "{rev}: {}{}", r.stdout, r.stderr);
            assert_eq!(r.stdout, "", "{rev}");
            assert!(r.stderr.contains(why), "{why}\n{}", r.stderr);
        }
    };
    refused(&p, "v9", "v9");
    let shallow = common::real_path(d.path()).join("shallow");
    let url = file_url(&p);
    let to = shallow.display().to_string();
    assert!(git(&p, &["clone", "-q", "--depth", "1", &url, &to]));
    run(&shallow, "run.log", &v1, &[11]);
    refused(&shallow, &v1, &v1[..12]);
    let good = read(&p, "tyr-model.yaml");
    write_file(&p, "tyr-model.yaml", "vcs: git\nitems: 5\n");
    release(&p, "broken");
    let none = &good[..good.find("event_sources").unwrap()];
    write_file(&p, "tyr-model.yaml", none);
    release(&p, "no-events");
    write_file(&p, "tyr-model.yaml", &good);
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 1\n";
    write_file(&p, "big.md", pointer);
    release(&p, "lfs");
    write_file(&p, "big.md", "Text.\n");
    release(&p, "text");
    refused(&p, "broken", "the model at broken does not load");
    let r = tyr(&p, &["events", "run.log", "--head", "no-events"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let why = "the model at no-events defines no event types";
    assert!(r.stderr.contains(why), "{}", r.stderr);
    refused(&p, "lfs", "version control holds no text of big.md");
    // A submodule holds the tests; at v4 it was at another commit than now.
    let sub = common::real_path(d.path()).join("sub");
    write_file(
        &sub,
        "s.md",
        &item(12, "test", "T-2", "Looks.", &verifies(1, "")),
    );
    assert!(git(&sub, &["init", "-q"]));
    release(&sub, "s1");
    let from = sub.display().to_string();
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        &from,
        "sub",
    ];
    assert!(git(&p, &add));
    release(&p, "v4");
    run(&p, "run.log", "", &[11]);
    let here = tyr(&p, &["events", "run.log", "--head", "v4"]);
    assert!(
        here.stdout.contains("T-2 none"),
        "{}{}",
        here.stdout,
        here.stderr
    );
    // At another commit now, it is read at the one recorded then.
    write_file(&p.join("sub"), "s.md", "Nothing.\n");
    release(&p.join("sub"), "s2");
    let moved = tyr(&p, &["events", "run.log", "--head", "v4"]);
    assert_eq!(moved.stdout, here.stdout);
    // Another repository in its place has no such commit.
    std::fs::remove_dir_all(p.join("sub")).unwrap();
    std::fs::create_dir(p.join("sub")).unwrap();
    assert!(git(&p.join("sub"), &["init", "-q"]));
    refused(&p, "v4", "the submodule 'sub' has no commit");
    // One that is not checked out: what it holds is not known, as in a checkout without it.
    std::fs::remove_dir_all(p.join("sub")).unwrap();
    std::fs::create_dir(p.join("sub")).unwrap();
    let r = tyr(&p, &["events", "run.log", "--head", "v4"]);
    let note = "note: the submodule 'sub' is not checked out: what it held is not known";
    assert!(r.stdout.contains(note), "{}{}", r.stdout, r.stderr);
    write_file(&p, "tyr-model.yaml", &good.replace("vcs: git\n", ""));
    refused(&p, "v1", "vcs");
}

/// The product with its own tests and event type, `v1.0` (N-1, N-2 and their tests) and
/// `v2.0` (N-1 reworded, N-3 added), its `v2.0` out; and `app`, a variant in a repository of
/// its own that verifies its needs and judges its own tests and the product's, its tag `r1`
/// made with `version` of the product in its model.
fn product(version: &str) -> Option<(tempfile::TempDir, PathBuf, PathBuf, [String; 2])> {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let (lib, app) = (top.join("lib"), top.join("app"));
    if !git(&top, &["init", "-q", "lib"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let key = "    fields:\n      - {name: key, type: string, unique: true}\n";
    let files = "files:\n  - {name: markdown, tags: hidden}\n";
    let outcome = |label: &str, targets: &str, through: &str| {
        format!(
            "events:\n  - name: result\n    label: {label}\n    targets: [{targets}]\n{OUTCOME}    \
             outcome: {{field: status, pass: [passed], fail: [failed], through: [{through}]}}\n"
        )
    };
    let model = format!(
        "id: x/lib\nvcs: git\n{files}items:\n  - name: need\n{key}  - name: check\n{key}\
         links:\n  - {{name: verifies, from: check, to: need}}\n{EVENTS}{}",
        outcome("Checks", "check", "verifies")
    );
    write_file(&lib, "tyr-model.yaml", &model);
    write_file(&lib, ".gitignore", "*.log\n");
    let needs = |one: &str, last: u32| {
        item(1, "need", "N-1", one, "") + &item(last, "need", &format!("N-{last}"), "Beep.", "")
    };
    let checks = |last: u32| {
        item(21, "check", "C-1", "Measures.", &verifies(1, ""))
            + &item(
                20 + last,
                "check",
                &format!("C-{last}"),
                "Hears.",
                &verifies(last, ""),
            )
    };
    write_file(&lib, "n.md", &needs("Within 9 s.", 2));
    write_file(&lib, "c.md", &checks(2));
    let one = release(&lib, "v1.0");
    let run = |name: &str, label: &str, target: &str, through: &str| {
        format!(
            "  - name: {name}\n    label: {label}\n    sources: [{name}]\n    \
             targets: [{target}]\n{OUTCOME}    \
             outcome: {{field: status, pass: [passed], fail: [failed], through: [{through}]}}\n"
        )
    };
    // The product's checks are run on a commit of the product.
    let source = "  - name: NAME\n    default_event: NAME\n    fields: [{name: commit, type: string, role: commit}]\n";
    let model = format!(
        "id: x/app\nvcs: git\nexternals:\n  - {{id: x/lib, path: ../lib{version}}}\n{files}\
         items:\n  - name: test\n{key}links:\n  \
         - {{name: verifies, from: test, to: 'x/lib:need'}}\nevent_sources:\n{}{}events:\n{}{}",
        source.replace("NAME", "run"),
        source.replace("NAME", "check"),
        run("run", "Results", "test", "verifies"),
        run("check", "Checks", "'x/lib:check'", "'x/lib:verifies'"),
    );
    write_file(&app, "tyr-model.yaml", &model);
    write_file(&app, ".gitignore", "*.log\n");
    write_file(
        &app,
        "t.md",
        &item(
            11,
            "test",
            "T-1",
            "Tries.",
            &(verifies(1, "x/lib") + &verifies(2, "x/lib")),
        ),
    );
    assert!(git(&app, &["init", "-q"]));
    let r1 = release(&app, "r1");
    write_file(&lib, "n.md", &needs("Within 3 s.", 3));
    write_file(&lib, "c.md", &checks(3));
    release(&lib, "v2.0");
    Some((d, lib, app, [one, r1]))
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d04" type="integrationtest">
/// A variant's run is judged with the product at the version the variant's model named then, whatever copy is out and whatever the model names now, also the results of the product's own tests; without a version named, or one that the copy lacks, a warning says that the product is taken as it is now and `--strict` fails.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn a_variant_is_judged_with_the_product_it_named() {
    let Some((_d, lib, app, [one, r1])) = product(", version: v1.0") else {
        return;
    };
    // The variant has moved on to the next version of the product.
    let model = read(&app, "tyr-model.yaml").replace("v1.0", "v2.0");
    write_file(&app, "tyr-model.yaml", &model);
    release(&app, "r2");
    run(&app, "own.log", &r1, &[11]);
    product_run(&app, &one);
    let args = [
        "events",
        "own.log",
        "product.log",
        "--strict",
        "--head",
        "r1",
    ];
    let r = tyr(&app, &args);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let first = format!("model; x/lib at {} (version v1.0)\n", &one[..12]);
    assert!(r.stdout.contains(&first), "{}", r.stdout);
    assert!(
        r.stdout.contains("N-2") && !r.stdout.contains("N-3"),
        "{}",
        r.stdout
    );
    let now = tyr(&app, &["events", "own.log", "product.log", "--strict"]);
    assert_eq!(now.code, 1);
    assert!(now.stdout.contains("N-3"), "{}", now.stdout);
    // The product's own project judges the same run at its own version.
    run(&lib, "product.log", &one, &[21, 22]);
    let own = tyr(
        &lib,
        &["events", "product.log", "--strict", "--head", "v1.0"],
    );
    assert_eq!(own.code, 0, "{}{}", own.stdout, own.stderr);

    // A copy that lacks the version.
    assert!(git(&lib, &["tag", "-d", "v1.0"]));
    let r = tyr(&app, &args);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let said = "warning[external-version-unnamed]: project 'x/lib' is judged as it is now, not as it was at r1: ";
    assert!(r.stdout.contains(said), "{}", r.stdout);
    assert!(
        r.stdout.contains("; x/lib: version then not known\n"),
        "{}",
        r.stdout
    );

    // No version named at r1.
    let Some((_d, _, app, [_, r1])) = product("") else {
        return;
    };
    run(&app, "own.log", &r1, &[11]);
    let r = tyr(&app, &["events", "own.log", "--head", "r1", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let why =
        format!("{said}it is in another repository, and the model there names no `version` of it");
    assert!(r.stdout.contains(&why), "{}", r.stdout);
    // Judged now, nothing is said of it.
    let r = tyr(&app, &["events", "own.log"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(!r.stdout.contains("unnamed"), "{}", r.stdout);
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d05" type="integrationtest">
/// `tyr report --head r1` gives, byte for byte, what `tyr report` gives in a clean checkout of r1 with the product at the version named, in Markdown and JSON, with a run's events, also of another commit, which is then compared with the one the report is of and not with the last one, and with `--since`; paths the version does not hold are refused.
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn a_baseline_of_a_version_is_that_of_its_checkout() {
    let Some((d, lib, app, [one, r1])) = product(", version: v1.0") else {
        return;
    };
    let t = item(11, "test", "T-1", "Tries twice.", &verifies(1, "x/lib"));
    write_file(
        &app,
        "t.md",
        &(t + &item(12, "test", "T-2", "Unlinked.", "")),
    );
    let r2 = release(&app, "r2");
    write_file(&app, "t.md", &item(13, "test", "T-3", "Another.", ""));
    write_file(&app, "added.md", &item(14, "test", "T-4", "Added.", ""));
    let model = read(&app, "tyr-model.yaml").replace("v1.0", "v2.0");
    write_file(&app, "tyr-model.yaml", &(model + "# More.\n"));
    release(&app, "r3");
    write_file(&app, "added.md", "Changed here.\n");
    run(&app, "own.log", &r2, &[11, 12]);
    product_run(&app, &one);
    // Runs on another commit of each project.
    run(&app, "old.log", &r1, &[11]);
    let v2 = git_out(&lib, &["rev-parse", "v2.0"]);
    product_run(&app, v2.trim());
    std::fs::rename(app.join("product.log"), app.join("new-product.log")).unwrap();
    product_run(&app, &one);
    let there = common::real_path(d.path()).join("there");
    for (dir, name, rev) in [(&lib, "lib", "v1.0"), (&app, "app", "r2")] {
        common::copy_dir(dir, &there.join(name));
        assert!(git(&there.join(name), &["checkout", "-qf", rev]));
    }
    for args in [
        vec!["report"],
        vec!["report", "--strict", "--summary"],
        vec!["report", "--events", "own.log", "--events", "product.log"],
        vec![
            "report",
            "--events",
            "old.log",
            "--events",
            "new-product.log",
        ],
        vec!["report", "--since", "r1", "t.md"],
        vec![
            "report", "--since", "r1", "--events", "own.log", "--format", "json",
        ],
    ] {
        let want = tyr(&there.join("app"), &args);
        let got = tyr(&app, &[&args[..], &["--head", "r2"]].concat());
        assert_eq!(got.code, 0, "{}", got.stderr);
        assert_eq!(got.stdout, want.stdout, "{args:?}");
        assert!(got.stdout.contains(&r2), "{}", got.stdout);
        assert!(!got.stdout.contains("last commit"), "{}", got.stdout);
        let old = args.contains(&"old.log");
        let of = format!("not commit {}, which this report is of: ", &r2[..12]);
        assert_eq!(got.stdout.contains(&of), old, "{}", got.stdout);
    }
    let r = tyr(&app, &["report", "--head", "r2", "added.md"]);
    assert_eq!(r.code, 2);
    let said = "no file or directory 'added.md' in that version";
    assert!(r.stderr.contains(said), "{}", r.stderr);
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d07" type="integrationtest">
/// A project taken as it is now is warned of only where the run rests on it: not one that is just listed, but one whose definitions the model takes, and one that a rule leaving items out may look into.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn only_a_project_the_run_rests_on_is_warned_of() {
    let Some((d, p, _)) = one() else { return };
    let lib = common::real_path(d.path()).join("lib");
    let level = "field_types:\n  - {name: level, type: enum, values: [low]}\n";
    write_file(
        &lib,
        "tyr-model.yaml",
        &format!("id: x/lib\nvcs: git\n{level}items: [{{name: need}}]\n"),
    );
    assert!(git(&lib, &["init", "-q"]));
    release(&lib, "v1");
    let good = read(&p, "tyr-model.yaml");
    let listed = |uses: &str| {
        format!("id: x/app\nexternals:\n  - {{id: x/lib, path: ../lib{uses}}}\n{good}")
    };
    let rule =
        "    out_of_scope:\n      - {items: 'type == \"req\" && reaches(\"x\")', reason: R.}\n";
    for (tag, model, warned) in [
        ("listed", listed(""), false),
        ("taken", listed(", uses: {field_types: [level]}"), true),
        ("asked", listed("") + rule, true),
    ] {
        write_file(&p, "tyr-model.yaml", &model);
        release(&p, tag);
        let r = tyr(&p, &["events", "run.log", "--head", tag]);
        assert!(r.stdout.contains("R-1"), "{tag}: {}{}", r.stdout, r.stderr);
        let said = r
            .stdout
            .contains("warning[external-version-unnamed]: project 'x/lib'");
        assert_eq!(said, warned, "{tag}: {}", r.stdout);
    }
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d09" type="integrationtest">
/// Nothing in the working tree or in git's settings hides what a version holds: a file taken as unchanged, one left out of a sparse checkout, a model added in a directory, an ignore file of one's own, a file without text diffs; and a path of the version is found though it is deleted since.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn the_working_tree_hides_nothing_of_a_version() {
    type Hide = fn(&Path);
    let hide: [(&str, Hide); 6] = [
        ("nothing", |_| ()),
        ("assume-unchanged", |p| {
            assert!(git(p, &["update-index", "--assume-unchanged", "r.md"]));
            write_file(p, "r.md", "Nothing.\n");
        }),
        ("skip-worktree", |p| {
            assert!(git(p, &["update-index", "--skip-worktree", "d/q.md"]));
            std::fs::remove_file(p.join("d/q.md")).unwrap();
        }),
        ("a model", |p| {
            write_file(p, "d/tyr-model.yaml", "items: [{name: x}]\n");
            release(p, "model");
        }),
        ("ignored", |p| {
            write_file(p, ".git/info/exclude", ".tyrignore\n");
            write_file(p, ".tyrignore", "d/\n");
        }),
        ("no diff", |p| {
            write_file(p, ".gitattributes", "*.md -diff\n");
            write_file(p, "r.md", "Nothing.\n");
            assert!(git(p, &["rm", "-qrf", "d"]));
            release(p, "attributes");
        }),
    ];
    let mut want: Option<Vec<String>> = None;
    for (how, hide) in hide {
        let Some((_d, p, _)) = one() else { return };
        let q = item(4, "req", "R-4", "Nobody tests it.", "");
        write_file(&p, "d/q.md", &q);
        // The same commit id each time.
        let date = "2026-01-01T00:00:00+00:00";
        let amend = ["commit", "-q", "--amend", "--no-edit", "--date", date];
        assert!(git(&p, &["checkout", "-qf", "v1"]));
        write_file(&p, "d/q.md", &q);
        assert!(git(&p, &["add", "-A"]) && git(&p, &amend));
        assert!(git(&p, &["tag", "v0"]));
        hide(&p);
        let commit = git_out(&p, &["rev-parse", "v0"]);
        let commit = commit.trim();
        run(&p, "run.log", commit, &[11]);
        let mut got = Vec::new();
        for args in [
            vec!["events", "run.log"],
            vec!["report"],
            vec!["report", "d/q.md"],
            vec!["report", "d", "--events", "run.log"],
        ] {
            let r = tyr(&p, &[&args[..], &["--head", "v0"]].concat());
            assert_eq!(r.code, 0, "{how}: {}", r.stderr);
            assert!(r.stdout.contains("R-4"), "{how}: {}", r.stdout);
            let sha = r.stdout.lines().filter(|l| !l.contains("sha256"));
            let text = sha.collect::<Vec<_>>().join("\n");
            got.push(text.replace(commit, "C").replace(&commit[..12], "C"));
        }
        match &want {
            None => want = Some(got),
            Some(w) => assert_eq!(&got, w, "{how}"),
        }
    }
}

/// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d10" type="integrationtest">
/// The other projects are those that the model of the version lists, at the places it gives: one moved since is not read from its new place, one that is gone here is warned of, and one listed since is not there.
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn the_projects_of_a_version_are_those_it_lists() {
    let d = tempfile::tempdir().unwrap();
    let p = common::real_path(d.path()).join("app");
    let key = "    fields:\n      - {name: key, type: string, unique: true}\n";
    let lib = |text: &str, more: &str| {
        let model = "id: x/lib\nvcs: git\nfiles:\n  - {name: markdown, tags: hidden}\n";
        let model = format!("{model}items:\n  - name: need\n{key}");
        (model, item(1, "need", "N-1", text, "") + more)
    };
    let write = |dir: &str, (model, text): (String, String)| {
        write_file(&p.join(dir), "tyr-model.yaml", &model);
        write_file(&p.join(dir), "n.md", &text);
    };
    let model = |externals: &str| {
        format!(
            "id: x/app\nvcs: git\nexternals:\n{externals}files:\n  \
             - {{name: markdown, tags: hidden}}\nitems:\n  - name: test\n{key}links:\n  \
             - {{name: verifies, from: test, to: 'x/lib:need'}}\n{EVENTS}events:\n  \
             - name: result\n    label: Results\n    targets: [test]\n{OUTCOME}    \
             outcome: {{field: status, pass: [passed], fail: [failed], through: [verifies]}}\n"
        )
    };
    let lib_at = |place: &str| format!("  - {{id: x/lib, path: {place}}}\n");
    write(
        "a",
        lib("As it was.", &item(2, "need", "N-2", "Untested.", "")),
    );
    write("b", lib("Elsewhere.", ""));
    write_file(&p, "tyr-model.yaml", &model(&lib_at("a")));
    write_file(
        &p,
        "t.md",
        &item(11, "test", "T-1", "T.", &verifies(1, "x/lib")),
    );
    if !git(&p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let v1 = release(&p, "v1");
    run(&p, "run.log", &v1, &[11]);
    let judge = || tyr(&p, &["events", "run.log", "--strict", "--head", "v1"]);
    let want = judge();
    assert!(want.stdout.contains("no link  N-2"), "{}", want.stdout);
    // Listed at another place now, beside a project of its own.
    let other = "id: x/new\nvcs: git\nitems: [{name: need}]\n";
    write_file(&p.join("new"), "tyr-model.yaml", other);
    let more = lib_at("b") + "  - {id: x/new, path: new}\n";
    write_file(&p, "tyr-model.yaml", &model(&more));
    release(&p, "v2");
    assert_eq!(judge().stdout, want.stdout);
    // Gone from here.
    std::fs::remove_dir_all(p.join("a")).unwrap();
    release(&p, "v3");
    assert_eq!(judge().stdout, want.stdout);
    // One outside of the repository, and gone: no version of it is to be had.
    write_file(&p, "tyr-model.yaml", &model(&lib_at("../lib")));
    release(&p, "v4");
    let r = tyr(&p, &["events", "run.log", "--strict", "--head", "v4"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let said = "warning[external-version-unnamed]: project 'x/lib' is not judged as it was at v4: it is not available here";
    assert!(r.stdout.contains(said), "{}", r.stdout);
}
