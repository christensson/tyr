//! What changes after the newer of two versions changes nothing of what `tyr report --base A
//! --head B`, `--since A --head B` and `tyr impact --base A --head B` say: the links, the model,
//! the reviews and the other projects are those of B.

use super::*;
use serde_json::Value;
use std::path::Path;

const MODEL: &str = concat!(
    "id: p/own\nvcs: git\nexternals:\n  - {id: p/base, path: ../base}\n",
    "items:\n",
    "  - name: sys\n    fields: [{name: key, type: string, unique: true}, {name: note, type: string}]\n",
    "  - name: sw\n    fields: [{name: key, type: string, unique: true}]\n",
    "  - name: test\n    fields: [{name: key, type: string, unique: true}]\n",
    "links:\n",
    "  - {name: refines, from: sw, to: [sys, \"p/base:prd\"], direction: up, review: true}\n",
    "  - {name: verifies, from: test, to: sw, direction: up, review: true}\n",
    "  - {name: allocates, from: sys, to: \"p/base:prd\", direction: down}\n",
);

const BASE: &str = concat!(
    "id: p/base\nvcs: git\n",
    "items:\n  - {name: prd, fields: [{name: key, type: string, unique: true}]}\n",
);

pub(crate) fn uuid(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// Item `n`, whose key is `TYPE-n`, with `text` and its links (`verifies 11`).
pub(crate) fn item(n: u32, ty: &str, text: &str, links: &[&str]) -> String {
    let links: String = (links.iter())
        .map(|l| {
            let (link, to) = l.split_once(' ').unwrap();
            let (to, more) = match to.strip_prefix("base:") {
                Some(to) => (to, " project=\"p/base\""),
                None => (to, ""),
            };
            let to = uuid(to.parse().unwrap());
            format!("<tyr-link type=\"{link}\" target=\"{to}\"{more}/>\n")
        })
        .collect();
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{}-{n}\">\n\n### Title of {n}\n\n{text}\n\n{links}</tyr-item>\n\n",
        uuid(n),
        ty.to_uppercase()
    )
}

pub(crate) fn commit(dir: &Path, name: &str) {
    assert!(git(dir, &["add", "-A"]) && git(dir, &["commit", "-qm", name]));
    assert!(git(dir, &["tag", name]));
}

