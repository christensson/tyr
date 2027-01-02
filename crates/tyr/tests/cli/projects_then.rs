//! Another project in the same repository is read from the version told of, where its model says,
//! whatever became of its folder since: `tyr report` and `tyr impact` up to a version.

use super::as_of_head::{TO_B, commit, done, impact, item, rows, same, swap, told};
use super::*;
use std::path::Path;

const KEY: &str = "fields: [{name: key, type: string, unique: true}]";

fn model(id: &str, lists: &[&str], rest: &str) -> String {
    let lists: String = (lists.iter())
        .map(|l| {
            let (id, path) = l.split_once(' ').unwrap();
            format!("  - {{id: {id}, path: {path}}}\n")
        })
        .collect();
    format!("id: {id}\nvcs: git\nexternals:\n{lists}{rest}")
}

/// The model of the project `id` whose items `sw` refine those of `own`, and its items `more`
/// those of `far`.
fn user_model(id: &str) -> String {
    let rest = format!(
        "items:\n  - {{name: sw, {KEY}}}\n  - {{name: more, {KEY}}}\nlinks:\n  \
         - {{name: refines, from: sw, to: \"p/own:sys\", direction: up, review: true}}\n  \
         - {{name: needs, from: more, to: \"p/far:prd\", direction: up, review: true}}\n"
    );
    model(id, &["p/own ../own", "p/far ../far"], &rest)
}

/// `text` with its links into the project `to`.
fn into(to: &str, text: String) -> String {
    text.replace("p/base", to)
}

/// The project `own`, which lists `user`, whose items link to its own; `user` lists `far`, which
/// `own` does not know of. In one repository, with the versions A and B, between which an item of
/// each was reworded; `user` gets one more item.
fn versions(top: &Path) {
    let prd = format!("items:\n  - {{name: prd, {KEY}}}\n");
    write_file(
        &top.join("far"),
        "tyr-model.yaml",
        &format!("id: p/far\nvcs: git\n{prd}"),
    );
    write_file(&top.join("far"), "prd.md", &item(41, "prd", "Old.", &[]));
    let own = top.join("own");
    let sys = format!("items:\n  - {{name: sys, {KEY}}}\n");
    write_file(
        &own,
        "tyr-model.yaml",
        &model("p/own", &["p/user ../user"], &sys),
    );
    let two = item(1, "sys", "Old.", &[]) + &item(2, "sys", "Same.", &[]);
    write_file(&own, "sys.md", &two);
    let user = top.join("user");
    write_file(&user, "tyr-model.yaml", &user_model("p/user"));
    let sw = item(11, "sw", "Same.", &["refines base:1"]) + &item(12, "sw", "Old.", &[]);
    write_file(&user, "sw.md", &into("p/own", sw));
    let more = into("p/far", item(13, "more", "Same.", &["needs base:41"]));
    write_file(&user, "deep/more.md", &more);
    done(&user, &["review", "."]);
    assert!(git(top, &["init", "-q"]));
    commit(top, "A");
    swap(&own, "sys.md", "Old.", "New.");
    swap(&user, "sw.md", "Old.", "New.");
    swap(&top.join("far"), "prd.md", "Old.", "New.");
    let more = into("p/own", item(14, "sw", "Came.", &["refines base:1"]));
    write_file(&user, "later.md", &more);
    commit(top, "B");
}

/// What is affected between A and B of [`versions`].
const AFFECTED: [&str; 1] = ["p/user:SW-11 refines SYS-1 suspect"];

/// What happens after B.
type Later<'a> = Box<dyn Fn() + 'a>;

fn back(top: &Path) {
    assert!(git(top, &["reset", "-q", "--hard", "B"]));
    assert!(git(top, &["clean", "-fdqx"]));
}

