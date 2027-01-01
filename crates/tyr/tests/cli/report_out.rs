//! `--out FILE`: a report written to a file, and what it must never do to another file.

use super::*;

/// `tyr report ARGS --out FILE` in `dir`.
fn write(dir: &std::path::Path, args: &[&str], file: &str) -> Run {
    tyr(dir, &[&["report"], args, &["--out", file]].concat())
}

/// <tyr-item id="9ec1f42c-3ae2-4620-9413-a704e7cc8fbf" type="integrationtest">
/// `tyr report --out FILE` writes the bytes that the same command prints, for a baseline, one
/// since a version, with a run's events, with one section, short, and a change, each as Markdown,
/// as HTML and as JSON, also with an escape character in a title; it prints the file and the verdict,
/// exits 0 though the check fails, and replaces each of its reports, also by one of another mode;
/// the folder is made.
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn the_file_is_what_is_printed() {
    let d = example();
    let p = d.path();
    // An error, and a title that a terminal would take a colour from.
    change(
        p,
        "requirements/system/brake.md",
        "asil=\"D\"",
        "asil=\"Z\"",
    );
    change(
        p,
        "requirements/system/brake.md",
        "### Brake on",
        "### \u{1b}[31mBrake\u{1b}[0m\u{7f} on",
    );
    std::fs::write(
        p.join("run.log"),
        "<tyr-event target=\"SW-BRK-1\" status=\"passed\"/>\n",
    )
    .unwrap();
    let mut modes: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--strict", "--summary"],
        vec!["--limit", "1"],
        vec!["--events", "run.log"],
    ];
    for section in ["verdict", "items", "trace", "open", "reviews"] {
        modes.push(vec!["--section", section]);
    }
    if git(p, &["--version"]) {
        let model = read(p, "tyr-model.yaml") + "vcs: git\n";
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(p.join(".gitignore"), "out/\n").unwrap();
        assert!(git(p, &["init", "-q"]));
        assert!(git(p, &["add", "-A"]));
        assert!(git(p, &["commit", "-q", "-m", "First"]));
        change(
            p,
            "requirements/system/brake.md",
            "drivers expect",
            "people expect",
        );
        change(p, "src/lib.rs", "//", "// Changed.\n//");
        modes.push(vec!["--since", "HEAD"]);
        modes.push(vec!["--since", "HEAD", "--section", "since"]);
        modes.push(vec!["--base", "HEAD"]);
        modes.push(vec!["--base", "HEAD", "--summary"]);
        for section in [
            "verdict", "changed", "impact", "findings", "gaps", "reviews", "model", "inputs",
        ] {
            modes.push(vec!["--base", "HEAD", "--section", section]);
        }
    }
    for args in &modes {
        for (format, file) in [
            ("text", "out/new/r.md"),
            ("html", "out/new/r.html"),
            ("json", "out/new/r.json"),
        ] {
            let printed = tyr(p, &[&["report", "--format", format], &args[..]].concat());
            assert_eq!(printed.code, 0, "{args:?}: {}", printed.stderr);
            // Twice: what each mode writes is known as a report of tyr's.
            for _ in 0..2 {
                let r = write(p, args, file);
                assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
                let (first, verdict) = r.stdout.split_once('\n').unwrap();
                assert_eq!(first, format!("written: {file}"));
                let text = read(p, file);
                assert!(text == printed.stdout, "{args:?} {format}");
                assert!(!text.contains(['\u{1b}', '\r', '\u{7f}']), "{args:?}");
                let whole = args.iter().all(|a| *a != "--section") || args.contains(&"verdict");
                assert_eq!(
                    verdict.starts_with("failed: "),
                    whole,
                    "{args:?}: {verdict}"
                );
                if format == "text" {
                    assert!(text.ends_with(verdict), "{verdict}");
                }
            }
        }
    }
    let left = files_under(&p.join("out"));
    assert_eq!(left.len(), 3, "{:?}", left.keys());
    // `>` makes the file first: an empty one is no one's.
    std::fs::write(p.join("out/empty.md"), "").unwrap();
    assert_eq!(write(p, &[], "out/empty.md").code, 0);
}

