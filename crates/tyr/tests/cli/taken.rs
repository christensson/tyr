//! The history of definitions a model takes from other projects (ADR 0048).

use std::path::PathBuf;

use super::history::git_at;
use super::*;

/// The verdicts of project `t/p` as it starts, and with one more.
const TWO: &str = "passed, failed";
const THREE: &str = "passed, failed, error";
/// The line of `tyr diff` and `tyr log` for the change from [`TWO`] to [`THREE`].
const CHANGED: &str =
    r#"field_types[verdict] (from t/p).values: ["passed","failed"] → ["passed","failed","error"]"#;

/// The model of `t/p`: a field type `verdict` with these values, and one nobody takes.
fn platform(values: &str, colours: &str) -> String {
    format!(
        "id: t/p\nitems:\n  - name: req\nfield_types:\n  - {{name: verdict, type: enum, values: [{values}]}}\n  - {{name: colour, type: enum, values: [{colours}]}}\n"
    )
}

/// The model of `t/a`, taking `verdict` from `t/p` in `../p`, with `more` after it.
fn taker(more: &str) -> String {
    format!(
        "id: t/a\nvcs: git\nexternals:\n  - {{id: t/p, path: ../p, uses: {{field_types: [verdict]}}}}\nitems:\n  - name: req\n    fields:\n      - {{name: v, type: verdict}}\n{more}"
    )
}

/// Directories under git, each commit a minute after the one before, whatever the
/// repository.
struct Repos {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    minute: std::cell::Cell<u32>,
}

impl Repos {
    /// `t/p` and `t/a` side by side, each directory of `repositories` (`""`: the one that
    /// holds both) a repository with a first commit; `None` without git.
    fn new(repositories: &[&str]) -> Option<Repos> {
        let tmp = tempfile::tempdir().unwrap();
        let top = common::real_path(tmp.path());
        let r = Repos {
            _tmp: tmp,
            top,
            minute: Default::default(),
        };
        r.write("p/tyr-model.yaml", &platform(TWO, "red"));
        r.write("a/tyr-model.yaml", &taker(""));
        for dir in repositories {
            if !git(&r.top.join(dir), &["init", "-q"]) {
                eprintln!("git is not installed: skipped");
                return None;
            }
            r.commit(dir, "base");
        }
        Some(r)
    }

    fn write(&self, file: &str, text: &str) {
        write_file(&self.top, file, text);
    }

    /// Commit everything in the repository at `dir`; the commit's id.
    fn commit(&self, dir: &str, message: &str) -> String {
        let n = self.minute.replace(self.minute.get() + 1);
        let date = format!("2026-02-01T{:02}:{:02}:00+00:00", 8 + n / 60, n % 60);
        let dir = self.top.join(dir);
        assert!(git(&dir, &["add", "-A"]));
        assert!(
            git_at(&dir, &date, &["commit", "-qm", message]),
            "{message}"
        );
        self.id(dir.to_str().unwrap(), "HEAD")
    }

    /// The id of revision `rev` in the repository at `dir`.
    fn id(&self, dir: &str, rev: &str) -> String {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["rev-parse", rev])
            .current_dir(self.top.join(dir))
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    }

    /// Run tyr in `t/a`: its output, which must be a success.
    fn tyr(&self, args: &[&str]) -> String {
        let r = tyr(&self.top.join("a"), args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.extend(["--format", "json"]);
        serde_json::from_str(&self.tyr(&all)).unwrap()
    }
}

/// The strings of a JSON list; none when it is absent.
fn strings(v: &Value) -> Vec<&str> {
    (v.as_array().into_iter().flatten())
        .map(|x| x.as_str().unwrap())
        .collect()
}

