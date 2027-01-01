//! Two versions compared name their items as they were then, whatever they are called since:
//! `tyr report --base A --head B`, `diff`, `log` and `impact`.

use super::*;
use std::path::Path;

const MODEL: &str = concat!(
    "id: p/own\nvcs: git\n",
    "items:\n",
    "  - {name: sys, files: [markdown], fields: [{name: key, type: string, unique: true}]}\n",
    "  - {name: sw, files: [markdown], fields: [{name: key, type: string, unique: true}]}\n",
    "links:\n  - {name: refines, from: sw, to: sys, direction: up, review: true}\n",
);

fn uuid(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// Item `n` with a title, a text and a link to each of `to`.
fn item(n: u32, ty: &str, key: &str, title: &str, text: &str, to: &[&str]) -> String {
    let links: String = (to.iter())
        .map(|t| format!("<tyr-link type=\"refines\" {t}/>\n"))
        .collect();
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n\n### {title}\n\n{text}\n\n{links}</tyr-item>\n\n",
        uuid(n)
    )
}

fn to(n: u32) -> String {
    format!("target=\"{}\"", uuid(n))
}

fn release(dir: &Path, tag: &str) {
    assert!(git(dir, &["add", "-A"]) && git(dir, &["commit", "-qm", tag]));
    assert!(git(dir, &["tag", tag]));
}

/// SW-1 links from Two to One between A and B, in which SYS-0 gets the key SYS-1; SW-3 links
/// to both, unchanged.
fn two_versions(dir: &Path) {
    write_file(dir, "tyr-model.yaml", MODEL);
    let sys = |one: &str, text: &str| {
        item(1, "sys", one, "One", text, &[]) + &item(2, "sys", "SYS-2", "Two", "Same.", &[])
    };
    let sw = |n: u32, text: &str| {
        item(11, "sw", "SW-1", "First", text, &[&to(n)])
            + &item(13, "sw", "SW-3", "Third", "Same.", &[&to(1), &to(2)])
    };
    write_file(dir, "sys.md", &sys("SYS-0", "Old."));
    write_file(dir, "sw.md", &sw(2, "Old."));
    assert!(git(dir, &["init", "-q"]));
    release(dir, "A");
    write_file(dir, "sys.md", &sys("SYS-1", "New."));
    write_file(dir, "sw.md", &sw(1, "New."));
    release(dir, "B");
}