/// <tyr-item id="a999aa26-d759-4af3-b03a-7ecd97a3e30d" type="integrationtest">
/// `impact` and the reports between two versions keep every byte when after the newer one the folder
/// of another project in this repository is deleted, renamed or moved, with and without its entry in
/// the model, when another project, a broken model, a repository of its own or (not on Windows) a
/// link stands at its place, committed or not; and they say what a clean checkout of it says.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_moved_or_gone_since_is_read_from_the_version() {
    let d = tempfile::tempdir().unwrap();
    let top = &common::real_path(d.path()).join("all");
    std::fs::create_dir(top).unwrap();
    let (own, user) = (top.join("own"), top.join("user"));
    versions(top);
    let first = told(&own);
    let j = impact(&own, &TO_B);
    assert_eq!(rows(&j["affected"]), AFFECTED);
    assert!(first.iter().all(|f| f.contains("SW-11")), "{first:#?}");

    let clone = d.path().join("clone");
    let (from, to) = (top.to_str().unwrap(), clone.to_str().unwrap());
    assert!(git(d.path(), &["clone", "-q", from, to]) && git(&clone, &["checkout", "-q", "B"]));
    let mut theirs = impact(&clone.join("own"), &["--base", "A"]);
    let mut ours = j.clone();
    for v in [&mut ours, &mut theirs] {
        v.as_object_mut().unwrap().remove("head");
    }
    assert_eq!(ours, theirs);

    let gone = || std::fs::remove_dir_all(&user).unwrap();
    let to = |place: &str| {
        let place = place.split('/').fold(top.clone(), |at, n| at.join(n));
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::rename(&user, place).unwrap();
    };
    let listed = |place: &str| swap(&own, "tyr-model.yaml", "../user}", &format!("{place}}}"));
    let unlisted = || {
        swap(
            &own,
            "tyr-model.yaml",
            "externals:\n  - {id: p/user, path: ../user}\n",
            "",
        )
    };
    let other = |id: &str| {
        write_file(&user, "tyr-model.yaml", &user_model(id));
        let text = item(99, "sw", "Another.", &["refines base:1"]);
        write_file(&user, "sw.md", &into("p/own", text));
    };
    let later: Vec<(&str, Later)> = vec![
        ("deleted", Box::new(gone)),
        (
            "deleted and no longer listed",
            Box::new(|| (gone(), unlisted()).1),
        ),
        ("no longer listed", Box::new(unlisted)),
        ("renamed", Box::new(|| to("client"))),
        (
            "renamed, and listed so",
            Box::new(|| (to("client"), listed("../client")).1),
        ),
        ("moved", Box::new(|| to("a/b/user"))),
        (
            "moved, and listed so",
            Box::new(|| {
                to("a/b/user");
                listed("../a/b/user");
                let theirs = top.join("a").join("b").join("user");
                swap(&theirs, "tyr-model.yaml", "../own", "../../../own");
                swap(&theirs, "tyr-model.yaml", "../far", "../../../far");
            }),
        ),
        (
            "another project in its place",
            Box::new(|| (to("client"), other("p/else")).1),
        ),
        (
            "another in its place, and itself listed where it is",
            Box::new(|| {
                to("client");
                other("p/else");
                listed("../client");
            }),
        ),
        (
            "its model broken",
            Box::new(|| write_file(&user, "tyr-model.yaml", "links: what\n")),
        ),
        (
            "its model file renamed",
            Box::new(|| {
                std::fs::rename(user.join("tyr-model.yaml"), user.join(".tyr-model.yaml")).unwrap()
            }),
        ),
        (
            "a repository of its own in its place",
            Box::new(|| {
                gone();
                other("p/user");
                assert!(git(&user, &["init", "-q"]));
                commit(&user, "own");
            }),
        ),
        (
            "what it lists gone too",
            Box::new(|| {
                gone();
                std::fs::remove_dir_all(top.join("far")).unwrap();
            }),
        ),
        #[cfg(unix)]
        (
            "a link in its place",
            Box::new(|| {
                to("client");
                std::os::unix::fs::symlink("client", &user).unwrap();
            }),
        ),
    ];
    for (what, change) in later {
        change();
        same(&first, &told(&own), &format!("{what}, not committed"));
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "later"]));
        same(&first, &told(&own), what);
        // What is linked is no item of the other project that is there now.
        let _ = std::fs::remove_dir_all(user.join(".git"));
        back(top);
    }
    same(&first, &told(&own), "as it was");
}

/// <tyr-item id="423b1fa3-d178-4632-91e9-d9a9adfe1763" type="integrationtest">
/// Of another project that the newer version itself could not read (a broken model, another id, no
/// folder yet), `impact` and the reports say that it is not available, and name nothing of the one
/// that is there now; the same once that is gone.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_the_version_could_not_read_is_not_available() {
    for (what, why) in [
        ("broken", "invalid model"),
        ("other", "holds project 'p/else', not 'p/user'"),
        ("none", "B has no user/tyr-model.yaml"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (top, own, user) = (d.path(), d.path().join("own"), d.path().join("user"));
        versions(top);
        match what {
            "broken" => write_file(&user, "tyr-model.yaml", "links: what\n"),
            "other" => write_file(&user, "tyr-model.yaml", &user_model("p/else")),
            _ => std::fs::remove_dir_all(&user).unwrap(),
        }
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "B again"]));
        assert!(git(top, &["tag", "-f", "B"]));
        let first = told(&own);
        for (n, said) in first.iter().enumerate() {
            assert!(!said.contains("SW-14"), "{what} {n}: {said}");
        }
        let j = impact(&own, &TO_B);
        assert_eq!(rows(&j["affected"]), [""; 0], "{what}");
        let notes = j["notes"].to_string();
        for part in [
            "its changes are not counted: it is not available (",
            why,
            "items affected may be in p/user, which is not available",
        ] {
            assert!(notes.contains(part), "{what}: {notes}");
        }
        assert!(first[3].contains("not known: what changed in `p/user`"));

        // Readable since, added or not.
        write_file(&user, "tyr-model.yaml", &user_model("p/user"));
        let text = into("p/own", item(14, "sw", "Came.", &["refines base:1"]));
        write_file(&user, "later.md", &text);
        same(&first, &told(&own), &format!("{what}, readable, not added"));
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "later"]));
        same(&first, &told(&own), &format!("{what}, readable since"));
        std::fs::remove_dir_all(&user).unwrap();
        same(&first, &told(&own), &format!("{what}, gone since"));
    }
}