/// <tyr-item id="05be588e-ae39-4f20-809d-c3c7189b8896" type="integrationtest">
/// `diff -c` of a commit lists the change of a definition the model takes from a project
/// in the same repository, made in that project's directory alone or with the model's
/// file, as `diff --base --head` of the commit does; the first commit, which has nothing
/// before it, and a merge compare too, and a commit before which the other project was
/// missing says that the definitions are not compared.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn diff_of_a_commit_shows_taken_definitions() {
    let Some(r) = Repos::new(&[""]) else { return };
    let first = r.id("", "HEAD");
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    let only_theirs = r.commit("", "error");
    r.write("p/tyr-model.yaml", &platform(TWO, "red"));
    r.write("a/tyr-model.yaml", &taker("name: A\n"));
    let both = r.commit("", "both");
    let model = |c: &str| {
        let v = r.json(&["diff", "-c", c]);
        assert!(v.get("notes").is_none(), "{v}");
        strings(&v["model"]).join("\n")
    };
    assert_eq!(model(&only_theirs), CHANGED);
    assert_eq!(
        model(&both),
        concat!(
            "name: (none) → A\n",
            r#"field_types[verdict] (from t/p).values: ["passed","failed","error"] → ["passed","failed"]"#
        )
    );
    for c in [&only_theirs, &both] {
        let v = r.json(&["diff", "--base", &format!("{c}^"), "--head", c]);
        assert_eq!(strings(&v["model"]).join("\n"), model(c));
    }
    assert_eq!(
        model(&first),
        "the model file was added\nfield_types[verdict] (from t/p): taken"
    );

    // A merge is compared with the line it was merged into.
    assert!(git(&r.top, &["checkout", "-q", "-b", "side"]));
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    r.commit("", "side");
    assert!(git(&r.top, &["checkout", "-q", "-"]));
    r.write("a/notes.txt", "x\n");
    r.commit("", "main");
    assert!(git(
        &r.top,
        &["merge", "-q", "--no-ff", "-m", "Merge", "side"]
    ));
    assert_eq!(model("HEAD"), CHANGED);

    // `t/p` moved in a commit: it is not where it is now before that.
    assert!(git(&r.top, &["mv", "p", "q"]));
    r.write(
        "a/tyr-model.yaml",
        &taker("name: A\n").replace("../p", "../q"),
    );
    let moved = r.commit("", "move");
    let v = r.json(&["diff", "-c", &moved]);
    let lines = strings(&v["model"]);
    assert_eq!(lines, ["externals[t/p].path: ../p → ../q"]);
    let notes = strings(&v["notes"]);
    assert_eq!(notes.len(), 1, "{v}");
    let before = format!("the commit before {}", &moved[..8]);
    assert!(
        notes[0].starts_with(&format!(
            "the definitions the model takes are not compared: its model at {before} does not load: "
        )),
        "{notes:?}"
    );
    assert!(!notes[0].contains(&moved), "{notes:?}");
}

/// A log's rows: each commit's subject, project (empty for this one's) and model lines.
fn rows(v: &Value) -> Vec<(String, String, Vec<String>)> {
    (v["commits"].as_array().unwrap().iter())
        .map(|c| {
            (
                c["summary"].as_str().unwrap().to_string(),
                c["project"].as_str().unwrap_or("").to_string(),
                strings(&c["model"])
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
            )
        })
        .collect()
}

/// The subjects of a log's rows.
fn subjects(v: &Value) -> Vec<String> {
    rows(v).into_iter().map(|(s, _, _)| s).collect()
}