/// What tyr says of A and B, without what the manifest says of the work tree it ran in.
fn told(dir: &Path) -> Vec<(String, String)> {
    let calls = [
        "report --base A --head B",
        "--format html report --base A --head B",
        "--format json report --base A --head B",
        "report --base A --head B --diff-limit 1",
        "--format json report --since A --head B",
        "--format html report --since A --head B",
        "diff --base A --head B",
        "--format json diff --base A --head B",
        "diff --base A --head B --markdown",
        "--format json diff --base A --head B --query true",
        "--format json diff -c B",
        "--format json impact --base A --head B",
    ];
    let mut out: Vec<(String, String)> = (calls.iter())
        .map(|call| {
            let r = tyr(dir, &call.split(' ').collect::<Vec<_>>());
            assert!(r.code < 2, "{call}: {}", r.stderr);
            let text = match call.contains("json") {
                true => {
                    let mut v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
                    v.as_object_mut().unwrap().remove("manifest");
                    v.to_string()
                }
                false => (r.stdout.lines())
                    .filter(|l| !l.contains("sha256") && !l.contains("commit"))
                    .map(|l| format!("{l}\n"))
                    .collect(),
            };
            (call.to_string(), text)
        })
        .collect();
    let r = tyr(dir, &["--format", "json", "log", "-p"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    let of_b = (v["commits"].as_array().unwrap().iter()).find(|c| c["summary"] == "B");
    out.push(("log".into(), of_b.expect("the commit B").to_string()));
    out
}

/// The same answer to each call.
fn same(before: &[(String, String)], after: &[(String, String)]) {
    for ((call, a), (_, b)) in before.iter().zip(after) {
        assert_eq!(a, b, "{call}");
    }
}

/// <tyr-item id="5d3c1f0e-7a42-4b69-9c15-e08b6a2d4f71" type="integrationtest">
/// A report, a diff, a log and the impact between two versions keep every byte when a key is
/// renamed after them and given to another item, the items moved to another file or deleted, or
/// put back as the older one had them;
/// a link removed between them names its target as the older version did, one added as the
/// newer, and no name in the page leads to another item.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn versions_keep_their_names() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    two_versions(p);
    let first = told(p);
    let of = |call: &str| &first.iter().find(|(c, _)| c == call).unwrap().1;
    let md = of("report --base A --head B");
    assert!(md.contains("link removed: `refines` → SYS-2\n"), "{md}");
    assert!(md.contains("link added: `refines` → SYS-1\n"), "{md}");
    let html = of("--format html report --base A --head B");
    assert!(html.contains("→ <code>SYS-2</code>"), "{html}");
    assert!(html.contains("→ <a href=\"#SYS-1\">SYS-1</a>"), "{html}");
    let long = of("report --base A --head B --diff-limit 1");
    let command = format!("`tyr diff {} --base A --head B`", uuid(1));
    assert!(long.contains(&command), "{long}");

    // Renamed, moved, and the old key given to an item of both versions, a third one new.
    let sys = item(1, "sys", "SYS-9", "Nine", "New.", &[])
        + &item(2, "sys", "SYS-1", "Other", "Same.", &[])
        + &item(3, "sys", "SYS-2", "Newest", "Here.", &[]);
    write_file(p, "later/sys.md", &sys);
    std::fs::remove_file(p.join("sys.md")).unwrap();
    same(&first, &told(p));
    release(p, "C");
    same(&first, &told(p));
    // The files again as they were at A, where B has other names.
    assert!(git(p, &["rm", "-qr", "later"]));
    assert!(git(p, &["checkout", "-q", "A", "--", "."]));
    same(&first, &told(p));
    assert!(git(p, &["reset", "-q", "--hard", "C"]));

    // Up to the working tree it is as the project has it now, a removed link's target too.
    let now = tyr(p, &["report", "--base", "A"]).stdout;
    assert!(now.contains("link removed: `refines` → SYS-1\n"), "{now}");
    assert!(now.contains("link added: `refines` → SYS-9\n"), "{now}");
}

/// <tyr-item id="8b6e2a94-3c17-4d5f-a0e8-71f9c2b5d630" type="integrationtest">
/// Between two versions a link to an item renamed there has its old name when it was removed and
/// its new one when it was added; an item deleted since is named as it was; a target that only
/// came later is given by its id, in a diff, a report and a log.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// </tyr-item>
#[test]
fn ends_of_links_by_the_version_told_of() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(p, "tyr-model.yaml", MODEL);
    let sys = |a: &str, b: &str| {
        item(1, "sys", a, "One", "Same.", &[]) + &item(2, "sys", b, "Two", "Same.", &[])
    };
    let sw = |first: &[&str], second: &[&str]| {
        item(11, "sw", "SW-1", "First", "Same.", first)
            + &item(12, "sw", "SW-2", "Second", "Same.", second)
    };
    let (one, two, later) = (to(1), to(2), to(7));
    write_file(p, "sys.md", &sys("OLD-1", "OLD-2"));
    write_file(p, "sw.md", &sw(&[&one], &[]));
    assert!(git(p, &["init", "-q"]));
    release(p, "A");
    // Each has the key the other had.
    write_file(p, "sys.md", &sys("OLD-2", "OLD-1"));
    write_file(p, "sw.md", &sw(&[], &[&one, &two, &later]));
    release(p, "B");
    write_file(p, "sys.md", &item(7, "sys", "OLD-1", "Seven", "Late.", &[]));
    release(p, "C");
    let links = |args: &[&str], lead: &str| -> Vec<String> {
        let out = tyr(p, args).stdout;
        let lines = out
            .lines()
            .map(|l| l.trim_start_matches(['│', ' ']).to_string());
        lines.filter(|l| l.contains(lead)).collect()
    };
    for args in [
        &["diff", "--base", "A", "--head", "B"][..],
        &["diff", "-c", "B"],
    ] {
        assert_eq!(
            links(args, "refines →"),
            [
                "- refines → OLD-1 00000001 sys  One".to_string(),
                "+ refines → OLD-2 00000001 sys  One".to_string(),
                "+ refines → OLD-1 00000002 sys  Two".to_string(),
                format!("+ refines → {} (not in the project)", uuid(7)),
            ]
        );
    }
    let log = links(&["log", "-p"], "refines → OLD-1 00000002");
    assert_eq!(log, ["+ refines → OLD-1 00000002 sys  Two"]);
    let html = tyr(
        p,
        &["--format", "html", "report", "--base", "A", "--head", "B"],
    )
    .stdout;
    // Two items have each of these names, in one version or the other.
    assert!(!html.contains("href=\"#OLD-"), "{html}");
    assert!(html.contains("<code>00000007</code>"), "{html}");
}

