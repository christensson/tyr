//! `tyr report`: a baseline's and a change's evidence.

use super::*;

mod written;

/// The brake example in a git repository of its own, committed once; false without git.
fn committed(d: &Example) -> bool {
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return false;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    true
}

fn replace(p: &std::path::Path, rel: &str, from: &str, to: &str) {
    let text = read(p, rel);
    assert!(text.contains(from), "{rel} has no '{from}'");
    std::fs::write(path(p, rel), text.replacen(from, to, 1)).unwrap();
}

/// <tyr-item id="a2880e7e-34bd-499c-96cc-b6bf686b0a2e" type="integrationtest">
/// Report is the same twice: the baseline report of the example gives the same bytes on
/// a second run, in Markdown and JSON, opens with the marker line, holds the manifest,
/// the verdict, every item with its hash and the trace of every rule, exits 0 though the
/// check fails, and `--summary`, `--limit` and `--section` keep it small.
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// <tyr-link type="verifies" target="c45c2b5b-ca82-4af9-b793-141727e33326"></tyr-link>
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn report_is_the_same_twice() {
    let d = example();
    let p = d.path();
    // A finding, so that the check fails: the report still exits 0.
    replace(
        p,
        "requirements/system/brake.md",
        "asil=\"D\"",
        "asil=\"Z\"",
    );
    let a = tyr(p, &["report"]);
    let b = tyr(p, &["report"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert_eq!(a.stdout, b.stdout);
    let md = &a.stdout;
    assert!(md.starts_with("<!-- tyr-report -->\n"), "{md}");
    assert!(md.contains("<details><summary>Manifest</summary>"), "{md}");
    assert!(md.contains("**Check:** failed"), "{md}");
    assert!(
        md.contains("Every sw_req needs a refines link to sys_req"),
        "{md}"
    );
    assert!(
        md.trim_end().ends_with("warnings") || md.contains("\nfailed: "),
        "{md}"
    );
    assert!(!md.contains("\n\n\n"), "{md}");

    let j = tyr(p, &["report", "--format", "json"]);
    assert_eq!(j.stdout, tyr(p, &["report", "--format", "json"]).stdout);
    let v = j.json();
    assert_eq!(v["mode"], "baseline");
    assert!(v["manifest"]["model"]["sha256"].as_str().unwrap().len() == 64);
    let items = v["items"]["rows"].as_array().unwrap();
    let sys = items.iter().find(|i| i["key"] == "SYS-BRK-1").unwrap();
    let show = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(
        sys["hash"], show["hash"],
        "the item's hash, as show and impact give it"
    );
    assert_eq!(v["verdict"]["check"]["ok"], false);
    assert!(!v["trace"].as_array().unwrap().is_empty());

    let s = tyr(p, &["report", "--summary", "--format", "json"]).json();
    assert!(
        s["items"]["rows"].as_array().is_none_or(|r| r.is_empty()),
        "{s}"
    );
    assert!(s["items"]["count"].as_u64().unwrap() > 3);
    let l = tyr(p, &["report", "--limit", "1", "--section", "items"]);
    assert!(
        l.stdout.contains("more: the full report has them all"),
        "{}",
        l.stdout
    );
    assert!(!l.stdout.contains("Trace ("), "{}", l.stdout);
    let wrong = tyr(p, &["report", "--section", "changed"]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.stderr.contains("--base"), "{}", wrong.stderr);
}

/// <tyr-item id="01ccf11c-4ebc-439d-a288-afe54c1e61d8" type="integrationtest">
/// Report without vcs: without `vcs:` the baseline report is given, and `--since` and
/// `--base` are refused saying that the model sets no version control; with a git
/// repository, `--since` lists what changed since then.
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9"></tyr-link>
/// </tyr-item>
#[test]
fn report_without_vcs() {
    let d = example();
    let p = d.path();
    assert_eq!(tyr(p, &["report", "--summary"]).code, 0);
    for flag in ["--since", "--base"] {
        let r = tyr(p, &["report", flag, "HEAD"]);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    }
    if !committed(&d) {
        return;
    }
    replace(
        p,
        "requirements/system/brake.md",
        "when the driver presses the brake pedal",
        "within 50 ms of a press",
    );
    let r = tyr(p, &["report", "--since", "HEAD", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = r.json();
    let rows = v["since"]["changed"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["item"]["key"], "SYS-BRK-1");
    assert_eq!(rows[0]["change"], "modified");
    assert!(v["since"]["affected"]["count"].as_u64().unwrap() >= 1);
}

/// <tyr-item id="8218b7f4-7b89-4bc0-a977-bb4c834f0d53" type="integrationtest">
/// Report Markdown folds and marks: a change report on a git copy folds each section with
/// its counts, marks a changed item's words `<del>`/`<ins>` or, with `--diff-marks
/// markdown`, `~~old~~ **new**`, names an item changed in more words than `--diff-limit`
/// with its counts and the `tyr diff` command, and counts the links made suspect.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn report_markdown_folds_and_marks() {
    let d = example();
    let p = d.path();
    if !committed(&d) {
        return;
    }
    let sys = "requirements/system/brake.md";
    replace(
        p,
        sys,
        "when the driver presses",
        "as soon as the driver presses",
    );
    replace(
        p,
        sys,
        "while the brakes are applied",
        "whenever the controller has applied the brakes, for any reason at all, and for at least one second after",
    );
    let r = tyr(p, &["report", "--base", "HEAD", "--diff-limit", "10"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let md = &r.stdout;
    assert!(
        md.starts_with("<!-- tyr-report -->\n# tyr report: change\n"),
        "{md}"
    );
    assert!(
        md.contains("<details><summary>Changed items (2)</summary>"),
        "{md}"
    );
    assert!(md.contains("<del>when</del> <ins>as soon as</ins>"), "{md}");
    assert!(md.contains("`tyr diff SYS-BRK-2 --base HEAD`"), "{md}");
    assert!(md.contains("links made suspect"), "{md}");
    assert!(!md.contains("\n\n\n"), "{md}");

    let m = tyr(
        p,
        &[
            "report",
            "--base",
            "HEAD",
            "--diff-marks",
            "markdown",
            "--section",
            "changed",
        ],
    );
    assert!(m.stdout.contains("**as soon as**"), "{}", m.stdout);
    assert!(!m.stdout.contains("<ins>"), "{}", m.stdout);
    let wrong = tyr(p, &["report", "--diff-marks", "rtf"]);
    assert_eq!(wrong.code, 2);
}

/// <tyr-item id="d41a8e07-6b25-4f9c-93d8-0a7c2e5f1b64" type="integrationtest">
/// An option that changes nothing in the report asked for is refused, with what it is for, in a
/// change report or one of a baseline, also one with `--since`; given in the other report it is
/// taken, and so is the default marks' name in both.
/// <tyr-link type="verifies" target="f13b4e0e-d871-40a6-8a66-76b412b7835f"></tyr-link>
/// </tyr-item>
#[test]
fn an_option_that_changes_nothing_is_refused() {
    let d = example();
    let p = d.path();
    if !committed(&d) {
        return;
    }
    let base = &["--base", "HEAD"][..];
    let words = "word diffs of a change report: give --base REV";
    let columns = "--field adds columns to the lists of a baseline report";
    for (option, other, mine, why) in [
        (["--diff-limit", "9"], &[][..], base, words),
        (["--diff-limit", "300"], &["--since", "HEAD"], base, words),
        (["--diff-marks", "markdown"], &[], base, words),
        (
            ["--diff-marks", "markdown"],
            &["--since", "HEAD"],
            base,
            words,
        ),
        (["--field", "asil"], base, &["--since", "HEAD"], columns),
    ] {
        let run = |more: &[&str]| tyr(p, &[&["report"], more, &option[..]].concat());
        let r = run(other);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{option:?} {other:?}");
        assert!(r.stderr.contains(why), "{}", r.stderr);
        let r = run(mine);
        assert!(r.code < 2, "{option:?} {mine:?}: {}", r.stderr);
    }
    for of in [&[][..], base] {
        let r = tyr(p, &[&["report", "--diff-marks", "html"], of].concat());
        assert!(r.code < 2, "{}", r.stderr);
    }
}

/// <tyr-item id="9ea929cf-726d-47f9-ad29-153d523bb6bb" type="integrationtest">
/// Report names model and input changes: with the brake example and its customer's
/// project in one repository, a rule set to `warn` is named as
/// weaker for the tool owner, also in a report limited to paths, and the customer's new
/// requirement is listed under the inputs with what here must answer it, as a coverage
/// gap introduced; a project of the same repository with nothing changed is no input,
/// though its commit moved.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// </tyr-item>
#[test]
fn report_names_model_and_input_changes() {
    let d = example();
    let p = d.path();
    let top = d.top();
    if !git(top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(top, &["init", "-q"]));
    assert!(git(top, &["add", "-A"]));
    assert!(git(top, &["commit", "-q", "-m", "First"]));
    replace(
        p,
        "tyr-model.yaml",
        "require_outgoing: true      # every software",
        "require_outgoing: warn      # every software",
    );
    let customer = top.join("brake-customer-reqs");
    let text = read(&customer, "requirements/customer.md")
        + "\n```xml tyr\n<tyr-item id=\"6f1c2a3b-4d5e-4f60-8a71-92b3c4d5e6f7\" type=\"customer_req\" priority=\"should\">\n```\n\n### Hill hold\n\nThe vehicle shall stay still on a slope.\n\n```xml tyr\n<tyr-field name=\"key\">CUS-BRK-4</tyr-field>\n</tyr-item>\n```\n";
    std::fs::write(customer.join("requirements/customer.md"), text).unwrap();
    let r = tyr(p, &["report", "--base", "HEAD", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = r.json();
    assert_eq!(v["verdict"]["change"]["model_changed"], true, "{v}");
    let weakened = v["model"]["weakened"].to_string();
    assert!(
        weakened.contains("refines") && weakened.contains("warn"),
        "{weakened}"
    );
    let inputs = v["inputs"].as_array().unwrap();
    assert_eq!(inputs.len(), 1, "{inputs:?}");
    assert_eq!(inputs[0]["id"], "tyr/brake-customer-reqs");
    let row = &inputs[0]["changed"]["rows"][0];
    assert_eq!(row["change"], "added", "{row}");
    assert_eq!(
        row["item"]["name"], "tyr/brake-customer-reqs:CUS-BRK-4",
        "{row}"
    );
    assert!(row["answer"].to_string().contains("satisfies"), "{row}");
    assert_eq!(v["verdict"]["change"]["gaps_introduced"], 1, "{v}");

    // Limited to paths, the verdict line says so first, before it calls anything ok.
    let r = tyr(p, &["report", "requirements/software"]);
    let line = r.stdout.lines().find(|l| l.contains("**Check:**")).unwrap();
    assert!(
        line.starts_with("**Only** `requirements/software/` · **Check:**"),
        "{line}"
    );
    let r = tyr(p, &["report"]);
    assert!(r.stdout.contains("\n**Check:**"), "{}", r.stdout);
    // The model's change is still named.
    let scoped = tyr(
        p,
        &[
            "report",
            "--base",
            "HEAD",
            "--format",
            "json",
            "requirements/software",
        ],
    );
    assert_eq!(
        scoped.json()["verdict"]["change"]["model_changed"],
        true,
        "{}",
        scoped.stdout
    );

    let md = tyr(
        p,
        &["report", "--base", "HEAD", "--section", "model,inputs"],
    )
    .stdout;
    assert!(
        md.contains("**Rules weakened (for the tool owner):**"),
        "{md}"
    );
    assert!(md.contains("tyr/brake-customer-reqs:CUS-BRK-4"), "{md}");

    // The customer's project as it was, the rest committed: its commit moved with the
    // repository's, but nothing of it changed, so it is not an input.
    assert!(git(top, &["checkout", "--", "brake-customer-reqs"]));
    assert!(git(top, &["commit", "-q", "-am", "Second"]));
    let r = tyr(p, &["report", "--base", "HEAD~1", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = r.json();
    assert_eq!(v["inputs"].as_array().map_or(0, Vec::len), 0, "{v}");
    assert_eq!(v["verdict"]["change"]["inputs_changed"], false, "{v}");
    assert!(
        v["verdict"]["change"].get("inputs_unknown").is_none(),
        "{v}"
    );
    let md = tyr(p, &["report", "--base", "HEAD~1", "--section", "inputs"]).stdout;
    assert!(md.contains("no external project's version moved"), "{md}");
}

/// <tyr-item id="c74a7c47-f32b-474a-9c72-0d64d5cc4987" type="integrationtest">
/// With an external project in a git repository of its own beside this project's, also
/// with this project below the top of its repository, `report --base` leaves the external
/// out of the comparison, though it changed, and says so once in the notes, also with
/// `--head` (one note naming both versions), in Markdown and JSON, with the command that compares it in its own repository; the change here is
/// reported. The verdict and the section Inputs name the external as not known, never as
/// unmoved, also one in no repository, and the manifest says whether its files are those of
/// its commit.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// </tyr-item>
#[test]
fn report_leaves_out_an_external_of_another_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let item = |text: &str| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\">\n{text}\n</tyr-item>\n"
        )
    };
    write_file(
        &top,
        "up/tyr-model.yaml",
        "id: t/up\nvcs: git\nitems:\n  - name: req\n",
    );
    write_file(&top, "up/r.md", &item("The rain."));
    for (rel, up) in [("home", "../up"), ("deep/home", "../../up")] {
        let model = format!(
            "id: t/home\nvcs: git\nexternals:\n  - {{id: t/up, path: {up}}}\nitems:\n  - name: req\n"
        );
        write_file(&top, &format!("{rel}/tyr-model.yaml"), &model);
        write_file(&top, &format!("{rel}/r.md"), &item("The wiper."));
    }
    for repo in ["up", "home", "deep"] {
        let repo = top.join(repo);
        assert!(git(&repo, &["init", "-q"]) && git(&repo, &["add", "-A"]));
        assert!(git(&repo, &["commit", "-qm", "First"]));
    }
    write_file(&top, "up/r.md", &item("The heavy rain."));
    assert!(git(&top.join("up"), &["commit", "-qam", "Second"]));
    let note = "project 't/up': it is in another repository that this version does not name \
                (`tyr report --base REV --project t/up` compares it in its own); it is taken as \
                it is now at HEAD";
    for rel in ["home", "deep/home"] {
        let home = top.join(rel);
        write_file(&home, "r.md", &item("The fast wiper."));
        let r = tyr(&home, &["report", "--base", "HEAD", "--format", "json"]);
        assert_eq!(r.code, 0, "{rel}: {}", r.stderr);
        let v = r.json();
        assert_eq!(v["notes"], serde_json::json!([note]), "{rel}: {v}");
        assert_eq!(v["inputs"], serde_json::json!([]), "{rel}: {v}");
        assert_eq!(v["changed"]["count"], 1, "{rel}: {v}");
        let md = tyr(&home, &["report", "--base", "HEAD"]);
        assert_eq!(md.stdout.matches("t/up': ").count(), 1, "{}", md.stdout);
        assert!(md.stdout.contains(note), "{rel}: {}", md.stdout);
        assert_eq!(
            v["verdict"]["change"]["inputs_unknown"],
            serde_json::json!(["t/up"]),
            "{rel}: {v}"
        );
        for want in [
            " · **not known: what changed in `t/up`**\n",
            "<details><summary>Inputs (0 projects, 1 not known)</summary>\n\n`t/up`: its version at the base is not known",
            "` (clean) |\n",
        ] {
            assert!(md.stdout.contains(want), "{rel}: {want}\n{}", md.stdout);
        }
        assert!(!md.stdout.contains("version moved"), "{}", md.stdout);
        // Between two versions, both of which leave it out: still one note.
        assert!(git(&home, &["commit", "-qam", "Second"]));
        let two = ["report", "--base", "HEAD~1", "--head", "HEAD"];
        let v = tyr(&home, &[&two[..], &["--format", "json"]].concat()).json();
        let both = note.replace("at HEAD", "at HEAD~1 and HEAD");
        assert_eq!(v["notes"], serde_json::json!([both]), "{rel}: {v}");
        let own = tyr(&home, &["report", "--base", "HEAD~1", "--project", "t/up"]);
        assert_eq!(own.code, 0, "{}", own.stderr);
        assert!(own.stdout.contains("Changed items (1)"), "{}", own.stdout);
    }
    // Files of the external not committed, then an external in no repository.
    let home = top.join("home");
    let external_row = |md: &str| {
        let row = md.lines().find(|l| l.starts_with("| external `t/up` |"));
        row.unwrap_or_default().to_string()
    };
    write_file(&top, "up/r.md", &item("The hail."));
    let md = tyr(&home, &["report", "--base", "HEAD"]).stdout;
    let row = external_row(&md);
    assert!(row.ends_with("` (uncommitted changes) |"), "{row}");
    std::fs::rename(top.join("up/.git"), top.join("up/.not-git")).unwrap();
    let md = tyr(&home, &["report", "--base", "HEAD", "--section", "inputs"]).stdout;
    assert!(md.contains("Inputs (0 projects, 1 not known)"), "{md}");
    // Not available: not compared, nor unmoved.
    let md = tyr(&home, &["report", "--base", "HEAD", "--no-externals"]).stdout;
    for want in [
        "**not known: what changed in `t/up`**",
        "1 not known)</summary>\n\n`t/up`: it is not available, so what changed in it was not compared.",
    ] {
        assert!(md.contains(want), "{want}\n{md}");
    }
    assert!(!md.contains("version moved"), "{md}");
    // New at the head: what it brings is introduced, so nothing is unknown.
    // (Its item is none of those here: another id.)
    let other = item("The hail.").replace("aaaaaaaa", "bbbbbbbb");
    write_file(&top, "up/r.md", &other);
    let model = "id: t/home\nvcs: git\nitems:\n  - name: req\n  - name: test\n";
    write_file(&home, "tyr-model.yaml", model);
    assert!(git(&home, &["commit", "-qam", "Alone"]));
    write_file(
        &home,
        "tyr-model.yaml",
        &format!(
            "{model}links:\n  - {{name: verifies, from: test, to: 't/up:req', require_incoming: true}}\nexternals:\n  - {{id: t/up, path: ../up}}\n"
        ),
    );
    let v = tyr(&home, &["report", "--base", "HEAD", "--format", "json"]).json();
    let change = &v["verdict"]["change"];
    assert_eq!(change["findings_introduced"], 1, "{v}");
    assert!(change.get("inputs_unknown").is_none(), "{v}");
}

/// <tyr-item id="5b3d921f-f33f-46c3-8f7a-59b5fd49aea6" type="integrationtest">
/// Report lists items leaving and entering the scan: a `.tyrignore` that takes a file out
/// of the scan lists its items as removed, though the file did not change, and the
/// file's items are added again when the ignore file goes.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn report_lists_items_leaving_and_entering_the_scan() {
    let d = example();
    let p = d.path();
    if !committed(&d) {
        return;
    }
    let changes = |args: &[&str]| -> Vec<(String, String)> {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let v = r.json();
        (v["changed"]["rows"].as_array().unwrap().iter())
            .map(|c| {
                (
                    c["change"].as_str().unwrap().to_string(),
                    c["item"]["key"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect()
    };
    let base = [
        "report",
        "--base",
        "HEAD",
        "--format",
        "json",
        "--section",
        "changed",
    ];
    std::fs::write(p.join(".tyrignore"), "requirements/software/brake-sw.md\n").unwrap();
    let gone = changes(&base);
    assert!(
        gone.iter().any(|(c, n)| c == "removed" && n == "SW-BRK-1"),
        "{gone:?}"
    );
    assert!(gone.iter().all(|(c, _)| c == "removed"), "{gone:?}");
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Ignore"]));
    std::fs::remove_file(p.join(".tyrignore")).unwrap();
    let back = changes(&base);
    assert!(
        back.iter().any(|(c, n)| c == "added" && n == "SW-BRK-1"),
        "{back:?}"
    );
    assert_eq!(back.len(), gone.len(), "{back:?}");
}

/// <tyr-item id="704294b1-2821-4b89-a505-e70bc2164887" type="integrationtest">
/// With a base whose model does not load, `report --base` says that findings and gaps are
/// not compared, and of the external projects too, never that no version moved.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// </tyr-item>
#[test]
fn report_of_a_base_that_does_not_load() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    write_file(p, "tyr-model.yaml", &format!("{model}nonsense: 1\n"));
    assert!(git(p, &["init", "-q"]) && git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-qm", "First"]));
    write_file(p, "tyr-model.yaml", &model);
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        "findings and gaps not compared",
        "<summary>Inputs (not compared)</summary>\n\nnot compared: the model at the base does not load\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    assert!(!r.stdout.contains("version moved"), "{}", r.stdout);
}

/// <tyr-item id="1cf1f67d-959b-41dc-bb5f-c548e58e506e" type="integrationtest">
/// The section Model of a change report lists exceptions changed both ways under a heading
/// of their own, apart from the rules weakened, a query shown as it is written.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// </tyr-item>
#[test]
fn report_lists_exceptions_changed_apart() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = |query: &str| {
        format!(
            "vcs: git\nitems:\n  - name: req\n    fields: [{{name: n, type: int}}]\n  - name: test\nlinks:\n  - name: verifies\n    from: test\n    to: req\n    require_incoming: {{except: [{{items: '{query}', reason: Not < now.}}]}}\n"
        )
    };
    write_file(p, "tyr-model.yaml", &model("n < 5"));
    write_file(
        p,
        "r.md",
        "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\" n=\"3\">\nPump.\n</tyr-item>\n",
    );
    assert!(git(p, &["init", "-q"]) && git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-qm", "First"]));
    write_file(p, "tyr-model.yaml", &model("n < 2"));
    let md = tyr(p, &["report", "--base", "HEAD", "--section", "model"]).stdout;
    let want = "**Exceptions changed (for the tool owner):**\n\n- links[verifies].require_incoming: excuses 0 more items and 1 fewer, now where `n < 2`: Not &lt; now.\n";
    assert!(md.contains(want), "{md}");
    assert!(!md.contains("Rules weakened"), "{md}");
}

/// <tyr-item id="ef37862d-c1df-4b45-a31b-8a6abed246c1" type="integrationtest">
/// An item whose only change is a review is counted alike by both reports of one change,
/// apart from the items changed: `Changed items (1, and 1 with only a review)`, and `Since
/// REV (1 item changed and 1 with only a review`, whose list and count in JSON have both.
/// Before the review neither names one, nor when the item's text changed as well.
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn reports_count_an_item_with_only_a_review_apart() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    write_file(
        p,
        "tyr-model.yaml",
        "vcs: git\nitems:\n  - name: req\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req, review: true}\n",
    );
    let item = |k: usize, ty: &str, link: &str| {
        format!(
            "<tyr-item id=\"0000000{k}-0000-4000-8000-000000000000\" type=\"{ty}\">\nText {k}.\n{link}</tyr-item>\n\n"
        )
    };
    let link = "<tyr-link type=\"verifies\" target=\"00000001-0000-4000-8000-000000000000\"/>\n";
    let items = [
        item(1, "req", ""),
        item(2, "req", ""),
        item(3, "test", link),
    ];
    write_file(p, "r.md", &items.concat());
    assert!(git(p, &["init", "-q"]) && git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-qm", "First"]));
    replace(p, "r.md", "Text 2.", "Other text.");
    let heads = || (["--base", "--since"]).map(|by| tyr(p, &["report", by, "HEAD"]).stdout);
    let [base, since] = heads();
    assert!(
        base.contains("<summary>Changed items (1)</summary>"),
        "{base}"
    );
    assert!(
        since.contains("<summary>Since HEAD (1 item changed, "),
        "{since}"
    );
    let r = tyr(p, &["review", "00000003"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let [base, since] = heads();
    let want = "<summary>Changed items (1, and 1 with only a review)</summary>";
    assert!(base.contains(want), "{base}");
    let want = "<summary>Since HEAD (1 item changed and 1 with only a review, ";
    assert!(since.contains(want), "{since}");
    let v = tyr(p, &["report", "--since", "HEAD", "--format", "json"]).json();
    assert_eq!(v["since"]["changed"]["count"], 2, "{v}");
    assert_eq!(v["since"]["only_reviewed"], 1, "{v}");
    // With another text too it is a changed one.
    replace(p, "r.md", "Text 3.", "More.");
    let [base, since] = heads();
    let want = "<summary>Changed items (2)</summary>";
    assert!(base.contains(want), "{base}");
    let want = "<summary>Since HEAD (2 items changed, ";
    assert!(since.contains(want), "{since}");
}

/// <tyr-item id="fc0cda79-bf78-404f-a1d8-d4c4487a5c84" type="integrationtest">
/// A baseline report says in its first line how many items are decided, for three of the fields
/// that count them and how many more, and per value above its items; its JSON has the numbers of
/// `tyr info`, within the paths given and, with `--head`, at that version. A rule's count says
/// linked. A model without `done` says nothing of it.
/// <tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"></tyr-link>
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn report_says_how_many_are_decided() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let model = |done: &str| {
        let items: String = ["a", "b", "c", "d"]
            .map(|t| format!("  - {{name: {t}, fields: [{{name: status, type: status}}]}}\n"))
            .concat();
        format!(
            "vcs: git\nfield_types:\n  - {{name: status, type: enum, values: [draft, ok]{done}}}\nitems:\n{items}links:\n  - {{name: l, from: a, to: b, require_outgoing: warn}}\n"
        )
    };
    write_file(&top, "tyr-model.yaml", &model(", done: [ok]"));
    let item = |n: usize, t: &str, status: &str| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000{n}\" type=\"{t}\" status=\"{status}\">\nItem {n}.\n</tyr-item>\n\n"
        )
    };
    let abc = [
        item(1, "a", "ok"),
        item(2, "a", "draft"),
        item(3, "b", "ok"),
        item(4, "c", "draft"),
    ];
    write_file(&top, "one.md", &abc.concat());
    write_file(&top, "two.md", &item(5, "d", "ok"));
    let r = tyr(&top, &["report"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        " · **Decided:** a 1 of 2 ok, b 1 of 1 ok, c 0 of 1 ok and 1 more",
        "\n- **Decided:** a: 2, 1 draft, 1 ok\n- **Decided:** b: 1, 1 ok\n- **Decided:** c: 1, 1 draft, 0 ok\n- **Decided:** d: 1, 1 ok\n\n| Item |",
        "\n\n0 of 2 linked (a warning rule)\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    assert!(!r.stdout.to_lowercase().contains("covere"), "{}", r.stdout);
    let progress = |args: &[&str]| {
        let j = tyr(&top, &[args, &["--format", "json"]].concat()).json();
        match args[0] {
            "info" => j["progress"].clone(),
            _ => j["verdict"]["progress"].clone(),
        }
    };
    assert_eq!(progress(&["report"]), progress(&["info"]));
    let part = progress(&["report", "two.md"]);
    assert_eq!(part, progress(&["info", "two.md"]));
    let counts = |v: &Value| -> Vec<(u64, u64)> {
        let n = |x: &Value| x.as_u64().unwrap();
        (v.as_array().unwrap().iter())
            .map(|p| (n(&p["done"]), n(&p["total"])))
            .collect()
    };
    assert_eq!(counts(&part), [(0, 0), (0, 0), (0, 0), (1, 1)]);
    if git(&top, &["init", "-q"]) {
        assert!(git(&top, &["add", "-A"]) && git(&top, &["commit", "-qm", "one"]));
        write_file(&top, "two.md", &item(5, "d", "draft"));
        let then = progress(&["report", "--head", "HEAD"]);
        assert_eq!(counts(&then)[3], (1, 1));
        assert_eq!(counts(&progress(&["report"]))[3], (0, 1));
    }
    write_file(&top, "tyr-model.yaml", &model(""));
    assert!(!tyr(&top, &["report"]).stdout.contains("Decided"));
    assert_eq!(progress(&["report"]), Value::Null);
}

/// <tyr-item id="9bbc5b5b-58d4-4eda-b0fd-0e82c9d75656" type="integrationtest">
/// `report --events` says of each test whose result an item takes which commit recorded the
/// review of its link, or that it waits for one, and that this is not who judged: without the
/// commit's author, several tests each by its name. `--head REV` says it of that version.
/// Where no link is reviewed there is no such column, and with `--summary` nothing of it.
/// <tyr-link type="verifies" target="a4e7a76f-cf88-490a-b9cc-1134e69218f5"></tyr-link>
/// </tyr-item>
#[test]
fn report_says_when_each_link_was_reviewed() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let case = |file: &str| {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-change-recorded");
        std::fs::read_to_string(at.join(file)).unwrap()
    };
    for file in ["tyr-model.yaml", "r.md", "t.md"] {
        write_file(p, file, &case(&format!("base/{file}")));
    }
    write_file(p, "run.log", &case("run.log"));
    let commit = || {
        assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "x"]));
        let id = git_out(p, &["log", "-1", "--format=%h of %as", "--abbrev=8"]);
        id.trim().to_string()
    };
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let first = commit();
    let args = ["report", "--events", "run.log"];
    let old = tyr(p, &args);
    assert_eq!(old.stderr, "");
    for file in ["r.md", "t.md", "moved.md"] {
        write_file(p, file, &case(file));
    }
    let last = commit();
    let r = tyr(p, &args);
    for row in [
        "| Item | Status | Targets | Review recorded in |\n".to_string(),
        "| T-3 pass (link suspect) | suspect |\n".to_string(),
        format!("| T-1 pass | {first}, one of 2 links, with the item |\n"),
        format!("| T-2 pass, T-5 pass | T-2: {last}, one of 2 links<br>T-5: unreviewed |\n"),
        "It does not say who judged it".to_string(),
    ] {
        assert!(r.stdout.contains(&row), "no '{row}' in\n{}", r.stdout);
    }
    assert!(!r.stdout.contains("author"), "{}", r.stdout);
    let j = tyr(p, &[&args[..], &["--format", "json"]].concat());
    assert!(j.stdout.contains("\"reviewed_in\""), "{}", j.stdout);
    assert!(!j.stdout.contains("\"author\""), "{}", j.stdout);
    // The version before says what it said then.
    let head = tyr(p, &[&args[..], &["--head", "HEAD~1"]].concat());
    let row = |t: &str| {
        let r = t.lines().find(|l| l.contains("T-1 pass |"));
        r.expect(t).to_string()
    };
    assert_eq!(row(&head.stdout), row(&old.stdout), "{}", head.stderr);
    assert!(row(&head.stdout).contains(&first));

    let r = tyr(p, &[&args[..], &["--summary"]].concat());
    assert!(!r.stdout.contains("Review recorded in"), "{}", r.stdout);
    replace(p, "tyr-model.yaml", ", review: true", "");
    let r = tyr(p, &args);
    assert!(!r.stdout.contains("recorded"), "{}", r.stdout);
    assert!(
        r.stdout.contains("| Item | Status | Targets |\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="d1a7e6c4-52f8-4b0e-9c3d-7f64b8a90e15" type="integrationtest">
/// A report names in its manifest the options it was made with, `none` without one, and no
/// directory of the machine in that line: two reports of one state that differ say why. With a run's
/// events its first line says how many tests have no result, and how many of them link to
/// nothing; when each has one, nothing.
/// <tyr-link type="verifies" target="f13b4e0e-d871-40a6-8a66-76b412b7835f"></tyr-link>
/// </tyr-item>
#[test]
fn report_says_how_it_was_made_and_what_has_no_result() {
    let top = tempfile::tempdir().unwrap();
    let top = common::real_path(top.path());
    let p = &top.join("p");
    std::fs::create_dir_all(p).unwrap();
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: req\n  - name: test\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "event_sources:\n  - {name: run}\n",
        "events:\n  - name: result\n    label: Results\n    targets: test\n",
        "    fields: [{name: verdict, type: string}]\n",
        "    outcome: {field: verdict, pass: [pass], fail: [fail], through: [verifies]}\n",
    );
    write_file(p, "tyr-model.yaml", model);
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    let item = |n: usize, t: &str, link: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"{t}\">\n### I{n}\n{link}</tyr-item>\n\n",
            id(n)
        )
    };
    let link = format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(9));
    let mut items = item(9, "req", "");
    for n in 1..=3 {
        items.push_str(&item(n, "test", if n == 3 { "" } else { &link }));
    }
    write_file(p, "a.md", &items);
    let run = |of: std::ops::RangeInclusive<usize>| -> String {
        let events = of.map(|n| {
            format!(
                "<tyr-event target=\"{}\" type=\"result\" verdict=\"pass\"/>\n",
                id(n)
            )
        });
        std::iter::once("<tyr-event-source type=\"run\"/>\n".to_string())
            .chain(events)
            .collect()
    };
    write_file(p, "run.log", &run(1..=1));
    write_file(&top, "out/all.log", &run(1..=3));
    let said = |args: &[&str]| {
        let r = tyr(p, &[&["report"], args].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    assert!(said(&[]).contains("| options | none |\n"));
    let r = said(&["--strict", "--events", "run.log", "--limit", "7"]);
    assert!(
        r.contains("| options | `--strict --limit 7 --events run.log` |\n"),
        "{r}"
    );
    assert!(
        r.contains(
            " · **Results:** 1 pass, 2 without a result (1 with no verifies link); through "
        ),
        "{r}"
    );
    // Windows allows no `|` in a name.
    if cfg!(unix) {
        write_file(p, "a|b.log", &run(1..=1));
        let r = said(&["--events", "a|b.log"]);
        assert!(r.contains(r#"| options | `--events "a\|b.log"` |"#), "{r}");
        assert!(r.contains(r"| events | `a\|b.log` sha256 "), "{r}");
    }
    let all = path(&top, "out/all.log");
    let r = said(&["--events", all.to_str().unwrap()]);
    assert!(
        r.contains("| options | `--events \"…/all.log\"` |\n"),
        "{r}"
    );
    assert!(r.contains(" · **Results:** 3 pass; through "), "{r}");
    assert!(!r.contains("without a result"), "{r}");
}

/// The project of the case `name` in `p`, its base in one commit and the head's files in place;
/// false without git.
fn case_with_base(p: &std::path::Path, name: &str) -> bool {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases")
        .join(name);
    let copy = |dir: &std::path::Path| {
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            if f.file_type().unwrap().is_file() && f.file_name() != "expected.json" {
                std::fs::copy(f.path(), p.join(f.file_name())).unwrap();
            }
        }
    };
    copy(&from.join("base"));
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return false;
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "base"]));
    copy(&from);
    true
}

/// <tyr-item id="aa5cd48e-8c9d-4cf5-9fb5-22104fcf2af5" type="integrationtest">
/// `report --base` counts in its first lines what the reviews done followed and says it of each
/// in the column Why, with a line that the item may have changed after its review;
/// `--summary` keeps the counts.
/// <tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"></tyr-link>
/// </tyr-item>
#[test]
fn report_says_what_a_review_followed() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !case_with_base(p, "report-change-why") {
        return;
    }
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert_eq!(r.stderr, "");
    let counts = "7 reviews done (1 after a change of the target alone, 1 where both items changed, 1 after a change of the target before the base, 2 of new links, 1 of a link without a review at the base, 1 of a link suspect again)";
    for want in [
        counts,
        "The item itself may have changed after its review.",
        "| Item | Link | Target | Why |\n|---|---|---|---|\n| T-1 | verifies | R-1 | R-1 changed (text), T-1 did not |\n| T-2 | verifies | R-1 | both changed: R-1 (text), T-2 (text) |\n",
    ] {
        assert!(r.stdout.contains(want), "no '{want}' in\n{}", r.stdout);
    }
    let r = tyr(p, &["report", "--base", "HEAD", "--summary"]);
    assert!(r.stdout.contains(counts), "{}", r.stdout);
}

/// <tyr-item id="e82c28fb-3fde-49c2-b3d6-e0f9a421027c" type="integrationtest">
/// `report --base` names below its first lines the reviews that stand though their item changed,
/// with what changed, and lists them in a folded table that says that nothing waits by it; with
/// `--summary` the line stays. A link of another type is counted as such. `check --strict` and
/// `coverage --strict` end as without the changed items. Without such a review neither is there.
/// <tyr-link type="verifies" target="7b8dcfbd-f80f-4d1a-81cc-71e6502dfc44"></tyr-link>
/// </tyr-item>
#[test]
fn report_names_reviews_of_changed_items() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !case_with_base(p, "report-change-reviews-kept") {
        return;
    }
    let line = "\n2 reviews stand though the item they are written in changed since HEAD: R-2 → R-1 (rationale), T-1 → R-1 (text)\n";
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert_eq!(r.stderr, "");
    for want in [
        line,
        "1 review done (1 of a link of another type at the base)",
        "| T-6 | verifies | R-1 | the link was verifies_part; its review was of that |",
        "<details><summary>2 reviews stand though the item they are written in changed since HEAD</summary>\n\nA review stands until the target changes: nothing waits for a review here.",
        "| Item | Link | Target | Changed in the item |\n|---|---|---|---|\n| R-2 | refines | R-1 | rationale |\n| T-1 | verifies | R-1 | text |\n",
    ] {
        assert!(r.stdout.contains(want), "no '{want}' in\n{}", r.stdout);
    }
    let r = tyr(p, &["report", "--base", "HEAD", "--summary"]);
    assert!(r.stdout.contains(line), "{}", r.stdout);

    // Only the two items that are told: every gate passes.
    assert!(git(p, &["checkout", "-q", "HEAD", "."]));
    for (file, from, to) in [
        ("t.md", "Closes it once.", "Closes it ten times."),
        ("r.md", "Saves power.", "Empty tanks burst."),
    ] {
        let text = std::fs::read_to_string(p.join(file)).unwrap();
        let gates = || {
            [
                ["check", "--strict"],
                ["coverage", "--strict"],
                ["review", "--list"],
            ]
            .map(|a| tyr(p, &a))
            .map(|r| (r.code, r.stdout))
        };
        let before = gates();
        write_file(p, file, &text.replace(from, to));
        assert_eq!(gates(), before);
    }
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert!(r.stdout.contains(line), "{}", r.stdout);
    assert!(git(p, &["checkout", "-q", "HEAD", "."]));
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert!(!r.stdout.contains("though the item"), "{}", r.stdout);
}

/// <tyr-item id="7dab80dd-6085-4b1d-9a74-f6d7f8c2b9a8" type="integrationtest">
/// `report --base` says in a line of the verdict what became of the items decided at the base,
/// also with `--summary`, and names each that is not the same in a folded table; the line is not
/// there when all are the same.
/// <tyr-link type="verifies" target="2a8fb65d-30d0-4481-a5cb-84d32872994f"></tyr-link>
/// </tyr-item>
#[test]
fn report_says_what_became_of_decided_items() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !case_with_base(p, "report-change-decided") {
        return;
    }
    let line = "\n**Decided at HEAD:** req 8 agreed; of these 2 the same, 3 changed and still agreed, 1 no longer agreed, 1 obsolete, 1 gone · 1 newly agreed\n";
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));
    for want in [
        line,
        "<details><summary>Decided at HEAD, and not the same now (6)</summary>\n\nNothing here was set back",
        "| Item | Was | Now | What changed |\n|---|---|---|---|\n| R-2 The pump stops within 4 s. | agreed | agreed | text |\n",
        "| R-3 The lamp lights. | agreed | agreed | link refines R-1 |\n",
        "| R-6 The tank holds 6 l. | agreed | in_review | text |\n",
        "| R-7 The door locks. | agreed | gone |  |\n",
    ] {
        assert!(r.stdout.contains(want), "no '{want}' in\n{}", r.stdout);
    }
    let r = tyr(p, &["report", "--base", "HEAD", "--summary"]);
    assert!(r.stdout.contains(line), "{}", r.stdout);
    assert!(git(p, &["checkout", "-q", "HEAD", "."]));
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert!(!r.stdout.contains("Decided at"), "{}", r.stdout);
}