/// <tyr-item id="d9cdb411-1b08-491a-94da-c18ce347abc2" type="integrationtest">
/// With a project in the same repository, `log` lists the commits that changed a
/// definition the model takes from it, with the lines `diff -c` gives: one that changed
/// only that project's model, one that changed both models (each line once), and one that
/// takes the definition or no longer does; not one that changed only what is not taken. A
/// log of paths, of an item or of some parts shows no model lines, and an uncommitted
/// change alone is shown without saying that no commit changed anything.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// </tyr-item>
#[test]
fn log_lists_changes_of_taken_definitions() {
    let Some(r) = Repos::new(&[""]) else { return };
    let item = "2b1f7c30-5a4e-4d0b-9c6f-3e8a1d7b5c24";
    r.write(
        "a/reqs.md",
        &format!("<tyr-item id=\"{item}\" type=\"req\">\n\nIt shall work.\n\n</tyr-item>\n"),
    );
    r.commit("", "item");
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    r.commit("", "error");
    r.write("p/tyr-model.yaml", &platform(THREE, "red, blue"));
    r.commit("", "colour");
    r.write("p/tyr-model.yaml", &platform(TWO, "red, blue"));
    r.write("a/tyr-model.yaml", &taker("name: A\n"));
    r.commit("", "both");
    let without = "id: t/a\nvcs: git\nname: A\nexternals:\n  - {id: t/p, path: ../p}\nitems:\n  - name: req\n";
    r.write("a/tyr-model.yaml", without);
    r.commit("", "untaken");
    r.write("a/tyr-model.yaml", &taker("name: A\n"));
    r.commit("", "taken");

    let v = r.json(&["log"]);
    assert!(v.get("notes").is_none(), "{v}");
    assert_eq!(
        subjects(&v),
        ["taken", "untaken", "both", "error", "item", "base"]
    );
    for c in v["commits"].as_array().unwrap() {
        assert!(c.get("project").is_none(), "{c}");
        let d = r.json(&["diff", "-c", c["id"].as_str().unwrap()]);
        assert_eq!(strings(&c["model"]), strings(&d["model"]), "{c}");
    }
    let lines = rows(&v);
    assert_eq!(lines[3].2, [CHANGED]);
    assert_eq!(
        lines[2].2,
        [
            "name: (none) → A",
            r#"field_types[verdict] (from t/p).values: ["passed","failed","error"] → ["passed","failed"]"#
        ]
    );
    let last = |n: usize| lines[n].2.last().unwrap().as_str();
    assert_eq!(last(1), "field_types[verdict] (from t/p): no longer taken");
    assert_eq!(last(0), "field_types[verdict] (from t/p): taken");
    let text = r.tyr(&["log"]);
    assert!(
        text.contains(&format!("\n  model     {CHANGED}\n")),
        "{text}"
    );

    for args in [
        &["log", "reqs.md"][..],
        &["log", item],
        &["log", "--only", "text"],
    ] {
        let v = r.json(args);
        assert!(
            rows(&v).iter().all(|(_, _, l)| l.is_empty()) && !subjects(&v).is_empty(),
            "{args:?}: {v}"
        );
    }

    // Without the external projects' commits, the project's own are still compared.
    let v = r.json(&["log", "--no-externals"]);
    assert!(!subjects(&v).contains(&"error".to_string()), "{v}");
    assert_eq!(rows(&v)[0], lines[0]);

    r.write("p/tyr-model.yaml", &platform(THREE, "red, blue"));
    r.write("a/notes.txt", "x\n");
    assert!(git(&r.top.join("a"), &["add", "notes.txt"]));
    assert!(git(&r.top, &["commit", "-qm", "notes"]));
    let text = r.tyr(&["log", "--depth", "1"]);
    assert!(text.contains(CHANGED), "{text}");
    assert!(!text.contains("No commit changed"), "{text}");
}

/// <tyr-item id="a5fd1bc9-3f28-4129-b3bc-483ecc61a03e" type="integrationtest">
/// A project in a repository of its own: `log` lists its commit that changed a definition
/// this model takes, marked with that project, in the order of the commits' dates; that
/// its definitions are read as they are now is said once, and only where a commit that
/// changed this model is listed; and a commit before which it lacked the definition says
/// once that what is taken is not compared there.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// </tyr-item>
#[test]
fn log_lists_changes_taken_from_another_repository() {
    let Some(r) = Repos::new(&["p"]) else { return };
    let none = "id: t/p\nitems:\n  - name: req\n";
    r.write("p/tyr-model.yaml", none);
    r.commit("p", "without");
    r.write("p/tyr-model.yaml", &platform(TWO, "red"));
    r.commit("p", "with");
    assert!(git(&r.top.join("a"), &["init", "-q"]));
    r.commit("a", "first");
    r.write("a/tyr-model.yaml", &taker("name: A\n"));
    r.commit("a", "second");
    r.write("p/tyr-model.yaml", &platform(THREE, "red"));
    r.commit("p", "error");
    r.write("p/tyr-model.yaml", &platform(THREE, "blue"));
    r.commit("p", "colour");

    let v = r.json(&["log", "-n", "1"]);
    assert_eq!(
        rows(&v),
        [(
            "error".to_string(),
            "t/p".to_string(),
            vec![CHANGED.to_string()]
        )]
    );
    assert!(!v.to_string().contains("as it is now"), "{v}");

    let v = r.json(&["log"]);
    assert_eq!(subjects(&v), ["error", "second", "first"]);
    let notes = strings(&v["notes"]);
    let count = |part: &str| notes.iter().filter(|n| n.contains(part)).count();
    assert_eq!(count("taken from t/p are as it is now"), 1, "{notes:?}");
    assert_eq!(
        count("are not compared at the commit before "),
        1,
        "{notes:?}"
    );
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("of project 't/p'") && n.contains("no field type 'verdict'")),
        "{notes:?}"
    );
}

