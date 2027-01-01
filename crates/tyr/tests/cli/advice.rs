//! The advice `check` and `review` print, followed as it reads: no link that was right is
//! gone afterwards.

use super::*;

/// The commands of `text`: what stands between backticks after `tyr `, as arguments.
fn commands(text: &str) -> Vec<Vec<String>> {
    (text.split("`tyr ").skip(1))
        .filter_map(|rest| rest.split_once('`'))
        .map(|(cmd, _)| cmd.split(' ').map(String::from).collect())
        .collect()
}

/// Run the command `args` of a message; its output.
fn follow(dir: &std::path::Path, args: &[String]) -> String {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = tyr(dir, &args);
    assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
    r.stdout
}

/// The one line of `check` in `dir` with the code `code`.
fn line(dir: &std::path::Path, code: &str) -> String {
    let out = tyr(dir, &["check"]).stdout;
    let lines: Vec<&str> = (out.lines())
        .filter(|l| l.contains(&format!("[{code}]")))
        .collect();
    assert_eq!(lines.len(), 1, "{code}: {out}");
    lines[0].to_string()
}

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("aaaaaaaa-0000-4000-8000-00000000000{n}")
}

/// Item `n` of type `ty` with the key `key`, the text `text` and `links` (tags) in it.
fn item(n: usize, ty: &str, key: &str, text: &str, links: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n\n{text}\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

/// The model of a project of requirements and the tests that verify them, reviewed; `more`
/// stands first.
fn model(more: &str, from: &str, to: &str) -> String {
    let field = "fields: [{name: key, type: string, unique: true}]";
    let types: String = (["req", "test"].iter())
        .map(|t| format!("  - {{name: {t}, {field}}}\n"))
        .collect();
    format!(
        "{more}vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n{types}links:\n  - {{name: verifies, from: {from}, to: {to}, review: true, require_outgoing: warn}}\n"
    )
}

/// A library `lib` with the versions v1.0 (L-1) and v2.0 (L-1 reworded, L-2 new), each a tag
/// of its own repository, and `app`, whose tests A-1 and A-2 link to both as they are in
/// v2.0, reviewed. `None` without git.
fn library_and_app() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    write_file(
        &lib,
        "tyr-model.yaml",
        &model("id: demo/lib\n", "test", "req"),
    );
    let first = item(1, "req", "L-1", "The pump shall stop within 3 s.", "");
    write_file(&lib, "lib.md", &first);
    let release = |tag: &str| {
        git(&lib, &["add", "-A"]) && git(&lib, &["commit", "-qm", tag]) && git(&lib, &["tag", tag])
    };
    if !(git(&lib, &["init", "-q"]) && release("v1.0")) {
        return None;
    }
    let second = first.replace("3 s", "2 s") + &item(2, "req", "L-2", "The pump shall start.", "");
    write_file(&lib, "lib.md", &second);
    assert!(release("v2.0"));
    write_file(
        &app,
        "tyr-model.yaml",
        &model(
            "id: demo/app\nexternals:\n  - {id: demo/lib, path: ../lib}\n",
            "test",
            "'demo/lib:req'",
        ),
    );
    for n in [1, 2] {
        write_file(
            &app,
            &format!("a{n}.md"),
            &item(n + 2, "test", &format!("A-{n}"), "Run it.", ""),
        );
        let r = tyr(
            &app,
            &["link", &format!("A-{n}"), "verifies", &format!("L-{n}")],
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let r = tyr(&app, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    Some(d)
}

/// The files of `app` in [`library_and_app`].
fn app_files(app: &std::path::Path) -> String {
    read(app, "a1.md") + &read(app, "a2.md")
}

/// <tyr-item id="7eeb2997-1149-4e76-94ae-166c08665637" type="integrationtest">
/// With a library checked out at an older version than the links were made at, `check` asks
/// whether that copy is up to date before anything else, and names removing the link last,
/// as the end of its trace; of a required link it does not also say to add it. With the
/// right version checked out, as asked, the check is clean and no link has changed.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn an_older_copy_costs_no_link() {
    let Some(d) = library_and_app() else { return };
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    let before = app_files(&app);
    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    let gone = id(2);
    let l = line(&app, "dangling-link");
    assert!(
        l.ends_with(&format!(
            "A-2: link 'verifies' points to {gone}, which is not in project 'demo/lib' as found \
             here. Is that copy up to date (`tyr projects` shows where it is and its commit)? If it is, link \
             what took the item's place, or remove the link, which ends this trace \
             (`tyr unlink A-2 verifies {gone}`)"
        )),
        "{l}"
    );
    let l = line(&app, "missing-outgoing-link");
    assert!(
        l.ends_with("; its link to aaaaaaaa leads to no item") && commands(&l).is_empty(),
        "{l}"
    );
    // The first command shows which copy it is.
    let asked = commands(&line(&app, "dangling-link")).remove(0);
    let shown = follow(&app, &asked);
    let lib_line = shown.lines().find(|l| l.starts_with("demo/lib")).unwrap();
    let commit = git_out(&lib, &["rev-parse", "HEAD"]);
    assert!(
        lib_line.ends_with(&format!("  1 item  at v1.0 ({})", &commit[..8])),
        "{shown}"
    );
    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    let r = tyr(&app, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(app_files(&app), before);
}

/// <tyr-item id="8cab5bb9-bef0-4b06-8b7a-16a67de632e3" type="integrationtest">
/// An item lost in an edit is asked back before its links are removed: brought back, the
/// check is clean with every link. Of a link to an obsolete item the message says to link
/// the replacement first: that and the printed command leave the link to the replacement.
/// A reference to a lost item is told the same.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn a_lost_item_is_brought_back_first() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        &model("", "test", "req").replace("vcs: git\n", ""),
    );
    let reqs = [
        item(1, "req", "R-1", "The pump shall stop.", ""),
        item(2, "req", "R-2", "The pump shall stop at once.", ""),
    ];
    write_file(p, "reqs.md", &reqs.concat());
    write_file(p, "tests.md", &item(3, "test", "T-1", "Run it.", ""));
    write_file(p, "notes.md", "# Notes\n\nSee R-1.\n");
    for args in [
        vec!["link", "T-1", "verifies", "R-1"],
        vec!["ref", "notes.md", "R-1"],
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
    }
    let (before, notes) = (read(p, "tests.md"), read(p, "notes.md"));
    // Lost in an edit.
    write_file(p, "reqs.md", &reqs[1]);
    let l = line(p, "dangling-link");
    let says = [
        "If the item was lost in an edit or a merge, bring it back;",
        "if another took its place, link that one instead;",
        "or remove the link, which ends this trace (`tyr unlink T-1 verifies ",
    ];
    let at: Vec<Option<usize>> = says.iter().map(|s| l.find(s)).collect();
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{l}");
    let l = line(p, "dangling-ref");
    assert!(
        l.contains("which no item here has: bring the item back if it was lost, point the"),
        "{l}"
    );
    write_file(p, "reqs.md", &reqs.concat());
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!((read(p, "tests.md"), read(p, "notes.md")), (before, notes));
    // Replaced: the command that is printed, with the replacement filled in.
    let out = tyr(p, &["obsolete", "R-1"]).stdout;
    assert!(
        out.contains(
            "still linked from (point these at what replaced it (`tyr link T-1 NEW --instead-of \
             R-1`); remove the links only if nothing did):"
        ),
        "{out}"
    );
    let l = line(p, "link-to-obsolete");
    assert!(
        l.contains("obsolete: point it at the item that replaced it (`tyr link T-1 verifies NEW")
            && l.contains("without a replacement, removing it (`tyr unlink T-1 verifies R-1`)"),
        "{l}"
    );
    follow(p, &commands(&l.replace("NEW", "R-2"))[0]);
    let j = tyr(p, &["show", "T-1", "--format", "json"]).json();
    let links = j["links_out"].as_array().unwrap();
    assert_eq!(links.len(), 1, "{j}");
    assert_eq!(links[0]["item"]["key"], "R-2", "{j}");
}

/// <tyr-item id="7dcc58ba-a66f-4960-a7ab-82d2c6b579c6" type="integrationtest">
/// After a merge in which two branches each added a requirement at one place, a test's
/// link to the one the conflict hides is reported with the file to resolve first and no
/// command, and so is a suspect link into that file. `tyr review` refuses a link to an item
/// of that file when its item is named, and leaves it out, with the reason and no
/// `tyr unlink`, of a review of everything. Both sides kept, as the conflict's own message
/// says, the check is clean and every link is as it was.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn an_open_conflict_holds_commands_back() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(p, "tyr-model.yaml", &model("", "test", "req"));
    let first = item(1, "req", "R-1", "The pump shall stop.", "");
    write_file(p, "reqs.md", &first);
    write_file(
        p,
        "more.md",
        &item(4, "req", "R-4", "The fan shall stop.", ""),
    );
    let tests = item(5, "test", "T-1", "Run it.", "") + &item(6, "test", "T-2", "Look.", "");
    write_file(p, "tests.md", &tests);
    let link = |from: &str, to: &str| {
        let r = tyr(p, &["link", from, "verifies", to]);
        assert_eq!(r.code, 0, "{}", r.stderr);
    };
    link("T-2", "R-1");
    let commit = |m: &str| git(p, &["add", "-A"]) && git(p, &["commit", "-qm", m]);
    if !(git(p, &["init", "-q"]) && commit("base")) {
        return;
    }
    // On another branch R-3 and the test of it; here R-2 at the same place.
    assert!(git(p, &["switch", "-qc", "other"]));
    let third = item(3, "req", "R-3", "The pump shall start.", "");
    write_file(p, "reqs.md", &(first.clone() + &third));
    link("T-1", "R-3");
    assert!(commit("R-3") && git(p, &["switch", "-q", "main"]));
    let second = item(2, "req", "R-2", "The pump shall wait.", "");
    write_file(p, "reqs.md", &(first.clone() + &second));
    assert!(commit("R-2"));
    assert!(!git(p, &["merge", "-q", "other"]), "a conflict");
    let merged = read(p, "tests.md");
    let l = line(p, "dangling-link");
    assert!(
        l.ends_with(&format!(
            "T-1: link 'verifies' points to {}, which is not read: reqs.md holds an unresolved \
             merge conflict, which may hide it. Resolve that first",
            id(3)
        )),
        "{l}"
    );
    // The target of T-2's link changed meanwhile, in the file with the conflict.
    let conflict = read(p, "reqs.md");
    write_file(
        p,
        "reqs.md",
        &conflict.replace("pump shall stop", "pump shall halt"),
    );
    let l = line(p, "suspect-link");
    assert!(
        l.ends_with(
            "T-2: 'verifies' link to R-1 is suspect: reqs.md, which holds R-1, has an \
             unresolved merge conflict. Resolve that first, then judge the link"
        ),
        "{l}"
    );
    let at = 1
        + (read(p, "reqs.md").lines())
            .position(|l| l.starts_with("<<<<<<<"))
            .unwrap();
    let holds = format!("reqs.md:{at} holds an unresolved merge conflict");
    let r = tyr(p, &["review", "T-2"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{holds}: resolve it, then judge the link T-2 verifies → R-1"
        )),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["review", "."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains(&format!(": {holds} (resolve it, then judge the link)"))
            && !r.stdout.contains("unlink")
            && r.stdout.ends_with("nothing to review; 1 not reviewed\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["review", ".", "--format", "json"]).json();
    assert_eq!(j["skipped"][0]["conflict"], true, "{j}");
    // Listed it waits, as before.
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert_eq!(j["links"][0]["state"], "suspect", "{j}");
    assert_eq!(read(p, "tests.md"), merged);
    // Both sides kept.
    write_file(p, "reqs.md", &(first + &second + &third));
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(read(p, "tests.md"), merged);
}

/// <tyr-item id="da58108a-b796-4cf1-b52a-b17e843bd3b8" type="integrationtest">
/// While a file of another project holds an unresolved conflict, a link and a reference to
/// an item it lacks and links to an obsolete item of that file name the conflict there and
/// no command.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn a_conflict_in_another_project_holds_commands_back() {
    let Some(d) = library_and_app() else { return };
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    write_file(&app, "notes.md", "See L-2.\n");
    assert_eq!(tyr(&app, &["ref", "notes.md", "L-2"]).code, 0);
    let text = read(&lib, "lib.md");
    let at = text
        .find("<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002")
        .unwrap();
    let conflict = "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
    let text = text[..at].replace("key=\"L-1\"", "key=\"L-1\" obsolete=\"true\"") + conflict;
    write_file(&lib, "lib.md", &text);
    for (code, says) in [
        (
            "dangling-link",
            "which is not in project 'demo/lib' as found here: lib.md of that project holds an \
             unresolved merge conflict, which may hide it. Resolve that first",
        ),
        ("dangling-ref", "which may hide it. Resolve that first"),
        (
            "link-to-obsolete",
            "link to L-1 in project 'demo/lib', which is obsolete as read here, but lib.md of \
             project 'demo/lib', which holds L-1, has an unresolved merge conflict. Resolve that \
             first, then judge the link",
        ),
    ] {
        let l = line(&app, code);
        assert!(l.ends_with(says) && commands(&l).is_empty(), "{l}");
    }
}

/// <tyr-item id="46bde682-3bc8-4349-8b51-cf16098e6f18" type="integrationtest">
/// `tyr review` of an item whose own links are current names the links to it that wait and
/// the command that lists them, in text and as `to_these` in JSON, with the one hint after
/// the list that confirms a link; not for a path, and not with `--to`. The message of a
/// suspect link gives the command that shows what changed before the one that confirms
/// that link alone; both followed, no other link is confirmed.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn a_review_leads_to_what_changed_first() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = model("", "test", "req").replace("vcs: git\n", "");
    write_file(p, "tyr-model.yaml", &model);
    let reqs = item(1, "req", "R-1", "The pump shall stop within 3 s.", "")
        + &item(2, "req", "R-2", "The fan shall stop within 3 s.", "");
    write_file(p, "reqs.md", &reqs);
    let tests = item(3, "test", "T-1", "Run it.", "") + &item(4, "test", "T-2", "Look.", "");
    write_file(p, "tests.md", &tests);
    for args in [
        ["link", "T-1", "verifies", "R-1"].as_slice(),
        &["link", "T-1", "verifies", "R-2"],
        &["link", "T-2", "verifies", "R-1", "--unreviewed"],
    ] {
        assert_eq!(tyr(p, args).code, 0);
    }
    write_file(p, "reqs.md", &reqs.replace("3 s", "2 s"));
    let says = "nothing to review in R-1's own links; 1 link to it is suspect, 1 unreviewed \
                (`tyr review --list --to R-1`)\n";
    assert_eq!(tyr(p, &["review", "R-1"]).stdout, says);
    let listed = follow(p, &commands(says)[0]);
    assert!(
        listed.ends_with("2 links to review (1 suspect, 1 unreviewed)\n"),
        "{listed}"
    );
    let both = tyr(p, &["review", "R-1", "R-2"]).stdout;
    assert_eq!(
        both,
        "nothing to review in the items' own links; 2 links to them are suspect, 1 unreviewed \
         (`tyr review --list`, for R-1, R-2)\n"
    );
    let j = tyr(p, &["review", "R-1", "--format", "json"]).json();
    assert_eq!(
        j["to_these"],
        json!({"items": ["R-1"], "suspect": 1, "unreviewed": 1,
               "command": "tyr review --list --to R-1"})
    );
    for args in [
        ["review", "reqs.md"].as_slice(),
        &["review", "R-1", "--to", "R-2"],
    ] {
        assert_eq!(tyr(p, args).stdout, "nothing to review\n", "{args:?}");
    }
    // The suspect link to R-1: look, then that link alone.
    let out = tyr(p, &["check"]).stdout;
    let l = (out
        .lines()
        .find(|l| l.contains("T-1: 'verifies' link to R-1")))
    .unwrap();
    assert!(
        l.ends_with(
            "is suspect: R-1 changed since the link was reviewed. See what changed (`tyr review \
             --list --to R-1`); if the link still holds, confirm it (`tyr review T-1 --to R-1`)"
        ),
        "{l}"
    );
    let outs: Vec<String> = commands(l).iter().map(|c| follow(p, c)).collect();
    assert!(outs[1].ends_with("reviewed 1 link\n"), "{outs:?}");
    // The unreviewed one the same: one link of the item.
    let l = line(p, "unreviewed-link");
    assert!(
        l.ends_with("read both items, then confirm it (`tyr review T-2 --to R-1`)"),
        "{l}"
    );
    follow(p, &commands(&l)[0]);
    let l = line(p, "suspect-link");
    assert!(l.contains("T-1: 'verifies' link to R-2"), "{l}");
}

