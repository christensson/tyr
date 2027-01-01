//! Tests of a text's code blocks in a change report.

use super::super::marked;
use crate::api::report::DiffMarks;

fn of(old: &str, new: &str) -> String {
    marked(old, new, true, DiffMarks::Html)
}

/// A block of `lines` between two paragraphs.
fn text(lines: &[&str]) -> String {
    let code: String = lines.iter().map(|l| format!("{l}\n")).collect();
    format!("Before.\n\n```c\n{code}```\n\nAfter.\n")
}

/// The old and the new lines that the `diff` blocks of a quote tell.
fn told(quote: &str) -> [Vec<String>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    let mut within = false;
    for l in quote.lines() {
        let l = l.strip_prefix('>').unwrap();
        let l = l.strip_prefix(' ').unwrap_or(l);
        match (within, l) {
            (false, "```diff") => within = true,
            (true, "```") => within = false,
            (true, l) => {
                // The space of an empty line that stays is not written.
                let (sign, rest) = l.split_at(l.len().min(1));
                let (old, new) = (sign != "+", sign != "-");
                [old, new].into_iter().zip(&mut out).for_each(|(is, side)| {
                    side.extend(is.then(|| rest.to_string()));
                });
            }
            (false, _) => {}
        }
    }
    out
}

/// <tyr-item id="5b1f0d5e-7a51-4c39-9f0f-1d6a2f3e8c01" type="unittest">
/// A code block with changes shows each old and each new line once: a line that only lost
/// or only gained words as its old and its new version, lines taken out each on its own, one
/// moved, one whose indent alone changed; for all texts of up to three lines out of a few, the
/// old and the new block are read back from the report.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn every_line_of_a_code_block_is_told_once() {
    let block = |old: &[&str], new: &[&str]| {
        let d = of(&text(old), &text(new));
        let d = d.strip_prefix("> Before.\n>\n> ```diff\n").expect(&d);
        let d = d.strip_suffix("> ```\n>\n> After.\n").expect(d);
        let lines = d
            .lines()
            .map(|l| l.strip_prefix("> ").expect(l).to_string() + "\n");
        lines.collect::<String>()
    };
    // Words lost alone, and gained alone.
    let (long, short) = ("filter -> actuator queue.", "filter -> queue.");
    assert_eq!(block(&[long], &[short]), format!("-{long}\n+{short}\n"));
    assert_eq!(block(&[short], &[long]), format!("-{short}\n+{long}\n"));
    assert_eq!(block(&["a", "b", "c"], &["a"]), " a\n-b\n-c\n");
    assert_eq!(block(&["a"], &["a", "b", "c"]), " a\n+b\n+c\n");
    assert_eq!(
        block(&["a;", "b;", "c;"], &["b;", "c;", "a;"]),
        "-a;\n b;\n c;\n+a;\n"
    );
    assert_eq!(
        block(&["if x", "y();"], &["if x", "  y();"]),
        " if x\n-y();\n+  y();\n"
    );

    let few = ["a b", "a", "b a", "  a b", ""];
    let mut all: Vec<Vec<&str>> = vec![vec![]];
    for n in 0..3 {
        let longer = all
            .iter()
            .filter(|v| v.len() == n)
            .flat_map(|v| few.iter().map(|l| [v.as_slice(), &[*l]].concat()));
        all.extend(longer.collect::<Vec<_>>());
    }
    for old in &all {
        for new in all.iter().filter(|new| *new != old) {
            let d = of(&text(old), &text(new));
            assert_eq!(told(&d), [old.clone(), new.clone()], "{old:?} {new:?}\n{d}");
        }
    }
}

