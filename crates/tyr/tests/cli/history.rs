//! `tyr log`, `tyr impact` and `tyr diff`, with and without git.

use super::*;

/// Run git as [`git`] does, with author and commit date `date`.
pub(super) fn git_at(dir: &std::path::Path, date: &str, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// <tyr-item id="6c2e9b14-8f3a-4d7e-a1b5-0e9d3c7f2a68" type="integrationtest">
/// `impact` in a project counts the changed items of its external projects, each read in
/// its own repository, and lists the items here that link to them; a change that only
/// touches fields marked `suspect: false` is listed without affecting anything downstream.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_across_projects() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (home, regs) = (top.join("home"), top.join("regs"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&regs).unwrap();
    std::fs::write(
        home.join("tyr-model.yaml"),
        "id: home\nvcs: git\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: complies_with, from: req, to: 'acme/regs:obligation'}\n",
    )
    .unwrap();
    std::fs::write(
        regs.join("tyr-model.yaml"),
        "id: acme/regs\nvcs: git\nitems:\n  - name: regulation\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: edition, type: string, suspect: false}\n  - name: obligation\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: part_of, from: obligation, to: regulation}\n",
    )
    .unwrap();
    let reg = "aaaaaaaa-0000-4000-8000-000000000001";
    let (c1, c2) = (
        "aaaaaaaa-0000-4000-8000-000000000002",
        "aaaaaaaa-0000-4000-8000-000000000003",
    );
    std::fs::write(
        regs.join("regs.md"),
        format!(
            "<tyr-item id=\"{reg}\" type=\"regulation\" key=\"EU-1\" edition=\"2015\">\nBraking act\n</tyr-item>\n\n\
             <tyr-item id=\"{c1}\" type=\"obligation\" key=\"EU-1-C1\">\nThe brake shall hold 18 %.\n<tyr-link type=\"part_of\" target=\"{reg}\"/>\n</tyr-item>\n\n\
             <tyr-item id=\"{c2}\" type=\"obligation\" key=\"EU-1-C2\">\nThe light shall warn.\n<tyr-link type=\"part_of\" target=\"{reg}\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("reqs.md"),
        format!(
            "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\nHold on a slope.\n<tyr-link type=\"complies_with\" target=\"{c1}\" project=\"acme/regs\"/>\n</tyr-item>\n\n\
             <tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000002\" type=\"req\" key=\"R-2\">\nWarn.\n<tyr-link type=\"complies_with\" target=\"{c2}\" project=\"acme/regs\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    assert!(git(&top, &["init", "-q"]));
    assert!(git(&top, &["add", "-A"]));
    assert!(git(&top, &["commit", "-q", "-m", "First"]));
    assert_eq!(
        tyr(&home, &["check"]).code,
        0,
        "{}",
        tyr(&home, &["check"]).stdout
    );

    // The amendment: one obligation's text, and the act's edition (not suspect).
    let text = read(&regs, "regs.md")
        .replace("hold 18 %", "hold 20 %")
        .replace("edition=\"2015\"", "edition=\"2026\"");
    std::fs::write(regs.join("regs.md"), text).unwrap();

    let r = tyr(&home, &["impact", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    let changed: Vec<String> = j["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            format!(
                "{} {} {} {}",
                c["change"].as_str().unwrap(),
                c["item"]["project"].as_str().unwrap_or("-"),
                c["item"]["key"].as_str().unwrap(),
                c.get("affects").is_none()
            )
        })
        .collect();
    assert_eq!(
        changed,
        [
            "modified acme/regs EU-1-C1 true",
            "modified acme/regs EU-1 false"
        ],
        "{j}"
    );
    let affected: Vec<String> = j["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            format!(
                "{} {} {}",
                a["item"]["key"].as_str().unwrap(),
                a["link"].as_str().unwrap(),
                a["via"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(affected, ["R-1 complies_with acme/regs:EU-1-C1"], "{j}");
    let out = tyr(&home, &["impact"]).stdout;
    assert!(
        out.contains("(only fields that need no review)") && out.contains("[acme/regs]"),
        "{out}"
    );
    // Limited to paths of this project, the externals are left out.
    let j = tyr(&home, &["impact", "reqs.md", "--format", "json"]).json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 0, "{j}");
}

/// <tyr-item id="88a8265b-ef15-4adb-981b-92a1db685344" type="integrationtest">
/// In a git repository: `impact` lists modified, added and removed items and what lies
/// downstream of them, between the last commit and the working tree or two commits, and
/// limited to paths; `log` lists an item's commits and its uncommitted changes.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// <tyr-link type="verifies" target="b4120430-c8e9-4653-b507-1af81f6a7b01"></tyr-link>
/// </tyr-item>
#[test]
fn impact_and_log_with_git() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("No item changed from the last commit to the working tree."),
        "{}{}",
        r.stdout,
        r.stderr
    );

    // Change SYS-BRK-1's text, remove SW-BRK-2, add a note.
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "within 100 ms of the driver pressing the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md");
    let a = sw.find("```xml tyr\n<tyr-item id=\"53f01fb8").unwrap();
    let b = a + sw[a..].find("</tyr-item>\n```\n").unwrap() + "</tyr-item>\n```\n".len();
    std::fs::write(
        p.join("requirements/software/brake-sw.md"),
        format!("{}{}", &sw[..a], &sw[b..]),
    )
    .unwrap();
    assert_eq!(
        tyr(p, &["create", "note", "notes.md", "--title", "N"]).code,
        0
    );

    // The text names the default base as the help does, and the affected items as JSON.
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("Changed from the last commit to the working tree")
            && r.stdout.contains("Affected downstream (links away)"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["impact", "--format", "json"]).json();
    let changed: Vec<(String, String)> = j["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let key = c["item"]["key"].as_str().or(c["item"]["title"].as_str());
            (c["change"].as_str().unwrap().into(), key.unwrap().into())
        })
        .collect();
    assert_eq!(
        changed,
        [
            ("modified".into(), "SYS-BRK-1".into()),
            ("added".into(), "N".into()),
            ("removed".into(), "SW-BRK-2".into()),
        ],
        "{j}"
    );
    let affected: Vec<String> = j["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| format!("{} {} {}", a["distance"], a["item"]["file"], a["via"]))
        .collect();
    assert_eq!(
        affected,
        [
            "1 \"requirements/software/brake-sw.md\" \"SYS-BRK-1\"",
            "1 \"tests/test_latency.cpp\" \"SYS-BRK-1\"",
            "1 \"tests/test_light.py\" \"SW-BRK-2\"",
        ],
        "{j}"
    );
    // Limited to a directory, from a subdirectory.
    let r = tyr(&p.join("requirements"), &["impact", "system"]);
    assert!(
        r.stdout.contains("Scope: requirements/system/"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("modified  SYS-BRK-1") && !r.stdout.contains("SW-BRK-2 "),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["log", "SYS-BRK-1"]);
    assert!(
        r.stdout.contains("uncommitted changes") && r.stdout.contains("First"),
        "{}",
        r.stdout
    );
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Second"]));
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    let summaries: Vec<&str> = j["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["summary"].as_str().unwrap())
        .collect();
    assert_eq!(summaries, ["Second", "First"]);
    assert_eq!(j["uncommitted"], false);
    assert_eq!(
        tyr(p, &["log", "SYS-BRK-2", "--format", "json"]).json()["commits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Between two commits gives the same changes.
    let j = tyr(
        p,
        &[
            "impact", "--base", "HEAD~1", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 3, "{j}");
    assert_eq!(j["head"], "HEAD");
    let r = tyr(p, &["impact", "--base", "nope"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
}

/// <tyr-item id="e1e92c70-0b45-4e66-8695-d3b560239064" type="integrationtest">
/// A review alone is not a change of the item: `impact` and `log` list it as reviewed,
/// affecting nothing, in text and JSON.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// </tyr-item>
#[test]
fn a_review_shows_as_reviewed() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md").replace(
        "the brake software shall command the actuator",
        "the brake software shall command the brake actuator",
    );
    std::fs::write(p.join("requirements/software/brake-sw.md"), sw).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["review", "1cb97a70", "--to", "SW-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout.contains("  reviewed  1cb97a70")
            && r.stdout.contains("tests/test_latency.cpp:")
            && !r.stdout.contains("modified")
            && !r.stdout.contains("affects nothing"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert_eq!(j["changed"][0]["change"], "reviewed", "{j}");
    assert_eq!(j["changed"][0]["affects"], false, "{j}");
    assert_eq!(j["affected"], json!([]), "{j}");
    let r = tyr(p, &["log"]);
    assert!(r.stdout.contains("  reviewed  1cb97a70"), "{}", r.stdout);
}

/// <tyr-item id="c435613b-767e-446e-92c6-fadd75a7eb09" type="integrationtest">
/// `tyr diff` in a git repository: one item, paths and the whole project; the working
/// tree, one commit and two revisions; the three layouts; only some parts or fields;
/// ignoring whitespace; JSON; the exit code on request; the hint for an item with no
/// uncommitted change; an item that has been removed; refused without version control,
/// for an item of another project, and for a version given as the item (pointed to
/// `--base`).
/// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn diff_with_git() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["diff", "SYS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let file = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, file);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(p.join(file), text.replacen(from, to, 1)).unwrap();
    };

    // Nothing to compare yet.
    let r = tyr(p, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("No item changed from"), "{}", r.stdout);
    let r = tyr(p, &["diff", "SYS-BRK-1", "--exit-code"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .contains("SYS-BRK-1 has no uncommitted changes. It last changed in")
            && r.stdout.contains("First (tyr diff SYS-BRK-1 -c "),
        "{}",
        r.stdout
    );

    edit(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    edit(
        "The brake controller shall apply the brakes when the driver presses the brake pedal.",
        "The brake controller shall apply the brakes\nwithin 100 ms of the driver pressing the brake pedal.",
    );
    assert!(git(p, &["commit", "-q", "-am", "Second"]));
    edit(
        "<tyr-link type=\"satisfies\" target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\" reviewed=\"v2:sha256:32a23fb8ddf780a0\"/>\n",
        "",
    );
    let text = read(p, file);
    let cut = text.find("```xml tyr\n<tyr-item id=\"90d90628").unwrap();
    std::fs::write(p.join(file), &text[..cut]).unwrap();

    // The working tree: one link gone from SYS-BRK-1, SYS-BRK-2 removed.
    let r = tyr(p, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(out.contains("Second  →  working tree"), "{out}");
    assert!(out.contains("modified  SYS-BRK-1"), "{out}");
    assert!(out.contains("- satisfies → CUS-BRK-2"), "{out}");
    assert!(out.contains("[tyr/brake-customer-reqs]"), "{out}");
    assert!(out.contains("removed   SYS-BRK-2"), "{out}");
    assert!(
        out.contains("- asil: B") && out.contains("-### Brake light"),
        "{out}"
    );
    assert_eq!(tyr(p, &["diff", "--exit-code"]).code, 1);
    assert_eq!(tyr(p, &["diff", "SW-BRK-1", "--exit-code"]).code, 0);
    // In summary: field names and that the text changed, no values or lines.
    let r = tyr(p, &["diff", "--summary"]);
    let out = &r.stdout;
    assert!(
        out.contains("removed   SYS-BRK-2")
            && out.contains("~ asil")
            && out.contains("text changed")
            && !out.contains("- asil: B")
            && !out.contains("-### Brake light"),
        "{out}"
    );
    // Paths limit it; an item that is gone is still found.
    let r = tyr(p, &["diff", "requirements/software"]);
    assert!(
        r.stdout
            .contains("No item in requirements/software/ changed"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "requirements/system", "--only", "links"]);
    assert!(
        r.stdout.contains("- satisfies → CUS-BRK-2") && !r.stdout.contains("-### Brake light"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "SYS-BRK-2", "--field", "asil"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("removed   SYS-BRK-2") && r.stdout.contains("- asil: B"),
        "{}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("links") && !r.stdout.contains("status"),
        "{}",
        r.stdout
    );

    // One commit, in each layout.
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(out.contains("before ") && out.contains("Second\n"), "{out}");
    assert!(out.contains("~ status: approved → review"), "{out}");
    assert!(out.contains("@@ -1,6 +1,7 @@"), "{out}");
    assert!(
        out.contains("\n-The brake controller shall apply the brakes when the driver presses")
            && out.contains("\n+The brake controller shall apply the brakes\n+within 100 ms"),
        "{out}"
    );
    assert!(out.contains("\n ### Brake on pedal press\n"), "{out}");
    let same = tyr(
        p,
        &["diff", "SYS-BRK-1", "--base", "HEAD~1", "--head", "HEAD"],
    );
    assert!(
        same.stdout.contains("~ status: approved → review"),
        "{}",
        same.stdout
    );
    assert!(same.stdout.contains("First  →  "), "{}", same.stdout);
    // No context lines.
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "-U", "0"]);
    assert!(r.stdout.contains("@@ -3,1 +3,2 @@"), "{}", r.stdout);
    assert!(
        !r.stdout.contains("\n ### Brake on pedal press"),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "--style", "words"]);
    assert!(
        r.stdout.contains(
            "apply the brakes\n[-when-] {+within 100 ms of+} the driver [-presses-] {+pressing+} the brake pedal."
        ),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &["diff", "SYS-BRK-1", "-c", "HEAD", "--style", "side-by-side"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let row = r
        .stdout
        .lines()
        .find(|l| l.contains("when the driver presses"))
        .unwrap_or_else(|| panic!("{}", r.stdout));
    let (left, right) = row.split_once(" │ ").unwrap();
    assert!(left.starts_with("- The brake controller"), "{row}");
    assert_eq!(
        right, "+ The brake controller shall apply the brakes",
        "{row}"
    );
    assert!(
        r.stdout.contains("\n  ### Brake on pedal press"),
        "{}",
        r.stdout
    );

    // A paragraph that was only wrapped differently is no change when asked.
    let wrapped = read(p, file).replace("apply the brakes\nwithin", "apply\nthe brakes within");
    std::fs::write(p.join(file), wrapped).unwrap();
    let r = tyr(p, &["diff", "SYS-BRK-1", "--only", "text"]);
    assert!(r.stdout.contains("+the brakes within"), "{}", r.stdout);
    let r = tyr(
        p,
        &["diff", "SYS-BRK-1", "--only", "text", "-w", "--exit-code"],
    );
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("No text of SYS-BRK-1 changed from ")
            && r.stdout.contains(" (its links and white space did)."),
        "{}",
        r.stdout
    );

    // JSON carries the same, structured.
    let j = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "--format", "json"]).json();
    assert_eq!(j["vcs"], "git");
    assert_eq!(j["head"]["commit"]["summary"], "Second");
    let item = &j["items"][0];
    assert_eq!(item["change"], "modified");
    assert_eq!(item["item"]["key"], "SYS-BRK-1");
    assert_eq!(item["fields"][0]["name"], "status");
    assert_eq!(item["fields"][0]["old"], "approved");
    let lines = item["text"]["hunks"][0]["lines"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l["op"] == "insert" && l["new_line"] == 4)
    );
    assert!(lines.iter().any(|l| l["op"] == "delete"
        && l["segments"].as_array().is_some_and(|s| !s.is_empty())));
    assert!(item["text"].get("old").is_none());

    // What cannot be compared: an external project's item without a history.
    let r = tyr(p, &["diff", "CUS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("project 'tyr/brake-customer-reqs' sets no `vcs:`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["diff", "NOPE-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no item 'NOPE-1'") && !r.stderr.contains("is a version"),
        "{}",
        r.stderr
    );
    // A version where the item goes: pointed to --base.
    let r = tyr(p, &["diff", "HEAD~1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("; 'HEAD~1' is a version: compare with it by `tyr diff --base HEAD~1`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["diff", "SYS-BRK-1", "--field", "nope"]);
    assert!(r.stderr.contains("no field 'nope'"), "{}", r.stderr);
    assert_ne!(tyr(p, &["diff", "-c", "HEAD", "--base", "HEAD"]).code, 0);
    assert_ne!(tyr(p, &["diff", "--only", "nope"]).code, 0);

    // A link reviewed again is shown as reviewed, not as a change of how it is written.
    assert!(git(p, &["commit", "-qam", "Third"]));
    let r = tyr(p, &["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(p, &["diff", "SW-BRK-1", "--format", "json"]).json();
    let item = &j["items"][0];
    assert_eq!(item["links"][0]["change"], "reviewed", "{j}");
    assert!(item.get("formatting_only").is_none(), "{j}");
    let r = tyr(p, &["diff", "SW-BRK-1"]);
    assert!(r.stdout.contains("(reviewed)"), "{}", r.stdout);
}

/// <tyr-item id="2fa0aca6-b9e1-4194-9048-5203a2eb01ca" type="integrationtest">
/// `tyr log -p`: each commit as a rule with the item's diff behind a gutter, for an item
/// and for paths; the uncommitted changes first; the diff options imply `-p` and filter
/// the commits; the layouts of `tyr diff`; JSON with the diffs; `tyr log` without `-p`
/// as before.
/// <tyr-link type="verifies" target="5dcfb12d-9802-40e9-833c-8d870dc318b7"></tyr-link>
/// </tyr-item>
#[test]
fn log_with_diffs() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let file = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, file);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(p.join(file), text.replacen(from, to, 1)).unwrap();
    };
    edit("when the driver presses", "as soon as the driver presses");
    assert!(git(p, &["commit", "-q", "-am", "Second"]));
    edit(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    assert!(git(p, &["commit", "-q", "-am", "Third"]));
    edit("as soon as the driver presses", "once the driver presses");

    // Without -p: as before.
    let plain = tyr(p, &["log", "SYS-BRK-1"]);
    let lines: Vec<&str> = plain.stdout.lines().collect();
    assert_eq!(lines.len(), 5, "{}", plain.stdout);
    assert!(lines[0].starts_with("SYS-BRK-1 "), "{}", plain.stdout);
    assert_eq!(lines[1], "  uncommitted changes");
    assert!(
        lines[2].ends_with("  Third  tyr") && lines[2].starts_with("  "),
        "{}",
        plain.stdout
    );
    assert!(!plain.stdout.contains('━') && !plain.stdout.contains('│'));

    // An item's log with diffs.
    let r = tyr(p, &["log", "SYS-BRK-1", "-p"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    let rules: Vec<&str> = out.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 4, "{out}");
    assert!(rules[0].starts_with("━━ uncommitted changes ━━"), "{out}");
    assert!(
        rules[1].contains("  Third  tyr ━━") && rules[1].chars().count() == 80,
        "{out}"
    );
    assert!(rules[3].contains("  First  tyr ━━"), "{out}");
    // Each rule follows an empty line, and the diff lines stand behind the gutter.
    assert!(out.contains("\n\n━━ uncommitted changes"), "{out}");
    let third = out.split("━━ ").nth(2).unwrap();
    assert!(
        third.contains("\n  modified  SYS-BRK-1 ")
            && third.contains("\n  │ fields\n  │ ~ status: approved → review\n"),
        "{third}"
    );
    assert!(!third.contains("│ text"), "{third}");
    let second = out.split("━━ ").nth(3).unwrap();
    assert!(
        second.contains("\n  │ text\n  │ @@ -1,6 +1,6 @@\n")
            && second.contains("\n  │ -The brake controller shall apply the brakes when")
            && second.contains("\n  │ +The brake controller shall apply the brakes as soon as"),
        "{second}"
    );
    assert!(
        out.split("━━ ")
            .nth(4)
            .unwrap()
            .contains("\n  added     SYS-BRK-1 "),
        "{out}"
    );
    for line in out.lines().skip(1).filter(|l| !l.is_empty()) {
        assert!(
            line.starts_with("━━ ") || line.starts_with("  │") || line.starts_with("  "),
            "{line}"
        );
    }

    // The diff options imply -p and filter the commits; -n counts those shown.
    let r = tyr(p, &["log", "SYS-BRK-1", "--field", "status"]);
    let rules: Vec<&str> = r.stdout.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 2, "{}", r.stdout);
    assert!(
        rules[0].contains("  Third  ") && rules[1].contains("  First  "),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--only", "text", "-n", "2"]);
    let rules: Vec<&str> = r.stdout.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 3, "{}", r.stdout);
    assert!(
        rules[0].contains("uncommitted changes") && rules[2].contains("  First  "),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--style", "words", "-n", "1"]);
    assert!(
        r.stdout.contains(
            "  │ The brake controller shall apply the brakes [-as soon as-] {+once+} the driver"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "-U", "0", "-n", "1"]);
    assert!(r.stdout.contains("│ @@ -3,1 +3,1 @@"), "{}", r.stdout);
    let r = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "-p",
            "--style",
            "side-by-side",
            "-n",
            "1",
        ],
    );
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("  │ - The brake controller") && l.contains(" │ + The brake")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--field", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no field 'nope'"), "{}", r.stderr);

    // Paths and the whole project.
    let r = tyr(p, &["log", "requirements/system", "-p", "-n", "1"]);
    let out = &r.stdout;
    assert!(
        out.starts_with("Scope: requirements/system/\n\n━━ uncommitted changes"),
        "{out}"
    );
    assert_eq!(
        out.lines().filter(|l| l.starts_with("━━ ")).count(),
        2,
        "{out}"
    );
    assert!(out.contains("  Third  tyr ━━"), "{out}");
    let r = tyr(p, &["log", "-p"]);
    let first = r.stdout.split("━━ ").last().unwrap().to_string();
    assert!(
        first.contains("  added     SW-BRK-1 ") && first.contains("  added     SYS-BRK-2 "),
        "{first}"
    );
    assert!(first.contains("  │ + satisfies → CUS-BRK-3"), "{first}");
    let r = tyr(p, &["log", "requirements/software", "--field", "status"]);
    assert_eq!(
        r.stdout.lines().filter(|l| l.starts_with("━━ ")).count(),
        1,
        "{}",
        r.stdout
    );

    // JSON carries the diffs.
    let j = tyr(p, &["log", "SYS-BRK-1", "-p", "--format", "json"]).json();
    assert_eq!(j["working_tree_diffs"][0]["change"], "modified");
    assert_eq!(j["commits"][0]["summary"], "Third");
    assert_eq!(j["commits"][0]["diffs"][0]["fields"][0]["new"], "review");
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    assert!(j.get("working_tree_diffs").is_none());
    assert!(j["commits"][0].get("diffs").is_none());
}

/// <tyr-item id="1d32a701-bbee-4ed7-a41a-5de9158eed53" type="integrationtest">
/// In a git repository, `log` without an item lists the commits that changed items, newest
/// first, each with those items, after uncommitted changes; commits that change no item
/// are left out, also when they move items; paths, globs and `-n` limit it; one argument
/// that is not a path is an item.
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn project_log_with_git() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));

    // Change SYS-BRK-1's text, remove SW-BRK-2, add a note.
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "within 100 ms of the driver pressing the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md");
    let a = sw.find("```xml tyr\n<tyr-item id=\"53f01fb8").unwrap();
    let b = a + sw[a..].find("</tyr-item>\n```\n").unwrap() + "</tyr-item>\n```\n".len();
    std::fs::write(
        p.join("requirements/software/brake-sw.md"),
        format!("{}{}", &sw[..a], &sw[b..]),
    )
    .unwrap();
    assert_eq!(
        tyr(p, &["create", "note", "notes.md", "--title", "N"]).code,
        0
    );
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Second"]));
    // Text outside every item, moving the items below it: no item changed.
    let sys = read(p, "requirements/system/brake.md").replace(
        "# System requirements: braking\n",
        "# System requirements: brakes\n\nAn introduction\nof two lines.\n",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    assert!(git(p, &["commit", "-q", "-am", "Heading"]));
    let j = tyr(
        p,
        &[
            "impact", "--base", "HEAD~1", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 0, "{j}");

    let changes = |c: &serde_json::Value| -> Vec<String> {
        c.as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let i = &c["item"];
                let name = i["key"].as_str().or(i["title"].as_str()).unwrap();
                format!("{} {name}", c["change"].as_str().unwrap())
            })
            .collect()
    };
    let j = tyr(p, &["log", "--format", "json"]).json();
    let commits = j["commits"].as_array().unwrap();
    let summaries: Vec<&str> = commits
        .iter()
        .map(|c| c["summary"].as_str().unwrap())
        .collect();
    assert_eq!(summaries, ["Second", "First"], "{j}");
    assert_eq!(
        changes(&commits[0]["changed"]),
        ["added N", "removed SW-BRK-2", "modified SYS-BRK-1"],
        "{j}"
    );
    assert!(
        changes(&commits[1]["changed"])
            .iter()
            .all(|c| c.starts_with("added ")),
        "{j}"
    );
    assert!(
        j.get("working_tree").is_none() && j.get("scope").is_none(),
        "{j}"
    );
    assert_eq!(
        tyr(p, &["log", "-n", "1", "--format", "json"]).json()["commits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Limited to a directory, from a subdirectory, and by a glob.
    let r = tyr(&p.join("requirements"), &["log", "system"]);
    assert!(
        r.stdout.contains("Scope: requirements/system/"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("modified  SYS-BRK-1") && !r.stdout.contains("SW-BRK-2 "),
        "{}",
        r.stdout
    );
    let j = tyr(
        p,
        &["log", "requirements/**/brake-sw.md", "--format", "json"],
    )
    .json();
    assert_eq!(
        changes(&j["commits"][0]["changed"]),
        ["removed SW-BRK-2"],
        "{j}"
    );

    // Uncommitted changes come first.
    let sys = read(p, "requirements/system/brake.md").replace("100 ms", "80 ms");
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let r = tyr(p, &["log"]);
    assert!(
        r.stdout
            .starts_with("uncommitted changes\n  modified  SYS-BRK-1"),
        "{}",
        r.stdout
    );

    // One argument that is not a path is an item; the item log is unchanged.
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["item"]["key"], "SYS-BRK-1");
    assert_eq!(j["uncommitted"], true);
    assert_eq!(j["commits"].as_array().unwrap().len(), 2, "{j}");
    let r = tyr(p, &["log", "nope"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("no item, file or directory 'nope'"),
        "{}",
        r.stderr
    );
    // A query given as one: `diff` takes it with `-q`, which `log` has not.
    let r = tyr(p, &["diff", "asil == \"D\""]);
    assert!(
        r.stderr.contains(&tyr_core::shell::command_here(
            "To filter with a query, use -q 'asil == \"D\"'"
        )),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="036b8c84-1311-4eed-acb4-a8d7a4a15254" type="integrationtest">
/// Without `vcs:` in the model, or with `vcs: git` outside a repository, `impact` and
/// `log` fail and say what to do; `init` sets `vcs: git` inside a repository only.
/// <tyr-link type="verifies" target="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9"></tyr-link>
/// <tyr-link type="verifies" target="b3159d90-1ad6-4bfe-b206-039018dfd8c8"></tyr-link>
/// </tyr-item>
#[test]
fn history_needs_version_control() {
    let d = example();
    let p = d.path();
    for args in [&["impact"][..], &["log", "SYS-BRK-1"][..], &["log"][..]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(r.stderr.contains("add `vcs: git`"), "{}", r.stderr);
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let r = tyr(p, &["impact"]);
    assert!(
        r.stderr.contains("not inside a git work tree"),
        "{}",
        r.stderr
    );
    // git cannot be run at all.
    let out = tyr_core::vcs::command_outside_repository(env!("CARGO_BIN_EXE_tyr"))
        .arg("impact")
        .current_dir(p)
        .env("PATH", "")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("cannot run git"), "{err}");
    std::fs::write(
        p.join("tyr-model.yaml"),
        read(p, "tyr-model.yaml").replace("vcs: git", "vcs: svn"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stderr
            .contains("unknown vcs 'svn'; expected one of: git, none"),
        "{}",
        r.stderr
    );

    let e = tempfile::tempdir().unwrap();
    assert_eq!(tyr(e.path(), &["init"]).code, 0);
    assert!(read(e.path(), "tyr-model.yaml").contains("\nvcs: none\n"));
    if git(e.path(), &["--version"]) {
        let e = tempfile::tempdir().unwrap();
        assert!(git(e.path(), &["init", "-q"]));
        let r = tyr(e.path(), &["init"]);
        assert!(r.stdout.contains("found a git repository"), "{}", r.stdout);
        assert!(read(e.path(), "tyr-model.yaml").contains("\nvcs: git\n"));
    }
}

/// <tyr-item id="9c3089f9-7b70-4d59-92a0-c840ebe19348" type="integrationtest">
/// `diff` of a multiple field names the values added and removed, and values only
/// reordered are no change.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn diff_multiple_fields() {
    let d = market_project();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let t = read(p, "reqs.md").replacen(r#"market="eu, uk""#, r#"market="uk,eu""#, 1);
    std::fs::write(p.join("reqs.md"), t).unwrap();
    let r = tyr(p, &["diff", "R-1"]);
    assert!(
        r.stdout
            .contains("only the way the item is written changed")
            && !r.stdout.contains("market"),
        "{}",
        r.stdout
    );

    assert_eq!(tyr(p, &["set", "R-1", "market=us,eu"]).code, 0);
    let r = tyr(p, &["diff"]);
    assert!(r.stdout.contains("~ market: +us -uk"), "{}", r.stdout);
    let r = tyr(p, &["diff", "--format", "json"]);
    let s = r.stdout;
    assert!(
        s.contains(r#""added": ["#) && s.contains(r#""removed": ["#),
        "{s}"
    );
}

/// <tyr-item id="ae81d76f-dfe7-431e-bece-6e432eb4db90" type="integrationtest">
/// A field whose value is long, in `diff`, `log -p` and the change report: the word changed at
/// its end is shown below the field's name, by lines or by words, while JSON gives both values
/// whole.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn diff_long_field() {
    let d = market_project();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml").replacen(
        "    fields:\n",
        "    fields:\n      - {name: why, type: markdown}\n",
        1,
    ) + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let long = "it goes on for a while ".repeat(130);
    let r = tyr(p, &["set", "R-1", &format!("why={long}first")]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    assert_eq!(tyr(p, &["set", "R-1", &format!("why={long}last")]).code, 0);
    for cmd in [&["diff"][..], &["log", "-p"]] {
        let r = tyr(p, cmd);
        assert!(r.stdout.contains("~ why:\n"), "{}", r.stdout);
        for end in ["-it goes", "+it goes", "while first\n", "while last\n"] {
            assert!(r.stdout.contains(end), "{end}: {}", r.stdout);
        }
    }
    let r = tyr(p, &["diff", "--style", "words"]);
    assert!(
        r.stdout.contains("while [-first-] {+last+}\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["report", "--base", "HEAD"]);
    assert!(
        r.stdout.contains("- `why`:\n\n  > it goes")
            && r.stdout.contains("<del>first</del> <ins>last</ins>"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    let f = &v["items"][0]["fields"][0];
    assert_eq!(f["new"], format!("{long}last"));
    assert_eq!(f.as_object().unwrap().len(), 3, "name, old, new: {f}");
}

/// <tyr-item id="8fdd1d8e-848d-4749-bcdb-8628d843f9a2" type="integrationtest">
/// A paragraph and an entry of a list removed from a text that stays have their own lines in
/// each output that shows it: `diff` by words, the release notes, and the change report as
/// Markdown, as a page and in `words` of its JSON; with CR LF the same.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn removed_lines_stay_lines() {
    let text = "\n\nLit when:\n\n- pressed;\n- held;\n- braking.\n\nIt dims.\n\nIt fades.\n\n";
    let now = "\n\nLit when:\n\n- pressed;\n- braking.\n\nIt fades.\n\n";
    for ends in ["\n", "\r\n"] {
        let d = market_project();
        let p = d.path();
        if !git(p, &["--version"]) {
            eprintln!("git is not installed: skipped");
            return;
        }
        let model = read(p, "tyr-model.yaml") + "vcs: git\n";
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let file = |text: &str| {
            format!(
                "# Lamp\n\n<tyr-item id=\"{LAMP}\" type=\"req\">\n\n### Lamp{text}</tyr-item>\n"
            )
            .replace('\n', ends)
        };
        std::fs::write(p.join("lamp.md"), file(text)).unwrap();
        assert!(git(p, &["init", "-q"]));
        assert!(git(p, &["config", "core.autocrlf", "false"]));
        assert!(git(p, &["add", "-A"]));
        assert!(git(p, &["commit", "-q", "-m", "First"]));
        std::fs::write(p.join("lamp.md"), file(now)).unwrap();
        let shown = |args: &[&str], want: &str| {
            let r = tyr(p, args);
            let out = r.stdout.replace("\r\n", "\n");
            assert!(out.contains(want), "{args:?} {ends:?}: {out}{}", r.stderr);
        };
        shown(
            &["diff", "--style", "words"],
            "- pressed;\n[-- held;-]\n- braking.\n\n[-It dims.-]\n\nIt fades.\n",
        );
        let marked = "> - pressed;\n> - <del>held;</del>\n> - braking.\n>\n> <del>It dims.</del>\n>\n> It fades.\n";
        shown(&["report", "--base", "HEAD"], marked);
        shown(&["diff", "--base", "HEAD", "--markdown"], marked);
        shown(
            &["report", "--base", "HEAD", "--format", "html"],
            "- pressed;\n- <del>held;</del>\n- braking.\n\n<del>It dims.</del>\n\nIt fades.\n",
        );
        let r = tyr(p, &["report", "--base", "HEAD", "--format", "json"]);
        let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
        let words = v["changed"]["rows"][0]["text"]["words"].as_array();
        let gone: Vec<&str> = (words.expect(&r.stdout).iter())
            .filter(|w| w["op"] == "delete")
            .map(|w| w["text"].as_str().unwrap())
            .collect();
        assert_eq!(gone, ["- held;\n", "It dims.\n\n"]);
    }
}
const LAMP: &str = "f47d0c52-a03c-4a2a-978b-f94f4fdc67d0";

/// <tyr-item id="3e8d1c47-9b2a-4f65-8c0e-7a4d2b9f6e15" type="integrationtest">
/// `log` and `diff` of the whole project show what commits did to the model, a line each,
/// and the external project's changes, marked with its project; a commit of the repository
/// both share is one entry, also when a clock set wrong dates the commit after it earlier,
/// and the external's uncommitted changes head the log.
/// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn history_of_model_and_externals() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (home, regs) = (top.join("home"), top.join("regs"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&regs).unwrap();
    let model = concat!(
        "id: home\nvcs: git\nexternals:\n  - {id: acme/regs, path: ../regs}\n",
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
        "links:\n  - {name: complies_with, from: req, to: 'acme/regs:obligation'}\n"
    );
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
        regs.join("tyr-model.yaml"),
        concat!(
            "id: acme/regs\nvcs: git\nitems:\n  - name: obligation\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n"
        ),
    )
    .unwrap();
    let c1 = "aaaaaaaa-0000-4000-8000-000000000002";
    std::fs::write(
        regs.join("regs.md"),
        format!(
            "<tyr-item id=\"{c1}\" type=\"obligation\" key=\"EU-1-C1\">\nThe brake shall hold 18 %.\n</tyr-item>\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("reqs.md"),
        format!(
            "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\nHold on a slope.\n<tyr-link type=\"complies_with\" target=\"{c1}\" project=\"acme/regs\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    assert!(git(&top, &["init", "-q"]));
    assert!(git(&top, &["add", "-A"]));
    assert!(git_at(
        &top,
        "2026-01-01T10:00:00+00:00",
        &["commit", "-q", "-m", "First"]
    ));
    let amend = |from: &str, to: &str| {
        let text = read(&regs, "regs.md").replace(from, to);
        std::fs::write(regs.join("regs.md"), text).unwrap();
    };
    amend("18 %", "20 %");
    // Commits of the two projects are listed by date.
    assert!(git_at(
        &top,
        "2026-01-02T10:00:00+00:00",
        &["commit", "-q", "-am", "Amend"]
    ));
    std::fs::write(
        home.join("tyr-model.yaml"),
        model.replace(
            "'acme/regs:obligation'}",
            "'acme/regs:obligation', review: true}",
        ),
    )
    .unwrap();
    assert!(git_at(
        &top,
        "2026-01-03T10:00:00+01:00",
        &["commit", "-q", "-am", "Review"]
    ));

    let out = tyr(&home, &["log"]).stdout;
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].contains("Review"), "{out}");
    assert_eq!(
        lines[1].split_whitespace().collect::<Vec<_>>().join(" "),
        "model links[complies_with].review: (none) → true",
        "{out}"
    );
    assert!(lines[2].contains("Amend"), "{out}");
    assert!(
        lines[3].contains("modified")
            && lines[3].contains("EU-1-C1")
            && lines[3].contains("[acme/regs]"),
        "{out}"
    );
    // The first commit, shared by both projects, is one entry with the items of both.
    assert_eq!(out.matches("First").count(), 1, "{out}");
    assert!(
        out.contains("added     R-1") && out.contains("added     EU-1-C1"),
        "{out}"
    );

    let j = tyr(
        &home,
        &[
            "diff", "--base", "HEAD~2", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(
        j["model"][0], "links[complies_with].review: (none) → true",
        "{j}"
    );
    assert_eq!(j["items"][0]["item"]["project"], "acme/regs", "{j}");
    assert_eq!(j["items"][0]["item"]["key"], "EU-1-C1", "{j}");
    let out = tyr(&home, &["diff", "-c", "HEAD~1"]).stdout;
    assert!(out.contains("+The brake shall hold 20 %."), "{out}");

    amend("20 %", "22 %");
    let out = tyr(&home, &["log", "-n", "1"]).stdout;
    assert!(
        out.starts_with("uncommitted changes\n") && out.contains("EU-1-C1"),
        "{out}"
    );

    // A clock set wrong: a commit dated before the one it follows still comes first, and
    // a commit of both projects stays one entry.
    let reqs = read(&home, "reqs.md").replace("Hold on a slope.", "Hold on any slope.");
    std::fs::write(home.join("reqs.md"), reqs).unwrap();
    assert!(git_at(
        &top,
        "2026-01-11T10:00:00+00:00",
        &["commit", "-q", "-am", "Both"]
    ));
    amend("22 %", "24 %");
    assert!(git_at(
        &top,
        "2026-01-09T10:00:00+00:00",
        &["commit", "-q", "-am", "Skewed"]
    ));
    let out = tyr(&home, &["log"]).stdout;
    assert_eq!(out.matches("Both").count(), 1, "{out}");
    assert!(out.find("Skewed") < out.find("Both"), "{out}");
}

/// <tyr-item id="8b768b9b-06eb-4885-978b-536c062d67cc" type="integrationtest">
/// `tyr log` stops at its depth and says how far back it read and how to go on; the
/// answers read one after another with `--next` list what one long answer lists, for the
/// project (an external project's commits in the same repository interleaved) and for an
/// item, with a filter too, also when a commit is made in between and when the item's
/// file moved since; a depth of 0 gives no commit and a `next` from the newest, a limit of 0 is refused; the last
/// answer gives no `next`; a `next` tyr did not give, one for another log, or one of
/// another repository, is refused.
/// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn log_goes_on_where_it_stopped() {
    let d = example();
    let (top, p) = (d.top(), d.path());
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    // One repository for both projects: the customer's commits are listed too.
    assert!(git(top, &["init", "-q"]));
    assert!(git(top, &["add", "-A"]));
    assert!(git(top, &["commit", "-q", "-m", "First"]));
    let edit = |dir: &std::path::Path, file: &str, from: &str, to: &str| {
        let text = read(dir, file);
        assert!(text.contains(from), "no '{from}' in {file}");
        std::fs::write(dir.join(file), text.replacen(from, to, 1)).unwrap();
    };
    let customer = top.join("brake-customer-reqs");
    // Changes to SYS-BRK-1, to a customer requirement and to no item, in turn.
    let mut last = [String::new(), String::new()];
    for n in 0..12 {
        let k = n % 3;
        if k == 2 {
            std::fs::write(p.join("notes.txt"), format!("{n}\n")).unwrap();
        } else {
            let (dir, file) = if k == 0 {
                (p, "requirements/system/brake.md")
            } else {
                (customer.as_path(), "requirements/customer.md")
            };
            let to = format!(" ({n})");
            edit(
                dir,
                file,
                &format!("the brake pedal{}.", last[k]),
                &format!("the brake pedal{to}."),
            );
            last[k] = to;
        }
        assert!(git(top, &["add", "-A"]));
        assert!(git(top, &["commit", "-q", "-m", &format!("Change {n}")]));
    }
    let ids = |j: &serde_json::Value| -> Vec<String> {
        (j["commits"].as_array().unwrap().iter())
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    // All of it, then page by page: the same commits.
    let pages = |first: &[&str]| -> Vec<String> {
        let mut all = Vec::new();
        let mut next: Option<String> = None;
        for _ in 0..50 {
            let mut args: Vec<&str> = first.to_vec();
            args.extend(["--format", "json"]);
            if let Some(n) = &next {
                args.extend(["--next", n.as_str()]);
            }
            let j = tyr(p, &args).json();
            all.extend(ids(&j));
            match j["next"].as_str() {
                Some(n) => next = Some(n.to_string()),
                None => return all,
            }
        }
        panic!("the log did not end");
    };
    let full = ids(&tyr(
        p,
        &["log", "--depth", "all", "-n", "100", "--format", "json"],
    )
    .json());
    assert_eq!(full.len(), 9, "{full:?}");
    assert_eq!(pages(&["log", "--depth", "3", "-n", "100"]), full);
    assert_eq!(pages(&["log", "--depth", "100", "-n", "2"]), full);
    assert_eq!(pages(&["log", "--depth", "1", "-n", "1"]), full);
    let item = ids(&tyr(
        p,
        &["log", "SYS-BRK-1", "--depth", "all", "--format", "json"],
    )
    .json());
    assert_eq!(item.len(), 5, "{item:?}");
    assert_eq!(pages(&["log", "SYS-BRK-1", "--depth", "2"]), item);
    // With a filter, also with the whole history (more than git counts).
    let text = ids(&tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--only",
            "text",
            "--depth",
            "all",
            "--format",
            "json",
        ],
    )
    .json());
    assert!(!text.is_empty() && text.len() <= item.len(), "{text:?}");
    assert_eq!(
        pages(&["log", "SYS-BRK-1", "--only", "text", "-n", "1"]),
        text
    );
    // Its last commit listed, the history ends: no `next` for an empty answer.
    let n = text.len().to_string();
    let j = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--only",
            "text",
            "-n",
            &n,
            "--format",
            "json",
        ],
    )
    .json();
    assert!(j["next"].is_null(), "{j}");
    // An item's log goes on in the file it was in, though the item moved since.
    let j = tyr(p, &["log", "SYS-BRK-1", "-n", "1", "--format", "json"]).json();
    let mut moved = ids(&j);
    let item_next = j["next"].as_str().unwrap().to_string();

    // The text says how far back it read and how to go on.
    let r = tyr(p, &["log", "--depth", "3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("History read back to "), "{}", r.stdout);
    assert!(r.stdout.contains("(3 commits looked at)"), "{}", r.stdout);
    assert!(
        r.stdout.contains("the same command with `--next ") && r.stdout.contains("`--depth all`"),
        "{}",
        r.stdout
    );
    assert!(!tyr(p, &["log", "--depth", "all"]).stdout.contains("--next"));
    // A depth of 0 looks at no commit; its `next` starts at the newest.
    let j = tyr(p, &["log", "--depth", "0", "--format", "json"]).json();
    assert_eq!(
        (j["looked_at"].as_u64(), ids(&j).len()),
        (Some(0), 0),
        "{j}"
    );
    let zero = j["next"].as_str().unwrap().to_string();
    let j = tyr(p, &["log", "-n", "1", "--next", &zero, "--format", "json"]).json();
    assert_eq!(ids(&j)[..], full[..1], "{j}");
    // A limit of 0 would list nothing either: refused, with what gives that.
    for (args, instead) in [
        (&["log", "-n", "0"][..], "`tyr log --depth 0`"),
        (
            &["log", "SYS-BRK-1", "-n", "0"],
            "`tyr log SYS-BRK-1 --depth 0`",
        ),
    ] {
        let r = tyr(p, args);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        assert!(r.stderr.contains(instead), "{}", r.stderr);
    }
    let r = tyr(p, &["log", "--depth", "0"]);
    assert!(
        r.stdout.contains("No commit looked at (a depth of 0).")
            && !r.stdout.contains("No commit changed"),
        "{}",
        r.stdout
    );
    // With a depth of 0, `next` would not read on: refused.
    let r = tyr(p, &["log", "--depth", "0", "--next", &zero]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("leave the depth out"), "{}", r.stderr);

    // A commit made between two answers changes nothing in the second.
    let j = tyr(p, &["log", "--depth", "4", "--format", "json"]).json();
    let mut both = ids(&j);
    let next = j["next"].as_str().unwrap().to_string();
    edit(
        p,
        "requirements/system/brake.md",
        "the brake pedal",
        "the pedal",
    );
    assert!(git(top, &["commit", "-q", "-am", "Meanwhile"]));
    let j = tyr(
        p,
        &[
            "log", "--depth", "all", "-n", "100", "--next", &next, "--format", "json",
        ],
    )
    .json();
    assert!(
        j["working_tree"].as_array().is_none_or(|w| w.is_empty()),
        "{j}"
    );
    both.extend(ids(&j));
    assert_eq!(both, full);
    assert!(git(
        p,
        &[
            "mv",
            "requirements/system/brake.md",
            "requirements/system/brakes.md"
        ]
    ));
    assert!(git(top, &["commit", "-q", "-m", "Moved"]));
    let j = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--depth",
            "all",
            "--next",
            &item_next,
            "--format",
            "json",
        ],
    )
    .json();
    moved.extend(ids(&j));
    assert_eq!(moved, item);

    // A `next` of another repository is refused, not an empty history.
    let other = example();
    let o = other.path();
    let model = read(o, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(o.join("tyr-model.yaml"), model).unwrap();
    assert!(git(o, &["init", "-q"]));
    assert!(git(o, &["add", "-A"]));
    assert!(git(o, &["commit", "-q", "-m", "Elsewhere"]));
    edit(
        o,
        "requirements/system/brake.md",
        "the brake pedal",
        "the pedal",
    );
    assert!(git(o, &["commit", "-q", "-am", "Elsewhere too"]));
    let j = tyr(o, &["log", "-n", "1", "--format", "json"]).json();
    let elsewhere = j["next"].as_str().unwrap().to_string();
    let r = tyr(p, &["log", "-n", "1", "--next", &elsewhere]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("is not in this repository") && r.stderr.contains("without `--next`"),
        "{}",
        r.stderr
    );

    // Refused: a next tyr did not give, one for another log.
    let r = tyr(p, &["log", "--next", "nonsense"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("run `tyr log` again without `--next`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--next", &next]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is for another log"), "{}", r.stderr);
}

/// <tyr-item id="039834b2-2fea-4691-8496-7e65b1210813" type="integrationtest">
/// An external project's item that changed is compared through the repository that holds
/// it: `diff ITEM --base` from this project and `--project ID diff` show the change,
/// `diff ITEM` names the commit that changed it last, and `review --list` names the version its suspect link was reviewed against; `--project ID`
/// `log` and `impact` read the same repository. Without version control in this project,
/// the item is compared in the external project's own.
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn external_item_diffed_through_its_repository() {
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
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "set",
            "CUS-BRK-2",
            "--replace",
            "150 ms",
            "--with",
            "120 ms",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(top, &["commit", "-q", "-am", "Amend"]));

    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", "HEAD~1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("modified  CUS-BRK-2")
            && r.stdout
                .contains("-The brakes shall start to act no later than 150 ms")
            && r.stdout
                .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "diff",
            "--base",
            "HEAD~1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("modified  CUS-BRK-2"), "{}", r.stdout);
    // Since the last commit nothing changed: the commit that changed it last is named.
    let r = tyr(p, &["diff", "CUS-BRK-2"]);
    assert!(
        r.stdout.contains("CUS-BRK-2 has no uncommitted changes") && r.stdout.contains("Amend"),
        "{}",
        r.stdout
    );

    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let l = &j["links"][0];
    assert_eq!(l["target"]["key"], "CUS-BRK-2", "{j}");
    assert_eq!(l["state"], "suspect", "{j}");
    assert_eq!(l["reviewed_version"]["summary"], "First", "{j}");

    // The external project's log and impact read the same repository.
    let ext = |args: &[&str]| {
        let mut a = vec!["--project", "brake-customer-reqs"];
        a.extend(args);
        let r = tyr(p, &a);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    let log = ext(&["log", "CUS-BRK-2"]);
    assert!(log.contains("Amend"), "{log}");
    assert!(ext(&["log"]).contains("Amend"));
    let impact = ext(&["impact", "--base", "HEAD~1"]);
    assert!(impact.contains("CUS-BRK-2"), "{impact}");

    // This project without version control: the external project's item is compared in
    // the external project's own repository, its revisions named.
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    let model = read(&lib, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(lib.join("tyr-model.yaml"), model).unwrap();
    assert!(git(&lib, &["init", "-q"]));
    assert!(git(&lib, &["add", "-A"]));
    assert!(git(&lib, &["commit", "-q", "-m", "First"]));
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", "HEAD~1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="484b7de6-8f84-484f-90b2-a74e83cff8d2" type="integrationtest">
/// `impact --base` with an external project in a repository of its own: a revision that
/// names another commit there (`HEAD~1`) or none (a commit of this project) leaves its
/// changes out with a note giving the reason and the command that compares it in its
/// own, which runs; without a revision its uncommitted changes count.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_base_with_an_external_in_another_repository() {
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    for dir in [p, lib.as_path()] {
        assert!(git(dir, &["init", "-q"]));
        assert!(git(dir, &["add", "-A"]));
        assert!(git(dir, &["commit", "-q", "-m", "First"]));
    }
    assert!(git(p, &["commit", "-q", "--allow-empty", "-m", "Second"]));
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let changed_keys = |j: &serde_json::Value| -> Vec<String> {
        j["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["item"]["key"].as_str().unwrap_or("").to_string())
            .collect()
    };

    // HEAD~1 here is another commit there: not counted, with the reason.
    let o = tyr_core::vcs::command_outside_repository("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(p)
        .output()
        .unwrap();
    let home = String::from_utf8(o.stdout).unwrap().trim().to_string();
    for base in ["HEAD~1", home.as_str()] {
        let r = tyr(p, &["impact", "--base", base, "--format", "json"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let j = r.json();
        assert!(!changed_keys(&j).contains(&"CUS-BRK-2".to_string()), "{j}");
        let notes = j["notes"].to_string();
        assert!(
            notes.contains(&format!(
                "project 'tyr/brake-customer-reqs': its changes are not counted: it is in \
                 another repository, where {base} is not this project's commit \
                 (`tyr impact --project tyr/brake-customer-reqs` compares it in its own; a \
                 `version` named under `externals` lets later changes be compared here)"
            )),
            "{j}"
        );
    }

    // The hint's command compares it in its own repository.
    let r = tyr(
        p,
        &[
            "impact",
            "--project",
            "brake-customer-reqs",
            "--base",
            "HEAD~1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("CUS-BRK-2"), "{}", r.stdout);

    // Without a revision: its uncommitted changes, against its own last commit.
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("120 ms", "100 ms", 1)).unwrap();
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert!(changed_keys(&j).contains(&"CUS-BRK-2".to_string()), "{j}");
    assert_eq!(j["notes"].as_array().map_or(0, Vec::len), 0, "{j}");
}

/// <tyr-item id="7d1d1b71-9e3c-4fbd-bb86-82b8ece8c6bf" type="integrationtest">
/// An item made of a document's text reads in `tyr diff` as made from the text, its
/// wording unchanged and no line of its text as added, with `(made from the text)` in
/// `tyr log` and `tyr impact` and `prose` in JSON; turned back into text, as turned back.
/// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
/// </tyr-item>
#[test]
fn diff_of_an_item_made_from_the_text() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let file = "requirements/system/brake.md";
    let para = "The brake controller shall hold the vehicle at standstill on a slope.";
    let text = read(p, file).replacen(
        "see the repository README.\n",
        &format!("see the repository README.\n\n{para}\n"),
        1,
    );
    std::fs::write(p.join(file), text).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(
        p,
        &[
            "create",
            "sys_req",
            file,
            "--prose",
            para,
            "-f",
            "key=SYS-BRK-3",
            "-f",
            "asil=B",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["diff"]);
    assert!(
        r.stdout.contains("SYS-BRK-3")
            && r.stdout
                .contains("\n  made from the text, wording unchanged\n")
            && !r.stdout.contains(&format!("+{para}")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "--format", "json"]);
    let v: Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(v["items"][0]["prose"], json!({"removed": 0, "added": 0}));
    assert!(v["items"][0].get("text").is_none(), "{}", r.stdout);
    for cmd in ["log", "impact"] {
        let r = tyr(p, &[cmd]);
        assert!(
            r.stdout
                .lines()
                .any(|l| l.contains("SYS-BRK-3") && l.contains("(made from the text)")),
            "{cmd}: {}",
            r.stdout
        );
    }
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Made"]));
    let r = tyr(p, &["delete", "SYS-BRK-3", "--keep-text"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["diff"]);
    assert!(
        r.stdout
            .contains("\n  turned back into text, wording unchanged\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="2c6e8a14-9b3d-4f70-a5e1-7d0b4c9f3e62" type="integrationtest">
/// A model that takes a field type from a project in the same repository: `diff` lists the
/// change of the taken type made in that project's directory, its own model file
/// unchanged, and `diff --base` reads that project at the base commit; with the project in
/// another repository, `diff` says it was read as it is now.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn taken_definitions_in_the_history() {
    let tmp = tempfile::tempdir().unwrap();
    let top = common::real_path(tmp.path());
    let p_model = |values: &str| {
        format!(
            "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {{name: verdict, type: enum, values: [{values}]}}\n"
        )
    };
    write_file(&top, "p/tyr-model.yaml", &p_model("passed, failed"));
    write_file(
        &top,
        "a/tyr-model.yaml",
        "id: t/a\nvcs: git\nexternals:\n  - {id: t/p, path: ../p, uses: {field_types: [verdict]}}\nitems:\n  - name: req\n    fields:\n      - {name: v, type: verdict}\n",
    );
    if !git(&top, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert!(git(&top, &["add", "-A"]) && git(&top, &["commit", "-qm", "base"]));
    let a = top.join("a");
    write_file(&top, "p/tyr-model.yaml", &p_model("passed, failed, error"));
    let r = tyr(&a, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains(r#"field_types[verdict] (from t/p).values: ["passed","failed"] → ["passed","failed","error"]"#),
        "{}",
        r.stdout
    );
    assert!(git(&top, &["commit", "-qam", "error"]));
    let r = tyr(&a, &["diff", "--base", "HEAD~1", "--head", "HEAD"]);
    assert!(
        r.stdout
            .contains(r#"["passed","failed"] → ["passed","failed","error"]"#),
        "{}",
        r.stdout
    );

    // In a repository of its own, the project is read as it is now.
    std::fs::rename(top.join("p"), top.join("p-own")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let other = common::real_path(elsewhere.path()).join("p");
    std::fs::rename(top.join("p-own"), &other).unwrap();
    assert!(git(&other, &["init", "-q"]) && git(&other, &["add", "-A"]));
    assert!(git(&other, &["commit", "-qm", "own"]));
    write_file(
        &a,
        "tyr-projects.yml",
        &format!("projects:\n  t/p: {:?}\n", other.display().to_string()),
    );
    let r = tyr(&a, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("the definitions taken from t/p are as it is now: it is not in this project's repository"),
        "{}",
        r.stdout
    );
}

/// The rows of `impact` or of one of its lists: distance, `PROJECT:KEY`, link and via.
fn reached(j: &serde_json::Value, list: &str) -> Vec<String> {
    (j[list].as_array().into_iter().flatten())
        .map(|a| {
            let project = a["item"]["project"].as_str().map(|p| format!("{p}:"));
            format!(
                "{} {}{} {} {}",
                a["distance"],
                project.unwrap_or_default(),
                a["item"]["key"].as_str().unwrap(),
                a["link"].as_str().unwrap(),
                a["via"].as_str().unwrap()
            )
        })
        .collect()
}

/// <tyr-item id="ee9a77a2-d662-4d4b-bca3-9e8a9babd0b3" type="integrationtest">
/// In a product, `impact` names the items of the customers that a change reaches, also
/// through an unchanged item and past one that changed itself, with those whose own link
/// goes down to it apart, and sums them up per project; for a removed item likewise, and
/// limited to paths. With a customer not available it says that affected items may be
/// there. A customer sees its own items the change reaches, not those that only refine an
/// upstream one, and nothing of the other customer or of the product's own items. The
/// reports `--since` and `--base` list the same items.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_reaches_the_projects_that_use_it() {
    let Some(d) = used_by_two() else {
        return;
    };
    let (pump, a) = (d.path().join("pump"), d.path().join("cust-a"));
    let impact = |p: &std::path::Path, more: &[&str]| {
        tyr(p, &[&["impact", "--format", "json"], more].concat()).json()
    };
    change(&pump, "reqs/prd.md", "Text of PRD-1", "Another text");
    let j = impact(&pump, &[]);
    let down = [
        "1 PRD-2 needs PRD-1",
        "1 T-1 verifies PRD-1",
        "1 demo/cust-b:B-1 satisfies PRD-1",
        "2 demo/cust-a:A-2 satisfies PRD-2",
    ];
    assert_eq!(reached(&j, "affected"), down);
    assert_eq!(
        reached(&j, "upstream"),
        ["1 demo/cust-a:A-1 allocates PRD-1"]
    );
    let r = tyr(&pump, &["impact", "reqs"]);
    assert!(
        r.stdout
            .ends_with("Reaches demo/cust-b (1 item), demo/cust-a (2 items)\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("Upstream, linked to a change\n"));

    // The customer: its own items, nothing of the other customer's, changed or not.
    change(&d.path().join("cust-b"), "b.md", "Text of B-1", "A secret");
    let j = impact(&a, &[]);
    assert_eq!(reached(&j, "affected"), ["2 A-2 satisfies demo/pump:PRD-2"]);
    assert_eq!(reached(&j, "upstream"), ["1 A-1 allocates demo/pump:PRD-1"]);
    let all = j.to_string();
    for hidden in ["cust-b", "B-1", "secret", "T-1"] {
        assert!(!all.contains(hidden), "{hidden} in {all}");
    }
    // B-1 changed itself: under the changes, and still counted.
    let j = impact(&pump, &[]);
    assert_eq!(reached(&j, "affected"), [down[0], down[1], down[3]]);
    assert_eq!(j["reaches"][0]["project"], "demo/cust-b", "{j}");

    // The reports.
    let head = |flag: &str| tyr(&pump, &["report", flag, "HEAD", "--format", "json"]).json();
    let (since, base) = (head("--since"), head("--base"));
    for part in [&since["since"], &base["impact"]] {
        let names = |list: &str| -> Vec<String> {
            (part[list]["rows"].as_array().unwrap().iter())
                .map(|r| r["item"]["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            names("affected"),
            ["PRD-2", "T-1", "demo/cust-b:B-1", "demo/cust-a:A-2"]
        );
        assert_eq!(names("upstream"), ["demo/cust-a:A-1"]);
    }
    let r = tyr(&pump, &["report", "--base", "HEAD"]);
    assert!(
        r.stdout.contains("| Upstream, linked to a change |"),
        "{}",
        r.stdout
    );

    // Removed: whatever still links to it, by the direction of its link.
    let text = read(&pump, "reqs/prd.md");
    let gone = text.find("</tyr-item>").unwrap() + "</tyr-item>\n\n".len();
    write_file(&pump, "reqs/prd.md", &text[gone..]);
    let j = impact(&pump, &["reqs"]);
    assert_eq!(j["changed"][0]["change"], "removed", "{j}");
    assert_eq!(reached(&j, "affected"), down);
    assert_eq!(
        reached(&j, "upstream"),
        ["1 demo/cust-a:A-1 allocates PRD-1"]
    );
    assert_eq!(
        reached(&impact(&a, &[]), "affected"),
        ["2 A-2 satisfies demo/pump:PRD-2"]
    );

    // A customer that is not there.
    std::fs::rename(d.path().join("cust-b"), d.path().join("away")).unwrap();
    for more in [&[][..], &["reqs"][..]] {
        let j = impact(&pump, more);
        let notes = j["notes"].to_string();
        assert!(
            notes.contains(
                "items affected may be in demo/cust-b, which is not available (see `tyr projects`)"
            ),
            "{notes}"
        );
    }
}

/// <tyr-item id="73e656f8-2513-4e43-90c3-3d7114546cd7" type="integrationtest">
/// `log --since` a date lists the commits after the last one made by then, and names it,
/// for the project, an item and with diffs, and goes on with `--next` from the same one; a
/// side branch merged since is listed though its commit is older; a version works too. A
/// date before the first commit, one to come and a slip are refused in words that help; an
/// external project in its own repository is read from its version then. A clone cut off
/// after the date says how to get the rest, and an external project's is listed whole.
/// <tyr-link type="verifies" target="ec4b6f98-45ac-4ebc-a26c-18cca9b8c6c5"></tyr-link>
/// </tyr-item>
#[test]
fn log_since_a_date() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    let (p, lib) = (top.join("app"), top.join("lib"));
    let ty = "items:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n";
    write_file(
        &lib,
        "tyr-model.yaml",
        &format!("id: demo/lib\nvcs: git\n{ty}"),
    );
    write_file(
        &p,
        "tyr-model.yaml",
        &format!("id: demo/app\nvcs: git\nexternals:\n  - {{id: demo/lib, path: ../lib}}\n{ty}"),
    );
    let commit = |dir: &std::path::Path, n: usize, day: &str, file: &str, text: &str| {
        write_file(
            dir,
            file,
            &format!(
                "<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"req\" key=\"R-{n}\">\n\n# Pump\n\n{text}\n</tyr-item>\n"
            ),
        );
        git(dir, &["add", "-A"]) && git_at(dir, day, &["commit", "-q", "-m", text])
    };
    if !git(&top, &["init", "-q", "app"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert!(git(&top, &["init", "-q", "lib"]));
    assert!(commit(&p, 1, "2026-01-10T12:00:00+00:00", "a.md", "First"));
    assert!(git(&p, &["switch", "-q", "-c", "side"]));
    assert!(commit(&p, 2, "2026-01-11T12:00:00+00:00", "b.md", "Aside"));
    assert!(git(&p, &["switch", "-q", "main"]));
    assert!(commit(&p, 1, "2026-01-12T12:00:00+00:00", "a.md", "Second"));
    assert!(git_at(
        &p,
        "2026-01-20T12:00:00+00:00",
        &["merge", "-q", "--no-ff", "-m", "Join", "side"],
    ));
    assert!(commit(&p, 1, "2026-01-21T12:00:00+00:00", "a.md", "Third"));
    assert!(commit(
        &lib,
        8,
        "2026-01-05T12:00:00+00:00",
        "l.md",
        "Lib old"
    ));
    assert!(commit(
        &lib,
        8,
        "2026-01-22T12:00:00+00:00",
        "l.md",
        "Lib new"
    ));

    let subjects = |args: &[&str]| {
        let r = tyr(&p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let j = r.json();
        let s: Vec<String> = (j["commits"].as_array().unwrap().iter())
            .map(|c| c["summary"].as_str().unwrap().to_string())
            .collect();
        (j, s)
    };
    let json = |more: &[&str]| {
        let mut args = vec!["log", "--format", "json"];
        args.extend(more);
        subjects(&args)
    };
    let (j, s) = json(&["--since", "2026-01-15"]);
    assert_eq!(s, ["Lib new", "Third", "Aside"], "{j}");
    assert_eq!(j["since"]["summary"], "Second", "{j}");
    // The day starts at midnight; a time in it counts, and its zone.
    for (date, became) in [
        ("2026-01-12", "First"),
        ("2026-01-12T11:59Z", "First"),
        ("2026-01-12 12:00:00+00:00", "Second"),
        ("2026-01-12 13:30 +01:00", "Second"),
        ("yesterday", "Third"),
    ] {
        assert_eq!(
            json(&["--since", date]).0["since"]["summary"],
            became,
            "{date}"
        );
    }
    let e = tyr(&p, &["diff", "r-1"]).stderr;
    assert!(e.contains("did you mean 'R-1'?"), "{e}");
    // A version, and an item's log.
    let (_, s) = json(&["--since", "HEAD~1"]);
    assert_eq!(s, ["Lib new", "Third"]);
    let (j, s) = json(&["R-1", "--since", "2026-01-15"]);
    assert_eq!(s, ["Third"], "{j}");
    assert_eq!(j["since"]["summary"], "Second", "{j}");

    // Page by page, the same commits, and none before.
    let (mut all, mut next) = (Vec::new(), None::<String>);
    for _ in 0..5 {
        let mut args = vec!["--since", "2026-01-15", "-n", "1"];
        if let Some(n) = &next {
            args.extend(["--next", n]);
        }
        let (j, s) = json(&args);
        all.extend(s);
        next = j["next"].as_str().map(String::from);
        if next.is_none() {
            break;
        }
    }
    assert_eq!(all, ["Lib new", "Third", "Aside"]);

    let text = tyr(&p, &["log", "--since", "2026-01-15"]).stdout;
    assert!(text.starts_with("Since: "), "{text}");
    assert!(text.lines().next().unwrap().contains("2026-01-12  Second"));
    let diffs = tyr(&p, &["log", "-p", "--since", "2026-01-15"]).stdout;
    assert!(diffs.starts_with("Since: "), "{diffs}");
    let none = tyr(&p, &["log", "--since", "yesterday"]).stdout;
    assert!(none.contains("No commit changed an item since."), "{none}");

    for (date, want) in [
        ("2025-06-01", "the history here begins on 2026-01-10 ("),
        ("1972-06-01", "the history here begins on 2026-01-10 ("),
        ("1970-01-01", "the history here begins on 2026-01-10 ("),
        ("80 years ago", "the history here begins on 2026-01-10 ("),
        ("2099-01-01", "it is still to come"),
        (
            "lastt week",
            "is no date and no version here: give a date (`2026-12-19`",
        ),
        ("2026-02-30", "is no date and no version here"),
        ("--all", "is no date and no version here"),
    ] {
        let r = tyr(&p, &["log", &format!("--since={date}")]);
        assert_eq!(r.code, 2, "{date}: {}", r.stdout);
        assert!(r.stderr.contains(want), "{date}: {}", r.stderr);
    }
    // git is there, so a clone of these has no reason to fail.
    let cut_off = |from: &std::path::Path, to: &str| {
        let url = file_url(from);
        let args = ["clone", "-q", "--depth", "1", &url, to];
        assert!(git(&top, &args), "cannot clone {url}");
        // git makes `to` first: an address that names it clones an empty repository.
        let model = top.join(to).join("tyr-model.yaml");
        assert!(model.is_file(), "the clone of {url} is empty");
    };
    // A clone cut off after the date says how to get the rest.
    cut_off(&p, "cut");
    let r = tyr(&top.join("cut"), &["log", "--since", "2026-01-15"]);
    assert!(r.stderr.contains("`git fetch --unshallow`"), "{}", r.stderr);
    // An external project's clone that is cut off is listed whole, and that is said.
    let whole = top.join("lib-all");
    std::fs::rename(&lib, &whole).unwrap();
    cut_off(&whole, "lib");
    let j = tyr(&p, &["log", "--since", "2026-01-15", "--format", "json"]).json();
    let notes = j["notes"].to_string();
    assert!(notes.contains("project 'demo/lib': all its commits"), "{j}");
}

/// <tyr-item id="adbfcc82-ebba-430c-a06e-0daf8767640b" type="integrationtest">
/// `tyr log` says how many commits it looked at and did not list, in words and as `unlisted`:
/// those that changed no item, not a merge, nor a commit that changed an external project's
/// item and is listed for that. The counts of the answers read one after another add up to
/// that of one long read. With paths or parts they changed nothing that was asked for.
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// </tyr-item>
#[test]
fn log_counts_the_commits_it_leaves_out() {
    let d = example();
    let (top, p) = (d.top(), d.path());
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(top, &["init", "-q", "-b", "main"]));
    let commit = |what: &str| {
        assert!(git(top, &["add", "-A"]));
        assert!(git(top, &["commit", "-q", "-m", what]));
    };
    commit("First");
    let customer = top.join("brake-customer-reqs");
    let (own, theirs) = ("requirements/system/brake.md", "requirements/customer.md");
    for n in 0..9 {
        std::fs::write(p.join("code.c"), format!("int n = {n};\n")).unwrap();
        let (dir, file) = match n % 3 {
            0 => (p, own),
            1 => (customer.as_path(), theirs),
            // Nothing but the code.
            _ => {
                commit(&format!("Change {n}"));
                continue;
            }
        };
        let text = read(dir, file).replacen("the brake pedal", "the brake pedal now", 1);
        std::fs::write(dir.join(file), text).unwrap();
        commit(&format!("Change {n}"));
    }
    // A merge that changed nothing itself.
    assert!(git(top, &["switch", "-q", "-c", "side", "HEAD~1"]));
    std::fs::write(p.join("side.c"), "int side;\n").unwrap();
    commit("Side");
    assert!(git(top, &["switch", "-q", "main"]));
    assert!(git(top, &["merge", "-q", "--no-ff", "--no-edit", "side"]));

    let log = |args: &[&str]| tyr(p, &[&["log"], args, &["--format", "json"]].concat()).json();
    let all = log(&["--depth", "all", "-n", "100"]);
    assert_eq!(all["commits"].as_array().unwrap().len(), 7, "{all}");
    assert_eq!(all["unlisted"], 4, "{all}");
    for first in [
        ["--depth", "1", "-n", "100"],
        ["--depth", "3", "-n", "2"],
        ["--depth", "100", "-n", "1"],
    ] {
        let (mut listed, mut unlisted) = (0, 0);
        let mut j = log(&first);
        loop {
            listed += j["commits"].as_array().unwrap().len();
            unlisted += j["unlisted"].as_u64().unwrap_or(0);
            let Some(next) = j["next"].as_str().map(str::to_string) else {
                break;
            };
            j = log(&[&first[..], &["--next", &next]].concat());
        }
        assert_eq!((listed, unlisted), (7, 4), "{first:?}");
    }
    let end = |args: &[&str]| {
        let r = tyr(p, &[&["log"], args].concat());
        r.stdout.lines().last().unwrap().to_string()
    };
    assert_eq!(
        end(&[]),
        "4 of the commits looked at changed no item and are not listed."
    );
    assert_eq!(
        end(&["--only", "text", "--since", "HEAD~1"]),
        "1 of the commits looked at changed nothing that was asked for and is not listed."
    );
    // An item's log lists the commits of the item alone, and says so.
    assert!(log(&["SYS-BRK-1"]).get("unlisted").is_none());
}

/// <tyr-item id="ef9c8015-7954-4f72-acd0-14f951630e21" type="integrationtest">
/// `impact` and `diff` say which files with items or events changed outside of items, also
/// where no item changed, before the notes, in text and JSON, and nothing of code without; `impact` names the test whose code did. The exit
/// status of `diff --exit-code` stays, and so does `impact`'s advice.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn what_changed_outside_of_items_is_told() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    let model = model.replacen(
        "  - name: test\n",
        "  - name: test\n    test_function: true\n",
        1,
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let run = |status: &str| {
        let event = format!("<tyr-event target=\"T-1\" status=\"{status}\"/>\n");
        std::fs::write(p.join("run.log"), event).unwrap();
    };
    run("passed");
    std::fs::write(p.join("speedwatch.c"), "int limit = 250;\n").unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    // Code that holds neither is no business of tyr's.
    std::fs::write(p.join("speedwatch.c"), "int limit = 900;\n").unwrap();
    for op in ["impact", "diff"] {
        let r = tyr(p, &[op]);
        assert!(!r.stdout.contains("Outside"), "{}", r.stdout);
        assert!(
            tyr(p, &[op, "--format", "json"])
                .json()
                .get("outside")
                .is_none()
        );
    }
    run("failed");
    let line = "Outside of items, 1 file with items or events changed: run.log";
    let out = tyr(p, &["impact"]).stdout;
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[..2],
        [
            "No item changed from the last commit to the working tree.",
            line
        ],
        "{out}"
    );
    assert!(
        lines[2].starts_with("impact follows changes already made"),
        "{out}"
    );
    let r = tyr(p, &["diff", "--exit-code"]);
    assert_eq!((r.code, r.stdout.lines().nth(1)), (0, Some(line)));
    assert!(git(p, &["commit", "-qam", "Second"]));
    let r = tyr(p, &["diff", "-c", "HEAD"]);
    assert_eq!(r.stdout.lines().nth(1), Some(line));
    let j = tyr(
        p,
        &[
            "impact", "--base", "HEAD~1", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(
        j["outside"],
        serde_json::json!({"count": 1, "files": ["run.log"]})
    );

    // Beside items that changed, and a test whose code did.
    let (sys, test) = ("requirements/system/brake.md", "tests/test_light.py");
    let text = read(p, sys).replacen("the brake pedal", "the pedal", 1);
    std::fs::write(p.join(sys), text).unwrap();
    let text = read(p, test);
    assert!(text.contains("assert True"), "{text}");
    std::fs::write(p.join(test), text.replacen("assert True", "pass", 1)).unwrap();
    let line = format!("Outside of items, 1 file with items or events changed: {test}");
    let out = tyr(p, &["impact"]).stdout;
    // The note on the project that is not compared comes last.
    let end: Vec<&str> = out.lines().rev().skip(1).take(2).collect();
    let code = "The code below 1 test changed, its item did not: 4a31d54d";
    assert_eq!(end, [code, &line], "{out}");
    assert!(out.contains("SYS-BRK-1"), "{out}");
    let out = tyr(p, &["diff"]).stdout;
    assert!(out.ends_with(&format!("\n\n{line}\n")), "{out}");
}