/// <tyr-item id="78d25652-e5d3-4e1d-9c60-626ee1b1ae0a" type="integrationtest">
/// `report --base` and `--since` name in one line a test whose code changed below an item that
/// did not, also committed, with `--head` and when its link was reviewed meanwhile, in few words
/// with `--summary`; with `--strict` too the check stays ok, and nothing waits for review by it.
/// A test whose file has other line ends or whose helper changed is not named, nor one outside
/// the paths given; without such a test there is no line.
/// <tyr-link type="verifies" target="ece980a0-5ada-4d14-ab0b-f40f3dd2d080"></tyr-link>
/// </tyr-item>
#[test]
fn report_names_tests_whose_code_changed() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !case_with_base(p, "report-change-test-code") {
        return;
    }
    let line = "\nThe code below 1 test changed, its item did not: T-1\n";
    let of = |args: &[&str]| {
        let r = tyr(p, &[&["report"], args].concat());
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{args:?}");
        r.stdout
    };
    for args in [&["--base", "HEAD"], &["--since", "HEAD"]] {
        let out = of(&[&args[..], &["--strict"]].concat());
        assert!(out.contains(line), "{args:?}\n{out}");
        assert!(out.contains("**Check --strict:** ok"), "{out}");
        let out = of(&[&args[..], &["--summary"]].concat());
        assert!(
            out.contains("The code below 1 test changed, its item did not\n"),
            "{out}"
        );
        let out = of(&[&args[..], &["b.rs"]].concat());
        assert!(!out.contains("The code below"), "{out}");
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "head"]));
    for args in [
        &["--base", "HEAD~1", "--head", "HEAD"],
        &["--since", "HEAD~1", "--head", "HEAD"],
    ] {
        assert!(of(args).contains(line), "{args:?}");
    }
    let text = std::fs::read_to_string(p.join("a.rs")).unwrap();
    let text = text
        .replace("-> i32 { 1 }", "-> i32 { 2 }")
        .replace('\n', "\r\n");
    write_file(p, "a.rs", &text);
    assert!(!of(&["--base", "HEAD"]).contains("The code below"));
}

