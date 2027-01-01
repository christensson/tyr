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

/// A result as a run writes it into its log.
fn event(n: usize, status: &str) -> String {
    format!(
        "ran\n<tyr-event target=\"{}\" status=\"{status}\"/>\n",
        id(n)
    )
}

fn put(root: &Path, file: &str, text: impl AsRef<[u8]>) {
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
/// A file with items counts as changed outside of them where a table between them, test code,
/// code on the line of a tag or indentation changed, or where a test or a table was commented
/// out, or which lost its last item and more; the same in `impact`, `diff`, the working tree
/// and a commit.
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
    for (what, file, before, after) in [
        (
            "a table between items",
            "r.md",
            &*table("250"),
            &*table("300"),
        ),
        (
            "its rows in another order",
            "r.md",
            &*rows("a", "b"),
            &*rows("b", "a"),
        ),
        (
            "an emptied test",
            "t.c",
            &*test(1, "    stop();\n"),
            &*test(1, ""),
        ),
        (
            "a test commented out",
            "t.c",
            &*two("", ""),
            &*two("/*\n", "*/\n"),
        ),
        (
            "a table commented out",
            "r.md",
            &*hidden("", ""),
            &*hidden("<!--\n", "-->\n"),
        ),
        (
            "a fence around a table",
            "r.md",
            &*hidden("", ""),
            &*hidden("```\n", "```\n"),
        ),
        (
            "code on the line of a tag",
            "t.c",
            &*on_the_line("5"),
            &*on_the_line("500"),
        ),
        (
            "the last item gone, with more",
            "r.md",
            &*(req(1, "A.") + "\nNote.\n"),
            "Note!\n",
        ),
        (
            "an item without an id",
            "r.md",
            &*(req(1, "A.") + "x\n"),
            &*(req(1, "A.") + "<tyr-item type=\"req\">y</tyr-item>\n"),
        ),
    ] {
        assert_eq!(
            change(&[(file, before)], &[(file, Some(after))]),
            [file],
            "{what}"
        );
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
}

/// <tyr-item id="dd55ef09-622f-4ba6-b8ed-d65b68cfabb6" type="unittest">
/// A file counts when one version holds an item or an event, also where the scan does not read
/// it: a log or an escaped result, changed, new, removed, renamed or hidden, one that held its
/// last before the change, an item in a file of no type or behind a broken tag, one in UTF-16 or
/// Latin-1, and a folder that cannot be read as a file.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_that_holds_an_item_or_an_event_in_one_version_counts() {
    if !has_git() {
        return;
    }
    let (passed, failed) = (event(1, "passed"), event(1, "failed"));
    let escaped = |status: &str| {
        let text = event(1, status).replace('<', "&lt;").replace('>', "&gt;");
        format!("<testsuite><system-out>{text}</system-out></testsuite>\n")
    };
    let item = |more: &str| format!("{}{more}\n", req(1, "A."));
    let source = |n: usize| format!("<tyr-event-source type=\"ci\" run=\"{n}\"/>\n");
    let wide = |t: &str| t.chars().flat_map(|c| [c, '\0']).collect::<String>();
    for (what, file, before, after) in [
        ("a log", "run.log", Some(&*passed), Some(&*failed)),
        ("a new log", "run.log", None, Some(&*passed)),
        ("a removed log", "run.log", Some(&*passed), None),
        ("a log emptied", "run.log", Some(&*passed), Some("ran\n")),
        ("a log filled", "run.log", Some("ran\n"), Some(&*passed)),
        (
            "a hidden log",
            ".ci/run.log",
            Some(&*passed),
            Some(&*failed),
        ),
        (
            "a source alone",
            "run.log",
            Some(&*source(1)),
            Some(&*source(2)),
        ),
        (
            "an escaped event",
            "junit.xml",
            Some(&*escaped("passed")),
            Some(&*escaped("failed")),
        ),
        (
            "an event written as a pair",
            "run.log",
            None,
            Some("<tyr-event target=\"T-1\" status=\"failed\"></tyr-event>\n"),
        ),
        (
            "an event never closed",
            "run.log",
            None,
            Some("<tyr-event target=\"T-1\" status=\"failed\"\n"),
        ),
        ("an event in code", "t.c", Some(&*passed), Some(&*failed)),
        ("a new file of items", "n.md", None, Some(&*item("x"))),
        ("a removed one", "n.md", Some(&*item("x")), None),
        (
            "a hidden one",
            ".h/n.md",
            Some(&*item("x")),
            Some(&*item("y")),
        ),
        (
            "its last item gone",
            ".h/n.md",
            Some(&*item("x")),
            Some("y\n"),
        ),
        (
            "one of no type",
            "n.txt",
            Some(&*item("x")),
            Some(&*item("y")),
        ),
        (
            "a tag never closed",
            "n.md",
            Some("x\n\n<tyr-item type=\"req\">\n"),
            Some("y\n\n<tyr-item type=\"req\">\n"),
        ),
        (
            "items in UTF-16",
            "n.md",
            Some(&*wide(&item("x"))),
            Some(&*wide(&item("y"))),
        ),
        (
            "events in UTF-16",
            "run.log",
            Some(&*wide(&passed)),
            Some(&*wide(&failed)),
        ),
    ] {
        let before: Vec<(&str, &str)> = before.iter().map(|t| (file, *t)).collect();
        assert_eq!(change(&before, &[(file, after)]), [file], "{what}");
    }
    // A renamed file: both names, and those changed or removed before the new ones.
    assert_eq!(
        change(
            &[("z.log", &passed)],
            &[("z.log", None), ("a.log", Some(&passed))]
        ),
        ["z.log", "a.log"]
    );
    // Bytes that are no UTF-8, and a repository nested without a model, which git names as a
    // folder.
    let d = project(&[]);
    put(
        d.path(),
        "latin.txt",
        [item("caf").as_bytes(), b"\xe9\n"].concat(),
    );
    // A tag past the first part of a large file, and a large one without.
    let large = vec![b'x'; 600 << 10];
    put(d.path(), "large.log", [&large, passed.as_bytes()].concat());
    put(d.path(), "large.out", &large);
    put(d.path(), "picture.png", b"\x89PNG\xff\0\xe9");
    let own = d.path().join("nested");
    put(&own, "a.c", "1\n");
    git(&own, &["init", "-q"]);
    commit(&own, "one");
    assert_eq!(
        told(d.path(), "HEAD", None).files,
        ["large.log", "latin.txt", "nested/"]
    );
}

