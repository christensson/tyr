use std::path::Path;

use super::*;
use crate::api::diff::{DiffArgs, Part, diff};
use crate::api::history::{ImpactArgs, impact, take_parsed};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{git, has_git};

const MODEL: &str = r#"id: demo/p
vcs: git
files:
  - {name: markdown, extensions: [.md]}
  - {name: c, extensions: [.c, .h]}
items:
  - name: req
    fields: [{name: key, type: string, unique: true}]
  - name: test
    test_function: true
    fields: [{name: key, type: string, unique: true}]
documents:
  fields: [{name: state, type: string}]
"#;

const SUB: &str = "files: [{name: markdown, extensions: [.md]}]\nitems: [{name: req}]\n";

fn id(n: usize) -> String {
    format!("{n:08}-1111-4111-8111-111111111111")
}

/// A requirement in a document, as `tyr create` writes it.
fn req(n: usize, text: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"{}\" type=\"req\">\n```\n\n{text}\n\n```xml tyr\n</tyr-item>\n```\n",
        id(n)
    )
}

fn test(n: usize, code: &str) -> String {
    format!(
        "/* <tyr-item id=\"{}\" type=\"test\"> Stops. </tyr-item> */\nvoid test_stop(void)\n{{\n{code}}}\n",
        id(n)
    )
}

fn put(root: &Path, file: &str, text: &str) {
    let p = root.join(file);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn commit(root: &Path, what: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", what]);
}

/// A repository with `files` and the model, committed.
fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-q"]);
    git(d.path(), &["config", "core.autocrlf", "false"]);
    put(d.path(), "tyr-model.yaml", MODEL);
    for (f, t) in files {
        put(d.path(), f, t);
    }
    commit(d.path(), "one");
    d
}

/// What `impact` and `diff` say of the files outside of items between two versions: the same,
/// but for the model, which `diff` may list itself.
fn told(root: &Path, base: &str, head: Option<&str>) -> Outside {
    let ws = Workspace::open(root, Access::ReadOnly).unwrap();
    let args = ImpactArgs {
        base: Some(base.into()),
        head: head.map(str::to_string),
        paths: Vec::new(),
    };
    let i = impact(&ws, &args).unwrap();
    let args = DiffArgs {
        base: Some(base.into()),
        head: head.map(str::to_string),
        ..DiffArgs::default()
    };
    let d = diff(&ws, &args).unwrap();
    if d.model.is_empty() {
        assert_eq!(i.outside, d.outside);
    }
    i.outside.unwrap_or_default()
}

/// The same after writing `after` (`None`: removed) over `before`: in the working tree, and
/// once committed between the two commits and of the last one alone.
fn change(before: &[(&str, &str)], after: &[(&str, Option<&str>)]) -> Vec<String> {
    let d = project(before);
    for (f, t) in after {
        match t {
            Some(t) => put(d.path(), f, t),
            None => std::fs::remove_file(d.path().join(f)).unwrap(),
        }
    }
    let now = told(d.path(), "HEAD", None);
    commit(d.path(), "two");
    assert_eq!(told(d.path(), "HEAD~1", Some("HEAD")), now);
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let args = DiffArgs {
        commit: Some("HEAD".into()),
        ..DiffArgs::default()
    };
    assert_eq!(diff(&ws, &args).unwrap().outside.unwrap_or_default(), now);
    assert_eq!(now.count, now.files.len());
    now.files
}