/// <tyr-item id="afa9bbe1-05be-4538-9dc6-a8d0f5f95c3d" type="integrationtest">
/// `report --base` always says in its verdict what changed outside of items: how many files with
/// items or events with the first three, also with `--summary`, or no such file in the project's
/// folder or under the paths given, where code there and a file beside the folder changed. The list names as many as `--limit`, else 50;
/// `--since` has the line, and nothing where none changed. The check and the exit status stay.
/// <tyr-link type="verifies" target="0cef1961-6854-454e-8f48-d0cd2c152c83"></tyr-link>
/// </tyr-item>
#[test]
fn report_counts_files_outside_of_items() {
    let d = tempfile::tempdir().unwrap();
    let (top, p) = (d.path(), &d.path().join("project"));
    std::fs::create_dir(p).unwrap();
    if !git(top, &["init", "-q"]) {
        return;
    }
    write_file(
        p,
        "tyr-model.yaml",
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems: [{name: req}]\n",
    );
    let item =
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\">\nStop.\n</tyr-item>\n";
    write_file(p, "r.md", item);
    write_file(top, "beside.c", "1\n");
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "base"]));
    let of = |args: &[&str]| {
        let r = tyr(p, &[&["report", "--strict"], args].concat());
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{args:?}");
        assert!(r.stdout.contains("**Check --strict:** ok"), "{}", r.stdout);
        r.stdout
    };
    write_file(top, "beside.c", "2\n");
    // Code without items or events is not told of, and the line says what was looked at.
    write_file(p, "code.c", "1\n");
    let none =
        "\n**Outside of items:** no file with items or events changed in the project's folder\n";
    assert!(of(&["--base", "HEAD"]).contains(none));
    assert!(!of(&["--since", "HEAD"]).contains("utside of items"));
    for n in 10..70 {
        let event = "<tyr-event target=\"T-1\" status=\"passed\"/>\n";
        write_file(p, &format!("{n}.c"), event);
    }
    let three = "60 files with items or events changed: `10.c`, `11.c`, `12.c` and 57 more\n";
    let verdict = format!("\n**Outside of items:** {three}");
    let line = format!("\nOutside of items, {three}");
    let out = of(&["--base", "HEAD"]);
    assert!(out.contains(&verdict), "{out}");
    let list = "\nOutside of items, 60 files with items or events changed:\n\n- `10.c`\n- `11.c`\n";
    assert!(out.contains(list), "{out}");
    assert!(out.contains("- `59.c`\n\nand 10 more\n"), "{out}");
    let out = of(&["--base", "HEAD", "--limit", "60"]);
    assert!(
        out.contains("- `69.c`\n") && !out.contains("\nand "),
        "{out}"
    );
    let out = of(&["--base", "HEAD", "--limit", "2"]);
    assert!(out.contains(&verdict), "{out}");
    assert!(
        out.contains("60 files with items or events changed: `10.c`, `11.c` and 58 more\n"),
        "{out}"
    );
    let out = of(&["--base", "HEAD", "--summary"]);
    assert!(out.contains(&verdict) && !out.contains("- `10.c`"), "{out}");
    assert!(of(&["--since", "HEAD"]).contains(&line));
    let out = of(&["--base", "HEAD", "r.md"]);
    assert!(
        out.contains(
            "**Outside of items:** no file with items or events changed under the paths given\n"
        ),
        "{out}"
    );
    // A change to what no item holds and no more: told, and still no changed item.
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "code"]));
    let out = of(&["--base", "HEAD~1", "--head", "HEAD"]);
    assert!(out.contains(&verdict), "{out}");
}

