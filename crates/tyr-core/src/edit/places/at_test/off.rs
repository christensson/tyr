//! The code of a source file that its compiler always leaves out: below `#if 0`, up to its
//! `#else` or `#endif`. Whether `#ifdef X` holds nobody can tell from the file, so nothing is
//! said of it, nor of `#if 1` and its `#else`.

use super::NoTest;
use crate::edit::TextLines;

/// Code that is left out, from the line of its directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::edit::places) struct Region {
    pub start: usize,
    /// Where the directive that ends it starts.
    pub end: usize,
    /// Whether that is an `#else` or `#elif`: code that may count follows.
    pub goes_on: bool,
    condition: String,
    /// The line of the condition, 1-based.
    line: usize,
}

impl Region {
    pub fn said(&self) -> NoTest {
        NoTest::Off(self.condition.clone(), self.line)
    }
}

/// The one of `regions` that `at` stands in.
pub(super) fn at(regions: &[Region], at: usize) -> Option<&Region> {
    let n = regions.partition_point(|r| r.start <= at);
    regions[..n].last().filter(|r| at < r.end)
}

/// Those of `doc`, in order, none inside another. One without its `#endif` is none: no compiler
/// takes such a file.
pub(in crate::edit::places) fn regions(doc: &TextLines) -> Vec<Region> {
    let language = doc.format.name();
    let never: &[&str] = match language {
        "c" => &["0"],
        "cpp" => &["0", "false"],
        "csharp" | "swift" => &["false"],
        _ => return Vec::new(),
    };
    let is_off = |word: &str, rest: &str| {
        let bare = |c: char| c.is_whitespace() || matches!(c, '(' | ')');
        word == "if" && never.contains(&rest.trim_matches(bare))
    };
    let all = || directives(doc.text);
    if !all().any(|d| is_off(d.word, d.rest)) {
        return Vec::new();
    }
    let (comments, strings) = doc.comments();
    let inside = |of: &[std::ops::Range<usize>], at: usize| {
        let n = of.partition_point(|r| r.start <= at);
        of[..n].last().is_some_and(|r| at < r.end)
    };
    let mut out = Vec::new();
    // The conditions open around the one left out, or all while none is.
    let mut open: Option<(Region, usize)> = None;
    for d in all() {
        // Code left out need not be right: an apostrophe there starts no string.
        if inside(comments, d.start) || (open.is_none() && inside(strings, d.start)) {
            continue;
        }
        let Some((region, depth)) = &mut open else {
            if is_off(d.word, d.rest) {
                let region = Region {
                    start: d.start,
                    end: d.start,
                    goes_on: false,
                    condition: format!("#if {}", d.rest.trim()),
                    line: d.line + 1,
                };
                open = Some((region, 0));
            }
            continue;
        };
        match d.word {
            "if" | "ifdef" | "ifndef" => *depth += 1,
            "endif" if *depth > 0 => *depth -= 1,
            "else" | "elif" | "elseif" | "elifdef" | "elifndef" | "endif" if *depth == 0 => {
                region.end = d.start;
                region.goes_on = d.word != "endif";
                out.extend(open.take().map(|(r, _)| r));
            }
            _ => {}
        }
    }
    out
}

struct Directive<'a> {
    /// Where its line starts, and which that is (0-based).
    start: usize,
    line: usize,
    word: &'a str,
    /// What follows, without a comment.
    rest: &'a str,
}