pub(crate) fn done(dir: &Path, args: &[&str]) {
    let r = tyr(dir, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
}

pub(crate) fn swap(dir: &Path, file: &str, from: &str, to: &str) {
    let text = read(dir, file);
    assert!(text.contains(from), "{from} in {file}");
    write_file(dir, file, &text.replace(from, to));
}

/// The projects `own` and `base`, in one repository or two (`apart`, where the model of `own`
/// names the `version` of `base`, if any), with the versions A and B. Between them SYS-1 and
/// PRD-7 are reworded, a field of SYS-4 gets another value, SYS-2 is removed and SYS-3 made obsolete, and the link of SW-12 to
/// SYS-1 is reviewed again; SW-11, SW-13, SW-14 and SW-17 wait.
fn versions(top: &Path, apart: Option<&str>) {
    let (own, base) = (top.join("own"), top.join("base"));
    write_file(&base, "tyr-model.yaml", BASE);
    write_file(&base, "prd.md", &item(7, "prd", "Old.", &[]));
    let model = match apart.unwrap_or_default() {
        "" => MODEL.to_string(),
        v => MODEL.replace("../base}", &format!("../base, version: {v}}}")),
    };
    write_file(&own, "tyr-model.yaml", &model);
    let sys: Vec<String> = (1..=4).map(|n| item(n, "sys", "Old.", &[])).collect();
    let sys = sys.concat().replace("\"SYS-4\"", "\"SYS-4\" note=\"Old.\"");
    let up = item(5, "sys", "Same.", &["allocates base:7"]);
    write_file(&own, "sys.md", &(sys + &up));
    let sw = [
        item(11, "sw", "Same.", &["refines 1"]),
        item(12, "sw", "Same.", &["refines 1"]),
        item(13, "sw", "Same.", &["refines 2", "refines 3"]),
        item(14, "sw", "Same.", &["refines 4"]),
        item(17, "sw", "Same.", &["refines base:7"]),
    ];
    write_file(&own, "more/sw.md", &item(19, "sw", "Old.", &[]));
    let referring = format!("See <tyr-ref target=\"{}\">SYS-1</tyr-ref>.", uuid(1));
    write_file(
        &own,
        "sw.md",
        &(sw.concat() + &item(18, "sw", &referring, &[])),
    );
    let tests = [
        item(21, "test", "Same.", &["verifies 11"]),
        item(22, "test", "Same.", &["verifies 12"]),
    ];
    write_file(&own, "test.md", &tests.concat());
    done(&own, &["review", "."]);
    let repositories = match apart {
        Some(_) => vec![own.clone(), base.clone()],
        None => vec![top.to_path_buf()],
    };
    for r in &repositories {
        assert!(git(r, &["init", "-q"]));
        commit(r, "A");
    }
    swap(&base, "prd.md", "Old.", "New.");
    if apart.is_some() {
        commit(&base, "v2");
        if apart == Some("A") {
            swap(&own, "tyr-model.yaml", "version: A", "version: v2");
        }
    }
    let sys = read(&own, "sys.md");
    let at = |n: u32| sys.find(&uuid(n)).unwrap() - "<tyr-item id=\"".len();
    let (one, three, four) = (&sys[..at(2)], &sys[at(3)..at(4)], &sys[at(4)..]);
    let three = three.replace("type=\"sys\"", "type=\"sys\" obsolete=\"true\"");
    let new = [
        one.replace("Old.", "New."),
        three,
        four.replacen("Old.", "New.", 1),
    ];
    write_file(&own, "sys.md", &new.concat());
    swap(&own, "more/sw.md", "Old.", "New.");
    done(&own, &["review", "SW-12", "--to", "SYS-1"]);
    commit(&repositories[0], "B");
}

const CALLS: [&str; 6] = [
    "--format json impact --base A --head B",
    "impact --base A --head B",
    "--format json report --base A --head B",
    "report --base A --head B",
    "--format json report --since A --head B",
    "report --base A --head B --section impact sys.md",
];

/// What tyr says between A and B.
pub(crate) fn told(own: &Path) -> Vec<String> {
    (CALLS.iter())
        .map(|call| {
            let r = tyr(own, &call.split(' ').collect::<Vec<_>>());
            assert!(r.code < 2, "{call}: {}", r.stderr);
            r.stdout
        })
        .collect()
}

/// The same answer to each call, else the lines that differ.
pub(crate) fn same(before: &[String], after: &[String], what: &str) {
    for (call, (a, b)) in CALLS.iter().zip(before.iter().zip(after)) {
        let only = |a: &str, b: &str| -> Vec<String> {
            let of_b: Vec<&str> = b.lines().collect();
            let lines = a.lines().filter(|l| !of_b.contains(l));
            lines.map(str::to_string).collect()
        };
        assert!(
            a == b,
            "{what}: {call}: {:#?}\ncame: {:#?}",
            only(a, b),
            only(b, a)
        );
    }
}

/// `KEY LINK VIA MARK` of each row of `list`.
pub(crate) fn rows(list: &Value) -> Vec<String> {
    (list.as_array().unwrap().iter())
        .map(|a| {
            let project = a["item"]["project"].as_str();
            let mark = match a["reviewed"] == true {
                true => "reviewed since",
                false => a["review"].as_str().unwrap_or("-"),
            };
            format!(
                "{}{} {} {} {mark}",
                project.map_or(String::new(), |p| format!("{p}:")),
                a["item"]["key"].as_str().unwrap(),
                a["link"].as_str().unwrap(),
                a["via"].as_str().unwrap(),
            )
        })
        .collect()
}

pub(crate) fn impact(own: &Path, more: &[&str]) -> Value {
    let r = tyr(own, &[&["--format", "json", "impact"], more].concat());
    assert_eq!(r.code, 0, "{}", r.stderr);
    serde_json::from_str(&r.stdout).unwrap()
}

pub(crate) const TO_B: [&str; 4] = ["--base", "A", "--head", "B"];

/// What is affected between A and B of [`versions`].
const AFFECTED: [&str; 7] = [
    "SW-11 refines SYS-1 suspect",
    "SW-12 refines SYS-1 reviewed since",
    "SW-13 refines SYS-2 -",
    "SW-14 refines SYS-4 suspect",
    "SW-17 refines p/base:PRD-7 suspect",
    "TEST-21 verifies SW-11 -",
    "TEST-22 verifies SW-12 -",
];

/// <tyr-item id="12f30e64-d6b2-4fbd-b2a8-2f61381f62c4" type="integrationtest">
/// `tyr impact` and the reports between two versions, and one of a version since another, keep every
/// byte, the manifest too, when after the newer one items are deleted, added, reviewed or
/// reworded, the model changes (review off, a type or a direction renamed or turned, a field that
/// needs no review), files are ignored, another project changes or is no longer listed or one more
/// is, committed or not; without a head each of these changes what is affected.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// </tyr-item>
#[test]
fn nothing_later_changes_what_a_version_affects() {
    let d = tempfile::tempdir().unwrap();
    let (top, own) = (d.path(), d.path().join("own"));
    versions(top, None);
    let first = told(&own);
    let j = impact(&own, &TO_B);
    assert_eq!(rows(&j["affected"]), AFFECTED);
    assert_eq!(rows(&j["upstream"]), ["SYS-5 allocates p/base:PRD-7 -"]);
    assert_eq!(j["refers"][0]["item"]["key"], "SW-18");
    // The reports name the same.
    for key in [
        "SW-11", "SW-12", "SW-13", "SW-14", "SW-17", "TEST-21", "TEST-22",
    ] {
        assert!(first[3].contains(key), "{key}: {}", first[3]);
    }

    let rewrite = |file: &str, from: &str, to: &str| swap(&own, file, from, to);
    let model = |from: &str, to: &str| rewrite("tyr-model.yaml", from, to);
    let later: [(&str, &dyn Fn()); 17] = [
        ("affected items deleted", &|| {
            write_file(&own, "sw.md", &item(18, "sw", "Same.", &[]));
            std::fs::remove_file(own.join("test.md")).unwrap();
        }),
        ("a link reviewed", &|| done(&own, &["review", "."])),
        ("the target changed again", &|| {
            rewrite("sys.md", "New.", "Newer.")
        }),
        ("an item and a link added", &|| {
            write_file(&own, "more.md", &item(30, "sw", "More.", &["refines 1"]));
            rewrite("sw.md", "Same.", "Other.");
        }),
        ("review off", &|| model(", review: true", "")),
        ("a link type renamed", &|| {
            model("name: refines", "name: satisfies");
            rewrite("sw.md", "\"refines\"", "\"satisfies\"");
        }),
        ("the direction turned", &|| {
            model("direction: up", "direction: down")
        }),
        ("an item type renamed", &|| {
            model("name: sw\n", "name: part\n");
            model("from: sw,", "from: part,");
            model("to: sw,", "to: part,");
            rewrite("sw.md", "type=\"sw\"", "type=\"part\"");
        }),
        ("the field needs no review", &|| {
            model(
                "{name: note, type: string}",
                "{name: note, type: string, suspect: false}",
            )
        }),
        ("the files ignored", &|| {
            write_file(&own, ".tyrignore", "sw.md\ntest.md\n")
        }),
        ("items in force again, and back", &|| {
            rewrite("sys.md", " obsolete=\"true\"", "");
            let sys = read(&own, "sys.md");
            write_file(&own, "sys.md", &(sys + &item(2, "sys", "Old.", &[])));
        }),
        ("the other project no longer listed", &|| {
            model("externals:\n  - {id: p/base, path: ../base}\n", "");
            model(", \"p/base:prd\"]", "]");
            model(
                "  - {name: allocates, from: sys, to: \"p/base:prd\", direction: down}\n",
                "",
            );
        }),
        ("a directory a project of its own", &|| {
            write_file(&own.join("more"), "tyr-model.yaml", BASE);
            swap(&own, "sw.md", "Same.", "Other.");
        }),
        ("a file no longer held, and ignored", &|| {
            assert!(git(top, &["rm", "-q", "--cached", "own/sw.md"]));
            write_file(top, ".gitignore", "sw.md\n");
            rewrite("sys.md", "New.", "Newer.");
        }),
        ("one more project listed", &|| {
            write_file(
                &top.join("more"),
                "tyr-model.yaml",
                &BASE.replace("p/base", "p/more"),
            );
            let linked = item(40, "prd", "Same.", &[]);
            write_file(&top.join("more"), "more.md", &linked);
            model("../base}\n", "../base}\n  - {id: p/more, path: ../more}\n");
            model("\"p/base:prd\"]", "\"p/base:prd\", \"p/more:prd\"]");
            rewrite("sys.md", "New.", "Newer.");
        }),
        ("the files as they were at A", &|| {
            assert!(git(top, &["checkout", "-q", "A", "--", "."]));
        }),
        ("the other project changed", &|| {
            swap(&top.join("base"), "prd.md", "New.", "Newer.");
            swap(&top.join("base"), "prd.md", "PRD-7", "PRD-9");
        }),
    ];
    for (what, change) in later {
        change();
        same(&first, &told(&own), &format!("{what}, not committed"));
        assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", what]));
        same(&first, &told(&own), what);
        // Without a head the change is told of.
        let now = impact(&own, &["--base", "A"]);
        assert_ne!(now["affected"], j["affected"], "{what}");
        assert!(git(top, &["reset", "-q", "--hard", "B"]));
    }
}

/// <tyr-item id="f6c29ef4-47b1-4087-b169-b32efef1e9a1" type="integrationtest">
/// `impact` and `report` up to a version give what they give in a clean checkout of it with the same
/// base, but for the name of the version: items suspect, reviewed since, linking to a removed one,
/// upstream, and of another project, in the same repository or at the version named of it.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_head_answers_as_its_checkout_does() {
    for apart in [None, Some("A")] {
        let d = tempfile::tempdir().unwrap();
        let (top, own) = (d.path(), d.path().join("own"));
        versions(top, apart);
        // Two checkouts side by side, as the model names the other project by its place.
        let there = tempfile::tempdir().unwrap();
        let at = |from: &Path, to: &Path, rev: &str| {
            let from = from.to_str().unwrap();
            let to = to.to_str().unwrap();
            assert!(git(top, &["clone", "-q", from, to]));
            assert!(git(Path::new(to), &["checkout", "-q", rev]));
        };
        let of_b = match apart {
            None => {
                at(Path::new("."), &there.path().join("all"), "B");
                there.path().join("all").join("own")
            }
            Some(_) => {
                at(Path::new("own"), &there.path().join("own"), "B");
                at(Path::new("base"), &there.path().join("base"), "v2");
                there.path().join("own")
            }
        };
        write_file(&own, "sw.md", &item(18, "sw", "Later.", &[]));
        swap(&own, "tyr-model.yaml", ", review: true", "");

        let (mut ours, mut theirs) = (impact(&own, &TO_B), impact(&of_b, &["--base", "A"]));
        for v in [&mut ours, &mut theirs] {
            v.as_object_mut().unwrap().remove("head");
            v.as_object_mut().unwrap().remove("model_changed");
        }
        assert_eq!(ours, theirs, "{apart:?}");
        assert_eq!(rows(&ours["affected"]), AFFECTED);

        let report = |dir: &Path, more: &[&str]| -> Value {
            let r = tyr(dir, &[&["--format", "json", "report"], more].concat());
            assert_eq!(r.code, 0, "{}", r.stderr);
            serde_json::from_str(&r.stdout).unwrap()
        };
        let (mut ours, mut theirs) = (report(&own, &TO_B), report(&of_b, &["--base", "A"]));
        for v in [&mut ours, &mut theirs] {
            // What names the version, in words.
            v.as_object_mut().unwrap().remove("head");
            v["manifest"].as_object_mut().unwrap().remove("options");
            v.as_object_mut().unwrap().remove("options");
        }
        assert_eq!(ours, theirs, "{apart:?}");
    }
}