/// <tyr-item id="584217a9-df94-4d21-b058-60cc0aad88bb" type="integrationtest">
/// The baseline report lists every reviewed link in a folded table, of each reviewed type and
/// without a run, with the commit that recorded it and never a name, also with `--head REV`,
/// where it is what a checkout of REV gives; of a shallow clone and without version control it
/// says why the commit is not known. `--limit` cuts it, `--summary` and other sections leave it
/// out, a path narrows it, a change report refuses to list it so and a model without reviewed
/// links has none.
/// <tyr-link type="verifies" target="6ff295cc-f98c-4a5d-b021-414d23871023"></tyr-link>
/// </tyr-item>
#[test]
fn report_lists_every_reviewed_link() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path()).join("deep/project");
    std::fs::create_dir_all(p).unwrap();
    if !case_with_base(p, "report-change-all-reviewed") {
        return;
    }
    let named = [
        "-c",
        "user.name=Zoe Zebra",
        "commit",
        "-q",
        "--amend",
        "--no-edit",
        "--author=Zoe Zebra <zoe@zebra.example>",
    ];
    assert!(git(p, &named));
    let of = |dir: &std::path::Path, args: &[&str]| {
        let r = tyr(dir, &[&["report"], args].concat());
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{args:?}");
        let list = r.stdout.split_once("<details><summary>Reviewed links (");
        list.map(|(_, l)| l.split_once("</details>").unwrap().0.to_string())
    };
    let who = git_out(p, &["log", "-1", "--format=%h %as %an"]);
    let who = git_out(p, &["rev-parse", "HEAD"]).trim()[..8].to_string()
        + " "
        + who.split_once(' ').unwrap().1;
    let mut who = who.trim().splitn(3, ' ');
    let (hash, day, author) = (
        who.next().unwrap(),
        who.next().unwrap(),
        who.next().unwrap(),
    );
    let list = of(p, &[]).unwrap();
    let base = format!("{hash} of {day}, one of 4 links, with the item");
    assert!(list.starts_with("3)</summary>\n\n"), "{list}");
    assert!(list.contains("does not say who judged it"), "{list}");
    let rows = format!(
        "|---|---|---|---|\n\
         | R-1 | refines | N-1 | {base} |\n\
         | T-1 | verifies | R-1 | {base} |\n\
         | T-2 | verifies | R-2 | not known: it is not in the last commit yet |\n"
    );
    assert!(list.contains(&rows), "{list}");
    assert!(!list.contains(author), "{list}");
    let json = tyr(p, &["report", "--format", "json"]);
    assert!(!json.stdout.contains(author), "{}", json.stdout);

    // Cut, narrowed, left out.
    let cut = of(p, &["--limit", "1", "--section", "reviews"]).unwrap();
    assert!(
        cut.contains("| R-1 | refines |") && !cut.contains("| T-1 |"),
        "{cut}"
    );
    assert!(cut.contains("and 2 more"), "{cut}");
    assert!(!of(p, &["--summary"]).unwrap().contains("| R-1 |"));
    assert_eq!(of(p, &["--section", "open"]), None);
    assert!(of(p, &["moved.md"]).unwrap().starts_with("1)"));
    assert!(of(p, &["n.md"]).unwrap().contains("none"));
    assert_eq!(of(p, &["--base", "HEAD"]), None);

    // A version, as in a checkout of it.
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "head"]));
    let head = tyr(p, &["report", "--head", "HEAD~1"]).stdout;
    assert!(git(p, &["checkout", "-q", "HEAD~1"]));
    let there = tyr(p, &["report"]).stdout;
    assert_eq!(head, there);
    assert!(there.contains("Reviewed links (4)"), "{there}");
    assert!(git(p, &["checkout", "-q", "-"]));

    // Not known.
    let root = common::real_path(d.path());
    let url = format!("file://{}", p.display());
    let to = root.join("shallow");
    assert!(git(
        &root,
        &["clone", "-q", "--depth", "1", &url, to.to_str().unwrap()]
    ));
    let list = of(&to, &[]).unwrap();
    assert_eq!(list.matches("| not known: ").count(), 3, "{list}");
    std::fs::remove_dir_all(to.join(".git")).unwrap();
    replace(&to, "tyr-model.yaml", "vcs: git\n", "");
    let list = of(&to, &[]).unwrap();
    assert_eq!(
        list.matches("not known: no version control").count(),
        3,
        "{list}"
    );
    let model = read(&to, "tyr-model.yaml").replace(", review: true", "");
    write_file(&to, "tyr-model.yaml", &model);
    assert_eq!(of(&to, &[]), None);
}

