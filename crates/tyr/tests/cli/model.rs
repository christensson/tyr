//! `tyr init`, `tyr model` (also changing it) and `tyr schema`.

use super::*;

/// <tyr-item id="97f005a1-42fd-49e8-8e7f-9932b6c493d0" type="integrationtest">
/// `init --index PATH` writes the index and, where PATH holds no model, the starter model
/// first, naming both; where it holds one, only the index. A path out, an existing index
/// without `--force`, a model beside it and a directory inside a project are refused,
/// and so is `init` beside an index.
/// <tyr-link type="verifies" target="ddc4291b-c8b2-4549-9795-4196bfefebf2"></tyr-link>
/// </tyr-item>
#[test]
fn init_writes_an_index() {
    let d = example();
    let top = d.top();
    let r = tyr(top, &["init", "--index", "docs/reqs", "--id", "acme/docs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(
        top,
        &[
            "init",
            "--index",
            "docs/reqs",
            "--force",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["path"], Value::Null, "the model exists now: {j}");
    std::fs::remove_file(top.join("tyr-index.yaml")).unwrap();
    std::fs::remove_dir_all(top.join("docs")).unwrap();
    let j = tyr(
        top,
        &[
            "init",
            "--index",
            "docs/reqs",
            "--id",
            "acme/docs",
            "--format",
            "json",
        ],
    )
    .json();
    let model = top.join("docs").join("reqs").join("tyr-model.yaml");
    assert_eq!(j["path"], model.display().to_string());
    assert_eq!(j["index"], top.join("tyr-index.yaml").display().to_string());
    std::fs::remove_file(top.join("tyr-index.yaml")).unwrap();
    std::fs::remove_dir_all(top.join("docs")).unwrap();
    let r = tyr(top, &["init", "--index", "docs/reqs", "--id", "acme/docs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.lines().next().unwrap(),
        format!(
            "created docs/reqs/tyr-model.yaml and tyr-index.yaml in {}",
            top.display()
        )
    );
    assert!(read(top, "docs/reqs/tyr-model.yaml").contains("\nid: acme/docs\n"));
    assert!(read(top, "tyr-index.yaml").ends_with("projects:\n  - docs/reqs\n"));
    let r = tyr(top, &["info", "--format", "json"]);
    assert_eq!(r.json()["project"]["id"], "acme/docs", "{}", r.stdout);
    // A project that exists: only the index, in JSON too.
    let r = tyr(top, &["init", "--index", "brake"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("tyr-index.yaml already exists, so nothing was written: edit it to open another project from here\nhint: `tyr init --index brake --force` starts over, losing it"),
        "{}",
        r.stderr
    );
    let r = tyr(top, &["init", "--index", "brake", "--force"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.lines().next().unwrap(),
        format!(
            "created tyr-index.yaml in {}: it opens the project in brake",
            top.display()
        )
    );
    let r = tyr(
        top,
        &["init", "--index", "brake", "--force", "--format", "json"],
    );
    let j = r.json();
    assert!(j.get("path").is_none(), "{j}");
    assert_eq!(j["opens"], "brake");
    assert_eq!(j["index"], top.join("tyr-index.yaml").display().to_string());
    let r = tyr(top, &["check"]);
    assert_eq!(r.stdout, tyr(d.path(), &["check"]).stdout);
    for (args, why) in [
        (
            &["init", "--index", "../x"][..],
            "not a path below the index",
        ),
        (
            &["init"][..],
            "holds tyr-index.yaml, which opens the project in brake",
        ),
        (
            &["init", "--force"][..],
            "start a project in another directory with `tyr -C PATH init`",
        ),
    ] {
        let r = tyr(top, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
    }
    let r = tyr(d.path(), &["init", "--index", "src"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("already holds tyr-model.yaml"),
        "{}",
        r.stderr
    );
    // Inside a project an index would hide it from the directories under it.
    let r = tyr(
        &d.path().join("requirements"),
        &["init", "--index", "sub/p"],
    );
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("is inside the project at"),
        "{}",
        r.stderr
    );
    assert!(!d.path().join("requirements/tyr-index.yaml").exists());
}

/// <tyr-item id="65b21a2d-7089-427c-8601-056e46ff6b26" type="integrationtest">
/// `init` writes a model; commands without a model fail clearly.
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// </tyr-item>
#[test]
fn init_and_empty_project() {
    let d = tempfile::tempdir().unwrap();
    let r = tyr(d.path(), &["init"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(d.path().join("tyr-model.yaml").is_file());
    assert_eq!(tyr(d.path(), &["init"]).code, 2);
    let r = tyr(d.path(), &["check"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("ok: 0 items"));
    let r = tyr(
        d.path(),
        &[
            "create",
            "sys_req",
            "reqs/system.md",
            "--title",
            "First",
            "-f",
            "key=REQ-SYS-1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(tyr(d.path(), &["check"]).code, 0);
}

/// <tyr-item id="e09b9780-c085-4073-bae1-7d2aa5f5f511" type="integrationtest">
/// `model` describes the model; a bad model is reported.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn model_command_and_bad_model() {
    let d = example();
    let j = tyr(d.path(), &["model", "--format", "json"]).json();
    assert_eq!(j["items"][1]["fields"][0]["regex"], "SW-[A-Z]+-\\d+");
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: a\n    files: [nope]\n",
    )
    .unwrap();
    let r = tyr(d.path(), &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("unknown file type 'nope'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="715761f6-10a7-4125-9cf6-803f95f56035" type="integrationtest">
/// `model` lists the coverage rules as sentences, required or wanted, in text and JSON;
/// `coverage` and `info` say each rule as that sentence, and a rule over no items as none
/// written yet, not as 100 %.
/// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_rules_in_words() {
    let d = example();
    let s = tyr(d.path(), &["model"]).stdout;
    assert!(
        s.contains(concat!(
            "coverage rules:\n",
            "  Every tyr/brake-customer-reqs:customer_req needs a satisfies link from sys_req ",
            "(required)\n",
            "  Every sw_req needs a refines link to sys_req (required)\n",
            "  Every sw_req and every sys_req needs a verifies link from test (required)\n",
        )),
        "{s}"
    );
    let j = tyr(d.path(), &["model", "--format", "json"]).json();
    assert_eq!(
        j["coverage_rules"][2],
        json!({
            "sentence": "Every sw_req and every sys_req needs a verifies link from test",
            "link": "verifies",
            "direction": "incoming",
            "severity": "error",
            "item_types": ["sw_req", "sys_req"],
            "other_types": ["test"],
        })
    );
    // The same sentence in coverage's JSON, beside the rule as before.
    let c = tyr(d.path(), &["coverage", "--format", "json"]).json();
    assert_eq!(
        c["rules"][2]["sentence"],
        j["coverage_rules"][2]["sentence"]
    );
    assert_eq!(c["rules"][2]["rule"], "sw_req|sys_req ← verifies from test");

    // A rule over no items yet.
    let e = tempfile::tempdir().unwrap();
    assert_eq!(tyr(e.path(), &["init"]).code, 0);
    let line = "  Every sw_req needs a verifies link from test: none written yet\n";
    let r = tyr(e.path(), &["coverage"]);
    assert!(r.stdout.starts_with(line), "{}", r.stdout);
    assert!(tyr(e.path(), &["info"]).stdout.contains(line));
    // Limited to paths: none in scope.
    std::fs::create_dir(e.path().join("reqs")).unwrap();
    let r = tyr(e.path(), &["coverage", "reqs"]);
    assert!(
        r.stdout
            .contains("  Every sw_req needs a verifies link from test: none in scope\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="f68c267d-ee70-4829-90a7-51388cd06d9b" type="integrationtest">
/// `tyr schema` prints every operation with its kind and JSON Schemas, and the API version.
/// <tyr-link type="verifies" target="89ca6405-c79f-4dd0-8696-cd188ba604cf"></tyr-link>
/// </tyr-item>
#[test]
fn schema_command() {
    let d = example();
    let r = tyr(d.path(), &["schema"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["api_version"], 1);
    let ops = j["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 31);
    for o in ops {
        assert_eq!(o["args"]["type"], "object", "{o}");
        assert_eq!(o["result"]["type"], "object", "{o}");
        assert!(["read", "write", "destructive"].contains(&o["kind"].as_str().unwrap()));
    }
    let j = tyr(d.path(), &["schema", "list"]).json();
    assert_eq!(j["operations"].as_array().unwrap().len(), 1);
    assert!(j["operations"][0]["args"]["properties"]["full"].is_object());
    let r = tyr(d.path(), &["schema", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown operation"), "{}", r.stderr);
}

/// <tyr-item id="7a1c4e8f-2b6d-4c9a-b3e5-8d0f1a6c2e47" type="integrationtest">
/// `tyr model --replace … --with …` changes the model when the result is valid, `--check`
/// validates without writing, `--raw` prints the file as written, and `--from -` applies
/// several replacements in order, all or nothing.
/// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
/// </tyr-item>
#[test]
fn change_the_model_on_the_command_line() {
    let d = example();
    let p = d.path();
    let before = read(p, "tyr-model.yaml");
    assert_eq!(tyr(p, &["model", "--raw"]).stdout, before);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: note\n",
            "--with",
            "  - name: memo\n    files: [markdown]\n  - name: note\n",
            "--check",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("valid, not written"), "{}", r.stdout);
    assert_eq!(read(p, "tyr-model.yaml"), before);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: note\n",
            "--with",
            "  - name: memo\n    files: [markdown]\n  - name: note\n",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("  - name: memo\n"));
    // A written model sends the user to check the items against it.
    assert!(r.stdout.contains("`tyr check --summary`"), "{}", r.stdout);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: memo\n    files: [markdown]\n",
            "--with",
            "  - name: memo\n    files: [nope]\n",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("unknown file type 'nope'"),
        "{}",
        r.stderr
    );
    assert_eq!(tyr(p, &["check"]).code, 0);

    // Several replacements from standard input, all or nothing; a failing one is named.
    let now = read(p, "tyr-model.yaml");
    let edits = r#"[{"replace": "  - name: memo\n", "with": "  - name: memo2\n"},
                    {"replace": "no such text", "with": "x"}]"#;
    let r = tyr_stdin(p, &["model", "--from", "-"], edits);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(r.stderr.contains("`edits` entry 2 of 2"), "{}", r.stderr);
    assert_eq!(read(p, "tyr-model.yaml"), now);
    let edits = r#"[{"replace": "  - name: memo\n", "with": "  - name: memo2\n"},
                    {"replace": "  - name: memo2\n", "with": "  - name: memo3\n"}]"#;
    let r = tyr_stdin(p, &["model", "--from", "-"], edits);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("  - name: memo3\n"));
}

/// <tyr-item id="072241b0-d8c1-4707-836f-4daff7056de5" type="integrationtest">
/// `tyr model` lists the autolinks; `tyr model --replace` refuses a rule that does not
/// compile, naming the rule, and writes nothing.
/// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_in_the_model_command() {
    let d = example();
    let p = d.path();
    let rule = "autolinks:\n  - {name: tracker, match: 'BUG-(\\d+)', url: 'https://issues.example.com/browse/BUG-$1'}\nlinks:\n";
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "\nlinks:\n",
            "--with",
            &format!("\n{rule}"),
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains(
            "autolinks:\n  tracker  BUG-(\\d+) → https://issues.example.com/browse/BUG-$1\n"
        ),
        "{}",
        r.stdout
    );
    let before = read(p, "tyr-model.yaml");
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "BUG-$1'}",
            "--with",
            "BUG-$1'}\n  - {name: wiki, match: 'W(', url: 'https://wiki.example.com/$1'}",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr
            .contains("autolinks 'wiki': match: 'W(' is not a valid regular expression"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "tyr-model.yaml"), before);
}

/// <tyr-item id="68a81fb9-ce1c-4f59-8e88-a87d71ea8992" type="integrationtest">
/// `init --index PATH` waits for a writer of the project in PATH, whether that directory is
/// there or not, and at its limit writes nothing, in PATH or here; a PATH that is a link back to
/// this directory does not make it wait for itself. It waits for a writer of this directory
/// too, and a writer in PATH does not.
/// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
/// </tyr-item>
#[test]
fn init_with_an_index_locks_both_projects() {
    let d = tempfile::tempdir().unwrap();
    let top = &common::real_path(d.path());
    let wait = [("TYR_LOCK_WAIT", "0.2")];
    let args = ["init", "--index", "reqs", "--id", "acme/docs"];
    let sub = top.join("reqs");
    for there in [false, true] {
        if there {
            std::fs::create_dir(&sub).unwrap();
        }
        let held = tyr_core::lock::WriteLock::acquire(&sub).unwrap();
        let r = tyr_env(top, &args, &wait);
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(
            r.stderr.contains("held this project's write lock"),
            "{}",
            r.stderr
        );
        assert!(!top.join("tyr-index.yaml").exists());
        assert!(!sub.join("tyr-model.yaml").exists());
        drop(held);
    }
    // This directory's lock is held too; a writer in the project below needs only its own.
    let held = tyr_core::lock::WriteLock::acquire(top).unwrap();
    let r = tyr_env(top, &args, &wait);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(!sub.join("tyr-model.yaml").exists());
    let r = tyr_env(&sub, &["init", "--id", "acme/docs"], &wait);
    assert_eq!(r.code, 0, "{}", r.stderr);
    std::fs::remove_file(sub.join("tyr-model.yaml")).unwrap();
    drop(held);
    let r = tyr_env(top, &args, &wait);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(sub.join("tyr-model.yaml").is_file() && top.join("tyr-index.yaml").is_file());

    // An index that is there opens another project: that one's writers do not matter here.
    let held = tyr_core::lock::WriteLock::acquire(&sub).unwrap();
    let other = ["init", "--index", "other", "--id", "acme/other", "--force"];
    let r = tyr_env(top, &other, &wait);
    assert_eq!(r.code, 0, "{}", r.stderr);
    drop(held);

    #[cfg(unix)]
    {
        let back = top.join("back");
        std::fs::create_dir(&back).unwrap();
        std::os::unix::fs::symlink(".", back.join("here")).unwrap();
        let r = tyr_env(&back, &["init", "--index", "here"], &wait);
        assert!(!r.stderr.contains("held"), "{}", r.stderr);
    }
}