/// <tyr-item id="d7c22342-04dd-4355-97b0-ac175b7faeb2" type="integrationtest">
/// `tyr report --out` and `tyr self-test --out` replace no file that is not an earlier report:
/// a requirements document, the model, a source file, a run's results, a note that quotes a
/// report, a report that somebody wrote in or below, and an item below a pasted one stay byte
/// for byte, by any spelling of the path, with exit status 2, no verdict and a message that
/// names the file and the way out; and so do a folder and, on Unix, a requirements document
/// behind a symbolic link, a read-only report and a device.
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn no_other_file_is_replaced() {
    let d = example();
    let p = d.path();
    let report = tyr(p, &["report"]).stdout;
    let inside = report.replacen("\n**Check", "\nApproved by me.\n\n**Check", 1);
    assert_ne!(inside, report);
    std::fs::write(p.join("inside.md"), inside).unwrap();
    std::fs::write(p.join("below.md"), format!("{report}\nok: 3 points.\n")).unwrap();
    let page = tyr(p, &["report", "--format", "html"]).stdout;
    let inside = page.replacen("</header>", "<p>Approved by me.</p></header>", 1);
    assert_ne!(inside, page);
    std::fs::write(p.join("inside.html"), inside).unwrap();
    std::fs::write(p.join("style.html"), page.replacen("#1d4ed8", "#1d4ed9", 1)).unwrap();
    std::fs::write(p.join("index.html"), "<!DOCTYPE html>\n<p>Mine.</p>\n").unwrap();
    std::fs::write(p.join("run.json"), "{\"events\": []}\n").unwrap();
    std::fs::write(p.join("note.md"), format!("# Review\n\n{report}")).unwrap();
    let pasted = format!(
        "{report}\n```xml tyr\n<tyr-item id=\"{}\" type=\"note\">\n</tyr-item>\n```\n",
        used_id('a', 1)
    );
    std::fs::write(p.join("pasted.md"), pasted).unwrap();
    std::fs::create_dir(p.join("folder.md")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        symlink("requirements/system/brake.md", p.join("link.md")).unwrap();
        std::fs::write(p.join("kept.md"), &report).unwrap();
        let only_read = std::fs::Permissions::from_mode(0o444);
        std::fs::set_permissions(p.join("kept.md"), only_read).unwrap();
    }
    let before = files_under(p);
    let absolute = path(p, "requirements/system/brake.md");
    let absolute = absolute.to_string_lossy();
    let not_one = "exists and is no report of tyr: nothing was written";
    let mut files = vec![
        ("requirements/system/brake.md", not_one),
        ("requirements/../requirements/system/brake.md", not_one),
        (&*absolute, not_one),
        ("note.md", not_one),
        ("pasted.md", not_one),
        ("run.json", not_one),
        ("inside.md", not_one),
        ("below.md", not_one),
        ("inside.html", not_one),
        ("style.html", not_one),
        ("index.html", not_one),
        ("folder.md", "is a folder: name the file"),
    ];
    if cfg!(unix) {
        files.push(("link.md", not_one));
        files.push(("kept.md", "is read-only"));
    }
    for (file, why) in files {
        // A folder is the self-test's to write its two files into.
        let commands: &[&str] = match file {
            "folder.md" => &["report"],
            _ => &["report", "self-test"],
        };
        for command in commands {
            let r = tyr(p, &[command, "--out", file]);
            assert_eq!(r.code, 2, "{command} {file}: {}", r.stdout);
            assert_eq!(r.stdout, "", "{command} {file}");
            assert!(
                r.stderr.contains(&format!("'{file}' {why}")),
                "{}",
                r.stderr
            );
        }
    }
    for (file, why) in [
        ("tyr-model.yaml", not_one),
        ("src/lib.rs", not_one),
        #[cfg(unix)]
        ("/dev/null", "is not an ordinary file"),
    ] {
        let r = write(p, &["--format", "text"], file);
        assert_eq!((r.code, &*r.stdout), (2, ""), "{file}");
        assert!(r.stderr.contains(why), "{}", r.stderr);
    }
    assert!(files_under(p) == before);
}

/// <tyr-item id="0ca54d13-3c60-4dc1-be09-7ecbc5854817" type="integrationtest">
/// A report that cannot be written ends with exit status 2 and without the verdict, nothing left
/// beside it: where a file stands for its folder, and on Unix in a folder without the right to
/// write, where the older report stays byte for byte.
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn a_failed_write_keeps_the_older_report() {
    let d = example();
    let p = d.path();
    std::fs::write(p.join("file"), "mine\n").unwrap();
    let before = files_under(p);
    let r = write(p, &[], "file/r.md");
    assert_eq!((r.code, &*r.stdout), (2, ""), "{}", r.stderr);
    assert!(files_under(p) == before);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let out = p.join("out");
        assert_eq!(write(p, &["--summary"], "out/r.md").code, 0);
        let older = files_under(p);
        let mode = |m| std::fs::set_permissions(&out, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        // Root may write anywhere.
        let root = std::fs::write(out.join("probe"), "").is_ok();
        let r = write(p, &[], "out/r.md");
        mode(0o755);
        if root {
            eprintln!("run as root: skipped");
            return;
        }
        assert_eq!((r.code, &*r.stdout), (2, ""), "{}", r.stderr);
        assert!(r.stderr.contains("r.md"), "{}", r.stderr);
        assert!(files_under(p) == older);
    }
}

