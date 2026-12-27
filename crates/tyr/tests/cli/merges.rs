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
fn ok(p: &std::path::Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stdout
}

/// The items of the project by id: title, text, fields (the key is one of them) and links
/// with their review.
fn items_of(p: &std::path::Path) -> std::collections::BTreeMap<String, Value> {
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
fn found(p: &std::path::Path, code: &str) -> Vec<(String, usize, String)> {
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
             of them; carry over what it needs from this one, then delete this one (`tyr delete \
             z.md:{line}`), and run `tyr check` again after each deletion"
        ));
        assert_eq!(three, left == 3, "{says}");
        assert_eq!(
            says.matches("`tyr delete").count(),
            if three { 1 } else { 2 }
        );
        assert_eq!(says.contains("`tyr check` again"), left > 1, "{says}");
        ok(&p, &["delete", &format!("{file}:{line}")]);
        left -= 1;
    }
    let titles: Vec<String> = (items_of(&p).values())
        .map(|v| v[0].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["One", "Two", "Three", "Four"]);
}