/// <tyr-item id="01a62bf6-1519-4ae1-b3cd-251e1f7aaf01" type="integrationtest">
/// A definition that comes through a second project is listed with the project that
/// defines it, once though two loaded projects lead to it; a commit at which a project
/// taken from is not where it is now keeps the lines of this model's file, says once that
/// what is taken is not compared, and the log goes on.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_definitions_through_two_projects_and_a_moved_one() {
    let Some(r) = Repos::new(&[""]) else { return };
    let q = |values: &str| platform(values, "red").replace("id: t/p", "id: t/q");
    r.write("q/tyr-model.yaml", &q(TWO));
    r.write(
        "p/tyr-model.yaml",
        "id: t/p\nexternals:\n  - {id: t/q, path: ../q, uses: {field_types: [verdict]}}\nitems:\n  - name: req\n",
    );
    r.write(
        "a/tyr-model.yaml",
        &taker("").replace(
            "externals:\n",
            "externals:\n  - {id: t/q, path: ../q, uses: {field_types: [verdict]}}\n",
        ),
    );
    r.commit("", "through");
    r.write("q/tyr-model.yaml", &q(THREE));
    r.commit("", "error");
    let v = r.json(&["log"]);
    assert_eq!(subjects(&v), ["error", "through", "base"]);
    let all = rows(&v);
    assert_eq!(all[0].2, [CHANGED.replace("t/p", "t/q")]);
    // `through` is where `t/q` came: before it, the definition was `t/p`'s own.
    assert_eq!(
        all[1].2.last().unwrap(),
        "field_types[verdict]: from t/p → t/q"
    );

    assert!(git(&r.top, &["mv", "q", "r"]));
    for p in ["a", "p"] {
        let file = r.top.join(p).join("tyr-model.yaml");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("path: ../q", "path: ../r")).unwrap();
    }
    r.commit("", "move");
    let v = r.json(&["log"]);
    assert_eq!(subjects(&v), ["move", "through", "base"]);
    let notes = strings(&v["notes"]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("nor maybe at older commits: its model does not load there: "),
        "{notes:?}"
    );
    assert!(rows(&v).iter().all(|(_, _, l)| !l.is_empty()), "{v}");
}

/// <tyr-item id="02426322-f16d-4b1e-b748-c3f3eda88b5d" type="integrationtest">
/// A log read a commit at a time with `--next` gives the rows and model lines of one long
/// log, with a project taken from in the same repository and with one in its own.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_taken_definitions_page_by_page() {
    for repositories in [&[""][..], &["p", "a"]] {
        let Some(r) = Repos::new(repositories) else {
            return;
        };
        let at = |dir: &'static str| if repositories.len() == 1 { "" } else { dir };
        for n in 0..12 {
            // Every third commit is this project's; the others change the type taken or not.
            match n % 3 {
                0 => {
                    r.write("a/tyr-model.yaml", &taker(&format!("name: A{n}\n")));
                    r.commit(at("a"), &format!("own {n}"));
                }
                1 => {
                    r.write(
                        "p/tyr-model.yaml",
                        &platform(&format!("passed, v{n}"), "red"),
                    );
                    r.commit(at("p"), &format!("taken {n}"));
                }
                _ => {
                    r.write(
                        "p/tyr-model.yaml",
                        &platform(&format!("passed, v{}", n - 1), &format!("c{n}")),
                    );
                    r.commit(at("p"), &format!("not taken {n}"));
                }
            }
        }
        let long = rows(&r.json(&["log", "-n", "100"]));
        assert_eq!(
            long.iter()
                .filter(|(s, _, _)| s.starts_with("taken"))
                .count(),
            4,
            "{long:?}"
        );
        assert!(!long.iter().any(|(s, _, _)| s.starts_with("not taken")));
        let mut paged = Vec::new();
        let mut next: Option<String> = None;
        loop {
            let mut args = vec!["log", "-n", "1"];
            if let Some(n) = &next {
                args.extend(["--next", n]);
            }
            let v = r.json(&args);
            paged.extend(rows(&v));
            next = v["next"].as_str().map(str::to_string);
            if next.is_none() {
                break;
            }
            assert!(paged.len() <= long.len(), "{paged:?}");
        }
        assert_eq!(paged, long);
    }
}