/// <tyr-item id="5b1f0d5e-7a51-4c39-9f0f-1d6a2f3e8c02" type="unittest">
/// A code block added or taken out whole keeps its lines, beside one that stays as it is and
/// one that changed; a fence that changed is among the lines; text made code and code made text
/// lose no line, paragraphs beside a block neither; a block in a list's entry is one and ends; spacing alone is no change where it is not to count.
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn whole_code_blocks_and_their_fences() {
    let one = "A.\n\n```\nsame\n```\n\n```\nx = 1\ny = 1\n```\n\nB.\n";
    let two = "A.\n\n```\nnew\n  two\n```\n\n```\nsame\n```\n\n```\nx = 1\ny = 2\n```\n\nB.\n";
    let same = "> ```\n> same\n> ```\n>\n> ```diff\n>  x = 1\n> -y = 1\n> +y = 2\n> ```\n>\n> B.\n";
    let added = format!("> A.\n>\n> ```diff\n> +new\n> +  two\n> ```\n>\n{same}");
    assert_eq!(of(one, two), added);
    let gone = of(two, one);
    assert!(
        gone.contains("> ```diff\n> -new\n> -  two\n> ```\n"),
        "{gone}"
    );
    assert!(gone.contains("> ```\n> same\n> ```\n"), "{gone}");

    let d = of("A.\n\n```c\nx\n```\n", "A.\n\n```cpp\nx\n```\n");
    assert_eq!(
        d,
        "> A.\n>\n> ````diff\n> -```c\n> +```cpp\n>  x\n>  ```\n> ````\n"
    );
    // In a list's entry, whose marker stays; the text below it is no code.
    let d = of(
        "- ```c\n  x\n  ```\n\nOld text.\n",
        "- ```c\n  y\n  ```\n\nNew text.\n",
    );
    assert_eq!(
        d,
        concat!(
            "> ````diff\n>  - ```c\n> -  x\n> +  y\n>    ```\n> ````\n>\n",
            "> <del>Old</del> <ins>New</ins> text.\n"
        )
    );
    // Never closed: to the text's end.
    let d = of("A.\n\n```c\nx\ny\n", "A.\n\n```c\nx\nz\n");
    assert_eq!(d, "> A.\n>\n> ```diff\n>  x\n> -y\n> +z\n> ```\n");
    let d = of(
        "A.\n\nint x;\nint y;\n",
        "A.\n\n```c\nint x;\nint y;\n```\n",
    );
    assert!(
        d.contains("> ```diff\n> +int x;\n> +int y;\n> ```\n"),
        "{d}"
    );
    assert!(
        d.contains("> <del>int x;</del>\n> <del>int y;</del>\n> ```diff\n"),
        "{d}"
    );
    // Paragraphs and a block taken out together, and before a block that stays.
    let d = of("A.\n\nB.\n\n```\nx\n```\n\nC.\n\nD.\n", "A.\n\nD.\n");
    assert_eq!(
        d,
        concat!(
            "> A.\n>\n> <del>B.</del>\n>\n> ```diff\n> -x\n> ```\n>\n",
            "> <del>C.</del>\n>\n> D.\n"
        )
    );
    let d = of("A.\n\nB.\n\n```\nx\n```\n", "```\nx\n```\n");
    assert_eq!(
        d,
        "> <del>A.</del>\n>\n> <del>B.</del>\n>\n> ```\n> x\n> ```\n"
    );
    let d = of("A.\n\n```\nx\n```\n\nB.\n", "A.\n\n```\nx\n```\n");
    let gone = "> A.\n>\n> ```\n> x\n> ```\n>\n> <del>B.</del>\n";
    assert_eq!(d, gone);
    assert_eq!(of("A.\n\n```\nx\n```\n\nB.", "A.\n\n```\nx\n```"), gone);
    // A text all gone keeps its lines, unmarked.
    assert_eq!(
        of("A.\n\n```\nx\ny\n```\n", ""),
        "> A.\n>\n> ```\n> x\n> y\n> ```\n"
    );

    let (was, is) = (text(&["if x", "y();", "z"]), text(&["if x", "  y();", "w"]));
    let d = marked(&was, &is, false, DiffMarks::Html);
    assert!(d.contains(">  if x\n>    y();\n> -z\n> +w\n"), "{d}");
    let d = marked(&text(&["a  b"]), &text(&["a b"]), false, DiffMarks::Html);
    assert!(d.contains("> ```c\n> a b\n> ```\n"), "{d}");
}
