//! The version of another project that a model names (ADR 0058).

use super::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const B: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const T: &str = "bbbbbbbb-0000-4000-8000-000000000001";
const U: &str = "bbbbbbbb-0000-4000-8000-000000000002";

fn need(id: &str, key: &str, text: &str) -> String {
    format!("<tyr-item id=\"{id}\" type=\"need\" key=\"{key}\">\n{text}\n</tyr-item>\n\n")
}

fn lib_model(levels: &str) -> String {
    format!(
        "id: x/lib\nvcs: git\nfield_types:\n  - {{name: level, type: enum, values: [{levels}]}}\n\
         files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: need\n    fields:\n      \
         - {{name: key, type: string, unique: true}}\n"
    )
}

/// The model of `app`, which needs `version` of the library and takes its `level`.
fn app_model(version: &str) -> String {
    format!(
        "id: x/app\nvcs: git\nexternals:\n  \
         - {{id: x/lib, path: ../lib{version}, uses: {{field_types: [level]}}}}\n\
         files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: test\n    fields:\n      \
         - {{name: key, type: string, unique: true}}\n      \
         - {{name: level, type: level}}\nlinks:\n  \
         - {{name: verifies, from: test, to: 'x/lib:need', review: true}}\n"
    )
}

/// `lib` with `v1.0` (N-1 and N-2) and `v2.0` (N-1 reworded, N-2 gone, a level more), its
/// `v2.0` out; `app` in a repository of its own, reviewed and committed against `v1.0`
/// with `version` in its model; `None` without git.
fn two(version: &str) -> Option<(tempfile::TempDir, PathBuf, PathBuf)> {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let (lib, app) = (top.join("lib"), top.join("app"));
    write_file(&lib, "tyr-model.yaml", &lib_model("low, high"));
    let one = need(A, "N-1", "Stop in 5 s.") + &need(B, "N-2", "Beep.");
    write_file(&lib, "n.md", &one);
    let release = |name: &str| {
        git(&lib, &["add", "-A"])
            && git(&lib, &["commit", "-qm", name])
            && git(&lib, &["tag", name])
    };
    if !(git(&lib, &["init", "-q"]) && release("v1.0")) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    write_file(&app, "tyr-model.yaml", &app_model(version));
    let test = |id: &str, key: &str, to: &str| {
        format!(
            "<tyr-item id=\"{id}\" type=\"test\" key=\"{key}\" level=\"low\">\nTry.\n\
             <tyr-link type=\"verifies\" target=\"{to}\" project=\"x/lib\"/>\n</tyr-item>\n\n"
        )
    };
    write_file(&app, "t.md", &(test(T, "T-1", A) + &test(U, "T-2", B)));
    let r = tyr(&app, &["review", "."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(&app, &["init", "-q"]) && git(&app, &["add", "-A"]));
    assert!(git(&app, &["commit", "-qm", "base"]));
    write_file(&lib, "tyr-model.yaml", &lib_model("low, high, top"));
    write_file(&lib, "n.md", &need(A, "N-1", "Stop in 3 s."));
    assert!(release("v2.0"));
    Some((d, lib, app))
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.extend(["--format", "json"]);
    let r = tyr(dir, &all);
    assert!(r.stderr.is_empty(), "{}", r.stderr);
    r.json()
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c04" type="integrationtest">
/// With a newer copy than the version named, `check` warns once, says to get that version at
/// the links judged against the copy and gives no command that would confirm or remove them;
/// `--require-externals` fails; `projects`, a report's manifest and `model` show the version.
/// With the version out nothing is said, and without `version` nothing ever is.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// <tyr-link type="verifies" target="dc40fe3d-50aa-4978-bd26-0b6c7328ad53"></tyr-link>
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// </tyr-item>
#[test]
fn a_copy_of_another_version_is_said() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let r = tyr(&app, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let codes = ["external-version-differs", "suspect-link", "dangling-link"];
    let line = |code: &str| {
        let all: Vec<&str> = (r
            .stdout
            .lines()
            .filter(|l| l.contains(&format!("[{code}]"))))
        .collect();
        assert_eq!(all.len(), 1, "{code}: {}", r.stdout);
        all[0].to_string()
    };
    assert!(line(codes[0]).contains("the copy here is not version v1.0"));
    for code in &codes[1..] {
        let l = line(code);
        assert!(l.ends_with("(see `external-version-differs`)"), "{l}");
        assert!(!l.contains("`tyr"), "{l}");
    }
    let j = json(&app, &["check", "--require-externals"]);
    let first = (j["diagnostics"].as_array().unwrap().iter())
        .find(|d| d["code"] == codes[0])
        .unwrap();
    assert_eq!(first["severity"], "error");

    let projects = tyr(&app, &["projects"]).stdout;
    assert!(
        projects.contains("wants v1.0, which this copy is not"),
        "{projects}"
    );
    let j = json(&app, &["projects"]);
    assert_eq!(j["projects"][1]["wants"]["copy"], "differs", "{j}");
    let stamp = tyr(&app, &["report"]).stdout;
    assert!(
        stamp.contains("not version v1.0, which the model names"),
        "{stamp}"
    );
    let model = tyr(&app, &["model"]).stdout;
    assert!(model.contains("at version v1.0"), "{model}");

    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    let r = tyr(&app, &["check", "--strict", "--require-externals"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(tyr(&app, &["projects"]).stdout.contains("  wants v1.0\n"));

    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    write_file(&app, "tyr-model.yaml", &app_model(""));
    let r = tyr(&app, &["check"]);
    assert!(!r.stdout.contains("version"), "{}", r.stdout);
    assert!(r.stdout.contains("Is that copy up to date"), "{}", r.stdout);
    let j = json(&app, &["projects"]);
    assert_eq!(j["projects"][1]["wants"], Value::Null);
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c10" type="integrationtest">
/// A later commit of a project with the items and model of the version named, or that version
/// with changes not committed, is not called the version in a report's manifest, on the line of
/// the version now in a report on a change, in a stamp and in `projects`: these name the
/// version and its commit beside the copy's. With the version out they call it that, also beside
/// a file that isn't added and holds no tag.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// </tyr-item>
#[test]
fn a_later_commit_is_not_called_the_version() {
    let Some((_d, lib, app)) = two(", version: v2.0") else {
        return;
    };
    let named = git_out(&lib, &["rev-parse", "v2.0"]);
    let looks = |when: &str, exact: bool| {
        let same = format!(
            "with the items and model of version v2.0 ({})",
            &named[..12]
        );
        for args in [
            &["report"][..],
            &["report", "--base", "HEAD"],
            &["check", "--stamp"],
        ] {
            let out = tyr(&app, args).stdout;
            assert_eq!(!out.contains(&same), exact, "{when} {args:?}: {out}");
            // The base names it by its commit, and is it.
            if args.contains(&"--base") {
                continue;
            }
            let version = out.contains(", version v2.0");
            assert_eq!(version, exact, "{when} {args:?}: {out}");
        }
        let out = tyr(&app, &["projects"]).stdout;
        let other = out.contains("wants v2.0, whose items this copy has");
        assert_eq!(!other, exact, "{when}: {out}");
        assert!(out.contains("wants v2.0"), "{when}: {out}");
    };
    looks("at the version", true);
    write_file(&lib, "f.c", "int limit = 5;\n");
    // Not added and without a tag, it is none of the project's files.
    looks("with a file of somebody's", true);
    assert!(git(&lib, &["add", "-A"]));
    looks("with a change", false);
    assert!(git(&lib, &["commit", "-qm", "code"]));
    looks("a commit later", false);
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c05" type="integrationtest">
/// A project in another repository moved from the version the base names to the one named
/// now: `report --base`, `diff --base`, `diff -c` and `impact --base` compare those two, the
/// definitions taken from it too, and the report names both.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_is_judged_against_the_versions_named() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    write_file(&app, "tyr-model.yaml", &app_model(", version: v2.0"));
    let commits = ["v1.0", "v2.0"].map(|t| git_out(&lib, &["rev-parse", t]));
    let looks = |when: &str, revs: &[&str]| {
        let run = |op: &str| json(&app, &[&[op], revs].concat());
        let r = run("report");
        for (side, n) in [("base", 0), ("head", 1)] {
            let e = &r[side]["externals"][0];
            assert_eq!(e["commit"], *commits[n], "{when} {side}: {e}");
            let want = json!({"name": (["v1.0", "v2.0"][n]), "commit": commits[n], "copy": "same"});
            assert_eq!(e["version"], want, "{when} {side}");
        }
        assert_eq!(
            r["inputs"][0]["changed"]["rows"].as_array().unwrap().len(),
            2,
            "{when}"
        );
        assert!(
            r["verdict"]["change"].get("inputs_unknown").is_none(),
            "{when}"
        );
        let introduced = r["findings"]["introduced"].to_string();
        assert!(introduced.contains("dangling-link") && introduced.contains("suspect-link"));
        let model = r["model_changes"].to_string() + &r["model"].to_string();
        assert!(model.contains("top"), "{when}: the level taken: {model}");
        for op in ["impact", "diff"] {
            let j = run(op).to_string();
            assert!(j.contains("N-1") && j.contains("N-2"), "{when} {op}: {j}");
            assert!(!j.contains("another repository"), "{when} {op}: {j}");
        }
        assert!(run("impact").to_string().contains("T-1"), "{when}");
    };
    looks("the working tree", &["--base", "HEAD"]);
    assert!(git(&app, &["commit", "-qam", "bump"]));
    // Read there, whatever is out now.
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    looks("two commits", &["--base", "HEAD~1", "--head", "HEAD"]);
    let j = json(&app, &["diff", "-c", "HEAD"]).to_string();
    assert!(j.contains("N-1") && j.contains("N-2"), "{j}");

    let md = tyr(&app, &["report", "--base", "HEAD~1", "--head", "HEAD"]).stdout;
    let short = |c: &str| c[..12].to_string();
    let line = format!(
        "**`x/lib`**: `{}` (version v1.0) → `{}` (version v2.0)",
        short(&commits[0]),
        short(&commits[1])
    );
    assert!(md.contains(&line), "{line}\n{md}");
}

/// <tyr-item id="e81b6f3c-4d90-4c27-b5fa-0a9e7d2c6148" type="integrationtest">
/// A query that finds nothing where a project is not compared is said to find nothing in the
/// versions compared, beside the line that names the project; with all compared, in either
/// version.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_that_finds_nothing_says_where_it_looked() {
    for (version, says) in [
        ("", "The query finds no item in the versions compared\n"),
        (
            ", version: v1.0",
            "The query finds no item in either version\n",
        ),
    ] {
        let Some((_d, _lib, app)) = two(version) else {
            return;
        };
        let r = tyr(&app, &["diff", "--base", "HEAD", "-q", "key == \"N-9\""]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(r.stdout.contains(says), "{}", r.stdout);
        let away = r.stdout.contains("x/lib is not compared");
        assert_eq!(away, version.is_empty(), "{}", r.stdout);
    }
}

/// <tyr-item id="5f0c2d8e-9b17-4a63-8de4-71c3a6b0f925" type="integrationtest">
/// While the model names another version of a project than the last commit does, not committed,
/// `impact` and `diff` without versions, and `diff` limited by a query, compare the project
/// between the two as `--base HEAD` does, also back to the older one or to none. Once that is
/// committed, or where only something else of the model changed, nothing of it is listed.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn a_version_named_and_not_committed_is_compared() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let query = ["diff", "-q", "key.startsWith(\"N-\")"];
    let ops = [&["impact"][..], &["diff"], &query];
    let looks = |when: &str, moved: bool| {
        for op in ops {
            let plain = tyr(&app, op);
            let based = tyr(&app, &[op, &["--base", "HEAD"]].concat());
            assert_eq!(plain.stdout, based.stdout, "{when} {op:?}");
            for key in ["N-1", "N-2"] {
                let has = plain.stdout.contains(key);
                assert_eq!(has, moved, "{when} {op:?}: {}", plain.stdout);
            }
        }
    };
    // Another change of the model, with the version named out.
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    let same = app_model(", version: v1.0").replace("review: true", "review: true, label: ok");
    write_file(&app, "tyr-model.yaml", &same);
    looks("another change", false);
    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    for to in [", version: v2.0", ""] {
        write_file(&app, "tyr-model.yaml", &app_model(to));
        looks(to, true);
    }
    write_file(&app, "tyr-model.yaml", &app_model(", version: v2.0"));
    let nothing = tyr(&app, &["impact"]).stdout;
    assert!(!nothing.contains("No item changed"), "{nothing}");
    assert!(git(&app, &["commit", "-qam", "bump"]));
    looks("committed", false);
    // And back.
    write_file(&app, "tyr-model.yaml", &app_model(", version: v1.0"));
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    looks("back", true);
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c06" type="integrationtest">
/// Where the base names no version, or one the copy does not have, the library stays "not
/// known" with the reason, in the report, `diff` and `impact`.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn a_base_without_a_known_version_is_not_known() {
    for (version, why) in [
        ("", "lets later changes be compared here"),
        (", version: v0.9", "the copy here has no version v0.9"),
        (
            ", version: main",
            "'main', which the model there names as its version, can move",
        ),
    ] {
        let Some((_d, _lib, app)) = two(version) else {
            return;
        };
        write_file(&app, "tyr-model.yaml", &app_model(", version: v2.0"));
        let r = json(&app, &["report", "--base", "HEAD"]);
        let unknown = &r["verdict"]["change"]["inputs_unknown"];
        assert_eq!(*unknown, json!(["x/lib"]), "{r}");
        assert_eq!(r["base"]["externals"][0]["commit"], Value::Null);
        if !version.is_empty() {
            assert!(r["notes"].to_string().contains(why), "{}", r["notes"]);
        }
        for op in ["diff", "impact"] {
            let j = json(&app, &[op, "--base", "HEAD"]);
            assert!(j["notes"].to_string().contains(why), "{op}: {}", j["notes"]);
        }
    }
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0a" type="integrationtest">
/// With an older copy than the version named, a value that only the newer one allows, a
/// reference and a key that only it has say to get that version first, in the place of advice
/// that would change this project.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn what_an_older_copy_lacks_is_not_put_down_to_this_project() {
    let Some((_d, lib, app)) = two(", version: v2.0") else {
        return;
    };
    let new = "aaaaaaaa-0000-4000-8000-000000000003";
    let n = lib.join("n.md");
    let text = std::fs::read_to_string(&n).unwrap() + &need(new, "N-3", "Light.");
    std::fs::write(&n, text).unwrap();
    assert!(git(&lib, &["commit", "-qam", "three"]) && git(&lib, &["tag", "-f", "v2.0"]));
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    let t = read(&app, "t.md").replacen("level=\"low\"", "level=\"top\"", 1);
    write_file(&app, "t.md", &t);
    write_file(
        &app,
        "doc.md",
        &format!(
            "# Doc\n\nSee <tyr-ref target=\"{new}\" project=\"x/lib\">N-3</tyr-ref>.\n\n\
             <tyr-list>\n<tyr-query q=\"key == 'N-3'\" project=\"x/lib\">\n</tyr-query>\n</tyr-list>\n"
        ),
    );
    let r = tyr(&app, &["check"]);
    for code in ["invalid-field-value", "dangling-ref", "unknown-key"] {
        let l = (r.stdout.lines().find(|l| l.contains(&format!("[{code}]"))))
            .unwrap_or_else(|| panic!("{code}: {}", r.stdout));
        assert!(l.ends_with("(see `external-version-differs`)"), "{l}");
        assert!(!l.contains("`tyr "), "{l}");
    }
    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    let r = tyr(&app, &["check"]);
    for code in [
        "invalid-field-value",
        "dangling-ref",
        "unknown-key",
        "external-version",
    ] {
        assert!(!r.stdout.contains(code), "{code}: {}", r.stdout);
    }
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0d" type="integrationtest">
/// While the copy is another version, `check --fix` leaves a reference's and a list's text as
/// written, since it may be the version's, also the text of a list that finds nothing in the
/// copy, and an unreviewed link is not to be confirmed. With the version there, both are written.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn text_of_another_version_is_not_written() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let doc = format!(
        "# Doc\n\nSee <tyr-ref target=\"{A}\" project=\"x/lib\" show=\"title\">Old</tyr-ref>.\n\n\
         <tyr-list>\n<tyr-query q=\"type == 'need'\" project=\"x/lib\">\n- Old\n</tyr-query>\n</tyr-list>\n\n\
         <tyr-list>\n<tyr-query q=\"title == 'Beep.'\" project=\"x/lib\">\n- Old\n</tyr-query>\n</tyr-list>\n"
    );
    write_file(&app, "doc.md", &doc);
    let t = read(&app, "t.md");
    let at = t.find(" reviewed=\"").expect("a reviewed link");
    let end = at + 11 + t[at + 11..].find('"').unwrap() + 1;
    write_file(&app, "t.md", &format!("{}{}", &t[..at], &t[end..]));
    let r = tyr(&app, &["check"]);
    for code in ["unreviewed-link", "stale-ref", "stale-query"] {
        let l = (r.stdout.lines().find(|l| l.contains(&format!("[{code}]"))))
            .unwrap_or_else(|| panic!("{code}: {}", r.stdout));
        assert!(l.ends_with("(see `external-version-differs`)"), "{l}");
        assert!(!l.contains("`tyr "), "{l}");
    }
    let stale = r.stdout.lines().filter(|l| l.contains("[stale-query]"));
    let stale: Vec<&str> = stale.collect();
    assert_eq!(stale.len(), 2, "{}", r.stdout);
    let wait = "(see `external-version-differs`)";
    assert!(stale.iter().all(|l| l.ends_with(wait)), "{stale:?}");
    tyr(&app, &["check", "--fix"]);
    assert_eq!(read(&app, "doc.md"), doc);
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    tyr(&app, &["check", "--fix"]);
    let now = read(&app, "doc.md");
    assert!(
        now.contains("Stop in 5 s.") && now.matches("Beep.").count() == 3 && !now.contains("Old"),
        "{now}"
    );
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0e" type="integrationtest">
/// What an old commit was made against: the version its model names, also where the other
/// project is a further work tree of the same repository, whose history has that commit; and
/// the commit a submodule is recorded at before the version named, also of a project in a
/// directory of the submodule.
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn what_stands_for_an_old_commit() {
    let Some((d, lib, _app)) = two(", version: v1.0") else {
        return;
    };
    let top = common::real_path(d.path());
    // One repository, a work tree of it beside it at v1.0.
    write_file(
        &lib,
        "app/tyr-model.yaml",
        &app_model(", version: v1.0").replace("../lib", "../../old"),
    );
    assert!(git(&lib, &["add", "-A"]) && git(&lib, &["commit", "-qm", "app"]));
    let old = top.join("old");
    assert!(git(
        &lib,
        &["worktree", "add", "-q", old.to_str().unwrap(), "v1.0"]
    ));
    let one = git_out(&lib, &["rev-parse", "v1.0"]);
    let app = lib.join("app");
    for base in ["HEAD".to_string(), git_out(&lib, &["rev-parse", "HEAD"])] {
        let r = json(&app, &["report", "--base", &base]);
        assert_eq!(r["base"]["externals"][0]["commit"], *one, "{base}");
        for op in ["impact", "diff"] {
            let j = json(&app, &[op, "--base", &base]).to_string();
            assert!(!j.contains("N-1"), "{base} {op}: {j}");
        }
    }

    // A submodule recorded at v2.0 with the project in a directory of it, named at v1.0.
    let whole = top.join("whole");
    let sub = whole.join("ext");
    write_file(&sub, "proj/tyr-model.yaml", &lib_model("low, high"));
    write_file(&sub, "proj/n.md", &need(A, "N-1", "One."));
    let save = |name: &str| {
        git(&sub, &["add", "-A"])
            && git(&sub, &["commit", "-qm", name])
            && git(&sub, &["tag", name])
    };
    assert!(git(&sub, &["init", "-q"]) && save("v1.0"));
    write_file(&sub, "proj/n.md", &need(A, "N-1", "Two."));
    assert!(save("v2.0"));
    let model = app_model(", version: v1.0").replace("../lib", "ext/proj");
    write_file(&whole, "tyr-model.yaml", &model);
    assert!(git(&whole, &["init", "-q"]) && git(&whole, &["add", "-A"]));
    assert!(git(&whole, &["commit", "-qm", "base"]));
    let r = json(&whole, &["report", "--base", "HEAD"]);
    let e = &r["base"]["externals"][0];
    assert_eq!(e["commit"], *git_out(&sub, &["rev-parse", "v2.0"]), "{e}");
    assert_eq!(e["version"]["copy"], "differs", "{e}");
}

/// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0f" type="integrationtest">
/// A definition taken through a second project from a submodule is read at the commit the
/// submodule was recorded at, whichever of the two projects is opened.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn a_definition_taken_through_a_second_project() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let platform = top.join("libs/platform");
    let ext = platform.join("ext");
    let save =
        |dir: &Path, name: &str| git(dir, &["add", "-A"]) && git(dir, &["commit", "-qm", name]);
    write_file(&ext, "tyr-model.yaml", &lib_model("low"));
    if !(git(&ext, &["init", "-q"]) && save(&ext, "one") && git(&ext, &["tag", "v1.0"])) {
        eprintln!("git is not installed: skipped");
        return;
    }
    write_file(&ext, "tyr-model.yaml", &lib_model("low, two"));
    assert!(save(&ext, "two"));
    let takes = |id: &str, from: &str| {
        format!(
            "id: {id}\nvcs: git\nexternals:\n  - {{{from}, uses: {{field_types: [level]}}}}\n\
             items:\n  - name: test\n    fields: [{{name: level, type: level}}]\n"
        )
    };
    write_file(
        &platform,
        "tyr-model.yaml",
        &takes("x/platform", "id: x/lib, path: ext, version: v1.0"),
    );
    let app = top.join("app");
    write_file(
        &app,
        "tyr-model.yaml",
        &takes("x/app", "id: x/platform, path: ../libs/platform"),
    );
    assert!(git(&top, &["init", "-q"]) && save(&top, "base"));
    write_file(&ext, "tyr-model.yaml", &lib_model("low, two, top"));
    for dir in [&platform, &app] {
        let j = json(dir, &["diff", "--base", "HEAD"])["model"].to_string();
        assert!(
            j.contains("two") && j.contains("top"),
            "{}: {j}",
            dir.display()
        );
        assert!(!j.contains("[\\\"low\\\"]"), "{}: {j}", dir.display());
    }
}

/// <tyr-item id="571f9f33-6ab6-47e6-a1e9-de8bec3c910f" type="integrationtest">
/// While the copy of another project is not the version the model names, `review --list` says
/// at each link into it to get that version first, puts it in no group and gives no command
/// that confirms or removes it, also after `tyr review` alone; with the version out it lists
/// nothing, and without `version` it gives the commands.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn the_list_to_review_waits_for_the_version() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let first = "first get the version of project 'x/lib' that this model names (see `external-version-differs`)";
    // A small change alone, which a group would hold, and an item that is obsolete there.
    let n = need(A, "N-1b", "Stop in 5 s.")
        + &need(B, "N-2", "Beep twice.").replace(" type=", " obsolete=\"true\" type=");
    write_file(&lib, "n.md", &n);
    for args in [&["review"][..], &["review", "--list"]] {
        let r = tyr(&app, args);
        assert!(!r.stderr.contains("tyr review"), "{}", r.stderr);
        assert!(!r.stdout.contains("`tyr review"), "{}", r.stdout);
        assert!(!r.stdout.contains("tyr unlink"), "{}", r.stdout);
        assert_eq!(r.stdout.matches(first).count(), 2, "{}", r.stdout);
    }
    let j = json(&app, &["review", "--list"]);
    assert_eq!(j["links"][0]["first"], first, "{j}");
    assert_eq!(j["skipped"][0]["first"], first, "{j}");
    assert!(j["groups"].as_array().is_none_or(|g| g.is_empty()), "{j}");

    write_file(&app, "tyr-model.yaml", &app_model(""));
    let r = tyr(&app, &["review"]);
    assert!(r.stdout.contains("`tyr review --group"), "{}", r.stdout);
    assert!(r.stdout.contains("tyr unlink"), "{}", r.stdout);
    assert!(!r.stdout.contains(first), "{}", r.stdout);
    write_file(&app, "tyr-model.yaml", &app_model(", version: v1.0"));
    assert!(git(&lib, &["checkout", "-qf", "v1.0"]));
    let r = tyr(&app, &["review", "--list"]);
    assert_eq!(r.stdout, "nothing to review\n");
}

/// <tyr-item id="5b0d3c1f-7a42-4e0b-8c96-1f2e9a6d4b83" type="integrationtest">
/// While the copy of another project is not the version the model names, or this is not known,
/// `coverage` says so below each rule that counts by it and in its last line, and `--strict`
/// fails, also with a missing link beside it, which is told too; `info` and `report` say it. Of a
/// rule it takes no part in nothing is said, nor with the version out or none named, where a full
/// coverage passes.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_says_that_the_copy_is_another_version() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let with = |version: &str, rules: &str| {
        let m = app_model(version)
            .replace(", uses: {field_types: [level]}", "")
            .replace("{name: level, type: level}", "{name: level, type: string}")
            .replace("review: true}", &format!("review: true{rules}}}"));
        write_file(&app, "tyr-model.yaml", &m);
    };
    let last = |args: &[&str]| {
        let r = tyr(&app, args);
        (r.code, r.stdout.lines().last().unwrap().to_string())
    };
    let strict = ["coverage", "--strict"];
    let says = "the copy of x/lib here is not version v1.0, which the model names";
    let covered = "covered: 1 rule, every item has its links";
    // Both tests link to N-1, which either version has.
    let t = std::fs::read_to_string(app.join("t.md")).unwrap();
    write_file(&app, "t.md", &t.replace(B, A));
    for rules in [", require_outgoing: true", ", require_incoming: true"] {
        with(", version: v1.0", rules);
        assert_eq!(last(&strict), (1, format!("failed: {says} (`tyr check`)")));
        let text = tyr(&app, &["coverage"]).stdout;
        assert!(text.contains(&format!("\n    {says}\n")), "{text}");
        assert_eq!(
            last(&["coverage"]),
            (0, format!("{covered}; {says} (`tyr check`)"))
        );
        let j = json(&app, &["coverage"]);
        let of = json!([{"project": "x/lib", "version": "v1.0", "copy": "differs"}]);
        assert_eq!(j["rules"][0]["other_version"], of);
        assert_eq!(j["doubts"]["other_version"], of);
        assert!(tyr(&app, &["info"]).stdout.contains(says));
        let report = tyr(&app, &["report"]).stdout;
        assert_eq!(report.matches(says).count(), 2, "{report}");
        // No version named, or the version out.
        with("", rules);
        assert_eq!(last(&strict), (0, covered.to_string()));
        with(", version: v2.0", rules);
        assert_eq!(last(&strict), (0, covered.to_string()));
    }
    // Two reasons at once, and one more that is not known to be the version.
    with(", version: v1.0", ", require_incoming: true");
    write_file(&app, "t.md", "None yet.\n");
    let gap = "gaps: 1 rule, 0 met; 1 missing link";
    assert_eq!(last(&strict), (1, format!("{gap}; {says} (`tyr check`)")));
    write_file(&app, "t.md", &t.replace(B, A));
    assert!(git(&lib, &["branch", "next"]));
    with(", version: next", ", require_incoming: true");
    let unknown = "the copy of x/lib here is not compared with version next, which the model names";
    assert_eq!(
        last(&strict),
        (1, format!("failed: {unknown} (`tyr check`)"))
    );
    // A rule of this project's own items, linked here and there: the copy decides nothing.
    let m = app_model(", version: v1.0")
        .replace(", uses: {field_types: [level]}", "")
        .replace("{name: level, type: level}", "{name: level, type: string}")
        .replace(
            "to: 'x/lib:need', review: true}",
            "to: [test, 'x/lib:need'], require_outgoing: true}",
        );
    write_file(&app, "tyr-model.yaml", &m);
    let own = |to: &str| format!("<tyr-link type=\"verifies\" target=\"{to}\"/>\n</tyr-item>");
    let mut both = t.replace(B, A).replacen("</tyr-item>", &own(U), 1);
    let at = both.rfind("</tyr-item>").unwrap();
    both.replace_range(at.., &own(T));
    write_file(&app, "t.md", &both);
    assert_eq!(last(&strict), (0, covered.to_string()));
    // One item whose only link leads into the copy is enough.
    write_file(&app, "t.md", &both.replacen(&own(U), "</tyr-item>", 1));
    assert_eq!(last(&strict), (1, format!("failed: {says} (`tyr check`)")));
}