/// <tyr-item id="b083e3b7-f9de-40f5-8c28-a04bca9703d5" type="unittest">
/// A file counts as changed outside of items whatever it is: code, a new, empty, removed,
/// renamed or hidden file, one of no type of the model, a comment in the model, and a file with
/// items whose table between them, test code, code on the line of a tag or indentation changed,
/// or where a test or a table was commented out, or which lost its last
/// item and more; the same in `impact`, `diff`, the working tree and a commit.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_changed_in_what_no_item_holds_counts() {
    if !has_git() {
        return;
    }
    let table = |limit: &str| format!("{}\n| high | {limit} |\n\n{}", req(1, "A."), req(2, "B."));
    let rows = |a: &str, b: &str| format!("| {a} |\n| {b} |\n\n{}", req(1, "A."));
    // A test between two items, and the same commented out.
    let two = |open: &str, close: &str| {
        let body = "void t(void)\n{\n    stop();\n}\n";
        let item = |n| {
            format!(
                "/* <tyr-item id=\"{}\" type=\"test\"> Stops. </tyr-item> */\n",
                id(n)
            )
        };
        format!("{}{open}{body}{close}{}{body}", item(1), item(2))
    };
    let hidden = |open: &str, close: &str| {
        format!(
            "{}\n{open}| high | 250 |\n{close}\n{}",
            req(1, "A."),
            req(2, "B.")
        )
    };
    let on_the_line =
        |limit: &str| test(1, "").replacen("*/", &format!("*/ int limit = {limit};"), 1);
    let python = "if x:\n    a()\n    b()\n";
    for (what, file, before, after) in [
        ("code", "a.c", Some("int a = 1;\n"), Some("int a = 2;\n")),
        (
            "no type of the model",
            "a.bin",
            Some("\0\u{1}"),
            Some("\0\u{2}"),
        ),
        ("a new file", "run.sh", None, Some("run\n")),
        ("a new empty one", "a.h", None, Some("")),
        ("a removed one", "old.txt", Some("x\n"), None),
        ("a hidden one", ".github/ci.yml", Some("a\n"), Some("b\n")),
        (
            "a table between items",
            "r.md",
            Some(&*table("250")),
            Some(&*table("300")),
        ),
        (
            "its rows in another order",
            "r.md",
            Some(&*rows("a", "b")),
            Some(&*rows("b", "a")),
        ),
        (
            "an emptied test",
            "t.c",
            Some(&*test(1, "    stop();\n")),
            Some(&*test(1, "")),
        ),
        (
            "a test commented out",
            "t.c",
            Some(&*two("", "")),
            Some(&*two("/*\n", "*/\n")),
        ),
        (
            "a table commented out",
            "r.md",
            Some(&*hidden("", "")),
            Some(&*hidden("<!--\n", "-->\n")),
        ),
        (
            "a fence around a table",
            "r.md",
            Some(&*hidden("", "")),
            Some(&*hidden("```\n", "```\n")),
        ),
        (
            "code on the line of a tag",
            "t.c",
            Some(&*on_the_line("5")),
            Some(&*on_the_line("500")),
        ),
        (
            "the last item gone, with more",
            "r.md",
            Some(&*(req(1, "A.") + "\nNote.\n")),
            Some("Note!\n"),
        ),
        (
            "an item without an id",
            "r.md",
            Some(&*(req(1, "A.") + "x\n")),
            Some(&*(req(1, "A.") + "<tyr-item type=\"req\">y</tyr-item>\n")),
        ),
        (
            "a comment in the model",
            "tyr-model.yaml",
            None,
            Some(&*format!("# Ours.\n{MODEL}")),
        ),
        (
            "indentation",
            "x.py",
            Some(python),
            Some(&*python.replace("    b", "b")),
        ),
    ] {
        let before: Vec<(&str, &str)> = before.iter().map(|t| (file, *t)).collect();
        assert_eq!(change(&before, &[(file, after)]), [file], "{what}");
    }
    // Indentation counts in a file the project reads too.
    let code = |b: &str| format!("{}{b}", test(1, ""));
    assert_eq!(
        change(
            &[("t.c", &code("a\n  b\n"))],
            &[("t.c", Some(&code("a\nb\n")))]
        ),
        ["t.c"]
    );
    // A renamed file: both names, and those changed or removed before the new ones.
    assert_eq!(
        change(
            &[("z.txt", "x\n")],
            &[("z.txt", None), ("a.txt", Some("x\n"))]
        ),
        ["z.txt", "a.txt"]
    );
}