/// <tyr-item id="d774a3a3-061a-4b8e-ab0f-2bf983e9102d" type="unittest">
/// A file without items and events in both versions is not counted, in `impact`, `diff`, the
/// working tree and a commit: code, a new, empty, removed, renamed or hidden file, one of no type
/// of the model, a comment in the model that shows a tag, a written report, and one that only shows or names a
/// tag: in backticks, a fence, a string or a comment of XML, or a tag of another name.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_without_items_and_events_does_not_count() {
    if !has_git() {
        return;
    }
    let tag = format!("<tyr-item id=\"{}\" type=\"req\">A.</tyr-item>", id(1));
    let model = format!("# Ours: {tag}\n{MODEL}");
    let in_xml = format!("<r>\n<!-- {} -->\n</r>\n", event(1, "passed"));
    let files = [
        // Code, no type of the model, a script, an empty one, a hidden one and a report.
        ("a.c", "int a = 1;\n"),
        ("a.bin", "\0\u{1}"),
        ("run.sh", "run\n"),
        ("a.h", ""),
        (".github/ci.yml", "a\n"),
        ("report.md", "<!-- tyr-report -->\n\n# Report\n"),
        // A tag in backticks, in a fence, in a string and in a comment of XML.
        ("ticks.md", &format!("Write `{tag}`.\n")),
        ("fence.md", &format!("```html\n{tag}\n```\n")),
        ("string.c", "char *t = \"<tyr-item \";\n"),
        ("comment.xml", &in_xml),
        // A document's own tag, and tags of other names.
        ("doc.md", "<tyr-doc state=\"draft\"/>\n\nx\n"),
        ("names.txt", "<tyr-events/> <tyr-items/> tyr-event\n"),
    ];
    let none = Vec::<String>::new();
    let mut new: Vec<(&str, Option<&str>)> = files.iter().map(|(f, t)| (*f, Some(*t))).collect();
    new.push(("tyr-model.yaml", Some(&model)));
    assert_eq!(change(&[], &new), none, "new, and the model");
    let more = files.map(|(f, t)| (f, format!("{t}\nmore\n")));
    let changed: Vec<_> = more.iter().map(|(f, t)| (*f, Some(t.as_str()))).collect();
    assert_eq!(change(&files, &changed), none, "changed");
    let gone = files.map(|(f, _)| (f, None));
    assert_eq!(change(&files, &gone), none, "removed");
    let to = files.map(|(f, t)| (format!("b/{f}"), t));
    let mut moved = gone.to_vec();
    moved.extend(to.iter().map(|(f, t)| (f.as_str(), Some(*t))));
    assert_eq!(change(&files, &moved), none, "renamed");
}