/// <tyr-item id="c4f70d1b-95e3-4a28-8f6d-2b0a7e13c958" type="integrationtest">
/// An item of another project that a link leads to is named as its project had it at the version:
/// in the same repository at that revision, else at the version the model names there; where that
/// is not known, as it is now.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// </tyr-item>
#[test]
fn items_of_other_projects_by_the_version_told_of() {
    let there = |key: &str| item(1, "sys", key, "One", "Same.", &[]);
    let product = concat!(
        "id: p/base\nvcs: git\n",
        "items:\n  - {name: sys, files: [markdown], fields: [{name: key, type: string, unique: true}]}\n",
    );
    // Whether it is in a repository of its own, and the version the model names.
    for (apart, version, expected) in [
        (false, "", "SYS-1"),
        (true, "", "SYS-9"),
        (true, ", version: v1", "SYS-1"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (top, own) = (d.path(), d.path().join("own"));
        let base = top.join("base");
        write_file(&base, "tyr-model.yaml", product);
        write_file(&base, "sys.md", &there("SYS-1"));
        let model = MODEL
            .replace(
                "vcs: git\n",
                &format!("vcs: git\nexternals: [{{id: p/base, path: ../base{version}}}]\n"),
            )
            .replace("to: sys,", "to: \"p/base:sys\",");
        write_file(&own, "tyr-model.yaml", &model);
        let sw = |links: &[&str]| item(11, "sw", "SW-1", "First", "Same.", links);
        write_file(&own, "sw.md", &sw(&[]));
        if apart {
            assert!(git(&base, &["init", "-q"]));
            release(&base, "v1");
        }
        let repository = if apart { &own } else { top };
        assert!(git(repository, &["init", "-q"]));
        release(repository, "A");
        let link = format!("{} project=\"p/base\"", to(1));
        write_file(&own, "sw.md", &sw(&[&link]));
        release(repository, "B");
        write_file(&base, "sys.md", &there("SYS-9"));
        release(if apart { &base } else { top }, "C");
        for command in ["diff", "report"] {
            let r = tyr(&own, &[command, "--base", "A", "--head", "B"]);
            let line = (r.stdout.lines()).find(|l| l.contains("refines") && l.contains("→ "));
            let line = line.unwrap_or_else(|| panic!("{command}: {}{}", r.stdout, r.stderr));
            assert!(
                line.contains(expected),
                "{apart} {version} {command}: {line}"
            );
        }
    }
}

/// <tyr-item id="71ce0b5a-28f4-4d96-b3a7-0c5e9d1f8b42" type="integrationtest">
/// A target that came after the first commit is given by its id as written in what that commit
/// did, and a link that a merge took out is named as in the version the merge is compared with.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// </tyr-item>
#[test]
fn ends_of_links_at_the_first_commit_and_a_merge() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let sys = |key: &str| item(1, "sys", key, "One", "Same.", &[]);
    let sw = |links: &[&str]| item(11, "sw", "SW-1", "First", "Same.", links);
    write_file(p, "tyr-model.yaml", MODEL);
    write_file(p, "sys.md", &sys("SYS-1"));
    write_file(
        p,
        "late.md",
        &item(12, "sw", "SW-2", "Late", "Same.", &[&to(7)]),
    );
    assert!(git(p, &["init", "-q", "-b", "main"]));
    release(p, "A");
    assert!(git(p, &["switch", "-q", "-c", "side"]));
    write_file(p, "sys.md", &sys("SYS-side"));
    write_file(p, "sw.md", &sw(&[&to(1)]));
    release(p, "S");
    assert!(git(p, &["switch", "-q", "main"]));
    write_file(
        p,
        "seven.md",
        &item(7, "sys", "SYS-7", "Seven", "Late.", &[]),
    );
    release(p, "B");
    assert!(git(p, &["merge", "-q", "--no-commit", "--no-ff", "side"]));
    write_file(p, "sw.md", &sw(&[]));
    write_file(p, "sys.md", &sys("SYS-1"));
    release(p, "M");
    let log = tyr(p, &["log", "-p"]).stdout;
    assert!(log.contains("- refines → SYS-side "), "{log}");
    let first = tyr(p, &["diff", "-c", "A"]).stdout;
    assert!(
        first.contains(&format!("+ refines → {}", uuid(7))),
        "{first}"
    );
    assert!(!log.contains("→ SYS-7"), "{log}");
}
