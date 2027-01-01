//! Tests of names in a line of a report.

use super::super::super::tree::*;
use super::super::{DiffMarks, cell, line, report, title_and_name};
use crate::formats::clean_title;

fn written(l: &Line, opens: bool) -> String {
    let mut out = String::new();
    line(&mut out, l, opens);
    out
}

/// What a reader of CommonMark shows for a line, its code between backticks.
fn read(md: &str) -> String {
    (clean_title(md).replace("&lt;", "<").replace("&gt;", ">")).replace("&amp;", "&")
}

/// What a line says, its code between backticks.
fn said(l: &Line) -> String {
    (l.0.iter())
        .map(|i| match i {
            Inline::Text(t) | Inline::Said(t) | Inline::Item(t, _) | Inline::Title(t) => t.clone(),
            Inline::Code(t) => format!("`{t}`"),
            Inline::Strong(l) => said(l),
            Inline::Aside(l) => format!("({})", said(l)),
            Inline::Status(word, _) => word.to_string(),
            Inline::KnownIssues => unreachable!("only a self-test names them"),
            Inline::Break | Inline::Soft => " ".to_string(),
        })
        .collect()
}

/// <tyr-item id="5b1e7a60-3f0d-4c52-9a86-0d1f6c2be741" type="unittest">
/// A `*` or `_` in a name gets a backslash in a line of a Markdown report only where it would
/// format there or make a list, and a backslash only where it would be left out: a name such as
/// `snake_case`, a lone `*`, code and an address stay. A mark that finds its partner in a
/// neighbouring name or in tyr's own `**` is seen, and what is inside `<summary>` gets none.
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn names_do_not_format() {
    for (name, want) in [
        ("src/__init__.py", r"src/\_\_init\_\_.py"),
        ("snake_case and a_b_c", "snake_case and a_b_c"),
        ("2 * 3, a* and _b", "2 * 3, a* and _b"),
        ("tests/*.rs", "tests/*.rs"),
        ("tests/*.rs, src/*.rs", r"tests/\*.rs, src/\*.rs"),
        ("2*3*4", r"2\*3\*4"),
        // The pair inside another is found too.
        ("*a _b* c_", r"\*a \_b\* c\_"),
        // No backslash of a name escapes what follows it, nor is one lost.
        (r"C:\dir\x", r"C:\dir\x"),
        (r"C:\_a_", r"C:\\\_a\_"),
        (r"a\*b", r"a\\*b"),
        (r"\\host\<x>", r"\\\host\\&lt;x&gt;"),
        (r"a\|b", r"a\\\|b"),
        // Code, and an address, which code hosts make a link as it stands.
        ("`*a*` *b*", r"`*a*` \*b\*"),
        (
            "see https://x.org/_a_/ _b_",
            r"see https://x.org/_a_/ \_b\_",
        ),
        ("*https://x.org/a*, *b*", r"\*https://x.org/a*, \*b\*"),
        // A symbol, which some readers take as a letter.
        ("°_a_", r"°\_a\_"),
        ("* a", r"\* a"),
        ("*** ", r"\***"),
    ] {
        assert_eq!(cell(name), want, "{name}");
    }

    for (l, want) in [
        // A name in two parts, and a mark with its partner in another name.
        (say("a *b").and(item("c* d")), r"a \*bc\* d"),
        (item("*a").say(": ").item("b*"), r"\*a: b\*"),
        (item("a").title("2*3").say(" 4*5"), r"a2\*3 4\*5"),
        (code("*a").say("*b*"), r"`*a`\*b\*"),
        // Beside tyr's own marks, which still do what they are for.
        (strong(data("a *b")).say(" c"), r"**a \*b** c"),
        (strong(data("*a")), r"**\*a**"),
        (strong(data(r"a\")).say(" c"), r"**a\\** c"),
        (strong(say("a")).data("**b"), r"**a**\*\*b"),
        (strong(say("x:")).say(" a_b"), "**x:** a_b"),
        // At the end of a line that is broken.
        (data(r"a\").line_break().say("* b"), "a\\\\\\\n\\* b"),
    ] {
        assert_eq!(written(&l, true), format!("{want}\n"));
    }
    // Several notes are one paragraph.
    let notes = Block::Notes(vec![data("_a"), data(r"b_ c\"), data("d")]);
    let mut md = String::new();
    super::super::block(&mut md, &notes, DiffMarks::Html);
    assert_eq!(md, "note: \\_a\nnote: b\\_ c\\\\\nnote: d\n");
    // A heading of the release notes.
    assert_eq!(title_and_name("a*b", "K*"), r"a\*b (K\*)");
    // Within a line it is no list.
    assert_eq!(written(&data("* a"), false), "* a\n");

    let name = "a/__init__.py";
    let tree = Report {
        title: "t".into(),
        page_title: "t".into(),
        shared: Default::default(),
        blocks: vec![Block::Section(Section {
            title: data(name),
            count: data(name),
            folded: true,
            body: vec![
                Block::Heading(4, data(name)),
                Block::Table(Table::new([name], vec![vec![data(name), code(name)]])),
                Block::List(vec![Entry {
                    line: data(name),
                    below: vec![data(name)],
                    quote: None,
                }]),
                Block::Notes(vec![data(name)]),
            ],
        })],
        last: Some(data(name)),
    };
    let md = report(&tree, DiffMarks::Html);
    assert!(md.contains("<summary>a/__init__.py (a/__init__.py)</summary>"));
    assert!(md.contains(r"| a/\_\_init\_\_.py | `a/__init__.py` |"));
    assert_eq!(md.matches(r"a/\_\_init\_\_.py").count(), 7, "{md}");
    // The page has names as they are.
    let page = crate::written::html::page(&tree);
    assert!(page.contains(name) && !page.contains('\\'), "{page}");
    // The parts of a verdict share a line.
    let part = |label, words| Labelled {
        label: data(label),
        sign: ":",
        words: data(words),
    };
    let parts = Block::Verdict(vec![part("A", "_x"), part("B", "b_")]);
    let mut md = String::new();
    super::super::block(&mut md, &parts, DiffMarks::Html);
    assert_eq!(md, "**A:** \\_x · **B:** b\\_\n");
}

/// Lines of names and tyr's own parts with all kinds of characters, the same on every run; no
/// link is among them.
fn generated(n: usize) -> impl Iterator<Item = Line> {
    const PARTS: &[&str] = &[
        "*", "**", "***", "_", "__", "\\", "\\*", "\\_", "a", "b1", "é", " ", " ", ".", "/", "°",
        "→", "—", "#", "<", "&", "|", ")", "[", "]", "-",
    ];
    let mut seed = 7u64;
    let mut next = move |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    (0..n).map(move |_| {
        let mut l = say("x ");
        for _ in 0..1 + next(4) {
            let name: String = (0..1 + next(7)).map(|_| PARTS[next(PARTS.len())]).collect();
            // White space at the ends of a name is gone before.
            let name = joined(&name);
            l = match next(6) {
                0 => l.item(&name),
                1 => l.title(&name),
                2 if !name.is_empty() => l.code(name),
                3 => l.say(" ").strong(say("It:").data(&name).say(".")).say(" "),
                4 => l.said(name),
                _ => l.say(" ").data(&name).say(", "),
            };
        }
        l
    })
}

/// <tyr-item id="c7a90f5e-6d3b-4e18-8b57-29e40ad1f36c" type="unittest">
/// Read by the rules of CommonMark, a line of a Markdown report shows each name as it is given,
/// whatever `*`, `_`, backslash and punctuation it holds and whatever stands beside it, over
/// 20,000 lines; and a line without a backslash in which nothing would format is written
/// without one.
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn names_are_shown_as_given() {
    let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    for l in generated(20_000) {
        let md = written(&l, true);
        let (shown, given) = (read(&md), words(&said(&l)));
        // A cell's rule of its own, before the line is read.
        assert_eq!(shown, given, "{md}");
        let plain = |i: &Inline| matches!(i, Inline::Text(_) | Inline::Said(_) | Inline::Item(..));
        if l.0.iter().all(plain) && !given.contains(['\\', '|', '°', '→', '—']) {
            let same = clean_title(&given) == given;
            assert_eq!(same, !md.contains('\\'), "{md}");
        }
    }
}