/// <tyr-item id="ec81a105-9108-4c00-ad50-be74dd85a19e" type="integrationtest">
/// Another project that this repository does not hold at the version is never read through it: one
/// outside that is gone is not available, and one there, one in an ignored folder and one that
/// `tyr-projects.yml` places are taken as they are now, each with a note; a link in an old version of
/// a project that leads out of the repository is not followed.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn only_what_the_version_holds_is_read_from_it() {
    let said = |own: &Path, what: &str, part: &str| {
        for args in [&["impact"][..], &["report"]] {
            let r = tyr(own, &[args, &TO_B].concat());
            assert!(r.code < 2, "{what}: {}", r.stderr);
            assert!(r.stdout.contains(part), "{what}, {args:?}: {}", r.stdout);
        }
    };
    let now = "it is taken as it is now at ";
    // Outside of the repository.
    let d = tempfile::tempdir().unwrap();
    let top = &d.path().join("all");
    let own = top.join("own");
    std::fs::create_dir(top).unwrap();
    versions(top);
    std::fs::rename(top.join("user"), d.path().join("user")).unwrap();
    swap(&own, "tyr-model.yaml", "../user}", "../../user}");
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "out"]));
    assert!(git(top, &["tag", "-f", "B"]) && git(top, &["tag", "-f", "A", "B"]));
    let user = d.path().join("user");
    swap(&user, "tyr-model.yaml", "../own", "../all/own");
    swap(&user, "tyr-model.yaml", "../far", "../all/far");
    said(&own, "outside", now);
    std::fs::remove_dir_all(&user).unwrap();
    said(&own, "outside and gone", "p/user");
    let notes = impact(&own, &TO_B)["notes"].to_string();
    assert!(notes.contains("is not available ("), "{notes}");
    assert!(notes.contains("does not exist"), "{notes}");

    // Links that the version holds, out of the repository.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let (top, out) = (&d.path().join("all"), d.path().join("out"));
        let (own, user) = (top.join("own"), top.join("user"));
        std::fs::create_dir(top).unwrap();
        versions(top);
        let text = item(77, "sw", "Secret.", &["refines base:1"]);
        write_file(&out, "x.md", &into("p/own", text));
        symlink(out.join("x.md"), user.join("x.md")).unwrap();
        symlink(&out, user.join("out")).unwrap();
        symlink("../../out", user.join("near")).unwrap();
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "links"]));
        assert!(git(top, &["tag", "-f", "B"]));
        std::fs::remove_dir_all(&user).unwrap();
        for text in told(&own) {
            assert!(text.contains("SW-11") && !text.contains("SW-77"), "{text}");
        }
        // The folder itself a link out of it.
        write_file(&out, "tyr-model.yaml", &user_model("p/user"));
        symlink(&out, &user).unwrap();
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "a link"]));
        assert!(git(top, &["tag", "-f", "B"]));
        said(&own, "a link", now);
        std::fs::remove_file(&user).unwrap();
        said(&own, "a link, gone", "B has no user/tyr-model.yaml");
    }

    // Ignored, and placed by `tyr-projects.yml`.
    for what in ["ignored", "placed"] {
        let d = tempfile::tempdir().unwrap();
        let (top, own) = (d.path(), d.path().join("own"));
        versions(top);
        match what {
            "ignored" => {
                // Never held: the history begins without it.
                write_file(top, ".gitignore", "user/\n");
                std::fs::remove_dir_all(top.join(".git")).unwrap();
                assert!(git(top, &["init", "-q"]));
                swap(&own, "sys.md", "New.", "Old.");
                commit(top, "A");
                swap(&own, "sys.md", "Old.", "New.");
                commit(top, "B");
            }
            _ => {
                std::fs::rename(top.join("user"), top.join("client")).unwrap();
                write_file(&own, "tyr-projects.yml", "projects:\n  p/user: ../client\n");
            }
        }
        said(&own, what, now);
        assert_eq!(rows(&impact(&own, &TO_B)["affected"]).len(), 2, "{what}");
    }
}