/// <tyr-item id="d1a7e6f4-52c8-4b39-a0fd-6c3b8e915d27" type="integrationtest">
/// `tyr review` writes no review of a text from a copy that is another version than the model
/// names: with a path such links are listed as not reviewed and the others are marked, with the
/// item it is refused; `--to` marks the one link and says against which copy. With the version
/// out, or none named, all are marked and nothing is said.
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn no_link_is_reviewed_against_another_version() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    let says = "the copy of x/lib here is not version v1.0, which the model names";
    let m = app_model(", version: v1.0").replace("to: 'x/lib:need'", "to: [test, 'x/lib:need']");
    write_file(&app, "tyr-model.yaml", &m);
    let t = std::fs::read_to_string(app.join("t.md")).unwrap();
    // T-1 is suspect by the copy; T-2 links to T-1.
    let own = format!("target=\"{B}\" project=\"x/lib\"");
    assert!(t.contains(&own), "{t}");
    let t: String = (t.lines())
        .map(|l| match l.contains(&own) {
            true => format!("<tyr-link type=\"verifies\" target=\"{T}\"/>\n"),
            false => format!("{l}\n"),
        })
        .collect();
    write_file(&app, "t.md", &t);
    let read = || std::fs::read_to_string(app.join("t.md")).unwrap();
    for named in [&["T-1"][..], &["T-1", "T-2"]] {
        let r = tyr(&app, &[&["review"][..], named].concat());
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains(says), "{}", r.stderr);
        assert!(!r.stderr.contains("`tyr review"), "{}", r.stderr);
        assert_eq!(read(), t);
    }
    let r = tyr(&app, &["review", "."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let first = "(first get the version of project 'x/lib' that this model names (see `external-version-differs`))";
    assert!(r.stdout.contains("not reviewed: "), "{}", r.stdout);
    assert!(
        r.stdout.contains(&format!("{says} {first}")),
        "{}",
        r.stdout
    );
    let end = "reviewed 1 link; 1 not reviewed\n";
    assert!(r.stdout.ends_with(end), "{}", r.stdout);
    let line = |s: &str| s.lines().find(|l| l.contains(A)).unwrap().to_string();
    assert_eq!(line(&read()), line(&t));

    let r = tyr(&app, &["review", "T-1", "--to", "x/lib:N-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("(was suspect: text) what changed: `tyr diff x/lib:N-1 --base ")
            && r.stdout.contains(&format!("`; {says}")),
        "{}",
        r.stdout
    );
    assert_ne!(line(&read()), line(&t));

    // The version named, or none.
    for (out, version) in [("v1.0", ", version: v1.0"), ("v2.0", "")] {
        assert!(git(&lib, &["checkout", "-q", out]));
        write_file(
            &app,
            "tyr-model.yaml",
            &m.replace(", version: v1.0", version),
        );
        let bare: String = (t.lines())
            .map(|l| match l.split_once(" reviewed=\"") {
                Some((a, b)) => format!("{a}{}\n", b.split_once('"').unwrap().1),
                None => format!("{l}\n"),
            })
            .collect();
        write_file(&app, "t.md", &bare);
        let r = tyr(&app, &["review", "T-1"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(!r.stdout.contains("the copy of"), "{}", r.stdout);
        assert_ne!(line(&read()), line(&bare));
    }
}

/// <tyr-item id="7a4535c7-a40a-45de-9b2f-51364e76f599" type="integrationtest">
/// A table with a column that the copy of the other project lacks says to get the version that
/// the model names first, which may have it, and `--fix` leaves its rows; with that version out
/// the column is right.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
/// </tyr-item>
#[test]
fn a_column_waits_for_the_version() {
    let Some((_d, lib, app)) = two(", version: v1.0") else {
        return;
    };
    // `v1.0` has the field, the copy out has not.
    let with = lib_model("low, high") + "      - {name: market, type: string}\n";
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    write_file(&lib, "tyr-model.yaml", &with);
    assert!(git(&lib, &["commit", "-qam", "market"]) && git(&lib, &["tag", "-f", "v1.0"]));
    let table = "<tyr-table columns=\"key, market\">\n<tyr-query project=\"x/lib\" q='type == \"need\"'/>\n</tyr-table>\n";
    write_file(&app, "table.md", table);
    assert_eq!(tyr(&app, &["check", "--fix"]).code, 0);
    let read = || std::fs::read_to_string(app.join("table.md")).unwrap();
    let written = read();
    assert!(written.contains("| Market |"), "{written}");

    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    let r = tyr(&app, &["check", "--fix"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let says = "column 'market', which is no field of x/lib; first get the version of it that this model names";
    assert!(r.stdout.contains(says), "{}", r.stdout);
    assert_eq!(read(), written);
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    assert!(!tyr(&app, &["check"]).stdout.contains("table.md"));
}