/// <tyr-item id="094f8534-8216-4460-8c6a-a719955c8820" type="unittest">
/// A file does not count for what the items' rows tell: an item changed, added, removed, moved,
/// made of the text or turned into it, a document's own field, a file renamed with its items;
/// nor for blank lines and line ends.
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
    // `diff` lists the change of the model itself; the file holds no item.
    let d = project(&[]);
    put(
        d.path(),
        "tyr-model.yaml",
        MODEL.replace("name: state", "name: stage"),
    );
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let all = diff(&ws, &DiffArgs::default()).unwrap();
    assert!(!all.model.is_empty() && all.outside.is_none());
    assert_eq!(told(d.path(), "HEAD", None), Outside::default());
}

/// <tyr-item id="4831c6e2-8a0d-4e30-903b-307ab25bbe89" type="unittest" runs_on="linux, macos">
/// A file with items or events whose mode alone changed counts, in the working tree, staged,
/// committed and of a commit, and one without does not.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_mode_alone_counts() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let d = project(&[
        ("run.sh", "run\n"),
        ("run.log", &event(1, "passed")),
        ("r.md", &req(1, "A.")),
    ]);
    for f in ["run.sh", "run.log", "r.md"] {
        let p = d.path().join(f);
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let both = ["r.md", "run.log"];
    assert_eq!(told(d.path(), "HEAD", None).files, both);
    git(d.path(), &["add", "-A"]);
    assert_eq!(told(d.path(), "HEAD", None).files, both, "staged");
    commit(d.path(), "two");
    assert_eq!(told(d.path(), "HEAD~1", Some("HEAD")).files, both);
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let args = DiffArgs {
        commit: Some("HEAD".into()),
        ..DiffArgs::default()
    };
    assert_eq!(diff(&ws, &args).unwrap().outside.unwrap().files, both);
}

/// <tyr-item id="b0d87239-8efc-40dc-ac5f-d998b6ca3435" type="unittest">
/// A file with items or events in the folder of another project is counted as that and never
/// named, also where that project is gone since or is a repository of its own; one without is not
/// counted there either, nor what is beside the project's folder.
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
    put(&root, "customer/tyr-model.yaml", SUB);
    let write = |code: &str| {
        put(&root, "a.c", test(1, code));
        put(&root, "customer/deep/secret.c", test(2, code));
        put(&root, "customer/deep/main.c", code);
        put(d.path(), "firmware/main.c", test(3, code));
    };
    write("1;\n");
    commit(d.path(), "one");
    write("2;\n");
    let now = told(&root, "HEAD", None);
    let as_told =
        "2 files with items or events changed: a.c, and 1 in the folder of another project";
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
        "1 file with items or events changed, in the folder of another project"
    );
    // Nothing of what stands beside the project.
    put(d.path(), "firmware/main.c", test(3, "3;\n"));
    assert_eq!(told(&root, "HEAD", None), Outside::default());
    // A repository of its own in the folder, which git names as a folder.
    let own = root.join("nested");
    put(&own, "tyr-model.yaml", SUB);
    git(&own, &["init", "-q"]);
    commit(&own, "one");
    let nested = told(&root, "HEAD", None);
    assert_eq!(
        nested.words(),
        "1 file with items or events changed, in the folder of another project"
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
    let (a, b) = (test(2, "1;\n"), test(3, "1;\n"));
    let d = project(&[("src/a.c", &a), ("b.c", &b), ("r.md", &req(1, "A."))]);
    put(d.path(), "src/a.c", test(2, "2;\n"));
    put(d.path(), "b.c", test(3, "2;\n"));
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
/// With a hundred times as many files changed, half of them results, git is asked as often, none
/// that the project does not read is read as a version of its items, and the steps grow with the
/// files.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// </tyr-item>
#[test]
fn many_files_cost_no_more_questions() {
    if !has_git() {
        return;
    }
    let run = |n: usize| {
        let d = project(&[("r.md", &req(1, "A."))]);
        for k in 0..n {
            // Every other one a result.
            let text = [format!("x {k}\n"), event(k, "passed")];
            put(d.path(), &format!("gen/d{}/f{k}.txt", k % 10), &text[k % 2]);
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
        assert_eq!((o.count, o.files.len()), (n / 2, NAMED));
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
    assert_eq!(
        of(1, &["a"], 0),
        "Outside of items, 1 file with items or events changed: a"
    );
    assert_eq!(
        of(5_000, &["a", "b", "c", "d"], 7),
        "Outside of items, 5000 files with items or events changed: a, b, c and 4990 more, and 7 in folders of other projects"
    );
    assert_eq!(
        of(1, &[], 1),
        "Outside of items, 1 file with items or events changed, in the folder of another project"
    );
}