/// <tyr-item id="b3a62339-67fd-4ce9-8ba8-a63bc59dd8a1" type="integrationtest" runs_on="linux, macos">
/// The report asks git as often for one reviewed link as for sixty, and with `--summary` less.
/// <tyr-link type="verifies" target="6ff295cc-f98c-4a5d-b021-414d23871023"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn report_reads_the_history_of_reviews_once() {
    let calls = |links: usize| {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let model = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\nlinks:\n  - {name: refines, from: req, to: req, review: true}\n";
        write_file(p, "tyr-model.yaml", model);
        let id = |n: usize| format!("{n:08}-1111-4111-8111-111111111111");
        let item = |n: usize, link: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n{link}Text {n}.\n</tyr-item>\n\n",
                id(n)
            )
        };
        let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(0));
        let all: String = (1..=links).map(|n| item(n, &link)).collect();
        write_file(p, "r.md", &(item(0, "") + &all));
        if !git(p, &["init", "-q"]) {
            eprintln!("git is not installed: skipped");
            return None;
        }
        assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
        assert_eq!(tyr(p, &["review", "."]).code, 0);
        assert!(git(p, &["commit", "-qam", "Second"]));
        let git = CountedGit::new();
        let (r, whole) = git.run(p, &["report"]);
        assert_eq!(
            r.stdout.matches("| refines | R-0 | ").count(),
            links,
            "{}",
            r.stdout
        );
        let (_, summary) = git.run(p, &["report", "--summary"]);
        Some((whole, summary))
    };
    let (Some(one), Some(sixty)) = (calls(1), calls(60)) else {
        return;
    };
    assert_eq!(one, sixty);
    assert!(one.1 < one.0, "{one:?}");
}

