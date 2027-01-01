//! Tests of a whole report as a document.

use super::tree::{Block, Inline, Line, Part, Quoted, Report};
use super::{field_line, marked};
use crate::api::diff::FieldDiff;
use crate::api::events::{OpenRow, ScopeRule};
use crate::api::report::{
    DiffMarks, FindingNotAsked, Findings, ReportArgs, ReportResult, Rows, VersionInfo, report,
};
use crate::api::stamp::{ExternalStamp, FileStamp};
use crate::api::{Access, Workspace};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::diff::Op;
use crate::growth::{LIMIT, growth};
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
        group_by: vec!["asil".into()],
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
/// block of its old and new lines, not with marks inside the code. A text all gone or all new
/// keeps its lines, and so do the lines removed from one that stays, marked line by line. The
/// space before words that ended the text is not marked, and a removed number that looks like a
/// list marker is shown.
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
    // All gone or all new, each line stays one, beside a code block too.
    for text in [
        "# Brake\n\nIt stops.\n- soon\n",
        "# A\n\nB\n\n```\nx\n```\n",
    ] {
        let quoted: String = (text.lines())
            .map(|l| format!("{}\n", format!("> {l}").trim_end()))
            .collect();
        assert_eq!(diff(text, "", DiffMarks::Html), quoted);
        let lines = super::texts::compared(text, "", true).lines;
        assert_eq!(
            lines.len(),
            super::texts::compared("", text, true).lines.len()
        );
        assert_eq!(diff("", text, DiffMarks::Html), quoted);
    }
    // Lines gone from a text that stays: each marked on its own, a blank one not.
    let was = "When:\n\n- in a\n  - or b\n- in c\n\n## Old\n\nGone\ntoo.\n\nEnd.\n";
    for was in [was.to_string(), was.replace('\n', "\r\n")] {
        assert_eq!(
            diff(&was, "When:\n\n- in c\n\nEnd.\n", DiffMarks::Markdown),
            concat!(
                "> When:\n>\n> - ~~in a~~\n>   - ~~or b~~\n> - in c\n>\n> ## ~~Old~~\n>\n",
                "> ~~Gone~~\n> ~~too.~~\n>\n> End.\n"
            )
        );
    }
    // The entry below one removed keeps its level.
    assert_eq!(
        diff("- a\n  - b\n  - c\n- d", "- a\n  - c\n- d", DiffMarks::Html),
        "> - a\n>   - <del>b</del>\n>   - c\n> - d\n"
    );
    // A sign from the middle of a line starts no list.
    assert_eq!(
        diff("A - b\nc.\n\nD.\n", "A\n\nD.\n", DiffMarks::Html),
        "> A\n>\n> <del>- b</del>\n> <del>c.</del>\n>\n> D.\n"
    );
    assert_eq!(
        diff("A.\n\nB.\n", "A.\n", DiffMarks::Html),
        "> A.\n>\n> <del>B.</del>\n"
    );
    // Words that ended the text stand apart from the one before them, the space unmarked.
    for (new, marks, want) in [
        ("It stops.", DiffMarks::Markdown, "> It stops. ~~Now.~~\n"),
        (
            "It stops.",
            DiffMarks::Html,
            "> It stops. <del>Now.</del>\n",
        ),
        (
            "It stops. Soon.",
            DiffMarks::Markdown,
            "> It stops. ~~Now.~~ **Soon.**\n",
        ),
    ] {
        assert_eq!(diff("It stops. Now.", new, marks), want);
    }
    // A removed number is no marker that the new line's replaced: from the middle of a line,
    // or alone on its own, at the text's end and before it.
    for (old, new, want) in [
        ("It is 3.", "It is\n- 4.", "> It is\n> - ~~3.~~ **4.**\n"),
        (
            "It is 3.\n\nEnd.",
            "It is\n- 4.\n\nEnd.",
            "> It is\n> - ~~3.~~ **4.**\n>\n> End.\n",
        ),
        (
            "It is:\n3.",
            "It is:\n- 4.",
            "> It is:\n> - ~~3.~~ **4.**\n",
        ),
    ] {
        assert_eq!(diff(old, new, DiffMarks::Markdown), want);
    }
    assert_eq!(diff("1. so", "- so", DiffMarks::Markdown), "> - so\n");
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
        field_line(&f(Some("- a\n- b 1"), "- a\n- b 2"), DiffMarks::Markdown),
        "- `why`:\n\n  > - a\n  > - b ~~1~~ **2**\n\n"
    );
    assert_eq!(
        field_line(&f(None, "a\nb"), DiffMarks::Html),
        "- `why` added:\n\n  > a\n  > b\n\n"
    );
    assert_eq!(
        field_line(&f(Some("a\nb"), "a b"), DiffMarks::Html),
        "- `why`: only line breaks or spacing changed\n"
    );
    // All gone: its lines as they were.
    let gone = FieldDiff {
        new: None,
        ..f(Some("- a\n- b"), "")
    };
    assert_eq!(
        field_line(&gone, DiffMarks::Html),
        "- `why` removed:\n\n  > - a\n  > - b\n\n"
    );
    // Not Markdown: read as written.
    let plain = FieldDiff {
        markdown: false,
        ..f(Some("# no *head*\n1. a_b 1"), "# no *head*\n1. a_b 2")
    };
    assert_eq!(
        field_line(&plain, DiffMarks::Html),
        concat!(
            "- `why`:\n\n  > &#35; no &#42;head&#42;  \n",
            "  > 1&#46; a_b <del>1</del> <ins>2</ins>\n\n"
        )
    );
}

