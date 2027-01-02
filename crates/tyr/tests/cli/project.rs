//! Which project a command opens and which of its paths it looks at, and `tyr projects`.

use super::*;

/// <tyr-item id="7567d75e-1a5e-4afc-822e-6f7294a68e22" type="integrationtest">
/// From the directory of a `tyr-index.yaml`, or one under it, tyr opens the project it
/// names as `-C` that directory does: `check` and `list` answer the same, with paths
/// relative to the project root, and a path argument is found relative to the project
/// or to where tyr started, and `info` names the index (a path in the home directory with
/// `~`); without an index the error names the projects below.
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// <tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"></tyr-link>
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// </tyr-item>
#[test]
fn index_opens_the_project_below() {
    let d = example();
    let top = d.top();
    let r = tyr(top, &["check"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains(
            "Projects lie below, in brake, brake-customer-reqs: open one with `tyr -C brake \
             check`, or write tyr-index.yaml to open one from here with `tyr init --index \
             brake`"
        ),
        "{}",
        r.stderr
    );
    std::fs::write(top.join("tyr-index.yaml"), "projects:\n  - brake\n").unwrap();
    std::fs::create_dir_all(top.join("docs/notes")).unwrap();
    let here = tyr(d.path(), &["check"]);
    for dir in [top.to_path_buf(), top.join("docs/notes")] {
        let r = tyr(&dir, &["check"]);
        assert_eq!(
            (r.code, &r.stdout),
            (here.code, &here.stdout),
            "{}",
            r.stderr
        );
    }
    let r = tyr(top, &["-C", "brake", "check"]);
    assert_eq!(r.stdout, here.stdout);
    let keys = |r: Run| -> Vec<String> {
        assert_eq!(r.code, 0, "{}", r.stderr);
        let j = r.json();
        let items = j["items"].as_array().unwrap();
        items
            .iter()
            .map(|i| i["key"].as_str().unwrap().to_string())
            .collect()
    };
    let system = keys(tyr(
        d.path(),
        &["list", "requirements/system", "--format", "json"],
    ));
    assert!(!system.is_empty());
    for path in ["requirements/system", "brake/requirements/system"] {
        assert_eq!(keys(tyr(top, &["list", path, "--format", "json"])), system);
    }
    let r = tyr(top, &["list", "requirements/system", "--format", "json"]);
    assert_eq!(r.json()["items"][0]["file"], "requirements/system/brake.md");
    // info names the index; without one, nothing. Its text writes a path in the home
    // directory with `~`, as Windows' temporary directory is: the home is set here, for all.
    let home = top.parent().unwrap().display().to_string();
    let r = tyr_env(
        top,
        &["info"],
        &[("HOME", home.as_str()), ("USERPROFILE", home.as_str())],
    );
    let first = r.stdout.lines().next().unwrap();
    let (sep, name) = (
        std::path::MAIN_SEPARATOR,
        top.file_name().unwrap().to_string_lossy(),
    );
    assert!(
        first.contains(&format!("  ~{sep}{name}{sep}brake, model tyr-model.yaml, "))
            && first.ends_with(&format!(", via tyr-index.yaml (~{sep}{name})")),
        "{first}"
    );
    let j = tyr(top, &["info", "--format", "json"]).json();
    let index = top.join("tyr-index.yaml");
    assert_eq!(j["project"]["index"], index.display().to_string());
    let j = tyr(d.path(), &["info", "--format", "json"]).json();
    assert!(j["project"].get("index").is_none());
    // An index beside a model is refused.
    std::fs::write(top.join("tyr-model.yaml"), "items:\n  - name: x\n").unwrap();
    let r = tyr(top, &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("both tyr-model.yaml and tyr-index.yaml"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="aedea2bb-12d3-4311-802f-82ca1ea00ca9" type="integrationtest">
/// The model is found from a subdirectory and items resolve by key.
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// <tyr-link type="verifies" target="5efaac47-d7c4-4e65-9468-01988658cfac"></tyr-link>
/// </tyr-item>
#[test]
fn finds_model_from_subdirectory() {
    let d = example();
    let r = tyr(
        &d.path().join("tests"),
        &["list", "-t", "sys_req", "--format", "json"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let keys: Vec<_> = r.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].clone())
        .collect();
    assert_eq!(keys, ["SYS-BRK-1", "SYS-BRK-2"]);
    // -C works the same way.
    let r = tyr(
        &std::env::temp_dir(),
        &[
            "-C",
            d.path().join("src").to_str().unwrap(),
            "show",
            "SYS-BRK-2",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("Brake light"));
}

/// <tyr-item id="6241ff3b-42bd-435e-83c0-62d60310fc69" type="integrationtest">
/// A directory with its own model is not scanned.
/// <tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"></tyr-link>
/// </tyr-item>
#[test]
fn nested_project_is_not_scanned() {
    let d = example();
    let sub = d.path().join("vendor/other");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("tyr-model.yaml"), "items:\n  - name: x\n").unwrap();
    std::fs::write(
        sub.join("a.md"),
        "<tyr-item id=\"44444444-2222-4333-8444-555555555555\" type=\"x\">\nx\n</tyr-item>\n",
    )
    .unwrap();
    std::fs::write(d.path().join(".tyrignore"), "tests/\n").unwrap();
    let r = tyr(d.path(), &["check"]);
    // The nested project's item is not seen; tests/ is ignored, so requirements lose
    // their verification.
    assert!(!r.stdout.contains("unknown-item-type"), "{}", r.stdout);
    assert!(r.stdout.contains("missing-incoming-link"), "{}", r.stdout);
    let r = tyr(&sub, &["check"]);
    assert!(r.stdout.contains("ok: 1 item"), "{}", r.stdout);
}

/// <tyr-item id="fcbfb35d-6770-4c09-ad3a-4d2b71e2d494" type="integrationtest">
/// From a subdirectory, PATHs limit list, info, coverage and check to files and directories there
/// (globs too), while links to items elsewhere still count; the query is `-q`, and a
/// positional argument that reads like a query gets a hint.
/// <tyr-link type="verifies" target="ee4189ca-9c06-4259-a743-3780a580ef75"></tyr-link>
/// <tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"></tyr-link>
/// </tyr-item>
#[test]
fn paths_limit_commands() {
    let d = example();
    let sw = path(d.path(), "requirements/software");
    let keys = |dir: &std::path::Path, args: &[&str]| -> Vec<String> {
        let mut a = vec!["list", "--format", "json"];
        a.extend_from_slice(args);
        let r = tyr(dir, &a);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["key"].as_str().unwrap_or("-").to_string())
            .collect()
    };
    assert_eq!(keys(&sw, &["."]), ["SW-BRK-1", "SW-BRK-2", "-"]);
    assert_eq!(
        keys(&sw, &["brake-sw.md", "-q", "status == \"draft\""]),
        ["SW-BRK-2"]
    );
    assert_eq!(keys(&sw, &["../system"]), ["SYS-BRK-1", "SYS-BRK-2"]);
    assert_eq!(keys(&sw, &["../**/*.md"]).len(), 5);
    assert_eq!(keys(&sw, &[]).len(), 8);
    let none = tyr(&sw, &["list", "-q", "key == \"x\"", "."]);
    assert_eq!(none.stdout, "No items in requirements/software/\n");

    // Info and coverage: counts and coverage of the scope; refines to system requirements
    // count.
    let s = tyr(&sw, &["info", "."]).stdout;
    assert!(
        s.contains("\nScope       requirements/software/ (3 of 8 items)\n"),
        "{s}"
    );
    assert!(s.contains("\nItems       3\n"), "{s}");
    let c = tyr(&sw, &["coverage", "."]).stdout;
    assert!(
        c.starts_with("Scope requirements/software/ (3 of 8 items)\n"),
        "{c}"
    );
    assert!(
        s.contains("Every sw_req needs a refines link to sys_req: 2/2 (100%)"),
        "{s}"
    );
    let j = tyr(&sw, &["info", "--format", "json", "../system"]).json();
    assert_eq!(
        j["scope"]["paths"],
        serde_json::json!(["requirements/system/"])
    );
    assert_eq!(j["items"], 2);

    // Check reports only the scope's problems, and its exit code follows.
    std::fs::write(
        path(d.path(), "requirements/system/bad.md"),
        "`<tyr-item type=\"sys_req\" asil=\"A\" key=\"SYS-X-1\">`\n\nX\n\n`</tyr-item>`\n",
    )
    .unwrap();
    let r = tyr(&sw, &["check", "."]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("in requirements/software/;"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(&sw, &["check"]).code, 1);
    assert_eq!(tyr(&sw, &["check", "../system"]).code, 1);

    // Errors: missing path, outside the project, and a query given as a path.
    let r = tyr(&sw, &["list", "nope"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no file or directory 'nope'"),
        "{}",
        r.stderr
    );
    let r = tyr(&sw, &["info", "../../.."]);
    assert!(r.stderr.contains("is outside the project"), "{}", r.stderr);
    let r = tyr(&sw, &["list", "asil == \"D\""]);
    assert!(
        r.stderr.contains(&tyr_core::shell::command_here(
            "To filter with a query, use -q 'asil == \"D\"'"
        )),
        "{}",
        r.stderr
    );
    // A command that takes none names the one that does.
    for (command, instead) in [("impact", "diff"), ("log", "diff"), ("check", "list")] {
        let r = tyr(&sw, &[command, "asil == \"D\""]);
        assert!(
            r.stderr.contains(&tyr_core::shell::commands_here(&format!(
                "takes no query; `tyr {instead} -q 'asil == \"D\"'`"
            ))),
            "{}",
            r.stderr
        );
    }
}

/// <tyr-item id="72a4f289-4d26-4412-a1e0-c68672eab206" type="integrationtest">
/// `tyr projects` lists the project and its externals with where each was found;
/// `projects add` records a project in the user's file or, with `--local`, in the
/// checkout's own file, which wins; a second checkout is refused without `--force`;
/// `TYR_PROJECTS` and `--project-path` win over both; `remove` deletes an entry; two
/// folders of checkouts each see their own partner.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// <tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"></tyr-link>
/// </tyr-item>
#[test]
fn projects_command() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    let items = "items:\n  - name: req\n";
    let project = |dir: &std::path::Path, model: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    };
    let a_model = format!("id: org/a\nexternals:\n  - id: org/b\n{items}");
    // Two folders of checkouts, as two agents with worktrees would have, and a main clone.
    for w in ["main", "wt1", "wt2"] {
        project(&top.join(w).join("a"), &a_model);
        project(&top.join(w).join("b"), &format!("id: org/b\n{items}"));
    }
    let cfg = top.join("cfg/tyr-config.yml");
    let cfg_s = cfg.to_str().unwrap().to_string();
    let run =
        |dir: &str, args: &[&str]| tyr_env(&top.join(dir), args, &[("TYR_CONFIG", cfg_s.as_str())]);
    let b_path = |dir: &str| -> String {
        let j = run(dir, &["projects", "--format", "json"]).json();
        j["projects"][1]["path"].as_str().unwrap_or("-").to_string()
    };
    let at = |w: &str| top.join(w).join("b").to_str().unwrap().to_string();

    // Nothing knows org/b yet.
    let r = run("main/a", &["projects"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("this project"), "{}", r.stdout);
    assert!(
        r.stdout.contains("not found") && r.stdout.contains("tyr projects add org/b PATH"),
        "{}",
        r.stdout
    );

    // Record the main clone in the user's file, from inside it.
    let r = run("main/b", &["projects", "add"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("recorded org/b"), "{}", r.stdout);
    assert!(top.join("cfg/tyr-projects.yml").is_file());
    for w in ["main", "wt1", "wt2"] {
        assert_eq!(b_path(&format!("{w}/a")), at("main"));
    }
    // Another checkout of the same id is refused there, and offered --local.
    let r = run("wt1/b", &["projects", "add"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("already recorded") && r.stderr.contains("--local"),
        "{}",
        r.stderr
    );

    // Each folder of checkouts records its own partner; that wins over the user's file.
    for w in ["wt1", "wt2"] {
        let r = run(&format!("{w}/a"), &["projects", "add", "--local", "../b"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let file = read(&top.join(w).join("a"), "tyr-projects.yml");
        assert!(file.contains("org/b: \"../b\""), "{file}");
        assert_eq!(b_path(&format!("{w}/a")), at(w));
    }
    assert_eq!(b_path("main/a"), at("main"));
    let r = run("wt1/a", &["projects"]);
    assert!(
        r.stdout.contains("tyr-projects.yml") && r.stdout.contains("0 items"),
        "{}",
        r.stdout
    );

    // An override for the run wins over both files.
    let over = format!("org/b={}", at("wt2"));
    let r = tyr_env(
        &top.join("wt1/a"),
        &["projects", "--format", "json"],
        &[
            ("TYR_CONFIG", cfg_s.as_str()),
            ("TYR_PROJECTS", over.as_str()),
        ],
    );
    assert_eq!(r.json()["projects"][1]["path"], at("wt2").as_str());
    assert_eq!(r.json()["projects"][1]["source"], "given for this run");
    let j = run(
        "wt1/a",
        &[
            "--project-path",
            &format!("org/b={}", at("main")),
            "projects",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["projects"][1]["path"], at("main").as_str());
    let r = run("wt1/a", &["--project-path", "nonsense", "projects"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("expected ID=PATH"), "{}", r.stderr);
    let j = run("wt1/a", &["--no-externals", "projects", "--format", "json"]).json();
    assert_eq!(j["projects"][1]["available"], false);

    // A wrong id for the directory, and a model without an id, are refused.
    let r = run("main/a", &["projects", "add", "org/zz", "../b"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("holds project 'org/b', not 'org/zz'"),
        "{}",
        r.stderr
    );
    project(&top.join("noid"), items);
    let r = run("noid", &["projects", "add"]);
    assert!(r.stderr.contains("has no id"), "{}", r.stderr);
    let r = run("noid", &["projects"]);
    assert!(
        r.stdout.contains("(no id)") && r.stdout.contains("Add `id:"),
        "{}",
        r.stdout
    );

    // --all shows what the files know and this project does not use; remove forgets.
    assert_eq!(run("main/a", &["projects", "add"]).code, 0);
    let r = run("noid", &["projects", "--all"]);
    assert!(
        r.stdout.contains("org/a") && r.stdout.contains("(not used here)"),
        "{}",
        r.stdout
    );
    assert_eq!(run("wt1/b", &["projects", "add", "--force"]).code, 0);
    assert_eq!(b_path("main/a"), at("wt1"));
    assert_eq!(run("main/a", &["projects", "remove", "org/b"]).code, 0);
    assert_eq!(b_path("main/a"), "-");
    assert_eq!(run("main/a", &["projects", "remove", "org/b"]).code, 2);
    assert_eq!(
        run("wt1/a", &["projects", "remove", "org/b", "--local"]).code,
        0
    );
    assert_eq!(b_path("wt1/a"), "-");

    // `tyr init` proposes the directory's name as the id.
    let fresh = top.join("New Thing");
    std::fs::create_dir(&fresh).unwrap();
    assert_eq!(tyr(&fresh, &["init"]).code, 0);
    assert!(read(&fresh, "tyr-model.yaml").contains("\nid: new-thing\n"));
    assert!(tyr(&fresh, &["model"]).stdout.contains("id: new-thing"));
}

/// <tyr-item id="a0d13c47-0b07-4daf-867b-5326e281df66" type="integrationtest">
/// With `-C DIR`, a relative path is looked up under DIR and then under the directory tyr
/// was started in (DIR first when both have it), an absolute path is taken as it is, for
/// `show`, `list` and `check`, also as a pattern; a path in neither names both
/// directories, and an argument that reads like a path but is neither a path nor an item
/// says so, while one that does not stays "no item matches".
/// <tyr-link type="verifies" target="ee4189ca-9c06-4259-a743-3780a580ef75"></tyr-link>
/// </tyr-item>
#[test]
fn paths_with_dir_option() {
    let d = example();
    let start = d.path().parent().unwrap();
    let run = |args: &[&str]| tyr(start, &[&["-C", "brake"], args].concat());
    let keys = |args: &[&str]| -> Vec<String> {
        let r = run(args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
            .lines()
            .filter_map(|l| l.strip_prefix("━━ "))
            .map(|l| l.split("  ").next().unwrap().to_string())
            .collect()
    };
    let sw = ["SW-BRK-1", "SW-BRK-2", "224333b9"];
    // A decoy of the same name where tyr was started: DIR wins.
    std::fs::create_dir_all(start.join("requirements/software")).unwrap();
    std::fs::write(
        start.join("requirements/software/brake-sw.md"),
        "No items.\n",
    )
    .unwrap();
    assert_eq!(keys(&["show", "requirements/software/brake-sw.md"]), sw);
    assert_eq!(
        keys(&["show", "./brake/requirements/software/brake-sw.md"]),
        sw
    );
    let abs = d.path().join("requirements/software/brake-sw.md");
    assert_eq!(keys(&["show", abs.to_str().unwrap()]), sw);
    assert_eq!(keys(&["show", "brake/requirements/software/*.md"]), sw);

    let r = run(&["list", "brake/requirements/software"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("SW-BRK-2") && !r.stdout.contains("SYS-BRK-1"),
        "{}",
        r.stdout
    );
    let r = run(&["check", "brake/requirements/software"]);
    assert!(
        r.stdout.contains("in requirements/software/"),
        "{}",
        r.stdout
    );

    // Found nowhere.
    let r = run(&["list", "nope"]);
    assert_ne!(r.code, 0);
    let dirs = format!(
        "paths are relative to {}, or to {}",
        d.path().display(),
        start.display()
    );
    assert!(r.stderr.contains(&dirs), "{}", r.stderr);
    let r = run(&["show", "./missing.md"]);
    assert!(
        r.stderr.contains(&format!(
            "no file or directory './missing.md' ({dirs}), and no item matches it"
        )),
        "{}",
        r.stderr
    );
    // An absolute path is not looked up relative to anything.
    let gone = if cfg!(windows) {
        r"C:\nonexistent\requirements\markdown.md"
    } else {
        "/nonexistent/requirements/markdown.md"
    };
    let r = run(&["show", gone]);
    assert!(
        r.stderr.contains(&format!(
            "no file or directory '{gone}', and no item matches it"
        )),
        "{}",
        r.stderr
    );
    let r = run(&["show", "SW-BRK-1", "sub/missing.md"]);
    assert!(
        r.stderr
            .contains("and no item matches it (argument 2 of 2)"),
        "{}",
        r.stderr
    );
    let r = run(&["show", "NOPE-1"]);
    assert!(
        r.stderr.contains("no item matches 'NOPE-1'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="8f2c6b4d-1e9a-4d73-a5b0-3c7e9d1f6a24" type="integrationtest">
/// `tyr --project ID` runs a command in an external project as if tyr had been started
/// there: `init` writes the external's id, `create` uses that project's model, and an
/// unknown project names the ones there are.
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// </tyr-item>
#[test]
fn a_command_in_an_external_project() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("tyr-model.yaml"),
        "id: home\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\n",
    )
    .unwrap();
    let r = tyr(&home, &["--project", "regs", "init"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(d.path(), "regs/tyr-model.yaml").contains("\nid: acme/regs\n"));
    let r = tyr(
        &home,
        &[
            "--project",
            "regs",
            "create",
            "sys_req",
            "regs.md",
            "-f",
            "key=REQ-EU-#",
            "--title",
            "Brakes shall hold.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("created REQ-EU-1 "), "{}", r.stdout);
    assert_eq!(tyr(&home, &["--project", "acme/regs", "check"]).code, 0);
    let r = tyr(&home, &["--project", "nowhere", "check"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("acme/regs"), "{}", r.stderr);
}

/// <tyr-item id="b586f03e-241f-41ba-9643-760d774c31ad" type="integrationtest">
/// The model `tyr init` writes requires its types' keys: an item without one is refused
/// with how to give it, and `key=PREFIX-#` makes it.
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn init_requires_keys() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    assert_eq!(tyr(p, &["init"]).code, 0);
    for (ty, file) in [("sys_req", "sys.md"), ("sw_req", "sw.md")] {
        let new = ["create", ty, file, "--title", "T"];
        let r = tyr(p, &new);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains("PREFIX-#"), "{}", r.stderr);
        let r = tyr(p, &[&new[..], &["-f", "key=REQ-A-#"]].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
}

/// <tyr-item id="c60351db-c1c7-41fe-8352-2bf0242440f0" type="integrationtest">
/// A project recorded in the user's file while the model's `path:` names another directory is
/// recorded, and not used: `projects add` says which directory is, and so does `projects`, each with
/// the command that has the recorded one used, which does; the order stays as it was. Nothing
/// is said where the two are one directory. Where the checkout's own file comes first, or a
/// directory given for the run, that is said.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// </tyr-item>
#[test]
fn a_record_that_is_not_used_is_said() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    let items = "items:\n  - name: req\n";
    for b in ["b", "b2"] {
        write_file(
            &top,
            &format!("{b}/tyr-model.yaml"),
            &format!("id: org/b\n{items}"),
        );
    }
    let model = format!("id: org/a\nexternals:\n  - {{id: org/b, path: ../b}}\n{items}");
    write_file(&top, "a/tyr-model.yaml", &model);
    let cfg = top.join("cfg").join("tyr-config.yml");
    let cfg = cfg.to_str().unwrap();
    let a = top.join("a");
    let run = |args: &[&str]| {
        let r = tyr_env(&a, args, &[("TYR_CONFIG", cfg)]);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r
    };
    let json = |args: &[&str]| run(&[args, &["--format", "json"]].concat()).json();
    let at = |b: &str| top.join(b).to_str().unwrap().to_string();
    let listed = || json(&["projects"])["projects"][1].clone();

    // The same directory: nothing to say.
    let r = run(&["projects", "add", "../b"]);
    assert!(!r.stdout.contains("not used"), "{}", r.stdout);
    assert!(listed()["not_used"].is_null(), "{}", listed());

    let r = run(&["projects", "add", "--force", "../b2"]);
    let word = |b: &str| tyr_core::api::projects::dir_word(&top.join(b)).or_why();
    let command = format!(
        "tyr -C {} projects add --local org/b {}",
        word("a"),
        word("b2")
    );
    for want in [
        "recorded org/b",
        "not used in this project",
        "(model path) first",
    ] {
        assert!(r.stdout.contains(want), "{want}: {}", r.stdout);
    }
    let j = json(&["projects", "add", "--force", "../b2"]);
    assert_eq!(j["used"]["path"], at("b"), "{j}");
    assert_eq!(j["used"]["source"], "model path", "{j}");
    // The model's path is the one read, as before.
    assert_eq!(listed()["path"], at("b"));
    assert_eq!(listed()["not_used"]["path"], at("b2"));
    let text = run(&["projects"]).stdout;
    assert!(
        text.contains("but not used, since the `path:` in the model comes first"),
        "{text}"
    );
    if !cfg!(windows) {
        assert_eq!(j["used"]["command"], command, "{j}");
        assert!(text.contains(&format!("`{command}`")), "{text}");
    }

    // One whose directory is gone is no way out.
    std::fs::rename(top.join("b2"), top.join("b3")).unwrap();
    assert!(listed()["not_used"].is_null(), "{}", listed());
    std::fs::rename(top.join("b3"), top.join("b2")).unwrap();

    // The command as it says it.
    let r = run(&["projects", "add", "--local", "org/b", &at("b2")]);
    assert!(!r.stdout.contains("not used"), "{}", r.stdout);
    assert_eq!(listed()["path"], at("b2"));
    assert!(listed()["not_used"].is_null(), "{}", listed());

    // That file comes first now, and keeps its entry without --force.
    let j = json(&["projects", "add", "--force", "../b"]);
    assert_eq!(j["used"]["path"], at("b2"), "{j}");
    let command = j["used"]["command"].as_str().unwrap().to_string();
    assert!(
        command.contains(" projects add --local --force org/b "),
        "{j}"
    );
    // Given for this run: no file comes before that.
    let given = format!("org/b={}", at("b"));
    let j = json(&[
        "--project-path",
        &given,
        "projects",
        "add",
        "--force",
        "../b2",
    ]);
    assert_eq!(j["used"]["source"], "given for this run", "{j}");
    assert!(j["used"]["command"].is_null(), "{j}");
}
