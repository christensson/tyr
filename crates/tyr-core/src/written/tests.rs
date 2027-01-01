//! Tests of a whole report as a document.

use super::{long_field, marked};
use crate::api::diff::FieldDiff;
use crate::api::events::{OpenRow, ScopeRule};
use crate::api::report::{DiffMarks, ReportArgs, ReportResult, VersionInfo, report};
use crate::api::stamp::{ExternalStamp, FileStamp};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{git, has_git};

/// The brake example in a repository, its run of two files reported with the changes since
/// its only commit; `None` without git.
fn run_since() -> Option<ReportResult> {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let (_top, root) = crate::disk::tests::brake();
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "First"]);
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let args = ReportArgs {
        since: Some("HEAD".into()),
        events: vec!["test-results/hil.xml".into(), "test-results/run.log".into()],
        ..Default::default()
    };
    Some(report(&ws, &args).unwrap())
}

/// <tyr-item id="d7f10f4b-14f0-42ac-902a-d048545404b9" type="unittest">
/// A name that holds `&`, `<`, `>` or `|` is text in every place of a Markdown report: the
/// revision of "Since REV", a run in a rule's count and in a target's reasons, what made the
/// run, a group of open rows with its reason; and a `|` in a file's or a project's name in
/// code ends no cell of the manifest.
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn names_are_text_everywhere() {
    let Some(mut r) = run_since() else { return };
    let name = |place: &str| format!("{place}<b>&|x");
    r.base.as_mut().unwrap().rev = name("rev");
    let events = r.verdict.as_mut().unwrap().events.as_mut().unwrap();
    events.made = Some(name("made"));
    events.open.insert(
        0,
        OpenRow {
            level: 0,
            word: name("group"),
            id: String::new(),
            project: None,
            name: String::new(),
            title: String::new(),
            text: name("reason"),
            file: String::new(),
            line: 0,
        },
    );
    let t = &mut r.events.as_mut().unwrap().types[0];
    t.out_of_scope.push(ScopeRule {
        items: "a | b".into(),
        sources: None,
        reason: name("why"),
        applies_to: Vec::new(),
        absent_runs: vec![name("absent")],
        items_out: 1,
        judged: 0,
        warned: false,
    });
    let item = (t.through[0].items.iter_mut()).find(|i| !i.targets.is_empty());
    item.unwrap().targets[0].missing_in = vec![name("missing")];
    let m = &mut r.manifest;
    let sha256 = "0".repeat(64);
    m.model.file = name("model");
    m.known_gaps = Some(FileStamp {
        file: name("gaps"),
        sha256,
    });
    m.externals = vec![ExternalStamp {
        id: name("external"),
        model: None,
        vcs: None,
        problem: Some("gone".into()),
        version: None,
    }];
    r.scope = vec![name("scope")];
    r.head = Some(VersionInfo {
        rev: name("head"),
        commit: None,
        model: Some(m.model.clone()),
        externals: Vec::new(),
    });

    let md = r.markdown();
    let text = |place: &str| format!("{place}&lt;b&gt;&amp;\\|x");
    for place in ["made", "group", "reason", "absent", "missing", "head"] {
        assert!(md.contains(&text(place)), "{place}: {md}");
    }
    let since = format!("<details><summary>Since {} (", text("rev"));
    assert!(md.contains(&since), "{md}");
    for (start, place) in [
        ("| model | ", "model"),
        ("| known gaps | ", "gaps"),
        ("| external ", "external"),
        ("| scope | ", "scope"),
    ] {
        let cell = format!("{start}`{place}<b>&\\|x`");
        assert!(md.contains(&cell), "{cell}: {md}");
    }
    // In a list, where it ends nothing.
    assert!(md.contains("items `a | b` in every run: why&lt;b&gt;&amp;|x ("));
    // Nowhere else is a name as it was given, but in code outside of a table.
    for line in md.lines().filter(|l| l.contains("<b>")) {
        let cells = line.starts_with("| ") && !line.contains("&|");
        assert!(cells || line.starts_with("**Only** `scope<b>"), "{line}");
    }
}

fn diff(old: &str, new: &str, marks: DiffMarks) -> String {
    marked(old, new, true, marks)
}

/// <tyr-item id="6d57b674-a0da-4108-bed6-b156ac071aa9" type="unittest">
/// Word diff keeps Markdown working: a changed heading, list item or quote keeps its
/// marker before the marks, and a fenced code block with a change is shown as a `diff`
/// block of its old and new lines, not with marks inside the code.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn word_diff_keeps_markdown_working() {
    let d = diff(
        "## Brake force\n\n- stops in 2 s\n> note one\n",
        "## Brake torque\n\n- stops in 3 s\n> note two\n",
        DiffMarks::Html,
    );
    assert!(
        d.contains("> ## Brake <del>force</del> <ins>torque</ins>"),
        "{d}"
    );
    assert!(d.contains("> - stops in <del>2</del>"), "{d}");
    assert!(d.contains("> > note <del>one</del>"), "{d}");
    let d = diff(
        "## Brake\n\nText.\n\n```c\nint x = 1;\nint y = 2;\n```\n",
        "## Brake\n\nText.\n\n```c\nint x = 5;\nint y = 2;\n```\n",
        DiffMarks::Markdown,
    );
    assert!(
        d.contains("> ```diff\n> -int x = 1;\n> +int x = 5;\n>  int y = 2;\n> ```\n"),
        "{d}"
    );
    assert!(!d.contains("**"), "{d}");
    // A text all gone reads as it was, unmarked.
    let d = diff("Gone for good.\n", "", DiffMarks::Html);
    assert_eq!(d, "> Gone for good.\n");
    // A heading whose level changed takes the new one.
    let d = diff("## Brake\n", "### Brake\n", DiffMarks::Html);
    assert!(d.starts_with("> ### Brake"), "{d}");
}

/// <tyr-item id="d67a18eb-de12-489a-950c-11b2e3330983" type="unittest">
/// In the change report a long field is a word diff below its name, in the list of
/// changes; one added is unmarked and said to be added; one only wrapped anew says
/// so.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn long_field_as_a_word_diff() {
    let f = |old: Option<&str>, new: &str| FieldDiff {
        name: "why".into(),
        old: old.map(str::to_string),
        new: Some(new.into()),
        markdown: true,
        ..FieldDiff::default()
    };
    assert_eq!(
        long_field(&f(Some("- a\n- b 1"), "- a\n- b 2"), DiffMarks::Markdown),
        "- `why`:\n\n  > - a\n  > - b ~~1~~**2**\n\n"
    );
    assert_eq!(
        long_field(&f(None, "a\nb"), DiffMarks::Html),
        "- `why` added:\n\n  > a\n  > b\n\n"
    );
    assert_eq!(
        long_field(&f(Some("a\nb"), "a b"), DiffMarks::Html),
        "- `why`: only line breaks or spacing changed\n"
    );
    // All gone: its lines as they were.
    let gone = FieldDiff {
        new: None,
        ..f(Some("- a\n- b"), "")
    };
    assert_eq!(
        long_field(&gone, DiffMarks::Html),
        "- `why` removed:\n\n  > - a\n  > - b\n\n"
    );
    // Not Markdown: read as written.
    let plain = FieldDiff {
        markdown: false,
        ..f(Some("# no *head*\n1. a_b 1"), "# no *head*\n1. a_b 2")
    };
    assert_eq!(
        long_field(&plain, DiffMarks::Html),
        concat!(
            "- `why`:\n\n  > &#35; no &#42;head&#42;  \n",
            "  > 1&#46; a_b <del>1</del><ins>2</ins>\n\n"
        )
    );
}