/// What a tree says, each text with what it is in.
fn texts_of(blocks: &[Block], out: &mut Vec<String>) {
    fn line(l: &Line, out: &mut Vec<String>) {
        for i in &l.0 {
            match i {
                Inline::Text(t) | Inline::Said(t) | Inline::Item(t, _) => out.push(t.clone()),
                Inline::Strong(l) | Inline::Aside(l) => line(l, out),
                // As the project has them.
                Inline::Title(_) | Inline::Code(_) => {}
                Inline::Status(..) | Inline::KnownIssues | Inline::Break | Inline::Soft => {}
            }
        }
    }
    for b in blocks {
        match b {
            Block::Heading(_, l) | Block::Para(l) => line(l, out),
            Block::Section(s) => {
                line(&s.title, out);
                line(&s.count, out);
                texts_of(&s.body, out);
            }
            Block::Verdict(parts) => parts.iter().for_each(|p| {
                line(&p.label, out);
                line(&p.words, out);
            }),
            Block::Facts(f) => f.iter().for_each(|(a, b)| {
                line(a, out);
                line(b, out);
            }),
            Block::Table(t) => {
                let rows = std::iter::once(&t.heads).chain(&t.rows);
                rows.flatten().for_each(|c| line(c, out));
            }
            Block::List(entries) => entries.iter().for_each(|e| {
                line(&e.line, out);
                e.below.iter().for_each(|l| line(l, out));
            }),
            Block::Notes(notes) => notes.iter().for_each(|n| line(n, out)),
            Block::Quote(_) | Block::Diff(_) => {}
        }
    }
}

/// <tyr-item id="314cdd8c-4cf5-4110-84b6-bfc821cd9265" type="unittest">
/// The tree of a report holds its words without the syntax of Markdown or HTML, so that
/// another writer can use it: names as they are given, no escaped sign, no mark, no fold, no
/// table; and a field that is no Markdown has its signs as characters.
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn the_tree_holds_no_markup() {
    let Some(mut r) = run_since() else { return };
    r.base.as_mut().unwrap().rev = "a<b>&|c".into();
    r.notes.push("one & <two> | three".into());
    let tree = r.tree();
    let mut all = Vec::new();
    texts_of(&tree.blocks, &mut all);
    assert!(all.iter().any(|t| t == "Since a<b>&|c"), "{all:?}");
    assert!(all.iter().any(|t| t == "one & <two> | three"), "{all:?}");
    for t in &all {
        for sign in [
            "&amp;", "&lt;", "\\|", "**", "| ", "details>", "<br>", "---", "\n",
        ] {
            let given = sign == "| " && t == "one & <two> | three";
            assert!(given || !t.contains(sign), "{sign:?} in {t:?}");
        }
    }
    let f = FieldDiff {
        name: "why".into(),
        old: Some("  *a* & b\nc".into()),
        new: Some("  *a* & d\nc".into()),
        ..FieldDiff::default()
    };
    let q = super::texts::field(&f).quote.unwrap();
    let text: String = (q.lines.iter())
        .flat_map(|l| match l {
            Quoted::Words(pieces) => pieces,
            _ => panic!("no code block"),
        })
        .filter(|p| p.op != Op::Delete)
        .flat_map(|p| &p.parts)
        .map(|p| match p {
            Part::Text(t) => t.clone(),
            Part::Sign(c) => c.to_string(),
        })
        .collect();
    assert!(text.starts_with("\u{a0}\u{a0}*a* & "), "{text:?}");
}