/// <tyr-item id="63a3de49-e125-4887-9bb3-8cbc4412ca64" type="integrationtest">
/// Another project whose version at the head is not known is named in a note of `impact` and of both
/// reports; a model that sets no version control there is read all the same, and one that does not
/// load there is refused: never the links of now in its place.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_not_known_of_a_head_is_said() {
    let d = tempfile::tempdir().unwrap();
    let (top, own) = (d.path(), d.path().join("own"));
    versions(top, Some(""));
    swap(&top.join("base"), "prd.md", "New.", "Newer.");
    for args in [
        &["impact", "--base", "A", "--head", "B"][..],
        &["report", "--base", "A", "--head", "B"],
        &["report", "--since", "A", "--head", "B"],
    ] {
        let r = tyr(&own, args);
        let notes = (r.stdout.lines())
            .filter(|l| l.contains("project 'p/base'") && l.contains("taken as it is now at "));
        assert_eq!(notes.count(), 1, "{args:?}: {}", r.stdout);
    }

    // The model there needs no `vcs:`, and has to load.
    let model = read(&own, "tyr-model.yaml");
    write_file(&own, "tyr-model.yaml", &model.replace("vcs: git\n", ""));
    commit(&own, "C");
    write_file(&own, "tyr-model.yaml", "links: what\n");
    commit(&own, "D");
    write_file(&own, "tyr-model.yaml", &model);
    let j = impact(&own, &["--base", "A", "--head", "C"]);
    assert_eq!(rows(&j["affected"])[..4], AFFECTED[..4]);
    for command in ["impact", "report"] {
        let r = tyr(&own, &[command, "--base", "A", "--head", "D"]);
        assert_eq!(r.code, 2, "{command}: {}", r.stdout);
        let why = "the model at D does not load";
        assert!(r.stderr.contains(why), "{command}: {}", r.stderr);
    }
}