/// <tyr-item id="58152696-3a17-4dda-94d4-1e8afb5dabf2" type="integrationtest">
/// `report --field` gives the fields named as columns beside the items missing a link, the known
/// gaps and the items of a run, in the order asked, and an empty cell where there is no value; a
/// value with `|`, HTML or a line break stays in its cell. `type` is a field too, a name that is
/// none is refused with those there are, `--limit` cuts the table and says so, and without
/// `--field` no list is a table.
/// <tyr-link type="verifies" target="5bd670ae-401e-4c56-a4f0-e562c56bd61c"></tyr-link>
/// </tyr-item>
#[test]
fn report_gives_chosen_fields_beside_each_gap() {
    let d = tempfile::tempdir().unwrap();
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/report-fields");
    copy_dir(&case, d.path());
    let p = d.path();
    replace(
        p,
        "r.md",
        " safety=\"B | C\">",
        ">\n<tyr-field name=\"safety\">B | <b>C</b>\nD</tyr-field>",
    );
    let run = |more: &[&str]| {
        let r = tyr(p, &[&["report", "--events", "run.log"], more].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    let md = run(&["--field", "safety", "--field", "type"]);
    for part in [
        concat!(
            "**Missing (3):**\n\n| Item | safety | type |\n|---|---|---|\n",
            "| **R-2** Not verified. | B \\| &lt;b&gt;C&lt;/b&gt; D | req |\n",
            "| **R-3** Not verified, without a class. |  | req |\n",
            "| **R-4** Not verified, and listed. | D | req |\n\n",
            "**1 known gap:** The tests follow.\n\n| Item | safety | type |\n",
        ),
        "| **product:R-2** Not, and with the key of an item here. | F | prd |\n",
        "| **PL-1** Of a type without the field. |  | plan |\n",
        concat!(
            "without `incoming verifies from test`:** The tests follow.\n\n",
            "| Item | safety | type |\n|---|---|---|\n| **R-4** Not verified, and listed. | D | req |\n",
        ),
        "| Item | safety | type | Status | Targets |\n|---|---|---|---|---|\n| **R-2** Not verified. | B \\| &lt;b&gt;C&lt;/b&gt; D | req | no link |  |\n",
        "| **product:P-1** Verified here. | E | prd | pass | T-1 pass |\n",
    ] {
        assert!(md.contains(part), "{part}\n{md}");
    }
    let cut = run(&["--field", "safety", "--limit", "1"]);
    let rest = " | B \\| &lt;b&gt;C&lt;/b&gt; D |\n\n… and 2 more: the full report has them all.\n\n**1 known";
    assert!(cut.contains(rest), "{cut}");
    let plain = run(&[]);
    assert!(
        plain.contains(
            "**Missing (3):** R-2, R-3, R-4\n\n**1 known gap:** The tests follow.\\\nR-4\n"
        )
    );
    assert!(plain.contains(
        "| Item | Status | Targets |\n|---|---|---|\n| **R-2** Not verified. | no link |  |\n"
    ));
    assert!(!plain.contains("safety"), "{plain}");
    let r = tyr(p, &["report", "--field", "safty"]);
    assert_eq!((r.code, r.stdout.as_str()), (2, ""));
    assert!(
        r.stderr
            .contains("no field 'safty'; fields: key, obsolete, safety, type"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="84b6f177-a073-4c5d-891a-e31ea63290d5" type="integrationtest">
/// A report's verdict says `none` of a link through which a run judges no item, where the project
/// that holds the items is not there, with the warning that says why.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_without_the_project_of_its_items() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-external-unavailable");
    common::copy_dir(&case, p);
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(
        p.join("tyr-model.yaml"),
        model.replace("to: [req, 'lib:need']", "to: 'lib:need'"),
    )
    .unwrap();
    let log = std::fs::read_to_string(p.join("run.log")).unwrap();
    let log: Vec<&str> = log.lines().filter(|l| !l.contains("00a\"")).collect();
    std::fs::write(p.join("run.log"), log.join("\n")).unwrap();
    let items = std::fs::read_to_string(p.join("r.md")).unwrap();
    let t2 = items
        .find("<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000b")
        .unwrap();
    std::fs::write(p.join("r.md"), &items[t2..]).unwrap();
    let r = tyr(p, &["report", "--events", "run.log"]);
    assert!(
        r.stdout.contains("1 pass; through verifies: none"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("external-unavailable"), "{}", r.stdout);
}

/// <tyr-item id="c3a4b42f-0493-41d9-93e8-900847ccf348" type="integrationtest">
/// `report --events --field` takes a field that only the project whose items the run judges has,
/// with its values beside those items; without the run, or with sections that leave it out, it is
/// refused, as a misspelt one always is, with the nearest field. While that project is not there
/// a note says that the field is not known.
/// <tyr-link type="verifies" target="5bd670ae-401e-4c56-a4f0-e562c56bd61c"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_of_the_project_a_run_judges() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/report-fields");
    common::copy_dir(&case, p);
    let product = p.join("product");
    for name in ["tyr-model.yaml", "p.md"] {
        let text = std::fs::read_to_string(product.join(name)).unwrap();
        std::fs::write(product.join(name), text.replace("safety", "asil")).unwrap();
    }
    let run = |more: &[&str]| tyr(p, &[&["report"], more].concat());
    let r = run(&[
        "--events", "run.log", "--field", "asil", "--field", "safety",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let row = "| **product:P-1** Verified here. | E |  | pass |";
    let head = "| Item | asil | safety | Status |";
    assert!(r.stdout.contains(head), "{}", r.stdout);
    assert!(r.stdout.contains(row), "{}", r.stdout);
    for (args, said) in [
        (
            &["--field", "asil"][..],
            "the model has no field 'asil'; fields: ",
        ),
        (
            &[
                "--events",
                "run.log",
                "--section",
                "items",
                "--field",
                "asil",
            ],
            "the model has no field 'asil'; fields: ",
        ),
        (
            &["--events", "run.log", "--field", "asli"],
            "the model has no field 'asli', nor has that of another project listed; fields: asil, key, obsolete, safety, type; did you mean 'asil'?",
        ),
        (&["--field", "safty"], "; did you mean 'safety'?"),
    ] {
        let r = run(args);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        assert!(r.stderr.contains(said), "{args:?}: {}", r.stderr);
    }
    std::fs::remove_dir_all(&product).unwrap();
    let r = run(&["--events", "run.log", "--field", "asil"]);
    let note = "whether 'asil' is a field is not known, and its column is empty: no project read has it, and project 'product' is not available";
    assert!(
        r.code == 0 && r.stdout.contains(note),
        "{}{}",
        r.stderr,
        r.stdout
    );
    assert_eq!(run(&["--field", "asil"]).code, 2);
}

/// <tyr-item id="7be5a0c4-0d5d-4f43-8a4e-1c9d3a6f2b57" type="integrationtest">
/// A baseline of a model that judges events says that none were given, in Markdown and JSON, with
/// `--summary` and for a part of the project too. It does not where files were given, also without
/// any event in them, in a change report, and where the model's events have no outcome.
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn a_baseline_without_results_says_so() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path()).join("p");
    common::copy_dir(
        &crate::docs::repo().join("validation/cases/report-no-events"),
        p,
    );
    let model = read(p, "tyr-model.yaml");
    write_file(p, "tyr-model.yaml", &format!("vcs: git\n{model}"));
    write_file(p, "empty.log", "");
    let told = |args: &[&str]| {
        let md = tyr(p, &[&["report"][..], args].concat());
        let json = tyr(p, &[&["report", "--format", "json"][..], args].concat());
        assert_eq!((md.code, json.code), (0, 0), "{}{}", md.stderr, json.stderr);
        let v: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        let said = md.stdout.contains(" · **Events:** none given\n");
        assert_eq!(v["verdict"]["events_not_given"] == true, said, "{args:?}");
        said
    };
    assert!(told(&[]) && told(&["--summary"]) && told(&["r.md"]));
    assert!(!told(&["--events", "empty.log"]));
    if git(p, &["init", "-q"]) {
        assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "base"]));
        assert!(!told(&["--base", "HEAD"]));
    }
    let no_outcome: String = (model.lines())
        .filter(|l| !l.contains("outcome:"))
        .map(|l| format!("{l}\n"))
        .collect();
    write_file(p, "tyr-model.yaml", &no_outcome);
    assert!(!told(&[]));
}

/// <tyr-item id="3f6d2b90-8c1e-4a57-9e02-71b5c0d4a611" type="integrationtest">
/// A report calls its project clean beside files that aren't added and hold no item, such as
/// notes or an older report; not with a requirement in such a file, also once it is added, in an
/// ignored folder that the model reads or in the file's new name.
/// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
/// </tyr-item>
#[test]
fn a_report_is_clean_beside_files_not_added() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        return;
    }
    let item = |n: u32| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000{n}\" type=\"req\">\nStop.\n</tyr-item>\n"
        )
    };
    write_file(
        p,
        "tyr-model.yaml",
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems: [{name: req}]\n",
    );
    write_file(p, "r.md", &item(1));
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "base"]));
    let of = || {
        let r = tyr(p, &["report"]);
        assert_eq!((r.code, r.stderr.as_str()), (0, ""));
        r.stdout
    };
    let clean = |out: &str| {
        (
            out.contains("(clean)"),
            out.contains("(uncommitted changes)"),
        )
    };
    let first = of();
    assert_eq!(clean(&first), (true, false), "{first}");
    write_file(p, "notes.txt", "Ask.\n");
    write_file(p, "report.md", &first);
    assert_eq!(of(), first);
    write_file(p, "new.md", &item(2));
    assert_eq!(clean(&of()), (false, true));
    assert!(git(p, &["add", "new.md"]));
    assert_eq!(clean(&of()), (false, true));
    assert!(git(p, &["rm", "-qf", "--cached", "new.md"]));
    write_file(p, ".git/info/exclude", "new.md\n");
    assert_eq!(clean(&of()), (false, true));
    std::fs::remove_file(p.join("new.md")).unwrap();
    assert_eq!(of(), first);
    std::fs::rename(p.join("r.md"), p.join("s.md")).unwrap();
    assert_eq!(clean(&of()), (false, true));
}
