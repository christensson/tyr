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
             here. Is that copy up to date (`tyr projects` shows where it is)? If it is, link \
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
    assert!(shown.contains("demo/lib"), "{shown}");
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
    // Replaced: the replacement linked, then the command that is printed.
    let out = tyr(p, &["obsolete", "R-1"]).stdout;
    assert!(
        out.contains(
            "still linked from (link these to what replaced it; remove the links only if \
             nothing did):"
        ),
        "{out}"
    );
    let l = line(p, "link-to-obsolete");
    assert!(
        l.contains("obsolete: link the item that replaced it, then remove this link (`tyr unlink")
            && l.ends_with("without a replacement, removing it ends this trace"),
        "{l}"
    );
    assert_eq!(tyr(p, &["link", "T-1", "verifies", "R-2"]).code, 0);
    follow(p, &commands(&l)[0]);
    let j = tyr(p, &["show", "T-1", "--format", "json"]).json();
    let links = j["links_out"].as_array().unwrap();
    assert_eq!(links.len(), 1, "{j}");
    assert_eq!(links[0]["item"]["key"], "R-2", "{j}");
}