/// <tyr-item id="28ffc564-f096-453d-855d-893717b95386" type="integrationtest">
/// `tyr projects` names the version of each copy with version control: its tag and commit,
/// the distance from the nearest tag, the commit alone without a tag, and whether files
/// differ from it (`vcs` and `describe` in JSON); a project without version control has
/// none.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// </tyr-item>
#[test]
fn projects_shows_the_version_of_each_copy() {
    let Some(d) = library_and_app() else { return };
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    let ends = |dir: &std::path::Path, id: &str| {
        let out = tyr(dir, &["projects"]).stdout;
        let l = out.lines().find(|l| l.starts_with(id)).unwrap();
        l.rsplit_once("items").unwrap().1.to_string()
    };
    let short = || git_out(&lib, &["rev-parse", "HEAD"])[..8].to_string();
    assert_eq!(ends(&app, "demo/lib"), format!("  at v2.0 ({})", short()));
    // In no repository: no version, and no error.
    assert_eq!(ends(&app, "demo/app"), "");
    let j = tyr(&app, &["projects", "--format", "json"]).json();
    assert_eq!(j["projects"][1]["describe"], "v2.0", "{j}");
    assert_eq!(j["projects"][1]["vcs"]["dirty"], false, "{j}");
    assert!(j["projects"][0].get("vcs").is_none(), "{j}");
    // Neither added nor of use to the project: no difference.
    write_file(&lib, "note.md", "A note.\n");
    assert_eq!(ends(&app, "demo/lib"), format!("  at v2.0 ({})", short()));
    assert!(git(&lib, &["add", "note.md"]));
    assert_eq!(
        ends(&app, "demo/lib"),
        format!("  at v2.0 ({}), uncommitted changes", short())
    );
    assert!(git(&lib, &["add", "-A"]) && git(&lib, &["commit", "-qm", "Note"]));
    assert_eq!(ends(&app, "demo/lib"), format!("  at v2.0-1-g{}", short()));
    // A tag that looks like git's name for a commit after one.
    assert!(git(&lib, &["tag", "rel-g"]));
    assert_eq!(ends(&app, "demo/lib"), format!("  at rel-g ({})", short()));
    assert!(git(&lib, &["tag", "-d", "v1.0", "v2.0", "rel-g"]));
    assert_eq!(ends(&app, "demo/lib"), format!("  at {}", short()));
    assert_eq!(ends(&lib, "demo/lib"), format!("  at {}", short()));
}

