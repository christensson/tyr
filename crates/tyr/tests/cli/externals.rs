//! Projects that link to, take from and use each other.

use super::*;

/// <tyr-item id="4ac55f21-5236-4338-8ee6-33c9fac10697" type="integrationtest">
/// The brake example links into the customer project beside it: `check` is clean and
/// coverage counts the customer's items; `link`, `unlink` and `create --link` write and
/// remove links with the project's id, also by `PROJECT:REF`; a target deleted over there
/// is a dangling link; without the other project there is one warning, an error with
/// `--require-externals`.
/// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
/// <tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"></tyr-link>
/// </tyr-item>
#[test]
fn links_into_another_project() {
    let d = example();
    let p = d.path();
    let customer = d.top().join("brake-customer-reqs");
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert_eq!(tyr(&customer, &["check"]).code, 0);
    let s = tyr(p, &["info"]).stdout;
    assert!(
        s.contains("Every tyr/brake-customer-reqs:customer_req needs a satisfies link from sys_req: 3/3 (100%)"),
        "{s}"
    );

    // Remove a link: the customer requirement is no longer covered.
    let r = tyr(p, &["unlink", "SYS-BRK-2", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!read(p, "requirements/system/brake.md").contains("bb96ba9b"));
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("[tyr/brake-customer-reqs] requirements/customer.md")
            && r.stdout.contains("CUS-BRK-3 of project 'tyr/brake-customer-reqs' needs at least one incoming 'satisfies' link"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["coverage", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["covered"], 2);
    assert_eq!(j["rules"][0]["uncovered"][0]["key"], "CUS-BRK-3");
    assert_eq!(
        j["rules"][0]["uncovered"][0]["project"],
        "tyr/brake-customer-reqs"
    );

    // Link again: the link type follows from the rules, the project id is written.
    let r = tyr(
        p,
        &[
            "link",
            "SYS-BRK-2",
            "brake-customer-reqs:CUS-BRK-3",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["link_types"][0], "satisfies");
    assert_eq!(j["to"]["project"], "tyr/brake-customer-reqs");
    assert_eq!(j["reviewed"], true, "{j}");
    assert!(
        read(p, "requirements/system/brake.md")
            .contains("<tyr-link type=\"satisfies\" target=\"bb96ba9b-")
    );
    // `satisfies` is reviewed: the link records CUS-BRK-3 as it is in its own project.
    assert!(
        read(p, "requirements/system/brake.md")
            .contains("\" project=\"tyr/brake-customer-reqs\" reviewed=\"v2:sha256:")
    );
    assert_eq!(
        tyr(p, &["link", "SYS-BRK-2", "CUS-BRK-3", "--format", "json"]).json()["changed"],
        false
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
    // The rules allow it from system requirements only.
    let r = tyr(p, &["link", "SW-BRK-1", "CUS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains(
            "no link type is allowed from sw_req to tyr/brake-customer-reqs:customer_req"
        ),
        "{}",
        r.stderr
    );

    // A new item with a link into the other project.
    let r = tyr(
        p,
        &[
            "create",
            "sys_req",
            "requirements/system/brake.md",
            "--title",
            "Hold",
            "-f",
            "key=SYS-BRK-#",
            "-f",
            "asil=B",
            "-l",
            "CUS-BRK-1",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let new_id = r.json()["id"].as_str().unwrap().to_string();
    let j = tyr(p, &["show", &new_id, "--format", "json"]).json();
    assert_eq!(j["links_out"][0]["item"]["key"], "CUS-BRK-1");
    assert_eq!(j["links_out"][0]["project"], "tyr/brake-customer-reqs");
    // Retire it again: nothing verifies it.
    assert_eq!(tyr(p, &["obsolete", &new_id]).code, 0);

    // The target goes away over there: a dangling link here.
    let text = read(&customer, "requirements/customer.md");
    let a = text.find("```xml tyr\n<tyr-item id=\"bb96ba9b").unwrap();
    std::fs::write(customer.join("requirements/customer.md"), &text[..a]).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("error[dangling-link]")
            && r.stdout.contains(
                "which is not in project 'tyr/brake-customer-reqs' as found here. Is that copy up \
                 to date (`tyr projects` shows where it is and its commit)? If it is, link what took the \
                 item's place, or remove the link, which ends this trace (`tyr unlink "
            ),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert!(j["links_out"][0]["item"].is_null(), "{j}");
    let t = tyr(p, &["trace", "SYS-BRK-2", "--up"]).stdout;
    assert!(
        t.contains("satisfies → bb96ba9b")
            && t.contains("(not found in project tyr/brake-customer-reqs)"),
        "{t}"
    );
    // It can still be removed by its id.
    let r = tyr(
        p,
        &[
            "unlink",
            "SYS-BRK-2",
            "bb96ba9b-2b0f-4e4d-a4d0-000000000000",
        ],
    );
    assert_ne!(r.code, 0);
    let id = j["links_out"][0]["target"].as_str().unwrap().to_string();
    assert_eq!(tyr(p, &["unlink", "SYS-BRK-2", &id]).code, 0);

    // Without the other project: one warning, links not checked, still a success.
    std::fs::rename(&customer, d.top().join("moved")).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("tyr-model.yaml:1:1: warning[external-unavailable]")
            && r.stdout
                .contains("3 links and 1 reference into it were not checked"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("0 errors, 1 warning"), "{}", r.stdout);
    let r = tyr(p, &["check", "--require-externals"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("error[external-unavailable]"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout
            .contains("(not found in project tyr/brake-customer-reqs)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["link", "SYS-BRK-2", "brake-customer-reqs:CUS-BRK-1"]);
    assert!(r.stderr.contains("is not available"), "{}", r.stderr);
    // Found again where this run says it is.
    let moved = format!(
        "tyr/brake-customer-reqs={}",
        d.top().join("moved").display()
    );
    let r = tyr(p, &["--project-path", &moved, "check"]);
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
}

/// <tyr-item id="c94400f5-a395-44b0-a30b-23e21ef07ecc" type="integrationtest">
/// `show`, `trace` and `list --linked-to` cross into the customer project in both
/// directions and mark its items; `list --project` lists them, and a query over them counts
/// the links written here with `linked_from`; completion offers them as
/// link targets; `edit` aside, commands that change an item or read its history refuse one.
/// <tyr-link type="verifies" target="c1494835-152e-4d9b-ae3e-2cab40d3b887"></tyr-link>
/// <tyr-link type="verifies" target="16d03173-d21a-4723-abe2-a1e78acc641a"></tyr-link>
/// </tyr-item>
#[test]
fn reading_across_projects() {
    let d = example();
    let p = d.path();
    let ext = "tyr/brake-customer-reqs";

    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout.contains("satisfies → CUS-BRK-1")
            && r.stdout.contains("[tyr/brake-customer-reqs]"),
        "{}",
        r.stdout
    );
    // An item of the other project, by key: its incoming links from here.
    let r = tyr(p, &["show", "CUS-BRK-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("in project tyr/brake-customer-reqs (read-only here)"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("satisfies ← SYS-BRK-1"), "{}", r.stdout);
    let j = tyr(p, &["show", "CUS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["project"], ext);
    assert_eq!(j["links_in"][0]["item"]["key"], "SYS-BRK-1");
    assert!(j["links_in"][0]["item"].get("project").is_none(), "{j}");

    // Up from software to the customer, down from the customer to the tests.
    let j = tyr(p, &["trace", "SW-BRK-1", "--up", "--format", "json"]).json();
    let sys = j["upstream"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["item"]["key"] == "SYS-BRK-1")
        .unwrap();
    let customers: Vec<&str> = sys["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["item"]["key"].as_str().unwrap())
        .collect();
    assert_eq!(customers, ["CUS-BRK-1", "CUS-BRK-2"]);
    assert_eq!(sys["children"][0]["item"]["project"], ext);
    assert_eq!(sys["children"][0]["link"], "satisfies");
    let r = tyr(p, &["trace", "CUS-BRK-1", "--down"]);
    assert!(
        r.stdout.contains("satisfies ← SYS-BRK-1")
            && r.stdout.contains("refines ← SW-BRK-1")
            && r.stdout.contains("verifies ←"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["trace", "CUS-BRK-1", "--up", "--format", "json"]).json();
    assert_eq!(j["upstream"].as_array().unwrap().len(), 0);

    let j = tyr(p, &["list", "--linked-to", "CUS-BRK-3", "--format", "json"]).json();
    assert_eq!(j["items"][0]["key"], "SYS-BRK-2");
    assert_eq!(j["items"].as_array().unwrap().len(), 1);
    let j = tyr(p, &["list", "--full", "-t", "sys_req", "--format", "json"]).json();
    assert_eq!(j["items"][0]["links"][0]["project"], ext);
    // The list is of this project unless another is asked for.
    let j = tyr(p, &["list", "--format", "json"]).json();
    assert!(
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i.get("project").is_none())
    );
    let j = tyr(
        p,
        &[
            "list",
            "--project",
            "brake-customer-reqs",
            "-f",
            "priority=must",
            "--format",
            "json",
        ],
    )
    .json();
    let keys: Vec<&str> = j["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["CUS-BRK-1", "CUS-BRK-2"]);
    assert_eq!(j["items"][0]["project"], ext);
    // A query over the other project sees the links this project writes into it.
    let uncovered = |p: &std::path::Path| -> Vec<String> {
        let j = tyr(
            p,
            &[
                "list",
                "--project",
                "brake-customer-reqs",
                "-q",
                "!linked_from(\"satisfies\")",
                "--format",
                "json",
            ],
        )
        .json();
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["key"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(uncovered(p).is_empty(), "{:?}", uncovered(p));
    let r = tyr(p, &["unlink", "SYS-BRK-2", "satisfies", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(uncovered(p), ["CUS-BRK-3"]);
    let r = tyr(p, &["link", "SYS-BRK-2", "satisfies", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["list", "--project", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no project 'nope'"), "{}", r.stderr);

    let c = complete(p, &["tyr", "link", "SYS-BRK-2", ""]);
    assert!(
        c.contains(&"CUS-BRK-1".to_string()) && c.contains(&"satisfies".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", ""]);
    assert!(!c.contains(&"CUS-BRK-1".to_string()), "{c:?}");
    let c = complete(p, &["tyr", "unlink", "SYS-BRK-2", ""]);
    assert!(c.contains(&"CUS-BRK-3".to_string()), "{c:?}");

    // The other project's items cannot be changed from here.
    let before = read(
        &d.top().join("brake-customer-reqs"),
        "requirements/customer.md",
    );
    for args in [
        &["obsolete", "CUS-BRK-1"][..],
        &["link", "CUS-BRK-1", "SYS-BRK-1"][..],
        &["unlink", "CUS-BRK-1", "SYS-BRK-1"][..],
        &["log", "CUS-BRK-1"][..],
        &[
            "create",
            "sys_req",
            "--after",
            "CUS-BRK-1",
            "--title",
            "X",
            "-f",
            "key=SYS-BRK-9",
            "-f",
            "asil=B",
        ][..],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?} {}", r.stdout);
        assert!(
            r.stderr.contains(
                "it belongs to project 'tyr/brake-customer-reqs'; \
                 do it there (`tyr --project tyr/brake-customer-reqs`)"
            ),
            "{args:?} {}",
            r.stderr
        );
    }
    assert_eq!(
        read(
            &d.top().join("brake-customer-reqs"),
            "requirements/customer.md"
        ),
        before
    );
}

/// <tyr-item id="31910201-ec09-4f7f-8764-093feb6f5fd0" type="integrationtest">
/// A write with `--project` into an external project reports what the opened project's
/// links to the item now give: a suspect link after a change, a link to an obsolete item,
/// and a dangling link, with its `tyr unlink`, after a delete.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn writes_into_an_external_report_this_projects_links() {
    let d = example();
    let p = d.path();
    let ext = ["--project", "brake-customer-reqs"];
    let run = |args: &[&str]| {
        let r = tyr(p, &[&ext[..], args].concat());
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let out = run(&[
        "set",
        "CUS-BRK-2",
        "--replace",
        "150 ms",
        "--with",
        "120 ms",
    ]);
    assert!(
        out.contains(
            "warning[suspect-link]: in project 'tyr/brake-example', the link from SYS-BRK-1 to \
             CUS-BRK-2 is suspect now (`tyr review SYS-BRK-1 --to CUS-BRK-2` once it is \
             checked)"
        ),
        "{out}"
    );
    // Already said: not again.
    let out = run(&[
        "set",
        "CUS-BRK-2",
        "--replace",
        "120 ms",
        "--with",
        "100 ms",
    ]);
    assert!(!out.contains("suspect"), "{out}");
    let out = run(&["obsolete", "CUS-BRK-1"]);
    assert!(
        out.contains(
            "warning[link-to-obsolete]: in project 'tyr/brake-example', the 'satisfies' link \
             from SYS-BRK-1 to CUS-BRK-1 is to an obsolete item: point it at the item \
             that replaced it (`tyr link SYS-BRK-1 satisfies NEW --instead-of \
             tyr/brake-customer-reqs:CUS-BRK-1`); without a replacement, removing it (`tyr unlink \
             SYS-BRK-1 satisfies tyr/brake-customer-reqs:CUS-BRK-1`) ends that trace"
        ),
        "{out}"
    );
    assert!(!run(&["obsolete", "CUS-BRK-1", "--undo"]).is_empty());
    let out = run(&["delete", "CUS-BRK-1"]);
    assert!(
        out.contains(
            "error[dangling-link]: in project 'tyr/brake-example', SYS-BRK-1's 'satisfies' link \
             points to CUS-BRK-1, which is gone: link what took its place, or remove \
             the link, which ends that trace (`tyr unlink SYS-BRK-1 satisfies \
             b87445d4-eba1-4e39-88c0-7eb57441c04c`)"
        ),
        "{out}"
    );
    // The command given works here.
    let r = tyr(
        p,
        &[
            "unlink",
            "SYS-BRK-1",
            "satisfies",
            "b87445d4-eba1-4e39-88c0-7eb57441c04c",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    // The opened project itself: no such lines.
    let r = tyr(p, &["set", "SYS-BRK-2", "--title", "Brake light on"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("in project"), "{}", r.stdout);
}

/// <tyr-item id="1b85acf9-9e2a-4373-abf0-2941c459023f" type="integrationtest">
/// An external the model marks `readonly: true` is shown so by `projects`, `info` and
/// `model`; `tyr --project ID` reads it but refuses a write with the same command in its
/// own directory, which then writes it; `model --replace`, `init` and `edit` refuse too.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_readonly_external_is_written_only_in_its_own_directory() {
    let e = example();
    let p = e.path();
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
    let ext = e.top().join("brake-customer-reqs");

    let r = tyr(p, &["projects"]);
    assert!(r.stdout.contains("(read-only from here)"), "{}", r.stdout);
    let j = tyr(p, &["projects", "--format", "json"]).json();
    assert_eq!(j["projects"][1]["readonly"], true);
    let r = tyr(p, &["info"]);
    assert!(
        r.stdout.contains("1 reference (read-only from here)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout
            .contains("at ../brake-customer-reqs  read-only from here"),
        "{}",
        r.stdout
    );

    let r = tyr(
        p,
        &["--project", "brake-customer-reqs", "show", "CUS-BRK-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "set",
            "CUS-BRK-1",
            "--title",
            "Braking, now",
        ],
    );
    assert_ne!(r.code, 0);
    let again = tyr_core::api::projects::in_own_directory(
        &ext,
        &tyr_core::shell::Word::plain(tyr_core::shell::command_here(
            "set CUS-BRK-1 --title 'Braking, now'",
        )),
    )
    .or_why();
    assert!(
        r.stderr.contains(
            "project 'tyr/brake-customer-reqs' is read-only from this one: its entry under \
             `externals` in this project's model says `readonly: true`; change it in its \
             own directory"
        ) && r.stderr.contains(&format!("(`{again}`)")),
        "{}",
        r.stderr
    );
    // The commands that write without an operation refuse it too; `tyr edit` does not open
    // its files.
    let model_before = std::fs::read_to_string(ext.join("tyr-model.yaml")).unwrap();
    for args in [
        &[
            "--project",
            "brake-customer-reqs",
            "model",
            "--replace",
            "version: 1",
            "--with",
            "version: 2",
        ][..],
        &["--project", "brake-customer-reqs", "init", "--force"][..],
        &[
            "--project",
            "brake-customer-reqs",
            "projects",
            "add",
            "--local",
            "t/p",
            ".",
        ][..],
        &[
            "--project",
            "brake-customer-reqs",
            "projects",
            "remove",
            "--local",
            "t/p",
        ][..],
        &["--project", "brake-customer-reqs", "edit", "CUS-BRK-1"][..],
    ] {
        let r = tyr_env(p, args, &[("EDITOR", "false"), ("VISUAL", "false")]);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(
            r.stderr.contains("is read-only from this one"),
            "{args:?}: {}",
            r.stderr
        );
    }
    assert_eq!(
        std::fs::read_to_string(ext.join("tyr-model.yaml")).unwrap(),
        model_before
    );
    assert!(!ext.join("tyr-projects.yml").exists());
    let before = std::fs::read_to_string(ext.join("requirements/customer.md")).unwrap();
    assert!(!before.contains("Braking, now"));
    let ext_s = ext.display().to_string();
    let r = tyr(
        p,
        &["-C", &ext_s, "set", "CUS-BRK-1", "--title", "Braking, now"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let after = std::fs::read_to_string(ext.join("requirements/customer.md")).unwrap();
    assert!(after.contains("Braking, now"));
}

/// <tyr-item id="bfc5d145-bfd0-4ecd-819a-be531f632eef" type="integrationtest">
/// Without the customer project, `coverage` and `info` do not show its rule as covered:
/// it reads `not checked` (also limited to paths), has no percent in JSON, is not counted
/// as met in the last line, and `check --strict` fails on the unavailable project, also with
/// `--errors`, which does not list the warning, and limited to a folder that the warning is not
/// in. `coverage --strict` fails where every item counted has its link and one is left out.
/// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
/// <tyr-link type="verifies" target="2afdc391-9ff5-41ed-8124-4e27388ff5e5"></tyr-link>
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_without_an_external_project() {
    let d = example();
    let p = d.path();
    std::fs::remove_dir_all(d.top().join("brake-customer-reqs")).unwrap();
    let r = tyr(p, &["coverage"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout,
        concat!(
            "  Every tyr/brake-customer-reqs:customer_req needs a satisfies link from sys_req: not checked\n",
            "    not checked: links into tyr/brake-customer-reqs (not available)\n",
            "  Every sw_req needs a refines link to sys_req: 2/2 (100%)\n",
            "  Every sw_req and every sys_req needs a verifies link from test: 4/4 (100%)\n",
            "covered: 2 rules, every item has its links; not checked: 1 rule, links into ",
            "tyr/brake-customer-reqs (not available)\n",
        )
    );
    let j = tyr(p, &["coverage", "--format", "json"]).json();
    let rule = &j["rules"][0];
    assert!(rule.get("percent").is_none(), "{rule}");
    assert_eq!(rule["unavailable"][0], "tyr/brake-customer-reqs", "{rule}");
    assert_eq!(j["rules"][1]["percent"], 100.0, "{j}");
    let info = tyr(p, &["info"]).stdout;
    assert!(
        info.contains("customer_req needs a satisfies link from sys_req: not checked\n"),
        "{info}"
    );
    assert!(!info.contains("0/0"), "{info}");
    // Limited to paths, which leaves external items out: still not checked, not 0/0.
    let r = tyr(
        p,
        &["coverage", "requirements/system", "--rule", "satisfies"],
    );
    assert!(
        r.stdout
            .contains("customer_req needs a satisfies link from sys_req: not checked\n")
            && r.stdout.ends_with(
                "not checked: 1 rule, links into tyr/brake-customer-reqs (not available)\n"
            ),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
    for (more, says) in [
        (&[][..], "warning[external-unavailable]"),
        (&["--errors"], "1 warning (not listed)"),
        (&["requirements/system"], "warning[external-unavailable]"),
    ] {
        let r = tyr(p, &[&["check", "--strict"], more].concat());
        assert_eq!(r.code, 1, "{more:?}: {}", r.stdout);
        assert!(r.stdout.contains(says), "{more:?}: {}", r.stdout);
    }

    // One of two links goes there: the other item has its link, and that is not all.
    let model = read(p, "tyr-model.yaml");
    let both = "    from: sw_req\n    to: [sys_req, 'tyr/brake-customer-reqs:customer_req']\n";
    let now = model.replace("    from: sw_req\n    to: sys_req\n", both);
    assert_ne!(now, model);
    std::fs::write(path(p, "tyr-model.yaml"), now).unwrap();
    let f = "requirements/software/brake-sw.md";
    let text = read(p, f);
    let there = "bb96ba9b-8eb4-426b-8120-42d1808688eb\" project=\"tyr/brake-customer-reqs\"";
    let now = text.replace("90d90628-8b5a-426d-8caf-9f707e50f4ff\"", there);
    assert_ne!(now, text);
    std::fs::write(path(p, f), now).unwrap();
    let args = ["coverage", "--rule", "refines"];
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains(": 1/1 (100%)\n"), "{}", r.stdout);
    let r = tyr(p, &[&args[..], &["--strict"]].concat());
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("not checked: links into tyr/brake-customer-reqs (not available)"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="7f3b9d2e-1c4a-4e86-b5d0-8a2e6c9f1b37" type="integrationtest">
/// A root project lists two projects as externals, and each lists it and takes its field
/// type: `check` runs in all three, an item outside the taken type's values is an error,
/// and `tyr model` says what is taken. A root that cannot be found stops the model with
/// where tyr looked and `tyr projects add`, which then says where it is.
/// <tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"></tyr-link>
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
/// </tyr-item>
#[test]
fn definitions_taken_from_a_root_project() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let model = |id: &str, more: &str| {
        format!(
            "id: {id}\nfiles:\n  - {{name: markdown, tags: hidden}}\n{more}items:\n  - name: req\n    fields:\n      - {{name: v, type: verdict}}\n"
        )
    };
    let item = |v: &str| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" v=\"{v}\">\nOne.\n</tyr-item>\n"
        )
    };
    write_file(
        &top,
        "p/tyr-model.yaml",
        &model(
            "t/p",
            "externals:\n  - {id: t/a, path: ../a}\n  - {id: t/b, path: ../b}\nfield_types:\n  - {name: verdict, type: enum, values: [passed, failed]}\n",
        ),
    );
    write_file(&top, "p/p.md", &item("failed"));
    for (name, v) in [("a", "passed"), ("b", "maybe")] {
        write_file(
            &top,
            &format!("{name}/tyr-model.yaml"),
            &model(
                &format!("t/{name}"),
                "externals:\n  - {id: t/p, path: ../p, uses: {field_types: [verdict]}}\n",
            ),
        );
        write_file(&top, &format!("{name}/r.md"), &item(v));
    }
    for (name, code) in [("p", 0), ("a", 0), ("b", 1)] {
        let r = tyr(&top.join(name), &["check"]);
        assert_eq!(r.code, code, "{name}: {}{}", r.stdout, r.stderr);
    }
    let r = tyr(&top.join("b"), &["check"]);
    assert!(
        r.stdout
            .contains("'maybe' is not one of the allowed values: passed, failed (values from t/p as found here)"),
        "{}",
        r.stdout
    );
    let r = tyr(&top.join("a"), &["model"]);
    assert!(
        r.stdout.contains("t/p  at ../p  takes field types verdict"),
        "{}",
        r.stdout
    );

    // The root moved: the model is not read, and says what to do.
    std::fs::rename(top.join("p"), top.join("root")).unwrap();
    let a = top.join("a");
    let r = tyr(&a, &["check"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr
            .contains("error: this project needs the project t/p, which tyr can't read: "),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains(&format!(
            "`{}`",
            tyr_core::api::projects::in_own_directory(&a, &"projects add --local t/p PATH".into())
                .or_why()
        )),
        "{}",
        r.stderr
    );
    let r = tyr(&a, &["projects", "add", "t/p", "../root", "--local"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(&a, &["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// <tyr-item id="de10751d-49a2-460d-a2df-0a156d9111f7" type="integrationtest">
/// Two projects name two checkouts of a third by a `path:` in their models, and one takes
/// definitions from both: the model is refused, naming both directories, and the command of
/// the message, run as it stands, makes it load, also where a `tyr-projects.yml` gave the
/// second checkout, and where the run names a project by a relative path. `diff` and
/// `report --base` against a version with the two say so without a command, which would
/// change where the projects are found now.
/// <tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"></tyr-link>
/// </tyr-item>
#[test]
fn two_checkouts_of_a_source_and_the_way_out() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    for p in ["p1", "my p2"] {
        write_file(
            &top,
            &format!("{p}/tyr-model.yaml"),
            "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {name: v, type: enum, values: [x]}\n",
        );
    }
    let model = |id: &str, path: &str, more: &str| {
        format!(
            "id: {id}\nexternals:\n  - {{id: t/p, path: '{path}', uses: {{field_types: [v]}}}}\n\
             {more}items:\n  - name: {}\n    fields: [{{name: r, type: v}}]\n",
            id.replace('/', "_")
        )
    };
    write_file(&top, "b/tyr-model.yaml", &model("t/b", "../p1", ""));
    let b = "  - {id: t/b, path: ../b, uses: {items: [t_b]}}\n";
    write_file(&top, "a/tyr-model.yaml", &model("t/a", "../my p2", b));
    let (a, b) = (top.join("a"), top.join("b"));
    let projects = b.join("tyr-projects.yml");

    let refused = |force: &str| {
        let r = tyr(&a, &["check"]);
        assert_ne!(r.code, 0, "{}", r.stdout);
        let add = tyr_core::words!(
            "projects add --local {force}t/p {}",
            tyr_core::api::projects::dir_word(&top.join("my p2"))
        );
        let says = format!(
            "externals 't/p': found at {} and, from t/b, at {}: two checkouts of one project, \
             which must be the same one. Say where it is: `{}`",
            top.join("my p2").display(),
            top.join("p1").display(),
            tyr_core::api::projects::in_own_directory(&b, &add).or_why()
        );
        assert!(r.stderr.contains(&says), "{}\n{says}", r.stderr);
    };
    // The command of the message, its directories as arguments.
    let run = |force: &[&str]| {
        let (b, p) = (b.to_str().unwrap(), top.join("my p2"));
        let mut args = vec!["-C", b, "projects", "add", "--local"];
        args.extend(force);
        args.extend(["t/p", p.to_str().unwrap()]);
        let r = tyr(&top, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let r = tyr(&a, &["check"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    };
    refused("");
    run(&[]);
    std::fs::remove_file(&projects).unwrap();
    let r = tyr(&b, &["projects", "add", "--local", "t/p", "../p1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    refused("--force ");
    // `a` finds `b` through a location of the run, relative to where tyr is started.
    let relative = tyr(&a, &["--project-path", "t/b=../b", "check"]);
    let path = tyr_core::api::projects::dir_word(&top.join("my p2"));
    let command = tyr_core::words!("projects add --local --force t/p {}", path);
    let command = tyr_core::api::projects::in_own_directory(&b, &command);
    let says = tyr_core::hint!("Say where it is: `{}`", command);
    assert!(relative.stderr.contains(&says), "{}", relative.stderr);
    run(&["--force"]);

    std::fs::remove_file(&projects).unwrap();
    let old = std::fs::read_to_string(a.join("tyr-model.yaml")).unwrap();
    std::fs::write(a.join("tyr-model.yaml"), format!("vcs: git\n{old}")).unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-qm", "two"],
    ] {
        assert!(git(&top, args), "{args:?}");
    }
    let one = format!("vcs: git\n{old}").replace("../my p2", "../p1");
    std::fs::write(a.join("tyr-model.yaml"), one).unwrap();
    let r = tyr(&a, &["diff"]);
    let report = tyr(&a, &["report", "--base", "HEAD"]);
    for r in [r, report] {
        assert!(
            r.stdout.contains("must be the same one"),
            "{}{}",
            r.stdout,
            r.stderr
        );
        assert!(!r.stdout.contains("Say where it is"), "{}", r.stdout);
    }
}

/// The product of [`types_taken_from_a_product`], with its own requirements and rules.
const PRODUCT: &str = "id: t/p
externals:
  - {id: t/a, path: ../a}
  - {id: t/b, path: ../b}
  - {id: t/c, path: ../c}
  - {id: t/d, path: ../d}
files:
  - {name: markdown, tags: hidden}
items:
  - name: prd_req
    fields: [{name: key, type: {type: pattern, regex: 'PRD-\\d+'}, required: true, unique: true}]
  - name: sw_req
    fields:
      - {name: key, type: {type: pattern, regex: 'SW-\\d+'}, required: true, unique: true}
      - {name: level, type: {type: enum, values: [low, high]}, required: true}
  - name: test
links:
  - {name: satisfies, from: sw_req, to: prd_req, require_outgoing: true}
  - {name: verifies, from: test, to: sw_req, require_incoming: true}
event_sources:
  - {name: ci, default_event: testrun}
events:
  - name: testrun
    sources: [ci]
    targets: [test]
    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]
    outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}
";

/// <tyr-item id="ff517252-0c32-4a07-8769-5794cab15411" type="integrationtest">
/// Four projects list a product as external and are listed by it, and take its item types,
/// link types and event type, each with its own key prefix and one with a field more. In
/// each, `create` and `set` number with its own prefix, `check` and `coverage` ask its
/// requirements for the product's links, and a run of its own test is judged. The product
/// sees in a query which requirement no project satisfies. A type it renames is an error in
/// the projects that says which name is missing.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// <tyr-link type="verifies" target="f5d0cf16-2250-4819-aedc-9acc4185d4ba"></tyr-link>
/// </tyr-item>
#[test]
fn types_taken_from_a_product() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let p = top.join("p");
    write_file(&top, "p/tyr-model.yaml", PRODUCT);
    for name in ["a", "b", "c", "d"] {
        let up = name.to_uppercase();
        let more = match name {
            "a" => "      - {name: bus, type: {type: enum, values: [can, lin]}}\n",
            _ => "",
        };
        write_file(
            &top,
            &format!("{name}/tyr-model.yaml"),
            &format!(
                "id: t/{name}
externals:
  - id: t/p
    path: ../p
    uses: {{items: [test], links: [satisfies, verifies], event_sources: [ci], events: [testrun]}}
files:
  - {{name: markdown, tags: hidden}}
items:
  - name: sw_req
    from: t/p
    fields:
      - {{name: key, type: {{type: pattern, regex: '{up}-SW-\\d+'}}}}
{more}"
            ),
        );
    }
    let ok = |dir: &str, args: &[&str]| {
        let r = tyr(&top.join(dir), args);
        assert_eq!(r.code, 0, "{dir}: {args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    let has = |text: String, want: &str| assert!(text.contains(want), "{want}\n{text}");
    for n in ["1", "2"] {
        let title = format!("Need {n}");
        let args = [
            "create", "prd_req", "p.md", "--title", &title, "--text", "Shall.",
        ];
        ok("p", &args);
    }
    for name in ["a", "b", "c", "d"] {
        let up = name.to_uppercase();
        let req = [
            "create",
            "sw_req",
            "r.md",
            "--title",
            "One",
            "--text",
            "It shall.",
            "-f",
            "level=low",
        ];
        // Each project numbers its own requirements, with its own prefix.
        has(ok(name, &req), &format!("created {up}-SW-1 "));
        let key = format!("{up}-SW-1");
        let r = tyr(&top.join(name), &["check"]);
        assert_eq!(r.code, 1, "{}", r.stdout);
        has(
            r.stdout.clone(),
            "needs at least one outgoing 'satisfies' link to t/p:prd_req",
        );
        has(
            r.stdout,
            "needs at least one incoming 'verifies' link from test",
        );
        ok(name, &["link", &key, "satisfies", "PRD-1"]);
        let link = format!("verifies={key}");
        ok(
            name,
            &[
                "create", "test", "t.md", "--title", "T", "--text", "Checks.", "-l", &link,
            ],
        );
        has(ok(name, &["check", "--strict"]), "0 errors, 0 warnings");
        let coverage = ok(name, &["coverage", "--strict"]);
        has(
            coverage.clone(),
            "Every sw_req needs a satisfies link to t/p:prd_req: 1/1",
        );
        has(
            coverage,
            "Every sw_req needs a verifies link from test: 1/1",
        );

        let list = ok(name, &["list", "-t", "test", "--format", "json"]);
        let v: Value = serde_json::from_str(&list).unwrap();
        let id = v["items"][0]["id"].as_str().unwrap();
        write_file(
            &top,
            &format!("{name}/run.log"),
            &format!(
                "<tyr-event-source type=\"ci\"/>\n<tyr-event target=\"{id}\" status=\"passed\"/>\n"
            ),
        );
        has(ok(name, &["events", "run.log", "--strict"]), &key);
    }
    has(ok("a", &["set", "A-SW-1", "key=A-SW-#"]), "A-SW-2");
    ok("a", &["set", "A-SW-2", "bus=can"]);
    assert_ne!(tyr(&top.join("b"), &["set", "B-SW-1", "bus=can"]).code, 0);

    // The product: nothing asked of it here, and what no project satisfies.
    ok("p", &["check", "--strict"]);
    let q = r#"type == "prd_req" && !linked_from("satisfies")"#;
    let open = ok("p", &["list", "-q", q]);
    assert!(open.contains("PRD-2") && !open.contains("PRD-1"), "{open}");

    let renamed = PRODUCT
        .replace("name: test\n", "name: unit_test\n")
        .replace("[test]", "[unit_test]");
    let renamed = renamed.replace("from: test,", "from: unit_test,");
    std::fs::write(p.join("tyr-model.yaml"), renamed).unwrap();
    let r = tyr(&top.join("a"), &["check"]);
    assert_ne!(r.code, 0);
    has(r.stderr, "t/p has no item type 'test'");
}

/// <tyr-item id="1aec7bcd-4a86-46e3-ab72-0b499fdcd5ff" type="integrationtest">
/// A product and four projects that list each other as externals: the product's `coverage`,
/// `info`, `check` and `report` count the requirements the projects satisfy, name each
/// project and linking item, and find only the one nothing satisfies; the projects' own
/// checks stay as they were. With one project gone, what only it satisfies is missing its
/// link: plain `check` fails and names the project on each such item, `coverage` and
/// `report` count it and name the project. A change report has a link dropped in a project
/// as a gap introduced, one that a project newly listed may hold as neither closed nor
/// introduced, and names the projects not available with a new one; what a project covered
/// that the change no longer lists, or lists where it is not, is introduced. A rule that
/// only warns still only warns.
/// <tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"></tyr-link>
/// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_by_links_from_users() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let p = top.join("p");
    let model = PRODUCT.replace(
        "to: prd_req, require_outgoing: true",
        "to: prd_req, require_incoming: true",
    );
    let model = format!("vcs: git\n{model}");
    write_file(&top, "p/tyr-model.yaml", &model);
    let id = |n: u32| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    let needs: String = (1..=4)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"prd_req\" key=\"PRD-{n}\">\nIt shall.\n</tyr-item>\n\n",
                id(n)
            )
        })
        .collect();
    write_file(&top, "p/p.md", &needs);
    // PRD-1 by all four, PRD-2 by B alone, PRD-3 by C and D, PRD-4 by none.
    for (k, (name, to)) in [
        ("a", &[1][..]),
        ("b", &[1, 2]),
        ("c", &[1, 3]),
        ("d", &[1, 3]),
    ]
    .into_iter()
    .enumerate()
    {
        write_file(
            &top,
            &format!("{name}/tyr-model.yaml"),
            &format!(
                "id: t/{name}\nexternals:\n  - id: t/p\n    path: ../p\n    uses: {{items: [sw_req], links: [satisfies]}}\nfiles:\n  - {{name: markdown, tags: hidden}}\n"
            ),
        );
        let links: String = (to.iter())
            .map(|n| {
                format!(
                    "<tyr-link type=\"satisfies\" project=\"t/p\" target=\"{}\"/>\n",
                    id(*n)
                )
            })
            .collect();
        write_file(
            &top,
            &format!("{name}/r.md"),
            &format!(
                "<tyr-item id=\"bbbbbbbb-0000-4000-8000-00000000000{k}\" type=\"sw_req\" key=\"SW-{k}\" level=\"low\">\nIt shall.\n{links}</tyr-item>\n"
            ),
        );
        let r = tyr(&top.join(name), &["check", "--strict"]);
        assert_eq!(r.code, 0, "{name}: {}{}", r.stdout, r.stderr);
    }
    assert!(git(&top, &["init", "-q"]) && git(&top, &["add", "-A"]));
    assert!(git(&top, &["commit", "-qm", "base"]));

    let r = tyr(&p, &["coverage", "--type", "prd_req"]);
    assert!(
        r.stdout.starts_with(concat!(
            "  Every prd_req needs a satisfies link from sw_req: 3/4 (75%)\n",
            "    covered by links in t/a (1 item), t/b (2 items), t/c (2 items), t/d (2 items)\n",
            "    missing: PRD-4 "
        )),
        "{}",
        r.stdout
    );
    let info = tyr(&p, &["info"]).stdout;
    assert!(info.contains("covered by links in t/a (1 item)"), "{info}");
    let r = tyr(&p, &["check"]);
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout.matches("missing-incoming-link").count(), 1);
    assert!(r.stdout.contains("PRD-4: needs"), "{}", r.stdout);
    let report = tyr(&p, &["report"]).stdout;
    assert!(
        report.contains("| **PRD-3** It shall. | t/c:SW-2, t/d:SW-3 |"),
        "{report}"
    );

    // B drops its link to PRD-2.
    let b = std::fs::read_to_string(top.join("b/r.md")).unwrap();
    let dropped: String = (b.split_inclusive('\n'))
        .filter(|l| !l.contains(&id(2)))
        .collect();
    write_file(&top, "b/r.md", &dropped);
    let j = tyr(&p, &["report", "--base", "HEAD", "--format", "json"]).json();
    let gaps = &j["gaps"][0];
    assert_eq!(gaps["introduced"]["rows"][0]["name"], "PRD-2", "{j}");
    assert_eq!(gaps["before"], serde_json::json!([3, 4]), "{gaps}");
    write_file(&top, "b/r.md", &b);

    // Without B.
    std::fs::rename(top.join("b"), top.join("gone")).unwrap();
    let r = tyr(&p, &["coverage", "--type", "prd_req"]);
    assert_eq!(
        r.stdout,
        concat!(
            "  Every prd_req needs a satisfies link from sw_req: 2/4 (50%)\n",
            "    covered by links in t/a (1 item), t/c (2 items), t/d (2 items)\n",
            "    missing links may be in t/b (not available)\n",
            "    missing: PRD-2 aaaaaaaa-0000-4000-8000-000000000002 prd_req  It shall.  p.md:5\n",
            "    missing: PRD-4 aaaaaaaa-0000-4000-8000-000000000004 prd_req  It shall.  p.md:13\n",
            "gaps: 1 rule, 0 met; 2 missing links\n"
        )
    );
    assert_eq!(
        tyr(&p, &["coverage", "--strict", "--type", "prd_req"]).code,
        1
    );
    let r = tyr(&p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    for name in ["PRD-2", "PRD-4"] {
        let line = format!(
            "error[missing-incoming-link]: {name}: needs at least one incoming 'satisfies' \
             link from sw_req; it may be in t/b, which is not available (see `tyr projects`)"
        );
        assert!(r.stdout.contains(&line), "{}", r.stdout);
    }
    let j = tyr(&p, &["report", "--format", "json"]).json();
    let c = &j["verdict"]["coverage"];
    assert_eq!(
        (&c["ok"], &c["met"], &c["gaps"]),
        (&false.into(), &0.into(), &2.into())
    );
    let report = tyr(&p, &["report"]).stdout;
    let line = "missing links may be in t/b (not available)";
    assert!(report.contains(line), "{report}");
    write_file(
        &top,
        "p/tyr-model.yaml",
        &model.replace("require_incoming: true", "require_incoming: warn"),
    );
    let r = tyr(&p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("warning[missing-incoming-link]: PRD-2"),
        "{}",
        r.stdout
    );
    write_file(&top, "p/tyr-model.yaml", &model);
    std::fs::rename(top.join("gone"), top.join("b")).unwrap();

    // A project newly listed that is not available: PRD-4 is the same gap as before.
    let more = model.replace("files:\n", "  - {id: t/e, path: ../e}\nfiles:\n");
    write_file(&top, "p/tyr-model.yaml", &more);
    let j = tyr(&p, &["report", "--base", "HEAD", "--format", "json"]).json();
    assert_eq!(j["gaps"], serde_json::json!([]), "{j}");
    let f = &j["findings"];
    assert_eq!(
        (&f["closed"]["count"], &f["unchanged"]),
        (&0.into(), &1.into()),
        "{f}"
    );
    let text = f["introduced"].to_string();
    assert!(!text.contains("missing-incoming-link"), "{f}");
    // B not available either, and a new requirement: PRD-2, which only B satisfies, is no
    // gap of this change, and the new one says where its link may be.
    std::fs::rename(top.join("b"), top.join("gone")).unwrap();
    let new = needs.replace(&id(4), &id(5)).replace("PRD-4", "PRD-5");
    let new = new
        .split_once("key=\"PRD-3\"")
        .unwrap()
        .1
        .split_once("\n\n")
        .unwrap()
        .1;
    write_file(&top, "p/p.md", &format!("{needs}{new}"));
    let j = tyr(&p, &["report", "--base", "HEAD", "--format", "json"]).json();
    let r = tyr(&p, &["report", "--base", "HEAD"]).stdout;
    let line = "; missing now: PRD-5 (missing links may be in t/b, t/e (not available))";
    assert!(r.contains(line), "{r}");
    let gap = &j["gaps"][0];
    assert_eq!(gap["introduced"]["rows"][0]["name"], "PRD-5", "{j}");
    assert_eq!(gap["introduced"]["count"], 1, "{gap}");
    assert_eq!(gap["may_be_in"], serde_json::json!(["t/b", "t/e"]), "{gap}");
    let note = "whether links in project 't/b' covered items at HEAD is not known";
    assert!(r.contains(note), "{r}");
    std::fs::rename(top.join("gone"), top.join("b")).unwrap();
    write_file(&top, "p/p.md", &needs);

    // B no longer listed, or listed where it is not: what only its link covered is a gap of
    // this change.
    let less = model.replace("  - {id: t/b, path: ../b}\n", "");
    let wrong = model.replace("../b", "../nowhere");
    for (model, away) in [(&less, None), (&wrong, Some("t/b"))] {
        write_file(&top, "p/tyr-model.yaml", model);
        let j = tyr(&p, &["report", "--base", "HEAD", "--format", "json"]).json();
        let gap = &j["gaps"][0];
        assert_eq!(gap["introduced"]["rows"][0]["name"], "PRD-2", "{j}");
        assert_eq!(gap["may_be_in"][0].as_str(), away, "{gap}");
        let text = j["findings"]["introduced"].to_string();
        assert_eq!(text.matches("missing-incoming-link").count(), 1, "{j}");
    }
}

/// <tyr-item id="950f2081-7666-4199-8425-7750d214edc8" type="integrationtest">
/// While a project that uses this one is not available, `tyr events` and a report's test
/// results have the items that no test here links to as `no link`, and name that project as
/// where a test may be; with the project they name none.
/// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
/// </tyr-item>
#[test]
fn events_name_a_project_not_available() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let case = common::real_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
        .join("../../validation/cases/events-from-users");
    for file in [
        "tyr-model.yaml",
        "p.md",
        "run.log",
        "part/tyr-model.yaml",
        "part/t.md",
    ] {
        write_file(
            &top,
            file,
            &std::fs::read_to_string(case.join(file)).unwrap(),
        );
    }
    let run = || tyr(&top, &["events", "run.log", "--format", "json"]).json();
    let status = |j: &serde_json::Value, id: u32| {
        let items = j["types"][0]["through"][0]["items"].as_array().unwrap();
        let id = format!("{id:012}");
        let item = items
            .iter()
            .find(|i| i["item"]["id"].as_str().unwrap().ends_with(&id));
        item.unwrap()["status"].clone()
    };
    let line = "missing links may be in part (not available)";
    let j = run();
    assert_eq!(status(&j, 2), "none", "{j}");
    assert!(j["types"][0]["through"][0]["may_be_in"].is_null(), "{j}");
    assert!(!tyr(&top, &["events", "run.log"]).stdout.contains(line));

    std::fs::rename(top.join("part"), top.join("gone")).unwrap();
    let j = run();
    assert_eq!(status(&j, 2), "no_link", "{j}");
    let through = &j["types"][0]["through"][0];
    assert_eq!(through["may_be_in"], serde_json::json!(["part"]), "{j}");
    assert!(tyr(&top, &["events", "run.log"]).stdout.contains(line));
    let passing = ["events", "run.log", "--query", "key == 'R-1'"];
    let r = tyr(&top, &passing).stdout;
    assert!(r.contains("R-1") && !r.contains(line), "{r}");
    let report = tyr(&top, &["report", "--events", "run.log"]).stdout;
    assert_eq!(report.matches(line).count(), 2, "{report}");
}

/// <tyr-item id="6349ca1c-3873-4deb-bcae-23ffab37d9f3" type="integrationtest">
/// A change report tells the missing links of two rules apart for an item of another project
/// whose key holds a semicolon: one closed, one introduced.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn report_tells_rules_apart_whatever_the_key() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let id = "aaaaaaaa-0000-4000-8000-000000000001";
    write_file(
        &top,
        "up/tyr-model.yaml",
        "id: up\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: need, fields: [{name: key, type: string, unique: true}]}\n",
    );
    let need = format!("<tyr-item id=\"{id}\" type=\"need\" key=\"N; 1\">\nN\n</tyr-item>\n");
    write_file(&top, "up/n.md", &need);
    write_file(
        &top,
        "p/tyr-model.yaml",
        "id: p\nvcs: git\nexternals:\n  - {id: up, path: ../up}\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\nlinks:\n  - {name: a, from: req, to: 'up:need', require_incoming: true}\n  - {name: b, from: req, to: 'up:need', require_incoming: true}\n",
    );
    let req = |link: &str| {
        let link = format!("<tyr-link type=\"{link}\" project=\"up\" target=\"{id}\"/>");
        format!(
            "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\">\nR\n{link}\n</tyr-item>\n"
        )
    };
    write_file(&top, "p/r.md", &req("a"));
    assert!(git(&top, &["init", "-q"]) && git(&top, &["add", "-A"]));
    assert!(git(&top, &["commit", "-qm", "base"]));
    write_file(&top, "p/r.md", &req("b"));
    let args = ["report", "--base", "HEAD", "--format", "json"];
    let j = tyr(&top.join("p"), &args).json();
    let f = &j["findings"];
    assert_eq!(f["introduced"]["count"], 1, "{j}");
    assert_eq!(f["closed"]["count"], 1, "{j}");
}

/// <tyr-item id="97544be6-68a8-4e96-a5cc-61fe13de6a39" type="integrationtest">
/// In a product, retiring a requirement names the active items of the customers' projects
/// that link to it, in the list and in a finding per project, and deleting one is refused
/// with them by `PROJECT:KEY`. With a customer not available both say that links may be
/// there and still write; `--undo` says nothing. What a deleted item linked to is named, also
/// in the product, with how many still link so. Opened from a customer, the product's
/// requirement is retired without saying the customer's links twice, and a customer sees
/// nothing of another one.
/// <tyr-link type="verifies" target="803d1769-bff0-490f-82c4-0a05fcdd82a3"></tyr-link>
/// </tyr-item>
#[test]
fn retiring_and_deleting_name_the_users_links() {
    let Some(d) = used_by_two() else {
        return;
    };
    let (pump, a) = (d.path().join("pump"), d.path().join("cust-a"));
    let r = tyr(&pump, &["delete", "PRD-1"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("T-1, demo/cust-a:A-1, demo/cust-b:B-1"),
        "{}",
        r.stderr
    );
    let r = tyr(&pump, &["obsolete", "PRD-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let one = "warning[link-to-obsolete]: in project 'demo/cust-b', the link to PRD-1 is to an obsolete item now, from B-1 (`tyr --project demo/cust-b check`)";
    assert!(r.stdout.contains(one), "{}", r.stdout);
    assert!(!r.stdout.contains("external-unavailable"), "{}", r.stdout);
    let links = |j: &serde_json::Value| -> Vec<String> {
        (j["linked_from"].as_array().unwrap().iter())
            .map(|i| {
                format!(
                    "{} {}",
                    i["project"].as_str().unwrap_or("-"),
                    i["key"].as_str().unwrap()
                )
            })
            .collect()
    };
    let r = tyr(&pump, &["obsolete", "PRD-1", "--undo"]);
    assert!(!r.stdout.contains("warning["), "{}", r.stdout);
    let j = tyr(&pump, &["obsolete", "PRD-1", "--format", "json"]).json();
    assert_eq!(
        links(&j),
        ["- PRD-2", "- T-1", "demo/cust-a A-1", "demo/cust-b B-1"]
    );

    // From the customer that uses it: its own link is said once.
    let r = tyr(&a, &["--project", "demo/pump", "obsolete", "PRD-3"]);
    assert_eq!(
        r.stdout.matches("warning[link-to-obsolete]").count(),
        1,
        "{}",
        r.stdout
    );
    // The customer's own items: nothing of the other customer, which is not listed.
    let r = tyr(&a, &["obsolete", "A-1"]);
    assert!(!r.stdout.contains("cust-b"), "{}", r.stdout);

    // Not available: done, and said.
    std::fs::rename(d.path().join("cust-b"), d.path().join("away")).unwrap();
    let may = |keys: &str| {
        format!(
            "warning[external-unavailable]: links to {keys} may be in demo/cust-b, which is not available (see `tyr projects`)"
        )
    };
    let r = tyr(&pump, &["obsolete", "PRD-2"]);
    assert!(r.stdout.contains(&may("PRD-2")), "{}", r.stdout);
    let r = tyr(&pump, &["obsolete", "PRD-2", "--undo"]);
    assert!(!r.stdout.contains("external-unavailable"), "{}", r.stdout);
    let r = tyr(&pump, &["delete", "T-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let left = "  verifies → PRD-1 went with it; no other item verifies PRD-1\n";
    assert!(r.stdout.contains(left), "{}", r.stdout);
    assert!(r.stdout.contains(&may("T-1")), "{}", r.stdout);
    let r = tyr(&a, &["delete", "A-3"]);
    let left =
        "  satisfies → demo/pump:PRD-3 went with it; no other item satisfies demo/pump:PRD-3\n";
    assert!(r.stdout.contains(left), "{}", r.stdout);
}

/// <tyr-item id="5d540c34-2dbc-467e-bee5-699af4998476" type="integrationtest">
/// A fresh clone of a project that takes definitions from one not there: `check`, `list` and
/// `check --no-externals` say first which project is missing and the command that says where
/// it is, while `projects` answers, with exit status 0: what is taken from the missing one and
/// the command to record it, the others with their places, one that another external needs in
/// turn, and with `--all` those not used. `projects add` as the message has it, then a clean
/// check. Where the model says where to get the missing one (`url:`), the message and
/// `projects` say it. A fault of the model itself is told after the missing project, and `projects` then
/// fails too.
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// <tyr-link type="verifies" target="dc40fe3d-50aa-4978-bd26-0b6c7328ad53"></tyr-link>
/// </tyr-item>
#[test]
fn the_first_minutes_without_a_needed_project() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let cfg = top.join("cfg/tyr-config.yml");
    let run = |args: &[&str]| {
        tyr_env(
            &top.join("app"),
            args,
            &[("TYR_CONFIG", cfg.to_str().unwrap())],
        )
    };
    let items = "items:\n  - name: req\n";
    let app = format!(
        "id: demo/app\nname: The app\nexternals:\n  \
         - {{id: demo/lib, url: https://example.com/lib.git, uses: {{field_types: [verdict]}}}}\n  \
         - {{id: demo/near, path: ../near}}\n  \
         - {{id: demo/mid, path: ../mid}}\n{items}    fields: [{{name: v, type: verdict}}]\n"
    );
    write_file(&top, "app/tyr-model.yaml", &app);
    write_file(
        &top,
        "near/tyr-model.yaml",
        &format!("id: demo/near\n{items}"),
    );
    write_file(
        &top,
        "mid/tyr-model.yaml",
        &format!(
            "id: demo/mid\nexternals:\n  - {{id: demo/deep, uses: {{field_types: [d]}}}}\n{items}"
        ),
    );
    for args in [
        &["check"][..],
        &["list"],
        &["check", "--no-externals"],
        &["--project", "demo/near", "list"],
    ] {
        let r = run(args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(
            r.stderr.starts_with(
                "error: this project needs the project demo/lib, which tyr can't find on this \
                 machine\nGet a copy of it from https://example.com/lib.git, then say where it is: `tyr projects add demo/lib PATH`\n\
                 For one run: `--project-path demo/lib=PATH`. Needed because "
            ),
            "{args:?}: {}",
            r.stderr
        );
    }

    let r = run(&["projects"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let row = |id: &str| {
        let l = r.stdout.lines().find(|l| l.starts_with(id));
        l.unwrap_or_else(|| panic!("{id}: {}", r.stdout))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(
        row("demo/app").ends_with("this project not read until the projects it needs are found"),
        "{}",
        r.stdout
    );
    assert_eq!(
        row("demo/lib"),
        "demo/lib not found needed for field types verdict; get it from \
         https://example.com/lib.git; record it with: tyr projects add demo/lib PATH"
    );
    assert!(
        row("demo/near").ends_with("near model path"),
        "{}",
        r.stdout
    );
    assert!(
        row("demo/mid").ends_with(
            "model path it needs demo/deep, which tyr can't find on this machine: `tyr projects \
             add demo/deep PATH`"
        ),
        "{}",
        r.stdout
    );
    let j = run(&["projects", "--format", "json"]).json();
    let lib = &j["projects"][1];
    assert_eq!(lib["available"], false);
    assert_eq!(lib["takes"], "field types verdict");
    assert_eq!(lib["url"], "https://example.com/lib.git");
    assert_eq!(lib["problem"], "not found");
    assert_eq!(j["projects"][0]["name"], "The app");
    assert!(j["projects"][0].get("items").is_none(), "{j}");

    // Not where the message found it, but where a checkout is.
    write_file(
        &top,
        "lib/tyr-model.yaml",
        &format!(
            "id: demo/lib\nfield_types:\n  - {{name: verdict, type: enum, values: [ok]}}\n{items}"
        ),
    );
    // A fault of the model's own: the list cannot be trusted.
    write_file(
        &top,
        "app/tyr-model.yaml",
        &app.replace("name: req", "name: req\n    files: no"),
    );
    for args in [&["check"][..], &["projects"]] {
        let r = run(args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(
            r.stderr
                .starts_with("error: this project needs the project demo/lib, ")
                && r.stderr
                    .contains(" has a problem of its own:\n- items 'req'"),
            "{args:?}: {}",
            r.stderr
        );
    }
    write_file(&top, "app/tyr-model.yaml", &app);
    let r = run(&["projects", "add", "demo/near", "../near"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = run(&["projects", "add", "demo/lib", "../lib"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = run(&["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    // Found: where to get it is said by the model alone.
    assert!(!run(&["projects"]).stdout.contains("example.com"));
    assert!(
        (run(&["model"]).stdout).contains("demo/lib  from https://example.com/lib.git  takes "),
        "{}",
        run(&["model"]).stdout
    );
}

/// <tyr-item id="073f0fb5-65c0-4e31-8d72-fd1226b7a795" type="integrationtest">
/// Two projects that take definitions from each other, neither recorded: `projects add`
/// records one although it cannot be opened yet, by its directory, by its id and in place, so
/// that both open once both are recorded; a directory that holds another project is refused
/// as before.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// </tyr-item>
#[test]
fn projects_that_need_each_other_are_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let cfg = top.join("cfg/tyr-config.yml");
    let run = |dir: &str, args: &[&str]| {
        tyr_env(
            &top.join(dir),
            args,
            &[("TYR_CONFIG", cfg.to_str().unwrap())],
        )
    };
    for (own, other) in [("a", "b"), ("b", "a")] {
        write_file(
            &top,
            &format!("{own}/tyr-model.yaml"),
            &format!(
                "id: demo/{own}\nexternals:\n  - {{id: demo/{other}, uses: {{field_types: \
                 [f{other}]}}}}\nfield_types:\n  - {{name: f{own}, type: enum, values: [x]}}\nitems:\n  \
                 - name: req\n"
            ),
        );
    }
    let r = run("a", &["projects", "add", "demo/c", "../b"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    for args in [&["demo/b", "../b"][..], &["../b"], &[]] {
        let mut all = vec!["projects", "add"];
        all.extend(args);
        let dir = if args.is_empty() { "b" } else { "a" };
        let r = run(dir, &all);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
    }
    let r = run("a", &["check"]);
    assert!(
        r.stderr.is_empty() && r.code == 0,
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert_eq!(run("a", &["projects", "add"]).code, 0);
    assert_eq!(run("b", &["check"]).code, 0);
}

/// <tyr-item id="11e453c6-8ee8-4b50-8df2-83c1b6450527" type="integrationtest">
/// A product that lists 20 projects, none of them there: `check` says so in one line, names
/// three of them in the message of each requirement whose link may be there, and still shows
/// the product's own fault; the summary line and the JSON count one warning for each project.
/// A project that is there with a broken model, and an absent one that a link points into,
/// keep a line of their own beside it; four absent projects have a line each.
/// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
/// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
/// </tyr-item>
#[test]
fn twenty_missing_projects_are_one_line() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let model = |n: usize| {
        let list: String = (1..=n)
            .map(|i| format!("  - {{id: demo/v{i}, path: ../v{i}}}\n"))
            .collect();
        format!(
            "id: demo/product\nexternals:\n{list}items:\n  - name: req\n  - name: sw\nlinks:\n  \
             - {{name: meets, from: sw, to: req, require_incoming: true}}\n"
        )
    };
    write_file(&top, "p/tyr-model.yaml", &model(20));
    let item = |n: usize, ty: &str| {
        format!(
            "```xml tyr\n<tyr-item id=\"{}\" type=\"{ty}\">\n```\n\nItem {n}\n\n```xml tyr\n</tyr-item>\n```\n",
            used_id('a', n)
        )
    };
    write_file(
        &top,
        "p/r.md",
        &format!("{}\n{}", item(1, "req"), item(2, "reqq")),
    );
    let p = top.join("p");
    let r = tyr(&p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{}", r.stdout);
    let has = |want: &str| assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    has("it may be in demo/v1, demo/v2, demo/v3 or 17 more, which are not available");
    has("error[unknown-item-type]");
    has(
        "tyr-model.yaml:1:1: warning[external-unavailable]: 20 projects are not available: \
         demo/v1, demo/v2, demo/v3 and 17 more; nothing here points into them (`tyr projects` \
         says where each is looked for)\n",
    );
    has("2 errors, 20 warnings");
    let j = tyr(&p, &["check", "--format", "json"]).json();
    let missing = (j["diagnostics"].as_array().unwrap().iter())
        .filter(|d| d["code"] == "external-unavailable")
        .count();
    assert_eq!(missing, 20);

    // One is there and broken, one is linked to: neither is hidden among the others.
    write_file(
        &top,
        "v7/tyr-model.yaml",
        "id: demo/v7\nitems: {no: list}\n",
    );
    let link = format!(
        "\">\n<tyr-link type=\"meets\" project=\"demo/v9\" target=\"{}\"/>\n```",
        used_id('b', 1)
    );
    write_file(
        &top,
        "p/r.md",
        &item(1, "sw").replacen("\">\n```", &link, 1),
    );
    let r = tyr(&p, &["check"]);
    let has = |want: &str| assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    has("18 projects are not available: demo/v1, demo/v2, demo/v3 and 15 more; nothing here");
    has("project 'demo/v7' is not available (invalid model ");
    has("project 'demo/v9' is not available (");
    has("; 1 link into it was not checked");
    has("20 warnings");

    write_file(&top, "p/tyr-model.yaml", &model(4));
    let r = tyr(&p, &["check"]);
    assert_eq!(
        r.stdout.matches("warning[external-unavailable]").count(),
        4,
        "{}",
        r.stdout
    );
}

/// <tyr-item id="3f9d7cfb-d1f8-4fbc-ac1a-8e3628b02068" type="integrationtest">
/// With a `tyr-projects.yml` that does not parse, `check` says to repair it and names no
/// command that fails too, and `projects` answers all the same: the file's fault stands at
/// the needed project and at one that is only linked to.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// </tyr-item>
#[test]
fn projects_with_a_broken_file_of_places() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    write_file(
        &top,
        "app/tyr-model.yaml",
        "id: demo/app\nexternals:\n  - {id: demo/lib, uses: {field_types: [t]}}\n  - {id: \
         demo/near, path: ../near}\nitems:\n  - name: req\n",
    );
    write_file(&top, "app/tyr-projects.yml", "projects: [\n");
    let app = top.join("app");
    let r = tyr(&app, &["check"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("\nRepair that file\nNeeded because ")
            && !r.stderr.contains("--project-path"),
        "{}",
        r.stderr
    );
    let r = tyr(&app, &["projects", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    for (i, id) in ["demo/lib", "demo/near"].iter().enumerate() {
        let p = &j["projects"][i + 1];
        assert_eq!(p["id"], *id);
        let why = p["problem"].as_str().unwrap();
        assert!(
            why.contains("tyr-projects.yml") && !why.contains('\n'),
            "{why}"
        );
    }
}

/// <tyr-item id="9ee3be43-d65e-4796-9b2e-e47fc0ecf251" type="integrationtest">
/// A new item's links into other projects stand after those into its own, whatever order
/// they are given in.
/// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_items_own_links_come_first() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    write_file(
        &top,
        "app/tyr-model.yaml",
        "id: demo/app\nexternals:\n  - {id: demo/lib, path: ../lib}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: refines, from: req, to: [req, demo/lib:req]}\n",
    );
    write_file(
        &top,
        "lib/tyr-model.yaml",
        "id: demo/lib\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
    );
    let item = |n: u8, key: &str| {
        format!(
            "<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"req\" key=\"{key}\">\n\nText.\n\n</tyr-item>\n"
        )
    };
    write_file(&top, "app/a.md", &item(1, "R-1"));
    write_file(&top, "lib/l.md", &item(2, "L-1"));
    let app = top.join("app");
    let r = tyr(
        &app,
        &[
            "create",
            "req",
            "n.md",
            "--title",
            "New",
            "--link",
            "demo/lib:L-1",
            "--link",
            "R-1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(&app, "n.md");
    let at = |id: &str| text.find(id).unwrap_or_else(|| panic!("{id}\n{text}"));
    assert!(at("00000001-") < at("00000002-"), "{text}");
}

/// <tyr-item id="f1159b1d-8070-4895-b001-8f37d1f6c1ed" type="integrationtest">
/// A command finds its project upwards from where it runs, also from a folder whose own project is
/// gone; run in an external project (`--project`) it does not: with that folder gone, or holding
/// another project, it is refused, `model --replace` and `mcp` too, and the project above it isn't written.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[test]
fn an_external_that_is_gone_is_not_the_project_above() {
    let d = tempfile::tempdir().unwrap();
    let outer = real_path(d.path());
    let sub = outer.join("sub");
    let project = |dir: &std::path::Path, id: &str, more: &str| {
        std::fs::create_dir_all(dir).unwrap();
        let model = format!("name: {id}\nid: demo/{id}\nitems:\n  - name: req\n{more}");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let text = "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\">\n\n### One\n\n</tyr-item>\n";
        std::fs::write(dir.join("i.md"), text).unwrap();
    };
    project(
        &outer,
        "outer",
        "externals:\n  - {id: demo/sub, path: sub}\n",
    );
    let above = || ["i.md", "tyr-model.yaml"].map(|f| read(&outer, f));
    let was = above();
    for other in [false, true] {
        if other {
            project(&sub, "other", "");
        }
        let model: &[&str] = &["model", "--replace", "name: ", "--with", "name: X"];
        let set: &[&str] = &["set", "11111111", "--title", "Written"];
        let mut runs = vec![set, &["check"], model];
        if cfg!(feature = "mcp") {
            // It serves no other project either.
            runs.push(&["mcp"]);
        }
        for args in runs {
            let r = tyr(&outer, &[&["--project", "demo/sub"], args].concat());
            assert_ne!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
            let place = sub.display().to_string();
            assert!(r.stderr.contains(&place), "{args:?}: {}", r.stderr);
        }
        assert_eq!(above(), was);
        if other {
            assert!(read(&sub, "tyr-model.yaml").starts_with("name: other"));
            assert!(read(&sub, "i.md").contains("### One"));
        }
    }
    std::fs::remove_dir_all(&sub).unwrap();
    std::fs::create_dir(&sub).unwrap();
    assert_eq!(
        tyr(&sub, &["set", "11111111", "--title", "Upwards"]).code,
        0
    );
    assert!(read(&outer, "i.md").contains("### Upwards"));
}