/// <tyr-item id="71103f72-6a92-46bb-905c-d1df93492afd" type="integrationtest">
/// A project moved between the two versions, and deleted since, is read at each version where the
/// model there places it: its items are not reported as gone or new beside the change.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_moved_between_the_versions_is_read_at_both_places() {
    let d = tempfile::tempdir().unwrap();
    let (top, own) = (d.path(), d.path().join("own"));
    versions(top);
    std::fs::rename(top.join("user"), top.join("client")).unwrap();
    swap(&own, "tyr-model.yaml", "../user}", "../client}");
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "moved"]));
    assert!(git(top, &["tag", "-f", "B"]));
    let first = told(&own);
    let j = impact(&own, &TO_B);
    assert_eq!(j["changed"].as_array().unwrap().len(), 5, "{j:#}");
    assert!(!first[3].contains("not known"), "{}", first[3]);
    std::fs::remove_dir_all(top.join("client")).unwrap();
    same(&first, &told(&own), "gone since");
    commit(top, "C");
    same(&first, &told(&own), "gone since, committed");
}

/// <tyr-item id="520b7da5-7c87-4bc0-a6df-0f3b5fb77ecf" type="integrationtest">
/// A project that the version reached through a link inside the repository, one with a template and
/// one whose `version` the model names are read from the version, and one first listed by the newer
/// version is compared with what it was, when their folder is gone or changed since.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn links_templates_and_versions_of_then_are_followed() {
    for what in [
        "template",
        "version",
        "first listed",
        "link",
        "link further on",
    ] {
        if what.starts_with("link") && !cfg!(unix) {
            continue;
        }
        let d = tempfile::tempdir().unwrap();
        let (top, own, user) = (d.path(), d.path().join("own"), d.path().join("user"));
        versions(top);
        // As A has it, what is tried is in both versions.
        let again = |tag: &str, change: &dyn Fn()| {
            assert!(git(top, &["checkout", "-q", tag]));
            change();
            assert!(git(top, &["add", "-A"]) && git(top, &["commit", "--allow-empty", "-qm", tag]));
            assert!(git(top, &["tag", "-f", tag]));
        };
        let listed = |to: &str| swap(&own, "tyr-model.yaml", "../user}", to);
        let change = || match what {
            "template" => {
                write_file(&user, "t/sw.j2", "{{ title }}\n");
                swap(
                    &user,
                    "tyr-model.yaml",
                    "name: sw, ",
                    "name: sw, template: t/sw.j2, ",
                );
            }
            "version" => listed("../user, version: A}"),
            #[cfg(unix)]
            "link" => {
                std::fs::create_dir(top.join("libs")).unwrap();
                std::os::unix::fs::symlink("../user", top.join("libs").join("user")).unwrap();
                listed("../libs/user}");
                // Found from the link, as they are listed.
                swap(&user, "tyr-model.yaml", "../own", "../../own");
                swap(&user, "tyr-model.yaml", "../far", "../../far");
            }
            #[cfg(unix)]
            "link further on" => {
                std::os::unix::fs::symlink(".", top.join("here")).unwrap();
                listed("../here/user}");
                swap(&user, "tyr-model.yaml", "../own", "../../own");
            }
            _ => {}
        };
        again("A", &|| {
            change();
            if what == "first listed" {
                let lists = "externals:\n  - {id: p/user, path: ../user}\n";
                swap(&own, "tyr-model.yaml", lists, "");
            }
        });
        again("B", &change);
        let first = told(&own);
        assert_eq!(rows(&impact(&own, &TO_B)["affected"]), AFFECTED, "{what}");
        if what == "first listed" {
            assert!(first[3].contains("Inputs (1 project)"), "{}", first[3]);
        }
        let after = |how: &str| {
            same(
                &first,
                &told(&own),
                &format!("{what}, {how}, not committed"),
            );
            assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", how]));
            same(&first, &told(&own), &format!("{what}, {how}"));
            assert!(git(top, &["reset", "-q", "--hard", "B"]));
        };
        let more = item(15, "sw", "Later.", &["refines base:1"]);
        write_file(&user, "more.md", &into("p/own", more));
        after("an item more");
        if what == "template" {
            std::fs::rename(user.join("t/sw.j2"), user.join("t/other.j2")).unwrap();
            swap(&user, "tyr-model.yaml", "t/sw.j2", "t/other.j2");
            after("another template");
        }
        std::fs::rename(&user, top.join("client")).unwrap();
        after("renamed");
        std::fs::remove_dir_all(&user).unwrap();
        after("gone");
    }
}