/// <tyr-item id="c75dcbd7-1cea-4225-b221-cf2d5a8ac52b" type="integrationtest">
/// A link to an item that is obsolete in another project's copy: `check` and `tyr review`
/// ask whether that copy is up to date before they name removing the link, with the project
/// in the command, so that it is found beside an item of the same key here. While the file
/// that holds the link has an open merge conflict, `check` gives no command for it.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn an_obsolete_item_elsewhere_asks_for_the_copy_first() {
    let Some(d) = library_and_app() else { return };
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    let text = read(&lib, "lib.md").replace("key=\"L-1\"", "key=\"L-1\" obsolete=\"true\"");
    write_file(&lib, "lib.md", &text.replace("2 s", "1 s"));
    write_file(&app, "own.md", &item(5, "req", "L-1", "Another one.", ""));
    let l = line(&app, "link-to-obsolete");
    let asks = l.find("Is that copy up to date (`tyr projects`)? If it is, point it at");
    let removes = l.find("`tyr unlink A-1 verifies demo/lib:L-1`");
    assert!(asks.is_some() && asks < removes, "{l}");
    let r = tyr(&app, &["review", "--list"]).stdout;
    // Changed since its review, and obsolete now: listed as not reviewed.
    let asks = r.find("is that project's copy up to date (`tyr projects`)? If it is, point");
    let removes = r.find("which ends this trace (`tyr unlink A-1 verifies demo/lib:L-1`");
    assert!(asks.is_some() && asks < removes, "{r}");
    // The command names the link that is meant.
    let before = read(&app, "a1.md");
    let r = tyr(&app, &["unlink", "A-1", "verifies", "demo/lib:L-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    let conflict = "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
    write_file(&app, "a1.md", &(before + conflict));
    let l = line(&app, "link-to-obsolete");
    assert!(
        l.ends_with(
            "but a1.md, which holds the link, has an unresolved merge conflict. Resolve that \
             first, then judge the link"
        ),
        "{l}"
    );
}

/// <tyr-item id="3d0c2f64-4469-47b5-8109-a549b0552e29" type="integrationtest">
/// A link whose fingerprint tyr cannot read is confirmed by the command `check` gives for
/// it. `tyr init` over a model names the command that starts over with the directory it was
/// given, so that it never replaces the model of another one.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// <tyr-link type="verifies" target="e7ce328a-539f-4072-b913-98b6b0976f98"></tyr-link>
/// </tyr-item>
#[test]
fn advice_works_as_given() {
    let Some(d) = library_and_app() else { return };
    let app = d.path().join("app");
    let text = read(&app, "a1.md");
    let at = text.find("reviewed=\"").unwrap() + "reviewed=\"".len();
    let end = at + text[at..].find('"').unwrap();
    write_file(
        &app,
        "a1.md",
        &format!("{}nonsense{}", &text[..at], &text[end..]),
    );
    let l = line(&app, "malformed-tag");
    let command = commands(&l).pop().unwrap();
    assert_eq!(command, ["review", "A-1", "--to", "demo/lib:L-1"], "{l}");
    follow(&app, &command);
    assert_eq!(read(&app, "a1.md"), text);

    let r = tyr(d.path(), &["-C", "lib", "init", "--id", "x/y"]);
    assert_eq!(r.code, 2);
    let command = commands(&r.stderr).pop().unwrap();
    // As `tyr` runs it here: its own `-C` first.
    assert!(
        command.join(" ").ends_with("-C lib init --id x/y --force"),
        "{}",
        r.stderr
    );
}

/// The messages of `check` in `dir` with the code `unknown-key`.
fn unknown_keys(dir: &std::path::Path) -> Vec<String> {
    (tyr(dir, &["check"]).stdout.lines())
        .filter(|l| l.contains("[unknown-key]"))
        .map(String::from)
        .collect()
}

/// <tyr-item id="c502574d-dd92-4f34-978e-fab5404ebd44" type="integrationtest">
/// A list whose query names an item by a key that no item has is a warning, which `--strict`
/// fails for: after a change of the key, which says before and after which lists lose the
/// item, and after its deletion. With the present key written, or the key taken out, as
/// asked, the check is clean and the list holds the item again. An open merge conflict is
/// named first, without a word of taking the key out. `tyr list` says nothing of it.
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_naming_a_key_nobody_has() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let types = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n";
    write_file(p, "tyr-model.yaml", types);
    let r1 = item(1, "req", "N-7", "Heat.", "");
    write_file(p, "a.md", &(r1 + &item(2, "req", "N-8", "Cool.", "")));
    let cr = "<tyr-list>\n\n<tyr-query q='key in [\"N-7\", \"N-8\"]'/>\n\n</tyr-list>\n\nAll others: \n\n<tyr-list>\n\n<tyr-query q='key != \"N-8\"'/>\n\n</tyr-list>\n";
    write_file(p, "cr.md", cr);
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);

    // Told before and after; the query that leaves the key out only holds the word.
    let looked = tyr(p, &["set", "N-8", "key=N-9", "--check"]).stdout;
    let would = "  lists that would lose the item, whose queries name the old key (write the new one there): cr.md:3\n";
    assert!(looked.contains(would), "{looked}");
    assert!(
        looked.contains("  the old key stays in queries: cr.md:16\n"),
        "{looked}"
    );
    let did = tyr(p, &["set", "N-8", "key=N-9"]).stdout;
    let lost = "  lists that lost the item, whose queries name the old key (write the new one there): cr.md:3\n";
    assert!(did.contains(lost), "{did}");

    let said = unknown_keys(p);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("cr.md:3:1: warning"), "{said:?}");
    assert!(
        said[0].ends_with(
            "no item has the key N-8: the key was changed, the item deleted, or it never was \
             there. Write the present key, or take it out (the whole query, if it asks for \
             nothing else)"
        ),
        "{said:?}"
    );
    assert_eq!(tyr(p, &["check", "--strict"]).code, 1);
    assert_eq!(tyr(p, &["list", "-q", "key == \"N-8\""]).code, 0);

    // Each list that lost a row moved what is below it: the lines are those of the file now.
    let two =
        "\n<tyr-list>\n\n<tyr-query q='key in [\"N-7\", \"N-9\"]'/>\n\n</tyr-list>\n\nAs N-7 is.\n";
    let was = read(p, "cr.md");
    write_file(p, "two.md", &two.repeat(2));
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    let said = tyr(p, &["set", "N-7", "N-9", "key=M-#"]).stdout;
    let text = read(p, "two.md");
    for (what, needle) in [
        ("(write the new one there)", "<tyr-query"),
        ("plain words", "As N-7"),
    ] {
        let at: Vec<String> = (text.lines().enumerate())
            .filter(|(_, l)| l.contains(needle))
            .map(|(n, _)| format!("two.md:{}", n + 1))
            .collect();
        let line = said.lines().find(|l| l.contains(what)).unwrap();
        assert!(line.ends_with(&at.join(", ")), "{at:?}: {said}");
    }
    std::fs::remove_file(p.join("two.md")).unwrap();
    for (from, to) in [("M-1", "N-7"), ("M-2", "N-9")] {
        assert_eq!(tyr(p, &["set", from, &format!("key={to}")]).code, 0);
    }
    write_file(p, "cr.md", &was);

    // The present key, as asked.
    let asked = read(p, "cr.md").replace("\"N-7\", \"N-8\"", "\"N-7\", \"N-9\"");
    write_file(p, "cr.md", &asked);
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
    assert!(read(p, "cr.md").contains("- [N-9: Cool.](a.md)"));

    // An obsolete item is there; a deleted one is not, and its key is taken out.
    assert_eq!(tyr(p, &["obsolete", "N-9"]).code, 0);
    assert!(unknown_keys(p).is_empty());
    assert_eq!(tyr(p, &["delete", "N-9"]).code, 0);
    assert_eq!(unknown_keys(p).len(), 1);
    write_file(p, "cr.md", &read(p, "cr.md").replace(", \"N-9\"", ""));
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);

    // A conflict that may hide the item comes first.
    let n9 = item(2, "req", "N-9", "Cool.", "");
    let open = format!("<<<<<<< HEAD\n{n9}=======\n>>>>>>> other\n");
    write_file(p, "a.md", &(read(p, "a.md") + &open));
    write_file(
        p,
        "cr.md",
        &read(p, "cr.md").replace("\"N-7\"]", "\"N-7\", \"N-5\"]"),
    );
    let said = unknown_keys(p);
    assert!(
        said.len() == 1 && said[0].contains("it names N-5, which is not read: a.md holds"),
        "{said:?}"
    );
    assert!(!said[0].contains("take it out"), "{said:?}");
}

