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

pub(super) fn item(n: usize, title: &str, more: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"9aa15014-0a1b-4c2d-8e3f-00000000000{n}\" type=\"req\">\n```\n\n### {title}\n\nThe text of {title}.\n\n```xml tyr\n<tyr-field name=\"key\">R-{n}</tyr-field>\n{more}</tyr-item>\n```\n"
    )
}

/// A project of four items in `z.md` with its first commit on `main`, the last linking to
/// the first; `None` without git.
pub(super) fn repository() -> Option<(tempfile::TempDir, std::path::PathBuf)> {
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

pub(super) fn git_ok(p: &std::path::Path, args: &[&str]) {
    assert!(git(p, args), "git {args:?}");
}

pub(super) fn commit(p: &std::path::Path, message: &str) {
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
            "the one at z.md:{} is gone; the other stays, now at z.md:{}",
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

/// <tyr-item id="b61f0c8e-27d4-4a93-8e15-3f9a07c2d5b4" type="integrationtest">
/// A place the check prints never names another item in a subdirectory with a file of the
/// same name: it is refused there, and `./` says which is meant.
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_from_a_subdirectory() {
    let d = tempfile::tempdir().unwrap();
    let p = real_path(d.path());
    let sub = p.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
    std::fs::write(p.join("a.md"), item(1, "One", "")).unwrap();
    std::fs::write(p.join("b.md"), item(1, "One", "")).unwrap();
    std::fs::write(sub.join("b.md"), item(5, "Five", "")).unwrap();
    let r = tyr(&sub, &["delete", "b.md:2"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let says = "b.md is sub/b.md from here and b.md from the project's root; give `./b.md:2`";
    assert!(r.stderr.contains(says), "{}", r.stderr);
    assert!(sub.join("b.md").exists() && p.join("b.md").exists());
    // From the root, or where only one file has the name, it is that file.
    let r = tyr(&sub, &["delete", "a.md:2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!p.join("a.md").exists() && p.join("b.md").exists());
    assert_eq!(tyr(&sub, &["delete", "./b.md:2"]).code, 0);
    assert!(!sub.join("b.md").exists() && p.join("b.md").exists());
}

/// Merge `branches` into the current one without committing, whatever conflicts there are,
/// then (with no `branches`, for the merge under way) write `z` as the merge has it and commit it as "Merge".
fn merge_as(p: &std::path::Path, branches: &[&str], z: &str) {
    let strategy: &[&str] = match branches.len() {
        1 => &["merge", "-q", "--no-ff", "--no-commit"],
        // Takes nothing from the others itself: what is committed is written below.
        _ => &["merge", "-q", "--no-commit", "-s", "ours"],
    };
    if !branches.is_empty() {
        let _ = git(p, &[strategy, branches].concat());
    }
    std::fs::write(p.join("z.md"), z).unwrap();
    git_ok(p, &["add", "-A"]);
    git_ok(p, &["commit", "-q", "-m", "Merge"]);
}

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p.join("z.md")).unwrap()
}

/// <tyr-item id="8f31b2d7-4a6e-4c05-91fb-e07d6c5a3b92" type="integrationtest">
/// The log lists a merge with the items that differ in it from every branch it joined: a
/// key changed in the merge, a text neither side had, a deleted item, one of three branches
/// joined at once, an item lost between the files of two sides; and leaves out the merge of edits to two items of one file, and a
/// conflict resolved to one side's text. An item new on the main line is shown against the
/// branch that has it. `--next` goes on past a merge, and `--depth` counts it.
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_merges() {
    let commits = |p: &std::path::Path, args: &[&str]| -> Vec<serde_json::Value> {
        let r = tyr(p, &[&["log", "--format", "json"][..], args].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
        let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
        v["commits"].as_array().unwrap().clone()
    };
    // The merge's items, as `KEY change`; `None` when it is not listed.
    let merge = |p: &std::path::Path| -> Option<Vec<String>> {
        let all = commits(p, &[]);
        let of = |c: &serde_json::Value| -> Vec<String> {
            (c["changed"].as_array().unwrap().iter())
                .map(|i| {
                    let s = |v: &serde_json::Value| v.as_str().unwrap().to_string();
                    format!("{} {}", s(&i["item"]["key"]), s(&i["change"]))
                })
                .collect()
        };
        let found = all.iter().find(|c| c["summary"] == "Merge");
        found.map(of)
    };
    // Two branches that changed `theirs` and `ours` (the text of R-2, say) of `z.md`.
    let branches = |theirs: &dyn Fn(String) -> String, ours: &dyn Fn(String) -> String| {
        let (d, p) = repository()?;
        let base = read(&p);
        git_ok(&p, &["switch", "-q", "-c", "side"]);
        std::fs::write(p.join("z.md"), theirs(base.clone())).unwrap();
        commit(&p, "Theirs");
        git_ok(&p, &["switch", "-q", "main"]);
        std::fs::write(p.join("z.md"), ours(base.clone())).unwrap();
        commit(&p, "Ours");
        Some((d, p, base))
    };
    let two = |to: &'static str| move |t: String| t.replace("The text of Two.", to);
    let three = |t: String| t.replace("The text of Three.", "Ours, three.");

    // Edits of two items, joined by git: nothing of the merge's own.
    let Some((_d, p, base)) = branches(&two("Theirs."), &three) else {
        return;
    };
    let joined = three(two("Theirs.")(base));
    merge_as(&p, &["side"], &joined);
    assert_eq!(merge(&p), None);
    // The same with a key changed in the merge.
    git_ok(&p, &["reset", "-q", "--hard", "HEAD^1"]);
    merge_as(&p, &["side"], &joined.replace(">R-4<", ">R-9<"));
    assert_eq!(merge(&p), Some(vec!["R-9 modified".to_string()]));
    let r = tyr(&p, &["log", "-p"]);
    let entry = r.stdout.split("Merge").nth(1).unwrap();
    let entry = entry.split("Ours").next().unwrap();
    assert!(
        entry.contains("R-4") && entry.contains("R-9"),
        "{}",
        r.stdout
    );
    assert!(!entry.contains("Theirs."), "{}", r.stdout);
    // An item deleted in the merge.
    git_ok(&p, &["reset", "-q", "--hard", "HEAD^1"]);
    let four = joined.find("```xml tyr\n<tyr-item id=\"9aa15014-0a1b-4c2d-8e3f-000000000004\"");
    merge_as(&p, &["side"], &joined[..four.unwrap()]);
    assert_eq!(merge(&p), Some(vec!["R-4 removed".to_string()]));

    // Both changed one text: resolved to a third is the merge's, to one side's is not.
    let (_d, p, base) = branches(&two("Theirs."), &two("Ours.")).unwrap();
    merge_as(&p, &["side"], &two("Both.")(base.clone()));
    assert_eq!(merge(&p), Some(vec!["R-2 modified".to_string()]));
    for side in ["Theirs.", "Ours."] {
        git_ok(&p, &["reset", "-q", "--hard", "HEAD^1"]);
        merge_as(&p, &["side"], &two(side)(base.clone()));
        assert_eq!(merge(&p), None, "{side}");
    }

    // New on the branch only, and changed in the merge: against the branch.
    let five = |t: String| format!("{t}\n{}", item(5, "Five", ""));
    let (_d, p, base) = branches(&five, &two("Ours.")).unwrap();
    let z = two("Ours.")(five(base)).replace("The text of Five.", "Both.");
    merge_as(&p, &["side"], &z);
    assert_eq!(merge(&p), Some(vec!["R-5 modified".to_string()]));

    // Moved to another file on the branch, and each file taken from one side: it is gone,
    // though neither file is the merge's own. Both files from the branch: nothing.
    let (_d, p) = repository().unwrap();
    std::fs::write(p.join("b.md"), item(5, "Five", "")).unwrap();
    commit(&p, "Second");
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    assert_eq!(tyr(&p, &["move", "R-3", "--to", "b.md"]).code, 0);
    commit(&p, "Theirs");
    let moved = std::fs::read_to_string(p.join("b.md")).unwrap();
    git_ok(&p, &["switch", "-q", "main"]);
    std::fs::write(p.join("b.md"), item(5, "Fifth", "")).unwrap();
    commit(&p, "Ours");
    git_ok(&p, &["checkout", "-q", "side", "--", "z.md"]);
    let z = read(&p);
    git_ok(&p, &["reset", "-q", "--hard"]);
    let _ = git(&p, &["merge", "-q", "--no-commit", "side"]);
    std::fs::write(p.join("b.md"), item(5, "Fifth", "")).unwrap();
    merge_as(&p, &[], &z);
    assert_eq!(merge(&p), Some(vec!["R-3 removed".to_string()]));
    git_ok(&p, &["reset", "-q", "--hard", "HEAD^1"]);
    let _ = git(&p, &["merge", "-q", "--no-commit", "side"]);
    std::fs::write(p.join("b.md"), &moved).unwrap();
    merge_as(&p, &[], &z);
    assert_eq!(merge(&p), None);

    // Three branches at once.
    let (_d, p, base) = branches(&two("Theirs."), &three).unwrap();
    git_ok(&p, &["switch", "-q", "-c", "more", "HEAD~1"]);
    std::fs::write(p.join("z.md"), base.replace("The text of One.", "More.")).unwrap();
    commit(&p, "More");
    git_ok(&p, &["switch", "-q", "main"]);
    let z = three(two("Theirs.")(base)).replace("The text of One.", "All.");
    merge_as(&p, &["side", "more"], &z);
    assert_eq!(merge(&p), Some(vec!["R-1 modified".to_string()]));

    // In parts of one commit each: the same as in one.
    let summaries = |v: &[serde_json::Value]| -> Vec<String> {
        (v.iter())
            .map(|c| c["summary"].as_str().unwrap().to_string())
            .collect()
    };
    let whole = summaries(&commits(&p, &[]));
    assert_eq!(whole.len(), 5, "{whole:?}");
    let (mut parts, mut next) = (Vec::new(), None::<String>);
    loop {
        let mut args = vec!["log", "--format", "json", "-n", "1"];
        if let Some(n) = &next {
            args.extend(["--next", n]);
        }
        let v: serde_json::Value = serde_json::from_str(&tyr(&p, &args).stdout).unwrap();
        parts.extend(summaries(v["commits"].as_array().unwrap()));
        match v["next"].as_str() {
            Some(n) => next = Some(n.to_string()),
            None => break,
        }
    }
    assert_eq!(parts, whole);
    assert_eq!(summaries(&commits(&p, &["--depth", "1"])), ["Merge"]);
}

/// <tyr-item id="c47e0a96-85d1-4b3f-a2e8-1f6d93b07c5e" type="integrationtest">
/// A merge's own changes of the model and of an external project's items are in the log
/// too, for projects in subdirectories of one repository: a setting that differs from both
/// branches, not one that a branch brought in.
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_merges_across_projects() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (home, regs) = (top.join("home"), top.join("regs"));
    let model = |name: &str, word: &str| {
        format!(
            "id: home\nname: {name}\nvcs: git\nexternals:\n  - {{id: acme/regs, path: ../regs}}\nitems:\n  - name: req\n    forbidden_words: [{word}]\n    fields:\n      - {{name: key, type: string, unique: true}}\n"
        )
    };
    let rule = |a: &str, b: &str| {
        format!(
            "{}\n{}",
            item(1, "Rule", "").replace("The text of Rule.", a),
            item(2, "Other rule", "").replace("The text of Other rule.", b)
        )
    };
    let write = |m: String, z: String| {
        std::fs::write(home.join("tyr-model.yaml"), m).unwrap();
        std::fs::write(regs.join("z.md"), z).unwrap();
    };
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&regs).unwrap();
    std::fs::write(
        regs.join("tyr-model.yaml"),
        MODEL.replace("vcs: git\n", "id: acme/regs\nvcs: git\n"),
    )
    .unwrap();
    write(model("Home", "A"), rule("One.", "Two."));
    git_ok(&top, &["init", "-q", "-b", "main"]);
    commit(&top, "First");
    git_ok(&top, &["switch", "-q", "-c", "side"]);
    write(model("Side", "B"), rule("Side.", "Two."));
    commit(&top, "Theirs");
    git_ok(&top, &["switch", "-q", "main"]);
    write(model("Main", "A"), rule("Main.", "New."));
    commit(&top, "Ours");
    let _ = git(&top, &["merge", "-q", "--no-commit", "side"]);
    write(model("Both", "B"), rule("Both.", "New."));
    commit(&top, "Merge");

    let r = tyr(&home, &["log", "--format", "json", "-n", "1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    let c = &v["commits"][0];
    assert_eq!(c["summary"], "Merge", "{v}");
    assert_eq!(c["model"], serde_json::json!(["name: Main → Both"]));
    let changed = c["changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "{c}");
    assert_eq!(changed[0]["item"]["key"], "R-1");
    assert_eq!(changed[0]["item"]["project"], "acme/regs");
}

/// Run tyr and expect success; its output.
pub(super) fn ok(p: &std::path::Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stdout
}

/// The items of the project by id: title, text, fields (the key is one of them) and links
/// with their review.
pub(super) fn items_of(p: &std::path::Path) -> std::collections::BTreeMap<String, Value> {
    let v: Value = serde_json::from_str(&ok(p, &["list", "--full", "--format", "json"])).unwrap();
    (v["items"].as_array().unwrap().iter())
        .map(|i| {
            let mut links = i["links"].clone();
            // A key in it follows the target's, not the link.
            for l in links.as_array_mut().into_iter().flatten() {
                l.as_object_mut().unwrap().remove("key");
            }
            let what = json!([i["title"], i["data"], i["fields"], links]);
            (i["id"].as_str().unwrap().to_string(), what)
        })
        .collect()
}

/// The messages of `check` with the code `code`, each with its file and line.
pub(super) fn found(p: &std::path::Path, code: &str) -> Vec<(String, usize, String)> {
    let v: Value = serde_json::from_str(&tyr(p, &["check", "--format", "json"]).stdout).unwrap();
    (v["diagnostics"].as_array().unwrap().iter())
        .filter(|d| d["code"] == code)
        .map(|d| {
            let s = |k: &str| d[k].as_str().unwrap().to_string();
            (
                s("file"),
                d["line"].as_u64().unwrap() as usize,
                s("message"),
            )
        })
        .collect()
}

/// <tyr-item id="b7c3e815-2d9f-4e06-8a74-59f1d6c0a3e8" type="integrationtest">
/// Of three items with one id each later one is reported with the command that deletes it
/// alone, and with several ids used twice each message says to check again after a deletion:
/// followed so, one item stays of each and no other is touched.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn three_items_with_one_id() {
    let d = tempfile::tempdir().unwrap();
    let p = real_path(d.path());
    std::fs::write(p.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
    let one = item(1, "One", "");
    let all = [
        one.clone(),
        item(2, "Two", ""),
        one.replace("The text", "Another text"),
        item(3, "Three", ""),
        one,
        item(2, "Two", ""),
        item(4, "Four", ""),
    ];
    std::fs::write(p.join("z.md"), all.join("\n")).unwrap();
    let mut left = 3;
    loop {
        let all = found(&p, "duplicate-id");
        assert_eq!(all.len(), left);
        let Some((file, line, says)) = all.first() else {
            break;
        };
        assert!(
            says.contains(&format!("`tyr delete {file}:{line}`")),
            "{says}"
        );
        let three = says.contains(&format!(
            "is used by 3 items, first at z.md:2, and the first and this one differ in text: keep one \
             of them; carry over what it needs from this one, run `tyr check` again, since that moves lines, then delete this one (`tyr delete \
             z.md:{line}`), and run `tyr check` again after each deletion"
        ));
        assert_eq!(three, left == 3, "{says}");
        assert_eq!(
            says.matches("`tyr delete").count(),
            if three { 1 } else { 2 }
        );
        assert_eq!(
            says.contains("`tyr check` again after each deletion"),
            left > 1,
            "{says}"
        );
        ok(&p, &["delete", &format!("{file}:{line}")]);
        left -= 1;
    }
    let titles: Vec<String> = (items_of(&p).values())
        .map(|v| v[0].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["One", "Two", "Three", "Four"]);
}

/// A model whose links record what they reviewed, with the tags of its documents written as
/// `tags` says.
fn reviewed_model(tags: &str) -> String {
    MODEL
        .replace(
            "items:\n",
            &format!("files:\n  - {{name: markdown, tags: {tags}}}\nitems:\n"),
        )
        .replace(
            "required: true}\n",
            "required: true}\n      - {name: release, type: string}\n",
        )
        .replace("to: req}", "to: req, review: true}")
}

/// The number in `text` after `before`.
pub(super) fn number(text: &str, before: &str) -> usize {
    let rest = text.split_once(before).unwrap_or_else(|| panic!("{text}"));
    let digits = rest.1.split(|c: char| !c.is_ascii_digit()).next();
    digits.unwrap().parse().unwrap()
}

/// `lines` without the marker lines of a conflict and the old text of git's diff3 styles.
pub(super) fn unmarked(lines: &[String]) -> String {
    let mut out = String::new();
    let mut old = false;
    for l in lines {
        match l.get(..7) {
            Some("|||||||") => old = true,
            Some("=======") => old = false,
            Some("<<<<<<<" | ">>>>>>>") => {}
            _ if old => {}
            _ => out.push_str(l),
        }
    }
    out
}

/// Do what the one `conflict-marker` message of the project says, word by word; the message.
fn follow_conflict(p: &std::path::Path) -> String {
    let all = found(p, "conflict-marker");
    assert_eq!(all.len(), 1, "{all:?}");
    let (file, _, says) = &all[0];
    let text = std::fs::read_to_string(p.join(file)).unwrap();
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    if says.contains(" above line ") {
        let (from, to) = if says.contains("copy line ") {
            let n = number(says, "copy line ");
            (n, n)
        } else if says.contains("copy that line ") {
            let n = number(says, "above them, line ");
            (n, n)
        } else {
            let from = number(says, "closing `</tyr-item>`, ");
            (from, number(says, &format!(", {from} to ")))
        };
        let copy = lines[from - 1..to].to_vec();
        let at = number(says, " above line ") - 1;
        lines.splice(at..at, copy);
    } else {
        assert!(says.contains(", one after the other, and "), "{says}");
    }
    assert!(says.contains("delete the marker lines"), "{says}");
    std::fs::write(p.join(file), unmarked(&lines)).unwrap();
    says.clone()
}

/// <tyr-item id="0c1c5f0e-7a53-4d6f-9b0e-3f5b1c9a7e21" type="integrationtest">
/// Two branches that each added an item at one place, with the same new key and a link to
/// the same item, stop on a conflict in which git shares the lines both have. The message
/// followed word by word, then the command that gives the second a key of its own, both
/// stand with their text, fields and links as each branch wrote them: in git's three
/// conflict styles, with tags in code fences and without, with CRLF line endings, and in a
/// rebase and a cherry-pick as in a merge.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn two_new_items_at_one_place_are_both_kept() {
    // What more each has: nothing, the same link, or a link of its own and prose after it.
    let cases = [
        ("merge", "fenced", "\n", "merge", "link"),
        ("merge", "fenced", "\r\n", "merge", "link"),
        ("merge", "hidden", "\r\n", "merge", ""),
        ("zdiff3", "fenced", "\n", "merge", ""),
        ("zdiff3", "hidden", "\n", "merge", "link"),
        ("diff3", "fenced", "\r\n", "merge", "link"),
        ("diff3", "hidden", "\n", "merge", ""),
        ("merge", "fenced", "\n", "rebase", "link"),
        ("diff3", "fenced", "\n", "cherry-pick", ""),
        ("merge", "hidden", "\n", "cherry-pick", "link"),
        ("merge", "fenced", "\n", "merge", "prose"),
        ("zdiff3", "fenced", "\r\n", "merge", "prose"),
        ("diff3", "fenced", "\n", "merge", "prose"),
    ];
    for (style, tags, nl, how, more) in cases {
        let case = format!("{style} {tags} {nl:?} {how} {more}");
        let Some((_d, p)) = repository() else { return };
        git_ok(&p, &["config", "merge.conflictStyle", style]);
        git_ok(&p, &["config", "core.autocrlf", "false"]);
        std::fs::write(p.join("tyr-model.yaml"), reviewed_model(tags)).unwrap();
        ok(&p, &["check", "--fix"]);
        ok(&p, &["review", "."]);
        std::fs::write(p.join("z.md"), read(&p).replace('\n', nl)).unwrap();
        commit(&p, "Settings");
        let add = |title: &str, release: &str| {
            let (text, release) = (format!("What {title} says."), format!("release={release}"));
            let mut args = vec!["create", "req", "--title", title, "--text", &text];
            args.extend(["-f", "key=R-#", "-f", &release, "--after", "R-4"]);
            match (more, title) {
                ("prose", "Main") => args.extend(["--link", "refines=R-2"]),
                ("", _) => {}
                _ => args.extend(["--link", "refines=R-1"]),
            }
            ok(&p, &args);
            if more == "prose" {
                let text = format!("{}{nl}About {title}.{nl}", read(&p));
                std::fs::write(p.join("z.md"), text).unwrap();
            }
            commit(&p, title);
            items_of(&p)
        };
        git_ok(&p, &["switch", "-q", "-c", "side"]);
        let theirs = add("Side", "2");
        git_ok(&p, &["switch", "-q", "main"]);
        let ours = add("Main", "3");
        let args: &[&str] = match how {
            "merge" => &["merge", "-q", "side"],
            "rebase" => &["rebase", "-q", "side"],
            _ => &["cherry-pick", "side"],
        };
        assert!(!git(&p, args), "{case}: no conflict");
        let says = follow_conflict(&p);
        assert!(
            says.contains("its sides are two items, ") && says.contains(": keep both"),
            "{case}: {says}"
        );
        // The second has the key of the first: the check says which is free.
        let all = found(&p, "duplicate-unique-value");
        assert_eq!(all.len(), 1, "{case}: {all:?}");
        let command = all[0].2.split("`tyr ").nth(1).unwrap();
        let args: Vec<&str> = command.split('`').next().unwrap().split(' ').collect();
        ok(&p, &args);
        ok(&p, &["check", "--strict"]);
        let now = items_of(&p);
        assert_eq!(now.len(), 6, "{case}: {now:?}");
        for (id, was) in theirs.iter().chain(&ours) {
            // But for the new key of the later one.
            let same = |v: &Value| v.to_string().replace("\"R-6\"", "\"R-5\"");
            let key = |v: &Value| v.to_string().contains("\"R-6\"");
            assert!(!key(was), "{case}");
            assert_eq!(same(&now[id]), same(was), "{case}");
        }
        let text = read(&p);
        if more == "prose" {
            let at = |t: &str| text.find(&format!("About {t}.")).unwrap();
            assert!(at("Side") > 0 && at("Main") > 0, "{case}");
            let fence = says.contains("The code fence above them, line ");
            assert_eq!(fence, style != "diff3", "{case}: {says}");
        }
        assert_eq!(text.contains("\r\n"), nl == "\r\n", "{case}");
        assert_eq!(
            text.replace("\r\n", "").contains('\n'),
            nl == "\n",
            "{case}"
        );
    }
}

/// <tyr-item id="e2a90d37-41bc-4f58-a6e3-7d15c08b9f42" type="integrationtest">
/// An item changed on both branches: the message about its tag says to keep one, with the
/// values of both. One that both branches moved, each with a change of its own, stands
/// twice after a merge without a conflict: `duplicate-id` says in what the two differ and
/// which link only one of them has; that carried over, the printed command leaves one item
/// with the values, text and links of both.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_changed_on_both_branches() {
    let Some((_d, p)) = repository() else { return };
    let model = reviewed_model("hidden").replace(
        "      - {name: release",
        "      - {name: owner, type: string}\n      - {name: release",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    ok(&p, &["check", "--fix"]);
    commit(&p, "Settings");
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    ok(&p, &["set", "R-2", "-f", "owner=Ann"]);
    commit(&p, "Theirs");
    git_ok(&p, &["switch", "-q", "main"]);
    ok(&p, &["set", "R-2", "-f", "release=3"]);
    commit(&p, "Ours");
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    let (_, _, says) = found(&p, "conflict-marker").remove(0);
    let two = ID.replace("0001", "0002");
    assert!(
        says.ends_with(&format!(
            "both sides hold the tag of {}: keep one tag, with the values of both, and delete \
             the marker lines",
            &two[..8]
        )),
        "{says}"
    );
    let text = read(&p);
    let (start, end) = (text.find("<<<<<<<").unwrap(), text.find(">>>>>>>").unwrap());
    let tag = text[start..end].lines().nth(1).unwrap();
    let after = end + text[end..].find('\n').unwrap();
    let one = tag.replace('>', " owner=\"Ann\">");
    let resolved = format!("{}{one}{}", &text[..start], &text[after..]);
    std::fs::write(p.join("z.md"), resolved).unwrap();
    ok(&p, &["check"]);
    let both = items_of(&p)[&two].to_string();
    assert!(
        both.contains("\"owner\":\"Ann\"") && both.contains("\"release\":\"3\""),
        "{both}"
    );
    commit(&p, "Merge");

    // Moved by both, and changed.
    git_ok(&p, &["switch", "-q", "-C", "side"]);
    ok(&p, &["move", "R-1", "--after", "R-4"]);
    ok(&p, &["link", "R-1", "refines", "R-3"]);
    ok(&p, &["set", "R-1", "--title", "First"]);
    commit(&p, "Move it last");
    git_ok(&p, &["switch", "-q", "main"]);
    ok(&p, &["move", "R-1", "--after", "R-2"]);
    ok(&p, &["set", "R-1", "-f", "release=5"]);
    commit(&p, "Move it down");
    git_ok(&p, &["merge", "-q", "-m", "Merge side", "side"]);
    let all = found(&p, "duplicate-id");
    assert_eq!(all.len(), 1, "{all:?}");
    let (_, later, says) = &all[0];
    let first = number(says, "z.md:");
    let expected = format!(
        ", and the two differ in release and title; only this one has the link 'refines' to \
         R-3: carry over what you need to the one you keep, run `tyr check` again, since that moves lines, then delete the other (`tyr delete z.md:{later}` \
         or `tyr delete z.md:{first}`), or give"
    );
    assert!(says.contains(&expected), "{expected}\n{says}");
    let text = read(&p);
    let link = text
        .lines()
        .find(|l| l.contains("refines") && l.contains("reviewed"));
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for l in &mut lines[first - 1..] {
        *l = l.replace("### One", "### First");
        if l.as_str() == "</tyr-item>" {
            *l = format!("{}\n</tyr-item>", link.unwrap());
            break;
        }
    }
    std::fs::write(p.join("z.md"), lines.join("\n") + "\n").unwrap();
    // The lines below moved: the message is read again.
    let (_, _, says) = found(&p, "duplicate-id").remove(0);
    assert!(says.contains("differ in release: carry over"), "{says}");
    let command = says
        .split("`tyr delete ")
        .nth(1)
        .unwrap()
        .split('`')
        .next()
        .unwrap();
    ok(&p, &["delete", command]);
    ok(&p, &["check"]);
    let v = items_of(&p)[ID].to_string();
    for says in ["\"First\"", "\"release\":\"5\"", "0003\""] {
        assert!(v.contains(says), "{says}: {v}");
    }
}

/// <tyr-item id="ffaec054-baf2-4cfa-93ca-19ddc9991791" type="integrationtest">
/// One branch replaced an item whose text the other changed, and git merges the new tag
/// without a conflict: joined as text, the change would become part of the new item, and the
/// check would pass. The message names the item both sides are now read as, and says that
/// lines written for another one go there; left out here, the new item is as it was written.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_of_an_item_that_was_replaced() {
    let Some((_d, p)) = repository() else { return };
    // Nothing links to it.
    ok(&p, &["unlink", "R-4", "refines", "R-1"]);
    commit(&p, "Settings");
    let was = read(&p);
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    let theirs = was.replace("text of One.", "text of One, now.");
    std::fs::write(p.join("z.md"), theirs).unwrap();
    commit(&p, "Theirs");
    git_ok(&p, &["switch", "-q", "main"]);
    let ours = was.replace(&item(1, "One", ""), &item(7, "Seven", ""));
    std::fs::write(p.join("z.md"), &ours).unwrap();
    commit(&p, "Ours");
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    let all = found(&p, "conflict-marker");
    assert_eq!(all.len(), 1, "{all:?}");
    let expected = "keep one side, or both joined, and delete the marker lines. Both sides are \
                    read as of 9aa15014 (line 4): lines written for another item, which a \
                    branch moved or replaced, go to that one";
    assert!(all[0].2.ends_with(expected), "{}", all[0].2);

    let text = read(&p);
    let lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    std::fs::write(p.join("z.md"), unmarked(&lines)).unwrap();
    ok(&p, &["check", "--strict"]);
    assert!(items_of(&p).values().any(|v| {
        let v = v.to_string();
        v.contains("Seven") && v.contains("One, now.")
    }));

    // The second side was written for the item that is gone.
    let from = text.find("=======").unwrap();
    let to = text.find(">>>>>>>").unwrap();
    let kept = format!("{}{}", &text[..from], &text[to..]);
    let lines: Vec<String> = kept.split_inclusive('\n').map(String::from).collect();
    std::fs::write(p.join("z.md"), unmarked(&lines)).unwrap();
    ok(&p, &["check", "--strict"]);
    assert_eq!(read(&p), ours);
}

/// <tyr-item id="94d0b6f1-5e27-4c38-b1a9-8c73e2f5d016" type="integrationtest">
/// A table that tyr wrote and that both branches changed by a new item each, in files of
/// their own: `tyr check --fix` takes the conflict away and the table has the rows of both.
/// <tyr-link type="verifies" target="48f7b1d0-a075-4faf-b5dd-9597f56a869d"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_of_both_branches() {
    let Some((_d, p)) = repository() else { return };
    let table = "# List\n\n<tyr-table columns=\"key, title\">\n<tyr-query q=\"type == 'req'\"/>\n</tyr-table>\n";
    std::fs::write(p.join("list.md"), table).unwrap();
    ok(&p, &["check", "--fix"]);
    commit(&p, "Table");
    let add = |file: &str, n: usize, title: &str| {
        std::fs::write(p.join(file), item(n, title, "")).unwrap();
        ok(&p, &["check", "--fix"]);
        commit(&p, title);
    };
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    add("side.md", 5, "Side");
    git_ok(&p, &["switch", "-q", "main"]);
    add("main.md", 6, "Main");
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    let all = found(&p, "conflict-marker");
    assert!(all.len() == 1 && all[0].0 == "list.md", "{all:?}");
    ok(&p, &["check", "--fix"]);
    ok(&p, &["check", "--strict"]);
    let list = std::fs::read_to_string(p.join("list.md")).unwrap();
    for title in ["One", "Four", "Side", "Main"] {
        assert_eq!(list.matches(&format!("| {title} ")).count(), 1, "{list}");
    }
}

/// <tyr-item id="6a2f8c4b-d710-4935-8be6-0e9d5c71f3a4" type="integrationtest">
/// A new link of a reviewed type to an item whose file holds an unresolved merge conflict
/// records no fingerprint and says so, made by `tyr link` with one target or several and by
/// `tyr create`; one that `tyr create` writes to an item of another file records it as before.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_into_a_conflict_waits_for_its_review() {
    let d = tempfile::tempdir().unwrap();
    let p = real_path(d.path());
    let model = reviewed_model("fenced").replace("vcs: git\n", "");
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let open = item(1, "One", "").replace(
        "The text of One.",
        "<<<<<<< HEAD\nOurs.\n=======\nTheirs.\n>>>>>>> side",
    );
    std::fs::write(p.join("open.md"), open).unwrap();
    std::fs::write(p.join("z.md"), item(2, "Two", "")).unwrap();
    std::fs::write(p.join("a.md"), item(3, "Three", "")).unwrap();
    std::fs::write(p.join("b.md"), item(4, "Four", "")).unwrap();
    let r: Value =
        serde_json::from_str(&ok(&p, &["link", "R-3", "R-1", "--format", "json"])).unwrap();
    assert_eq!(
        (&r["unreviewed"], &r["reviewed"]),
        (&json!(true), &Value::Null)
    );
    let r: Value =
        serde_json::from_str(&ok(&p, &["link", "R-4", "R-1", "R-2", "--format", "json"])).unwrap();
    assert_eq!(
        (&r["unreviewed"], &r["reviewed"]),
        (&json!(2), &Value::Null)
    );
    let mut args = vec!["create", "req", "c.md", "--title", "Five", "-f", "key=R-5"];
    args.extend(["--text", "It is five."]);
    args.extend(["--link", "refines=R-1", "--link", "refines=R-2"]);
    ok(&p, &args);
    for (file, reviewed) in [("a.md", 0), ("b.md", 0), ("c.md", 1)] {
        let text = std::fs::read_to_string(p.join(file)).unwrap();
        assert_eq!(
            text.matches("reviewed=").count(),
            reviewed,
            "{file}: {text}"
        );
    }
    let all = found(&p, "unreviewed-link");
    let held = all.iter().filter(|d| d.2.contains("Resolve that first"));
    assert_eq!((all.len(), held.count()), (4, 3), "{all:?}");
}

/// Move the chapter `## A` of `z.md` below `## B`, the last one.
fn swap_chapters(p: &std::path::Path) {
    let text = read(p);
    let (a, b) = (text.find("## A\n").unwrap(), text.find("## B\n").unwrap());
    let moved = format!(
        "{}{}\n{}",
        &text[..a],
        text[b..].trim_end().to_string() + "\n",
        text[a..b].trim_end().to_string() + "\n"
    );
    std::fs::write(p.join("z.md"), moved).unwrap();
}

/// A repository whose `z.md` has a chapter A of R-1 and R-2 and a longer chapter B; on
/// `side` A is moved below B, on `main` R-1 gets a release and a link, and R-2 another text.
/// What the items are on main.
fn moved_and_changed(
    style: &str,
) -> Option<(
    tempfile::TempDir,
    std::path::PathBuf,
    std::collections::BTreeMap<String, Value>,
)> {
    let (d, p) = repository()?;
    git_ok(&p, &["config", "merge.conflictStyle", style]);
    std::fs::write(p.join("tyr-model.yaml"), reviewed_model("fenced")).unwrap();
    let long = |n| item(n, &format!("Long {n}"), "").replace("The text", "A long\n\ntext");
    let a = [item(1, "One", ""), item(2, "Two", "")].join("\n");
    let b = [long(3), long(4), long(5), long(6)].join("\n");
    std::fs::write(p.join("z.md"), format!("# Z\n\n## A\n\n{a}\n## B\n\n{b}")).unwrap();
    commit(&p, "Chapters");
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    swap_chapters(&p);
    commit(&p, "Move A");
    git_ok(&p, &["switch", "-q", "main"]);
    ok(&p, &["set", "R-1", "-f", "release=3"]);
    ok(&p, &["link", "R-1", "refines", "R-3"]);
    ok(&p, &["set", "R-2", "--text", "Changed on main."]);
    commit(&p, "Change A");
    let ours = items_of(&p);
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    Some((d, p, ours))
}

/// <tyr-item id="5b8e2f64-90c7-4a1d-8d3b-c6a7f10e2b95" type="integrationtest">
/// A chapter moved on one branch whose items changed on the other: the conflict's message
/// names each of its items with the line where the move put it, and each `duplicate-id` in
/// what the two differ, with no command. Its items left out of the conflict after what
/// differs is carried over, as the message says, or the side with the move taken whole and
/// what the comparison that `check` names shows brought back, as the guide says, the merge has every
/// value, link and text. With the other side taken, the other comparison shows
/// the move's branch without the changes.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_moved_chapter_keeps_the_changes_of_the_other_branch() {
    let id = |n: usize| format!("9aa15014-0a1b-4c2d-8e3f-00000000000{n}");
    for style in ["merge", "diff3"] {
        let Some((_d, p, ours)) = moved_and_changed(style) else {
            return;
        };
        let text = read(&p);
        let last = |n: usize| {
            1 + (text.lines().enumerate())
                .filter(|(_, l)| l.contains(&format!("id=\"{}\"", id(n))))
                .last()
                .unwrap()
                .0
        };
        let (_, _, says) = found(&p, "conflict-marker").remove(0);
        let expected = format!(
            "{} also stands at line {} and {} at line {}, where one branch moved them: leave \
             them out here, after carrying over what differs in each; then delete the marker \
             lines",
            id(1),
            last(1),
            id(2),
            last(2)
        );
        assert!(says.contains(&expected), "{expected}\n{says}");
        let twice = found(&p, "duplicate-id");
        let of = |n: usize| {
            let at = last(n);
            &twice.iter().find(|d| d.1 == at).unwrap().2
        };
        assert!(
            of(1).contains("differ in release; only the one at z.md:")
                && of(1).contains(" has the link 'refines' to R-3. z.md holds an unresolved"),
            "{}",
            of(1)
        );
        assert!(of(2).contains("differ in text. z.md holds"), "{}", of(2));
        assert!(twice.iter().all(|d| !d.2.contains("`tyr delete")));

        // Carried over: what the conflict has of each goes where the move put it.
        let of_main = git_out(&p, &["show", "HEAD:z.md"]) + "\n";
        let block = |t: &str, n: usize| {
            let tag = t.rfind(&format!("<tyr-item id=\"{}\"", id(n))).unwrap();
            let end = tag + t[tag..].find("</tyr-item>").unwrap();
            t[tag..end].to_string()
        };
        let end = text.find(">>>>>>>").unwrap();
        let after = end + text[end..].find('\n').unwrap() + 1;
        let mut resolved = text[..text.find("<<<<<<<").unwrap()].to_string() + &text[after..];
        for n in [1, 2] {
            resolved = resolved.replace(&block(&resolved, n), &block(&of_main, n));
        }
        std::fs::write(p.join("z.md"), resolved).unwrap();
        ok(&p, &["check", "--strict"]);
        assert_eq!(items_of(&p), ours, "{style}");

        // The side with the move whole: the check is green, and says where to look.
        git_ok(&p, &["checkout", "-q", "--theirs", "z.md"]);
        let r = tyr(&p, &["check"]);
        assert_eq!(r.code, 0, "{}", r.stdout);
        assert_ne!(items_of(&p), ours);
        let commands: Vec<Vec<&str>> = (r.stderr.split("`tyr ").skip(1))
            .map(|c| c.split('`').next().unwrap().split(' ').collect())
            .collect();
        assert_eq!(commands.len(), 1, "{}", r.stderr);
        assert!(r.stderr.contains(" changed: R-1, R-2; "), "{}", r.stderr);
        let theirs = ["diff", "--base", "MERGE_HEAD"];
        let lost = ok(&p, &commands[0]);
        for says in [
            "- release: 3",
            "- refines → R-3",
            "-Changed on main.",
            "+The text of Two.",
        ] {
            assert!(lost.contains(says), "{says}\n{lost}");
        }
        assert!(ok(&p, &theirs).starts_with("No item changed"));
        ok(&p, &["set", "R-1", "-f", "release=3"]);
        ok(&p, &["link", "R-1", "refines", "R-3"]);
        ok(&p, &["set", "R-2", "--text", "Changed on main."]);
        assert!(ok(&p, &commands[0]).starts_with("No item changed"));
        assert_eq!(items_of(&p), ours);
        let at = |t: &str, what: &str| t.find(what).unwrap();
        assert!(at(&read(&p), "## B") < at(&read(&p), "## A"));

        // The other side whole: nothing gone here, and the other branch lacks the changes.
        git_ok(&p, &["checkout", "-q", "--ours", "z.md"]);
        assert!(ok(&p, &commands[0]).starts_with("No item changed"));
        assert!(ok(&p, &theirs).contains("+ release: 3"));
    }
}

/// <tyr-item id="3f6d9a02-c8e1-4b75-9e40-a2b7d4f18c63" type="integrationtest">
/// The line that asks for a look before a merge is committed stands on standard error once
/// no conflict is open: in the repository, in a further worktree and for a project in a
/// subdirectory; not in JSON, without `vcs: git`, while a conflict is open, after the commit,
/// nor in a rebase or a cherry-pick. The report is the same with it and without.
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_look_before_a_merge_is_committed() {
    const HINT: &str = "hint: before you commit this merge: `tyr diff --base HEAD` shows what it \
                        changes in this branch, `tyr diff --base MERGE_HEAD` in the other one; \
                        look for values, links and items that are gone\n";
    let Some((_d, top)) = repository() else {
        return;
    };
    // The project in a subdirectory.
    let sub = top.join("docs");
    std::fs::create_dir(&sub).unwrap();
    for f in ["tyr-model.yaml", "z.md"] {
        std::fs::rename(top.join(f), sub.join(f)).unwrap();
    }
    commit(&top, "Below");
    let text = |p: &std::path::Path, t: &str| ok(p, &["set", "R-2", "--text", t]);
    git_ok(&top, &["switch", "-q", "-c", "side"]);
    text(&sub, "Theirs.");
    commit(&top, "Theirs");
    git_ok(&top, &["switch", "-q", "main"]);
    text(&sub, "Ours.");
    commit(&top, "Ours");
    let away = tempfile::tempdir().unwrap();
    let tree = real_path(away.path()).join("tree");
    git_ok(
        &top,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "more",
            tree.to_str().unwrap(),
        ],
    );
    for dir in [&top, &tree] {
        let p = dir.join("docs");
        let said = |args: &[&str]| tyr(&p, &[&["check"], args].concat()).stderr;
        let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
        assert_eq!(said(&[]), "");
        for (args, hint) in [
            (["merge", "-q", "side"], HINT),
            (["rebase", "-q", "side"], ""),
            (["cherry-pick", "--keep-redundant-commits", "side"], ""),
        ] {
            let head = git_out(dir, &["rev-parse", "HEAD"]);
            assert!(!git(dir, &args), "{args:?}: no conflict");
            assert_eq!(said(&[]), "", "{args:?}: open");
            text(&p, "Both.");
            let r = tyr(&p, &["check"]);
            assert_eq!((r.code, r.stderr.as_str()), (0, hint), "{args:?}");
            assert_eq!(said(&["--format", "json"]), "");
            let without = model.replace("vcs: git\n", "");
            std::fs::write(p.join("tyr-model.yaml"), without).unwrap();
            let bare = tyr(&p, &["check"]);
            assert_eq!((bare.stderr.as_str(), bare.stdout), ("", r.stdout));
            std::fs::write(p.join("tyr-model.yaml"), &model).unwrap();
            if args[0] == "merge" {
                commit(dir, "Merge");
                assert_eq!(said(&[]), "");
            } else {
                assert!(git(dir, &[args[0], "--abort"]));
            }
            git_ok(dir, &["reset", "-q", "--hard", &head]);
        }
    }
}