/// <tyr-item id="eb79a362-7e63-4dc2-ab84-089f92e13b0d" type="integrationtest">
/// Two projects taken from in one repository of their own: a commit that changed both is
/// one row with the lines of both, once, though a later commit of the same second changed
/// only one of them, and also read a commit at a time; that what is taken is not compared
/// at an old commit is said once for that repository; and a version of this model that
/// takes nothing, though it does not load, says nothing.
/// <tyr-link type="verifies" target="da004f26-8e79-4f08-9f36-f7b06b2ecd08"></tyr-link>
/// </tyr-item>
#[test]
fn log_of_two_projects_in_a_repository_of_their_own() {
    let Some(r) = Repos::new(&[]) else { return };
    let q = |values: &str| {
        platform(values, "red")
            .replace("id: t/p", "id: t/q")
            .replace("verdict", "grade")
    };
    let lib = r.top.join("lib");
    if !git(&r.top, &["init", "-q", "lib"]) || !git(&r.top, &["init", "-q", "a"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    // This model as it was: it takes nothing, and does not load.
    r.write(
        "a/tyr-model.yaml",
        "id: t/a\nvcs: git\nitems:\n  - name: req\n    fields:\n      - {name: v, type: nothing}\n",
    );
    r.commit("a", "broken");
    r.write(
        "a/tyr-model.yaml",
        "id: t/a\nvcs: git\nexternals:\n  - {id: t/p, path: ../lib/p, uses: {field_types: [verdict]}}\n  - {id: t/q, path: ../lib/q, uses: {field_types: [grade]}}\nitems:\n  - name: req\n",
    );
    r.commit("a", "taken");
    let none = "items:\n  - name: req\n";
    r.write("lib/p/tyr-model.yaml", &format!("id: t/p\n{none}"));
    r.write("lib/q/tyr-model.yaml", &format!("id: t/q\n{none}"));
    r.commit("lib", "empty");
    r.write("lib/p/tyr-model.yaml", &platform(TWO, "red"));
    r.write("lib/q/tyr-model.yaml", &q(TWO));
    r.commit("lib", "defined");
    let same_second = |message: &str| {
        assert!(git(&lib, &["add", "-A"]));
        assert!(git_at(
            &lib,
            "2026-02-01T12:00:00+00:00",
            &["commit", "-qm", message]
        ));
    };
    r.write("lib/p/tyr-model.yaml", &platform(THREE, "red"));
    r.write("lib/q/tyr-model.yaml", &q(THREE));
    same_second("both");
    r.write("lib/q/tyr-model.yaml", &q("passed"));
    same_second("one");

    let v = r.json(&["log"]);
    let long = rows(&v);
    let mut subjects = subjects(&v);
    subjects.sort();
    assert_eq!(subjects, ["both", "broken", "one", "taken"], "{v}");
    let both = long.iter().find(|(s, _, _)| s == "both").unwrap();
    assert_eq!(both.2.len(), 2, "{both:?}");
    assert!(both.2.contains(&CHANGED.to_string()), "{both:?}");
    let notes = strings(&v["notes"]);
    let count = |part: &str| notes.iter().filter(|n| n.contains(part)).count();
    assert_eq!(count("are not compared at"), 1, "{notes:?}");

    let mut paged = Vec::new();
    let mut next: Option<String> = None;
    loop {
        let mut args = vec!["log", "-n", "1"];
        if let Some(n) = &next {
            args.extend(["--next", n]);
        }
        let v = r.json(&args);
        paged.extend(rows(&v));
        next = v["next"].as_str().map(str::to_string);
        if next.is_none() || paged.len() > long.len() {
            break;
        }
    }
    assert_eq!(paged, long);
}

/// <tyr-item id="20eb8295-10d7-419c-9e86-6e9a9033fe84" type="integrationtest">
/// `diff` and `log` show a change of an item type and of a link type the model takes from
/// another project of the repository, as changes of what it took, with the project's name.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn history_shows_taken_item_and_link_types() {
    let Some(r) = Repos::new(&[""]) else { return };
    let product = |required: bool, incoming: bool| {
        format!(
            "id: t/p\nitems:\n  - name: spec\n    fields: [{{name: level, type: string, required: {required}}}]\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: spec, require_incoming: {incoming}}}\n"
        )
    };
    r.write("p/tyr-model.yaml", &product(false, false));
    r.write(
        "a/tyr-model.yaml",
        "id: t/a\nvcs: git\nexternals:\n  - {id: t/p, path: ../p, uses: {items: [spec, test], links: [verifies]}}\n",
    );
    r.commit("", "take");
    r.write("p/tyr-model.yaml", &product(true, true));
    let c = r.commit("", "ask for more");
    let v = r.json(&["diff", "-c", &c]);
    let lines = strings(&v["model"]);
    let want = [
        "items[spec] (from t/p).fields[level].required: false → true",
        "links[verifies] (from t/p).require_incoming: false → true",
    ];
    assert_eq!(lines, want);
    let log = r.tyr(&["log"]);
    for w in want {
        assert!(log.contains(w), "{w}\n{log}");
    }
}

/// <tyr-item id="b8ab1327-5ea3-48ce-9438-9858c0fc2f37" type="integrationtest">
/// A product that adds a value to its type's `done` changes what the project taking the type
/// counts as decided, though that project's own files stay the same: `diff` and `log` name the
/// change, for a type taken by name and for one written on a field of a taken item type,
/// `report --since` calls it weaker, and the stamp names the product's changed model.
/// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
/// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
/// </tyr-item>
#[test]
fn a_product_that_counts_more_as_done_is_seen() {
    let Some(r) = Repos::new(&[""]) else { return };
    let product = |done: &str| {
        format!(
            "id: t/p\nfield_types:\n  - {{name: state, type: enum, values: [new, built, ok], done: [{done}]}}\nitems:\n  - name: spec\n    fields:\n      - {{name: state, type: state}}\n      - {{name: seen, type: {{type: enum, values: [new, built, ok], done: [{done}]}}}}\n"
        )
    };
    r.write("p/tyr-model.yaml", &product("ok"));
    r.write(
        "a/tyr-model.yaml",
        "id: t/a\nvcs: git\nexternals:\n  - {id: t/p, path: ../p, uses: {field_types: [state], items: [spec]}}\n",
    );
    let before = r.commit("", "take");
    let stamp = |r: &Repos| r.json(&["info", "--stamp"])["stamp"].clone();
    let was = stamp(&r);
    r.write("p/tyr-model.yaml", &product("ok, built"));
    let c = r.commit("", "count more");
    let places = [
        "field_types[state] (from t/p).done",
        "items[spec] (from t/p).fields[seen].type.done",
    ];
    let v = r.json(&["diff", "-c", &c]);
    let mut lines = strings(&v["model"]);
    lines.sort();
    let log = r.tyr(&["log"]);
    for (line, place) in lines.iter().zip(places) {
        assert_eq!(*line, format!(r#"{place}: ["ok"] → ["ok","built"]"#));
        assert!(log.contains(line), "{line}\n{log}");
    }
    let v = r.json(&["report", "--since", &before]);
    assert_eq!(
        strings(&v["since"]["model"]["weakened"]),
        places.map(|p| format!("{p}: `built` counts as done now"))
    );
    let is = stamp(&r);
    assert_eq!(was["model"], is["model"]);
    assert_ne!(was["externals"][0]["model"], is["externals"][0]["model"]);
}