/// <tyr-item id="1eef4056-ee4c-4836-b662-b03537360816" type="unittest">
/// The text of a report grows with its rows, not with their square: 16 times the items, gaps,
/// findings, open rows, rows and groups of a run and reasons, and 16 times the lines of a changed text,
/// take about 16 times the steps and allocations, in the tree, in the Markdown and
/// in the page.
/// <tyr-link type="verifies" target="125b2f8c-b8b2-4639-ae5e-8fe8f8978cea"></tyr-link>
/// </tyr-item>
#[test]
fn a_report_is_written_in_linear_time() {
    #[track_caller]
    fn fill<T: Clone>(rows: &mut Vec<T>, n: usize) {
        assert!(!rows.is_empty());
        *rows = rows.iter().cycle().take(n).cloned().collect();
    }
    let Some(r) = run_since() else { return };
    let finding = Diagnostic {
        file: "reqs/a.md".into(),
        line: 1,
        col: 1,
        severity: Severity::Error,
        code: Code::MalformedTag,
        message: "a tag without an end".into(),
        item: Some("SW-1".into()),
    };
    let of = |n: usize| {
        let mut r = r.clone();
        let items = r.items.as_mut().unwrap();
        fill(&mut items.rows, n);
        items.count = n;
        let rules = r.trace.as_mut().unwrap();
        let rule = rules.iter_mut().find(|r| !r.subjects.rows.is_empty());
        let subjects = &mut rule.unwrap().subjects;
        fill(&mut subjects.rows, n);
        subjects.count = n;
        r.open.as_mut().unwrap().findings = Rows {
            count: n,
            rows: vec![finding.clone(); n],
        };
        let events = r.verdict.as_mut().unwrap().events.as_mut().unwrap();
        fill(&mut events.open, n);
        let t = &mut r.events.as_mut().unwrap().types[0];
        fill(&mut t.through[0].items, n);
        fill(&mut t.targets, n);
        let groups = &mut t.through[0].groups;
        fill(groups, n);
        for (k, g) in groups.iter_mut().enumerate() {
            g.values.insert("asil".into(), k.into());
        }
        fill(&mut t.sources, n);
        let rows: Vec<_> = (0..n)
            .map(|k| FindingNotAsked {
                finding: finding.clone(),
                reason: format!("SW-{k} is gone"),
            })
            .collect();
        let none = || Rows {
            count: 0,
            rows: Vec::new(),
        };
        r.findings = Some(Findings {
            introduced: none(),
            closed: none(),
            accepted: none(),
            no_longer_asked: Rows { count: n, rows },
            unchanged: 0,
        });
        r
    };
    let (small, large) = (of(200), of(3200));
    let tree = growth(200, || drop(small.tree()), || drop(large.tree()));
    assert!(tree.ratio() < LIMIT, "tree: {tree}");
    let (small, large) = (small.tree(), large.tree());
    let write = |t: &Report| drop(super::markdown::report(t, DiffMarks::Html));
    let md = growth(200, || write(&small), || write(&large));
    assert!(md.ratio() < LIMIT, "Markdown: {md}");
    let write = |t: &Report| drop(super::html::page(t));
    let html = growth(200, || write(&small), || write(&large));
    assert!(html.ratio() < LIMIT, "the page: {html}");

    let text = |n: usize, word: &str| format!("- a {word} *line* of it\n").repeat(n);
    let text = |n| (text(n, "long"), text(n, "short"));
    let (small, large) = (text(50), text(800));
    let compare = |(a, b): &(String, String)| drop(marked(a, b, true, DiffMarks::Markdown));
    let texts = growth(50, || compare(&small), || compare(&large));
    assert!(texts.ratio() < LIMIT, "texts: {texts}");
    // Entries removed between others.
    let text = |n: usize| {
        let all = "- a long *line* of it\n- a *line* taken out\n".repeat(n);
        (all, "- a long *line* of it\n".repeat(n))
    };
    let (small, large) = (text(50), text(800));
    let texts = growth(50, || compare(&small), || compare(&large));
    assert!(texts.ratio() < LIMIT, "removed: {texts}");
}
