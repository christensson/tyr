//! What a `git merge` leaves: an item that stands twice, unresolved conflicts, and what the
//! log says of the merge.

use super::*;

/// The id of R-1.
const ID: &str = "9aa15014-0a1b-4c2d-8e3f-000000000001";

const MODEL: &str = concat!(
    "vcs: git\n",
    "items:\n  - name: req\n    fields:\n",
    "      - {name: key, type: string, unique: true, required: true}\n",
    "links:\n  - {name: refines, from: req, to: req}\n",
);

fn item(n: usize, title: &str, more: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"9aa15014-0a1b-4c2d-8e3f-00000000000{n}\" type=\"req\">\n```\n\n### {title}\n\nThe text of {title}.\n\n```xml tyr\n<tyr-field name=\"key\">R-{n}</tyr-field>\n{more}</tyr-item>\n```\n"
    )
}

/// A project of four items in `z.md` with its first commit on `main`, the last linking to
/// the first; `None` without git.
fn repository() -> Option<(tempfile::TempDir, std::path::PathBuf)> {
    let d = tempfile::tempdir().unwrap();
    let p = real_path(d.path());
    if !git(&p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    let link = "<tyr-link type=\"refines\" target=\"9aa15014-0a1b-4c2d-8e3f-000000000001\"/>\n";
    let items = [
        item(1, "One", ""),
        item(2, "Two", ""),
        item(3, "Three", ""),
        item(4, "Four", link),
    ];
    std::fs::write(p.join("z.md"), format!("# Z\n\n{}", items.join("\n"))).unwrap();
    git_ok(&p, &["init", "-q", "-b", "main"]);
    commit(&p, "First");
    Some((d, p))
}

fn git_ok(p: &std::path::Path, args: &[&str]) {
    assert!(git(p, args), "git {args:?}");
}

fn commit(p: &std::path::Path, message: &str) {
    git_ok(p, &["add", "-A"]);
    git_ok(p, &["commit", "-q", "-m", message]);
}

/// <tyr-item id="e5a4c913-6b7d-4f20-9c38-1d0b7e42f86a" type="integrationtest">
/// An item that two branches moved, each to another place, stands twice after a merge git
/// makes without a conflict: the check names both places and says they are alike, its first
/// command deletes the second one, though another item links to it, and the check passes
/// again. The same without version control.
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_moved_on_two_branches() {
    for vcs in [true, false] {
        let Some((_d, p)) = repository() else { return };
        git_ok(&p, &["switch", "-q", "-c", "side"]);
        assert_eq!(tyr(&p, &["move", "R-1", "--after", "R-4"]).code, 0);
        commit(&p, "Move it last");
        git_ok(&p, &["switch", "-q", "main"]);
        assert_eq!(tyr(&p, &["move", "R-1", "--after", "R-2"]).code, 0);
        commit(&p, "Move it down");
        git_ok(&p, &["merge", "-q", "-m", "Merge side", "side"]);
        if !vcs {
            std::fs::write(p.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
        }
        let r = tyr(&p, &["check"]);
        assert_eq!(r.code, 1, "{}", r.stdout);
        let text = std::fs::read_to_string(p.join("z.md")).unwrap();
        let at: Vec<usize> = (text.lines().enumerate())
            .filter(|(_, l)| l.contains("<tyr-item") && l.contains("000000000001\""))
            .map(|(n, _)| n + 1)
            .collect();
        let says = format!(
            "z.md:{1}:1: error[duplicate-id]: {ID}: id {ID} is also used at z.md:{0}: delete \
             one of the two (`tyr delete z.md:{1}` or `tyr delete z.md:{0}`), or give",
            at[0], at[1]
        );
        assert!(r.stdout.contains(&says), "{says}\n{}", r.stdout);
        // By its key it is refused, with both places.
        assert_eq!(tyr(&p, &["delete", "R-1"]).code, 2);
        let r = tyr(&p, &["delete", &format!("z.md:{}", at[1])]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let says = format!(
            "the one at z.md:{} is gone; the one at z.md:{} stays",
            at[1], at[0]
        );
        assert!(r.stdout.contains(&says), "{}", r.stdout);
        let r = tyr(&p, &["check", "--strict"]);
        assert_eq!(r.code, 0, "{}", r.stdout);
        // As the main branch had it.
        if vcs {
            git_ok(&p, &["diff", "--exit-code", "HEAD^1", "--", "z.md"]);
        }
    }
}

/// <tyr-item id="0d92f7b6-3e41-4a85-b0c7-95a6d81e274f" type="integrationtest">
/// A merge that stops on a conflict fails the check at its lines, with and without version
/// control, and no write goes around it; the same lines resolved, the check passes.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// <tyr-link type="verifies" target="48f7b1d0-a075-4faf-b5dd-9597f56a869d"></tyr-link>
/// </tyr-item>
#[test]
fn a_merge_that_stops_on_a_conflict() {
    let Some((_d, p)) = repository() else { return };
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    assert_eq!(tyr(&p, &["set", "R-2", "--text", "Theirs."]).code, 0);
    commit(&p, "Theirs");
    git_ok(&p, &["switch", "-q", "main"]);
    assert_eq!(tyr(&p, &["set", "R-2", "--text", "Ours."]).code, 0);
    commit(&p, "Ours");
    assert!(!git(&p, &["merge", "-q", "side"]));
    let text = std::fs::read_to_string(p.join("z.md")).unwrap();
    let line = text.lines().position(|l| l.starts_with("<<<<<<<")).unwrap() + 1;
    for model in [MODEL.to_string(), MODEL.replace("vcs: git\n", "")] {
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let r = tyr(&p, &["check"]);
        assert_eq!(r.code, 1);
        let says =
            format!("z.md:{line}:1: error[conflict-marker]: R-2: a merge conflict is not resolved");
        assert!(r.stdout.contains(&says), "{}", r.stdout);
        let r = tyr(&p, &["set", "R-1", "--title", "New"]);
        assert_eq!(r.code, 2, "{}", r.stderr);
        let says = format!("z.md:{line} holds an unresolved merge conflict; resolve it first");
        assert!(r.stderr.contains(&says), "{}", r.stderr);
        assert_eq!(std::fs::read_to_string(p.join("z.md")).unwrap(), text);
    }
    assert_eq!(tyr(&p, &["set", "R-2", "--text", "Both."]).code, 0);
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 0);
}