/// <tyr-item id="dd969b75-1763-414a-9dbf-05194f76d235" type="integrationtest">
/// Reports written into the project, as Markdown, HTML and JSON, that quote tags of items, references
/// and events, in a code block that changed, in one that did not and in a code span, add no item
/// and no finding: `tyr check --strict`, `tyr list` and `tyr events` of the report say the same
/// as before it was there, and it is an earlier report to the next run. The report shows each
/// quoted line.
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn a_written_report_holds_no_tag() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let doc = "requirements/system/brake.md";
    let block = concat!(
        "\n\n```text\n<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"note\">\nOne.\n</tyr-item>\n",
        "<tyr-event target=\"SW-BRK-1\" status=\"passed\"/>\n```\n\n",
        "Same:\n\n```text\n<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"note\">\n```\n\n",
        "```text\nThree.\n</tyr-item>\n```\n\nAs `<tyr-ref target=\"x\">` says.\n"
    );
    let at = "presses the brake pedal.";
    change(p, doc, at, &format!("{at}{block}"));
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    change(p, doc, "One.", "Two.");
    change(p, doc, "Three.", "Four.");
    change(p, doc, "As `", "Now as `");
    let seen = || {
        let check = tyr(p, &["check", "--strict", "--unscanned", "--format", "json"]);
        let mut said: Value = serde_json::from_str(&check.stdout).unwrap();
        // The report is one more file that the scan looks into.
        said.as_object_mut().unwrap().remove("files_scanned");
        (
            check.code,
            said,
            tyr(p, &["list", "--format", "json"]).stdout,
        )
    };
    let before = seen();
    for args in [&["--base", "HEAD"][..], &["--since", "HEAD"], &[]] {
        for file in ["report.md", "report.html", "report.json"] {
            for _ in 0..2 {
                let r = write(p, args, file);
                assert_eq!(r.code, 0, "{}", r.stderr);
            }
            let text = read(p, file);
            let held = text.contains("<tyr-") || text.contains("</tyr-");
            assert!(!held, "{args:?} {file}");
            let now = seen();
            assert!(now == before, "{args:?} {file}: {now:?}\n{before:?}");
            let events = tyr(p, &["events", file, "--format", "json"]).json();
            assert_eq!(events["types"], json!([]), "{events}");
            if args.contains(&"--base") && file == "report.md" {
                let text = read(p, file);
                for line in [
                    "> <pre lang=\"diff\">\n",
                    ">  &lt;tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"note\"&gt;\n",
                    "> -One.\n> +Two.\n",
                    "> -Three.\n> +Four.\n>  &lt;/tyr-item&gt;\n> </pre>\n",
                    ">  &lt;tyr-event target=\"SW-BRK-1\" status=\"passed\"/&gt;\n",
                    "> <pre lang=\"text\">\n> &lt;tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"note\"&gt;\n> </pre>\n",
                ] {
                    assert!(text.contains(line), "{line} in\n{text}");
                }
            }
            if file.ends_with(".json") {
                let v: Value = serde_json::from_str(&read(p, file)).unwrap();
                assert_eq!(
                    v,
                    tyr(p, &[&["report", "--format", "json"], args].concat()).json()
                );
            }
        }
    }
}

