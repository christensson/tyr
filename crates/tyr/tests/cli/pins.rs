//! `tyr pin`, `tyr unpin` and `tyr pins`.

use super::*;

/// <tyr-item id="dd41bbc2-fd4b-4700-a7e5-a41d72c662de" type="integrationtest">
/// The user's scenario: an item pinned in the project opened and one pinned with
/// `--project` in its external project are one list, which `tyr pins` and `tyr --project
/// … pins` both show in pin order, each naming the other project's pin `PROJECT:KEY`, the
/// external saying whose list it is (`opened` in JSON); the external opened on its own
/// (`-C`) keeps its own list, empty.
/// <tyr-link type="verifies" target="275e4621-0bc4-4c94-96b6-2d4a2316acee"></tyr-link>
/// </tyr-item>
#[test]
fn pins_of_externals_in_one_list() {
    let e = example();
    let d = e.path();
    let ext = ["--project", "brake-customer-reqs"];
    let r = tyr(d, &["pin", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(d, &[&ext[..], &["pin", "CUS-BRK-2"]].concat());
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("pinned: CUS-BRK-2\n"), "{}", r.stdout);
    let home = tyr(d, &["pins"]).stdout;
    let rows: Vec<&str> = home.lines().collect();
    assert!(rows[0].starts_with("1  SYS-BRK-1 "), "{home}");
    assert!(
        rows[1].starts_with("2  tyr/brake-customer-reqs:CUS-BRK-2 "),
        "{home}"
    );
    assert_eq!(rows[2], "2 pinned (yours, not in the project)");
    let there = tyr(d, &[&ext[..], &["pins"]].concat()).stdout;
    let rows: Vec<&str> = there.lines().collect();
    assert!(
        rows[0].starts_with("1  tyr/brake-example:SYS-BRK-1 "),
        "{there}"
    );
    assert!(rows[1].starts_with("2  CUS-BRK-2 "), "{there}");
    assert_eq!(
        rows[2],
        "2 pinned (yours, tyr/brake-example's list, not in the project)"
    );
    let j = tyr(d, &[&ext[..], &["pins", "--format", "json"]].concat()).json();
    assert_eq!(j["opened"], "tyr/brake-example", "{j}");
    assert_eq!(j["pins"][1]["key"], "CUS-BRK-2", "{j}");
    assert!(j["pins"][1].get("project").is_none(), "{j}");
    let h = tyr(d, &["pins", "--format", "json"]).json();
    assert!(h.get("opened").is_none(), "{h}");
    assert_eq!(h["file"], j["file"]);
    let alone = e.top().join("brake-customer-reqs");
    let r = tyr(d, &["-C", alone.to_str().unwrap(), "pins"]);
    assert_eq!(r.stdout, "no pinned items: `tyr pin ITEM` pins one\n");
}

/// <tyr-item id="26c13d17-daeb-4c04-8892-1aa529cf3378" type="integrationtest">
/// `tyr pin` pins items and a document in the order given, `--at` moves one, `tyr pins`
/// lists them numbered with their count, in text and JSON, from a file in the tests' state
/// directory, never the user's; an unknown item is refused as not found, naming no item
/// with the `tyr pins` hint; `tyr unpin` and `--all` take them off; six processes
/// pinning at once lose none, and no project file changes.
/// <tyr-link type="verifies" target="275e4621-0bc4-4c94-96b6-2d4a2316acee"></tyr-link>
/// </tyr-item>
#[test]
fn pin_and_unpin_items() {
    let e = example();
    let d = e.path();
    let before = read(d, "requirements/software/brake-sw.md");
    let r = tyr(
        d,
        &["pin", "SW-BRK-2", "SYS-BRK-1", "requirements/overview.md"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .starts_with("pinned: SW-BRK-2, SYS-BRK-1, requirements/overview.md\n"),
        "{}",
        r.stdout
    );
    let r = tyr(d, &["pin", "SYS-BRK-1", "--at", "1"]);
    assert!(r.stdout.contains("\n1  SYS-BRK-1"), "{}", r.stdout);
    let r = tyr(d, &["pins"]);
    let rows: Vec<&str> = r.stdout.lines().collect();
    assert!(rows[0].starts_with("1  SYS-BRK-1 "), "{}", r.stdout);
    assert!(rows[1].starts_with("2  SW-BRK-2 "), "{}", r.stdout);
    assert!(rows[2].contains("tyr-doc"), "{}", r.stdout);
    assert_eq!(rows[3], "3 pinned (yours, not in the project)");
    let j = tyr(d, &["pins", "--format", "json"]).json();
    assert_eq!(j["pins"][1]["key"], "SW-BRK-2");
    assert_eq!(j["pins"][2]["doc"], true);
    let file = j["file"].as_str().unwrap();
    assert!(
        std::path::Path::new(file).starts_with(state_dir()),
        "{file} is not in the tests' state directory"
    );
    let r = tyr(d, &["pin", "SW-NOPE-1"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("SW-NOPE-1"), "{}", r.stderr);
    let r = tyr(d, &["pin", "--format", "json"]);
    assert!(r.stderr.contains("`tyr pins`"), "{}", r.stderr);
    let r = tyr(d, &["unpin", "SW-BRK-2"]);
    assert!(r.stdout.starts_with("unpinned: SW-BRK-2\n"), "{}", r.stdout);
    // Processes at once: each pin is kept.
    let children: Vec<_> = [
        "SW-BRK-1",
        "SW-BRK-2",
        "SYS-BRK-2",
        "CUS-BRK-1",
        "CUS-BRK-2",
        "CUS-BRK-3",
    ]
    .iter()
    .map(|k| {
        tyr_core::vcs::command_outside_repository(EXE)
            .args(["pin", k])
            .current_dir(d)
            .env("TYR_STATE_DIR", state_dir())
            .env("TYR_CONFIG", d.join(".no-user-config/tyr-config.yml"))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    })
    .collect();
    for mut c in children {
        assert!(c.wait().unwrap().success());
    }
    let j = tyr(d, &["pins", "--format", "json"]).json();
    assert_eq!(j["pins"].as_array().unwrap().len(), 8, "{j}");
    let r = tyr(d, &["unpin", "--all"]);
    assert!(
        r.stdout
            .ends_with("no pinned items: `tyr pin ITEM` pins one\n"),
        "{}",
        r.stdout
    );
    assert_eq!(read(d, "requirements/software/brake-sw.md"), before);
}