/// <tyr-item id="c36cb768-2c3d-42a7-b760-b1bcbb87699d" type="integrationtest">
/// Paths given beside a head version are of that version: a file and a directory that are gone
/// since limit `impact` and a change report to what changed in them, and one that only came later
/// is refused, as is one that never was. A template that changed is named in a note, and without a
/// head the manifest names the commit of now and its uncommitted changes.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn paths_and_templates_by_the_version_told_of() {
    let d = tempfile::tempdir().unwrap();
    let (top, own) = (d.path(), d.path().join("own"));
    versions(top, None);
    write_file(&own, "old/sw.md", &item(51, "sw", "Old.", &[]));
    let model = read(&own, "tyr-model.yaml");
    let with_template = model.replace("- name: sw\n", "- name: sw\n    template: sw.txt\n");
    write_file(&own, "tyr-model.yaml", &with_template);
    write_file(&own, "sw.txt", "To be written.\n");
    commit(top, "C");
    swap(&own, "old/sw.md", "Old.", "New.");
    commit(top, "D");
    std::fs::remove_dir_all(own.join("old")).unwrap();
    write_file(&own, "sw.txt", "To do.\n");
    write_file(&own, "later.md", &item(52, "sw", "Later.", &[]));

    for command in ["impact", "report"] {
        let call = |path: &str| {
            let args = [
                "--format", "json", command, "--base", "C", "--head", "D", path,
            ];
            tyr(&own, &args)
        };
        for path in ["old/sw.md", "old"] {
            let r = call(path);
            assert_eq!(r.code, 0, "{command} {path}: {}", r.stderr);
            let v: Value = serde_json::from_str(&r.stdout).unwrap();
            let changed = match command {
                "impact" => &v["changed"],
                _ => &v["changed"]["rows"],
            };
            assert_eq!(changed[0]["item"]["key"], "SW-51", "{command} {path}");
        }
        for path in ["later.md", "never.md"] {
            let r = call(path);
            assert_eq!(r.code, 2, "{command} {path}: {}", r.stdout);
            let gone = r.stderr.contains("in that version");
            assert!(gone, "{command} {path}: {}", r.stderr);
        }
    }

    let report = |more: &[&str]| -> Value {
        let args = [&["--format", "json", "report", "--base", "C"], more].concat();
        serde_json::from_str(&tyr(&own, &args).stdout).unwrap()
    };
    let then = report(&["--head", "D"]);
    for rev in ["C", "D"] {
        let note = format!("the template sw.txt was another at {rev}");
        assert!(
            then["notes"].to_string().contains(&note),
            "{}",
            then["notes"]
        );
    }
    assert_eq!(then["manifest"]["vcs"]["commit"], then["head"]["commit"]);
    assert_ne!(then["manifest"]["vcs"]["dirty"], true);
    commit(top, "E");
    write_file(&own, "later.md", "");
    let now = report(&[]);
    assert_ne!(now["manifest"]["vcs"]["commit"], then["head"]["commit"]);
    assert_eq!(now["manifest"]["vcs"]["dirty"], true);
}