/// <tyr-item id="094f8534-8216-4460-8c6a-a719955c8820" type="unittest">
/// A file does not count for what the items' rows tell: an item changed, added, removed, moved,
/// made of the text or turned into it, a document's own field, a file renamed with its items;
/// nor for blank lines and line ends. In `diff` the model file does not where its changes are
/// listed.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn what_the_items_tell_or_blank_lines_do_not_count() {
    if !has_git() {
        return;
    }
    let doc = |state: &str| {
        format!(
            "<tyr-doc state=\"{state}\"/>\n\n# Title\n\n{}",
            req(1, "A.")
        )
    };
    let both = format!("# One\n\n{}\n{}", req(1, "A."), req(2, "B."));
    let prose = "# One\n\nThe brake shall stop the wheel within one second.\n\nMore.\n";
    let made = format!(
        "# One\n\n{}\nMore.\n",
        req(1, "The brake shall stop the wheel within one second.")
    );
    let edited = format!(
        "# One\n\n{}\nMore.\n",
        req(1, "The brake shall stop the wheel within one second now.")
    );
    let code = test(1, "    stop();\n");
    let other = format!("<tyr-item id=\"{}\" type=\"test\">Stops.</tyr-item>", id(2));
    for (what, before, after) in [
        ("an item's text", req(1, "A."), req(1, "C.")),
        (
            "an item added",
            format!("# One\n\n{}", req(1, "A.")),
            both.clone(),
        ),
        (
            "an item removed",
            both.clone(),
            format!("# One\n\n{}", req(1, "A.")),
        ),
        (
            "items in another order",
            format!("{}\n{}", req(1, "A."), req(2, "B.")),
            format!("{}\n{}", req(2, "B."), req(1, "A.")),
        ),
        ("line ends", both.clone(), both.replace('\n', "\r\n")),
        (
            "blank lines",
            both.clone(),
            both.replace("# One\n", "\n# One\n\n\n"),
        ),
        ("a document's own field", doc("draft"), doc("approved")),
        ("text made an item", prose.into(), made.clone()),
        ("text made an item, and edited", prose.into(), edited),
        ("an item turned back into text", made, prose.into()),
    ] {
        let told = change(&[("r.md", &before)], &[("r.md", Some(&after))]);
        assert!(told.is_empty(), "{what}: {told:?}");
    }
    for (what, after) in [
        ("line ends in code", code.replace('\n', "\r\n")),
        (
            "a comment around another item",
            format!("{code}/*\n{other}\n*/\n"),
        ),
    ] {
        let told = change(&[("t.c", &code)], &[("t.c", Some(&after))]);
        assert!(told.is_empty(), "{what}: {told:?}");
    }
    // An item that went to another file, and a file renamed with all in it.
    let one = format!("# One\n\n{}", req(1, "A."));
    let two = format!("# Two\n\n{}", req(3, "C."));
    let moved = change(
        &[("a.md", &both), ("b.md", &two)],
        &[
            ("a.md", Some(&one)),
            ("b.md", Some(&format!("{two}\n{}", req(2, "B.")))),
        ],
    );
    assert!(moved.is_empty(), "{moved:?}");
    let renamed = change(
        &[("a.md", &both)],
        &[("a.md", None), ("b/c.md", Some(&both))],
    );
    assert!(renamed.is_empty(), "{renamed:?}");
    // Renamed and changed beside its items.
    let other = both.replace("# One", "# Other");
    let renamed = change(
        &[("a.md", &both)],
        &[("a.md", None), ("b/c.md", Some(&other))],
    );
    assert_eq!(renamed, ["a.md", "b/c.md"]);
    // `diff` lists the change of the model itself; `impact` does not, and counts the file.
    let d = project(&[]);
    put(
        d.path(),
        "tyr-model.yaml",
        &MODEL.replace("name: state", "name: stage"),
    );
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let all = diff(&ws, &DiffArgs::default()).unwrap();
    assert!(!all.model.is_empty() && all.outside.is_none());
    assert_eq!(told(d.path(), "HEAD", None).files, ["tyr-model.yaml"]);
}

/// <tyr-item id="4831c6e2-8a0d-4e30-903b-307ab25bbe89" type="unittest" runs_on="linux, macos">
/// A file whose mode alone changed counts, in the working tree, staged and committed, with
/// items in it or none.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_mode_alone_counts() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let d = project(&[("run.sh", "run\n"), ("r.md", &req(1, "A."))]);
    for f in ["run.sh", "r.md"] {
        let p = d.path().join(f);
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let both = ["r.md", "run.sh"];
    assert_eq!(told(d.path(), "HEAD", None).files, both);
    git(d.path(), &["add", "-A"]);
    assert_eq!(told(d.path(), "HEAD", None).files, both, "staged");
    commit(d.path(), "two");
    assert_eq!(told(d.path(), "HEAD~1", Some("HEAD")).files, both);
}

/// <tyr-item id="b0d87239-8efc-40dc-ac5f-d998b6ca3435" type="unittest">
/// A file in the folder of another project is counted as that and never named, also where that
/// project is gone since or is a repository of its own; code beside the project's folder is not
/// counted.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn another_projects_files_are_counted_and_not_named() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("p");
    git(d.path(), &["init", "-q"]);
    put(&root, "tyr-model.yaml", MODEL);
    put(&root, "a.c", "1\n");
    put(&root, "customer/tyr-model.yaml", SUB);
    put(&root, "customer/deep/secret.c", "1\n");
    put(d.path(), "firmware/main.c", "1\n");
    commit(d.path(), "one");
    put(&root, "a.c", "2\n");
    put(&root, "customer/deep/secret.c", "2\n");
    put(d.path(), "firmware/main.c", "2\n");
    let now = told(&root, "HEAD", None);
    let as_told = "2 files changed: a.c, and 1 in the folder of another project";
    assert_eq!(now.words(), as_told);
    commit(d.path(), "two");
    // That project is gone since: the version compared with still had it.
    std::fs::remove_dir_all(root.join("customer")).unwrap();
    commit(d.path(), "three");
    assert_eq!(told(&root, "HEAD~2", Some("HEAD~1")).words(), as_told);
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let args = DiffArgs {
        commit: Some("HEAD~1".into()),
        ..DiffArgs::default()
    };
    let of = diff(&ws, &args).unwrap().outside.unwrap();
    assert_eq!(of.words(), as_told);
    // Removed with its model.
    let gone = told(&root, "HEAD~1", Some("HEAD"));
    assert_eq!(
        gone.words(),
        "2 files changed, in folders of other projects"
    );
    // Nothing of what stands beside the project.
    put(d.path(), "firmware/main.c", "3\n");
    assert_eq!(told(&root, "HEAD", None), Outside::default());
    // A repository of its own in the folder, which git names as a folder.
    let own = root.join("nested");
    put(&own, "tyr-model.yaml", SUB);
    git(&own, &["init", "-q"]);
    commit(&own, "one");
    let nested = told(&root, "HEAD", None);
    assert_eq!(
        nested.words(),
        "1 file changed, in the folder of another project"
    );
}