/// <tyr-item id="7d8984fd-8551-448b-ae17-1e96facdbd6b" type="integrationtest">
/// A query's keys are looked for in the project it queries: one missing in another project
/// asks first whether its copy is up to date, and checking out the right one ends it; keys
/// that only another project has ask for `project="…"`, on the query or on one of its own,
/// which ends it too; of a project that is not available nothing is said, nor of a query
/// refused as an error.
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_naming_a_key_of_another_project() {
    let Some(d) = library_and_app() else { return };
    let (lib, app) = (d.path().join("lib"), d.path().join("app"));
    let list = |q: &str| write_file(&app, "q.md", &format!("<tyr-list>\n\n{q}\n\n</tyr-list>\n"));
    let query = "<tyr-query project=\"demo/lib\" q='key in [\"L-1\", \"L-2\"]'/>";
    list(query);
    assert!(unknown_keys(&app).is_empty());

    assert!(git(&lib, &["checkout", "-q", "v1.0"]));
    let said = unknown_keys(&app);
    assert!(
        said.len() == 1
            && said[0].contains(
                "no item of project 'demo/lib' as found here has the key L-2. Is that copy up to \
                 date (`tyr projects` shows"
            ),
        "{said:?}"
    );
    assert!(git(&lib, &["checkout", "-q", "v2.0"]));
    assert!(unknown_keys(&app).is_empty());

    list("<tyr-query q='key in [\"L-1\", \"L-2\"]'/>");
    let said = unknown_keys(&app);
    assert!(
        said.len() == 1
            && said[0].ends_with(
                "no item here has the key L-1 or L-2, but project demo/lib does: add \
                 project=\"demo/lib\" to the query's tag"
            ),
        "{said:?}"
    );
    list(query);
    assert!(unknown_keys(&app).is_empty());

    // Of both projects: a query for each.
    list("<tyr-query q='key in [\"A-1\", \"L-2\"]'/>");
    let said = unknown_keys(&app);
    assert!(
        said.len() == 1
            && said[0].ends_with(
                "no item here has the key L-2, but project demo/lib does: take it out here and \
                 list it with a query of its own, with project=\"demo/lib\""
            ),
        "{said:?}"
    );
    list(&format!(
        "<tyr-query q='key in [\"A-1\"]'/>\n{}",
        query.replace("\"L-1\", ", "")
    ));
    assert!(unknown_keys(&app).is_empty());

    // Refused as asking for what cannot be there: said once.
    list("<tyr-query q='type == \"tyr-doc\" && key == \"a1.md\"'/>");
    assert!(tyr(&app, &["check"]).stdout.contains("[invalid-query]"));
    assert!(unknown_keys(&app).is_empty());

    std::fs::rename(&lib, d.path().join("away")).unwrap();
    list("<tyr-query project=\"demo/lib\" q='key == \"L-9\"'/>");
    assert!(unknown_keys(&app).is_empty());
}