/// <tyr-item id="34cb5068-9dcd-4fa8-84ac-cdbe53da24fd" type="integrationtest">
/// A relative `--out` is taken from the folder tyr was started in, with `-C` from that one, and
/// with `--project` still from there, never from the other project's; a run whose file's ending
/// says no format or contradicts the one given writes nothing.
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn where_the_file_goes() {
    let d = example();
    let p = d.path();
    let top = p.parent().unwrap().to_path_buf();
    assert_eq!(write(&p.join("src"), &[], "a.md").code, 0);
    assert!(p.join("src").join("a.md").is_file());
    let r = tyr(&top, &["-C", "brake", "report", "--out", "b.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(p.join("b.md").is_file() && !top.join("b.md").exists());
    let id = "tyr/brake-customer-reqs";
    let r = tyr(p, &["report", "--project", id, "--out", "c.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(p.join("c.md").is_file());
    assert!(!top.join("brake-customer-reqs").join("c.md").exists());
    let before = files_under(&top);
    for args in [
        ["--format=text", "--out=e.html"],
        ["--out", "e"],
        ["--format=json", "--out=e.md"],
    ] {
        for command in ["report", "self-test"] {
            // Any other path is a folder to the self-test.
            if command == "report" || args[1] != "e" {
                let r = tyr(p, &[command, args[0], args[1]]);
                assert_eq!((r.code, &*r.stdout), (2, ""), "{command} {args:?}");
            }
        }
    }
    assert!(files_under(&top) == before);
}

/// <tyr-item id="7d76f08e-b6b6-4aeb-9b8b-ab46be6ef5b7" type="integrationtest">
/// `--format html` with any command but `report` and `self-test`, and a page with `--diff-marks markdown`, asked for
/// by `--format` or by the ending, are refused with what to do, and nothing is written; a page
/// into a folder of `tyr self-test` too.
/// <tyr-link type="verifies" target="db5fa453-0ba2-42d9-b555-293c1b36104e"></tyr-link>
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn only_a_report_is_a_page() {
    let d = example();
    let p = d.path();
    let before = files_under(p);
    for args in [
        &["check"][..],
        &["check", "--fix"],
        &["init", "--force"],
        &["show", "SW-BRK-1"],
        &["set", "SW-BRK-1", "status=draft"],
        &["delete", "SW-BRK-1"],
        &["events", "test-results/run.log"],
        &["schema"],
        &["mcp"],
    ] {
        let r = tyr(p, &[args, &["--format", "html"]].concat());
        assert_eq!((r.code, &*r.stdout), (2, ""), "{args:?}");
        let said = "only `tyr report` and `tyr self-test` write HTML: leave out --format";
        assert!(r.stderr.contains(said), "{args:?}: {}", r.stderr);
    }
    let marks = ["report", "--diff-marks", "markdown"];
    for (args, why) in [
        (
            [&marks[..], &["--format", "html"]].concat(),
            "--diff-marks markdown is for",
        ),
        (
            [&marks[..], &["--out", "r.HTM"]].concat(),
            "--diff-marks markdown is for",
        ),
        (
            vec!["self-test", "--format", "html", "--out", "reports"],
            "'reports' is a folder to `tyr self-test`",
        ),
    ] {
        let r = tyr(p, &args);
        assert_eq!((r.code, &*r.stdout), (2, ""), "{args:?}");
        assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
    }
    assert!(files_under(p) == before);
}

/// <tyr-item id="34b5a4f8-515f-407a-8617-c748e2a40d0d" type="integrationtest">
/// A report names its project in JSON, in the first row of the manifest and in the page's title: by
/// the model's name, without one by its id, and without either not at all.
/// <tyr-link type="verifies" target="68c2ce33-0819-44d2-a9bc-a4ff0ed4cd3a"></tyr-link>
/// </tyr-item>
#[test]
fn a_report_names_its_project() {
    let d = example();
    let p = d.path();
    let report = |format: &str| tyr(p, &["report", "--section", "items", "--format", format]);
    let shown = |name: Option<&str>| {
        let json = report("json").json();
        assert_eq!(json["project"].as_str(), name);
        let (md, html) = (report("text").stdout, report("html").stdout);
        let row = name.map_or(String::new(), |n| format!("| project | {n} |\n"));
        let first = format!("|---|---|\n{row}| tyr | ");
        assert!(md.contains(&first), "{md}");
        let title = match name {
            Some(n) => format!("{n}: baseline report"),
            None => "tyr report: baseline".to_string(),
        };
        assert!(html.contains(&format!("<title>{title}</title>")), "{html}");
        assert!(html.contains(&format!("<h1>{title}</h1>")));
        let fact = name.map_or(String::new(), |n| format!("<dt>project</dt><dd>{n}</dd>\n"));
        assert!(html.contains(&format!("<dl>\n{fact}<dt>tyr</dt>")));
    };
    shown(Some("Brake controller"));
    change(p, "tyr-model.yaml", "name: Brake controller\n", "");
    shown(Some("tyr/brake-example"));
    let model = "files:\n  - {name: markdown}\nitems:\n  - name: note\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    shown(None);
}