/// The lines of `text` that start with `#` and a word.
fn directives(text: &str) -> impl Iterator<Item = Directive<'_>> {
    let mut start = 0;
    (text.split_inclusive('\n').enumerate()).filter_map(move |(line, whole)| {
        #[cfg(test)]
        crate::growth::step();
        let at = start;
        start += whole.len();
        let t = whole.trim_start_matches('\u{feff}').trim();
        let t = t.strip_prefix('#')?.trim_start();
        let end = t.find(|c: char| !c.is_ascii_alphabetic());
        let (word, rest) = t.split_at(end.unwrap_or(t.len()));
        let cut = ["//", "/*"].iter().filter_map(|c| rest.find(c)).min();
        Some(Directive {
            start: at,
            line,
            word,
            rest: &rest[..cut.unwrap_or(rest.len())],
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::edit::places::at_test::tests::said;

    /// <tyr-item id="0c9d2e57-41f6-4a8b-b3d0-7e15a8c6f294" type="unittest">
    /// A test below `#if 0` (C and C++), or `#if false` (C++, C# and Swift), is none, wherever its
    /// item stands: above the condition, above the test or first in its body. In the `#else` or
    /// `#elif` of it, behind its `#endif`, below `#ifdef`, `#if 1` or another condition it is one,
    /// also with conditions nested, inside a comment or a string, and in a language without
    /// conditions.
    /// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_switched_off_is_none() {
        const T: &str = "void test_a(void) {}\n";
        const I: &str = "// @test\n";
        let off = |condition: &str, line: usize| format!("{condition} on {line}");
        let rows: Vec<(&str, String, String)> = vec![
            // The item in the condition, above it, and in the body.
            ("a.c", format!("#if 0\n{I}{T}#endif\n"), off("#if 0", 1)),
            ("a.c", format!("{I}#if 0\n{T}#endif\n"), off("#if 0", 4)),
            (
                "a.c",
                format!(
                    "\n# if (0) // later\nvoid test_a(void)\n{{\n    {I}    run();\n}}\n#endif\n"
                ),
                off("#if (0)", 2),
            ),
            (
                "a.cpp",
                format!("#if false\n{I}TEST(A, B) {{}}\n#endif\n"),
                off("#if false", 1),
            ),
            (
                "A.cs",
                format!("#if false\n{I}[Test]\nvoid A() {{}}\n#endif\n"),
                off("#if false", 1),
            ),
            (
                "a.swift",
                format!("#if false\n{I}func testA() {{}}\n#endif\n"),
                off("#if false", 1),
            ),
            // Behind a byte order mark.
            (
                "a.c",
                format!("\u{feff}#if 0\n{I}{T}#endif\n"),
                off("#if 0", 1),
            ),
            // At a test that is there, above one that is not.
            (
                "a.c",
                format!("void test_b(void)\n{{\n    {I}#if 0\n{T}#endif\n}}\n"),
                "-".into(),
            ),
            (
                "a.cpp",
                "TEST(A, B) { run(); } // @test\n#if 0\nTEST(A, C) {}\n#endif\n".into(),
                "-".into(),
            ),
            // `false` is a name of the program's in C, and `0` nothing in Swift.
            ("a.c", format!("#if false\n{I}{T}#endif\n"), "-".into()),
            (
                "a.swift",
                format!("#if 0\n{I}func testA() {{}}\n#endif\n"),
                "-".into(),
            ),
            // Nested: whatever stands in it is off, and its own `#else` ends it.
            (
                "a.c",
                format!("#if 0\n#ifdef X\n#else\n{I}{T}#endif\n{I}{T}#else\n{I}{T}#endif\n{I}{T}"),
                format!("{0} | {0} | - | -", off("#if 0", 1)),
            ),
            (
                "a.c",
                format!("#ifdef X\n#if 0\nint a;\n#endif\n{I}{T}#if 0\n{I}{T}#endif\n#endif\n"),
                format!("- | {}", off("#if 0", 9)),
            ),
            (
                "a.c",
                format!("#if 0\nint a;\n#elif X\n{I}{T}#endif\n"),
                "-".into(),
            ),
            // Above the whole condition the test of its `#else` counts, but not from inside it.
            (
                "a.c",
                format!("{I}#if 0\n{T}#else\n{T}#endif\n"),
                "-".into(),
            ),
            (
                "a.c",
                format!("#if 0\n{I}{T}#else\n{T}#endif\n"),
                off("#if 0", 1),
            ),
            // Nobody can tell.
            ("a.c", format!("#ifdef X\n{I}{T}#endif\n"), "-".into()),
            ("a.c", format!("{I}#ifndef X\n{T}#endif\n"), "-".into()),
            (
                "a.c",
                format!("#if 1\n{I}{T}#else\n{I}{T}#endif\n"),
                "- | -".into(),
            ),
            ("a.c", format!("#if 0 || X\n{I}{T}#endif\n"), "-".into()),
            ("a.c", format!("#if 01\n{I}{T}#endif\n"), "-".into()),
            // Text, and a condition nothing ends.
            (
                "a.c",
                format!("/*\n#if 0\n*/\n{I}{T}/*\n#endif\n*/\n"),
                "-".into(),
            ),
            (
                "a.cpp",
                format!("auto s = R\"(\n#if 0\n)\";\n{I}{T}"),
                "-".into(),
            ),
            (
                "a.c",
                format!("#if 0\nThat isn't \"C.\n#endif\n{I}{T}"),
                "-".into(),
            ),
            ("a.c", format!("#if 0\n{I}{T}"), "-".into()),
            // Without conditions: a comment.
            (
                "a.py",
                "#if 0\n# @test\ndef test_a():\n    pass\n#endif\n".into(),
                "-".into(),
            ),
        ];
        for (name, text, want) in rows {
            for text in [text.clone(), text.replace('\n', "\r\n")] {
                assert_eq!(said(name, &text).join(" | "), want, "{name}:\n{text}");
            }
        }
    }
}