/// <tyr-item id="045bc66b-8f44-4421-81ab-eaa3a096ae7d" type="integrationtest">
/// A conflict in a code fence and in a string literal fails the check while git joins the file,
/// after `git add` too as long as the merge waits for its commit; a guide's example of a
/// conflict, old or new on a branch, never does, nor any without version control. Once
/// committed, a line beside the report names those left, until they are gone or another commit
/// follows, and the report is sound.
/// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
/// <tyr-link type="verifies" target="48f7b1d0-a075-4faf-b5dd-9597f56a869d"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_a_code_block() {
    let Some((_d, p)) = repository() else { return };
    let write = |name: &str, text: &str| std::fs::write(p.join(name), text).unwrap();
    let guide = |port: &str| format!("# G\n\n{}\n```\nport = {port}\n```\n", item(5, "Five", ""));
    let source = |port: &str| {
        let item = item(6, "Six", "")
            .replace("```xml tyr\n", "")
            .replace("```\n", "");
        let item = item.trim_end().replace('\n', "\n# ").replace("# \n", "#\n");
        format!("# {item}\nUSAGE = \"\"\"\nport = {port}\n\"\"\"\n")
    };
    let example = |n: usize| {
        let c = "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> side\n";
        format!("# E\n\n{}\n```\n{c}```\n", item(n, "Shown", ""))
    };
    write("guide.md", &guide("1"));
    write("a.py", &source("1"));
    write("example.md", &example(7));
    commit(&p, "Code");
    let r = tyr(&p, &["check"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{}", r.stdout);
    git_ok(&p, &["switch", "-q", "-c", "side"]);
    write("guide.md", &guide("2"));
    write("a.py", &source("2"));
    write("new.md", &example(8));
    commit(&p, "Theirs");
    git_ok(&p, &["switch", "-q", "main"]);
    write("guide.md", &guide("3"));
    write("a.py", &source("3"));
    commit(&p, "Ours");
    let main = git_out(&p, &["rev-parse", "HEAD"]);

    // Where a file has its first marker line, and what the check says there.
    let line = |name: &str| {
        let text = std::fs::read_to_string(p.join(name)).unwrap();
        1 + text.lines().position(|l| l.starts_with("<<<<<<<")).unwrap()
    };
    let error = |name: &str| {
        let at = line(name);
        let to = at + 4;
        format!(
            "{name}:{at}:1: error[conflict-marker]: a merge conflict in code is not resolved (to \
             line {to}): keep one side, or both joined, and delete the marker lines; an example \
             of your own is none once the merge is committed\n"
        )
    };
    let fails = |names: &[&str], when: &str| {
        let r = tyr(&p, &["check"]);
        assert_eq!(r.code, i32::from(!names.is_empty()), "{when}: {}", r.stdout);
        for name in names {
            assert!(r.stdout.contains(&error(name)), "{when}: {}", r.stdout);
        }
        let n = r.stdout.matches("conflict-marker").count();
        assert_eq!(n, names.len(), "{when}: {}", r.stdout);
        r.stderr
    };
    let both = ["guide.md", "a.py"];
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    fails(&both, "open");
    // One path only.
    let r = tyr(&p, &["check", "guide.md"]);
    assert!(r.stdout.contains(&error("guide.md")) && !r.stdout.contains("a.py"));
    // Without version control as before.
    std::fs::write(p.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
    assert_eq!(fails(&[], "no vcs"), "");
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    git_ok(&p, &["add", "-A"]);
    fails(&both, "added");
    let left = std::fs::read_to_string(p.join("a.py")).unwrap();
    write("guide.md", &guide("4"));
    fails(&["a.py"], "one resolved");

    commit(&p, "Merge side");
    let merge = git_out(&p, &["rev-parse", "HEAD"]);
    let hint = |places: &str| {
        format!(
            "warning: the last commit, merge {}, has a conflict in code that no branch had: \
             {places}; resolve it, or leave an example as it is\n",
            &merge[..8]
        )
    };
    let at = |shift: usize| format!("a.py:{}", line("a.py") + shift);
    assert_eq!(fails(&[], "committed"), hint(&at(0)));
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 0);
    assert_eq!(tyr(&p, &["check", "--format", "json"]).stderr, "");
    // An example written since is none of the merge.
    write("later.md", &example(9).replace("side", "topic"));
    let own = "\n```\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> topic\n```\n";
    write("guide.md", &(guide("4") + own));
    assert_eq!(fails(&[], "written since"), hint(&at(0)));
    write("a.py", &source("4"));
    assert_eq!(fails(&[], "resolved"), "");
    write("a.py", &left);
    commit(&p, "One later");
    assert_eq!(fails(&[], "one commit later"), "");

    // Of a version, whatever the files have by now.
    git_ok(&p, &["reset", "-q", "--hard", &main]);
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    fails(&both, "again");
    let r = tyr(&p, &["report", "--head", "HEAD", "--format", "json"]);
    assert!(!r.stdout.contains("conflict-marker"), "{}", r.stdout);
    git_ok(&p, &["merge", "--abort"]);

    // An example in a file that the other branch renamed.
    git_ok(&p, &["switch", "-q", "side"]);
    std::fs::create_dir(p.join("docs")).unwrap();
    git_ok(&p, &["mv", "example.md", "docs/example.md"]);
    commit(&p, "Rename");
    git_ok(&p, &["switch", "-q", "main"]);
    let more = "\n```\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> new\n```\n";
    write("example.md", &(example(7) + more));
    commit(&p, "One more");
    let main = git_out(&p, &["rev-parse", "HEAD"]);
    assert!(!git(&p, &["merge", "-q", "side"]), "no conflict");
    let moved = std::fs::read_to_string(p.join("docs").join("example.md")).unwrap();
    assert!(moved.contains(">>>>>>> new"), "{moved}");
    fails(&both, "renamed");
    git_ok(&p, &["add", "-A"]);
    fails(&both, "renamed, added");
    for (name, text) in [("guide.md", guide("4")), ("a.py", source("4"))] {
        write(name, &text);
    }
    commit(&p, "Merge again");
    let said = fails(&[], "renamed, committed");
    assert!(!said.contains("conflict in code"), "{said}");

    // In a rebase while git has the file unmerged.
    git_ok(&p, &["reset", "-q", "--hard", &main]);
    assert!(!git(&p, &["rebase", "-q", "side"]), "no conflict");
    fails(&both, "rebase");
}