/// <tyr-item id="d50e311b-4691-4acb-9a69-04a92e353693" type="unittest">
/// With paths only the files under them count; a diff of an item, by a query or of some parts
/// says nothing of files.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn with_paths_only_what_is_under_them() {
    if !has_git() {
        return;
    }
    let d = project(&[("src/a.c", "1\n"), ("b.c", "1\n"), ("r.md", &req(1, "A."))]);
    for f in ["src/a.c", "b.c"] {
        put(d.path(), f, "2\n");
    }
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let args = ImpactArgs {
        paths: vec!["src".into()],
        ..ImpactArgs::default()
    };
    assert_eq!(
        impact(&ws, &args).unwrap().outside.unwrap().files,
        ["src/a.c"]
    );
    let of = |args: DiffArgs| diff(&ws, &args).unwrap().outside.map(|o| o.files);
    let paths = DiffArgs {
        paths: vec!["src".into()],
        ..DiffArgs::default()
    };
    assert_eq!(of(paths), Some(vec!["src/a.c".to_string()]));
    for args in [
        DiffArgs {
            item: Some(id(1)),
            ..DiffArgs::default()
        },
        DiffArgs {
            query: Some("type == \"req\"".into()),
            ..DiffArgs::default()
        },
        DiffArgs {
            only: vec![Part::Text],
            ..DiffArgs::default()
        },
    ] {
        assert_eq!(of(args), None);
    }
}

/// <tyr-item id="20ab5e7f-b306-456e-8924-cf0178b8609a" type="unittest">
/// With a hundred times as many files changed git is asked as often, no file that the project
/// does not read is opened, and the steps grow with the files.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn many_files_cost_no_more_questions_and_none_is_opened() {
    if !has_git() {
        return;
    }
    let run = |n: usize| {
        let d = project(&[("r.md", &req(1, "A."))]);
        for k in 0..n {
            put(d.path(), &format!("gen/d{}/f{k}.txt", k % 10), "x\n");
        }
        commit(d.path(), "two");
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let _once = crate::vcs::once();
        let _ = (take_parsed(), crate::vcs::take_runs());
        let args = ImpactArgs {
            base: Some("HEAD~1".into()),
            head: Some("HEAD".into()),
            paths: Vec::new(),
        };
        let (r, steps) = crate::growth::steps(|| impact(&ws, &args).unwrap());
        let o = r.outside.unwrap();
        assert_eq!((o.count, o.files.len()), (n, NAMED));
        assert_eq!(take_parsed(), Vec::<String>::new());
        (crate::vcs::take_runs().len(), steps)
    };
    let (few, many) = (run(20), run(2_000));
    assert_eq!(few.0, many.0, "questions to git");
    assert!(many.1 <= 110 * few.1, "{few:?} {many:?}");
}

/// <tyr-item id="0a30d2ff-45e7-41e9-b749-b30faf326e88" type="unittest">
/// The line names three files and gives the rest as a number, those of other projects apart.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn the_line_names_three_files() {
    let of = |count, files: &[&str], others| {
        let files = files.iter().map(|f| f.to_string()).collect();
        let o = Outside {
            count,
            files,
            in_other_projects: others,
        };
        o.line().unwrap_or_default()
    };
    assert_eq!(of(0, &[], 0), "");
    assert_eq!(of(1, &["a"], 0), "Outside of items, 1 file changed: a");
    assert_eq!(
        of(5_000, &["a", "b", "c", "d"], 7),
        "Outside of items, 5000 files changed: a, b, c and 4990 more, and 7 in folders of other projects"
    );
    assert_eq!(
        of(1, &[], 1),
        "Outside of items, 1 file changed, in the folder of another project"
    );
}
