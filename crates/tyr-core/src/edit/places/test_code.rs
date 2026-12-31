//! The code of the tests that items stand at, as it is compared between two versions
//! (`tyr report`, SW-REP-15): the test function with its attributes, without comments, blank
//! lines and indentation. It is compared, never interpreted.

use std::collections::HashMap;

use super::at_test::{LANGUAGES, Tests, off};
use super::*;

/// The code of the test that each item of the source file at `path` stands at, `text` being
/// what the file holds, by the item's id, of those that `asked` asks for. An item is left out
/// that stands at no test, and one whose id another item of the file has too. In a language
/// whose tests tyr does not know, it is the code right below the comment.
pub(crate) fn test_code(
    model: &Model,
    path: &Path,
    text: &str,
    asked: &dyn Fn(&str) -> bool,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if model.file_type_for(path).is_none_or(|ft| ft.is_markdown()) {
        return out;
    }
    let Ok(doc) = Doc::from_text(model, path, text.to_string()) else {
        return out;
    };
    let mut twice = Vec::new();
    let lines = doc.lines();
    let known = LANGUAGES.contains(&lines.format.name());
    let mut file: Option<(Tests, Vec<off::Region>)> = None;
    for (n, (it, raw)) in doc.parsed.items.iter().zip(&doc.parsed.raw).enumerate() {
        if it.id.is_empty() || !asked(&it.id) {
            continue;
        }
        let code = if known {
            let (tests, off) =
                file.get_or_insert_with(|| (Tests::of(&lines), off::regions(&lines)));
            tests.code_at(raw, off).map(|starts| {
                let (test, above) = starts.split_last().expect("the test's own");
                let mut all: Vec<String> = (above.iter())
                    .map(|&at| Code::new(&lines, at).attribute())
                    .collect();
                all.push(Code::new(&lines, *test).function());
                all.join("\n")
            })
        } else {
            // Up to the next item: no file is copied once for each of its items.
            let next = doc.parsed.raw.get(n + 1);
            let end = next.map_or(doc.text.len(), |r| {
                lines
                    .comment_at(r.open.start)
                    .map_or(r.open.start, |c| c.start)
            });
            below(&lines, raw, end)
        };
        let Some(code) = code.filter(|c| !c.is_empty()) else {
            continue;
        };
        if out.insert(it.id.clone(), code).is_some() {
            twice.push(it.id.clone());
        }
    }
    for id in twice {
        out.remove(&id);
    }
    out
}

/// The code right below the comment of `raw`, before `end`: [`crate::api::review::card`]
/// shows the same.
fn below(doc: &TextLines, raw: &RawItem, end: usize) -> Option<String> {
    let close = raw.close.as_ref()?;
    let comment = doc.comment_at(close.start).map_or(close.end, |c| c.end);
    let from = doc.line_end(comment.max(close.end)) + 1;
    let text = doc.text.get(from..end)?;
    let (comments, strings) = doc.comments();
    let here = |all: &[Range<usize>]| -> Vec<Range<usize>> {
        let n = all.partition_point(|r| r.start < from);
        (all[n..].iter().take_while(|r| r.end <= end))
            .map(|r| r.start - from..r.end - from)
            .collect()
    };
    let below = Below {
        line: 1,
        text: text.to_string(),
        comments: here(comments),
        strings: here(strings),
    };
    let n = crate::api::review::card::code_lines(&below)?;
    let len: usize = text.split_inclusive('\n').take(n).map(str::len).sum();
    Some(Code::new(doc, from).up_to(from + len))
}

/// A reader of code from a place on: its lines without comments, spaces beside each other as
/// one, strings as they are.
struct Code<'a> {
    doc: &'a TextLines<'a>,
    at: usize,
    /// Which comment and which string come next.
    comment: usize,
    string: usize,
    out: Vec<String>,
    line: String,
    /// How far the line is indented, in columns; `None` before its first code.
    indent: Option<usize>,
    space: bool,
    /// The brackets open.
    open: Vec<char>,
    /// The present line goes on from the one before, in brackets or behind a backslash; and
    /// whether the line before ends in one.
    goes_on: bool,
    backslash: bool,
    /// The indentation of the lines around the present one, where it is part of the code.
    levels: Option<Vec<usize>>,
}

/// What was read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Char(char),
    Text,
    /// A line's end; whether a line with code is whole now.
    Line(bool),
    End,
}

impl<'a> Code<'a> {
    fn new(doc: &'a TextLines<'a>, at: usize) -> Code<'a> {
        let (comments, strings) = doc.comments();
        Code {
            doc,
            at,
            comment: comments.partition_point(|r| r.end <= at),
            string: strings.partition_point(|r| r.end <= at),
            out: Vec::new(),
            line: String::new(),
            indent: None,
            space: false,
            open: Vec::new(),
            goes_on: false,
            backslash: false,
            levels: None,
        }
    }

    /// The code on the next lines that [`Code::next`] would skip or read, without reading it.
    fn peek(&self) -> Option<char> {
        let mut c = Code::new(self.doc, self.at);
        loop {
            match c.next() {
                Read::Char(ch) => return Some(ch),
                Read::Text => return Some('"'),
                Read::Line(_) => {}
                Read::End => return None,
            }
        }
    }

    fn column(&self) -> usize {
        let start = self.doc.text[..self.at].rfind('\n').map_or(0, |p| p + 1);
        (self.doc.text[start..self.at].chars()).fold(0, |n, c| match c {
            '\t' => (n / 8 + 1) * 8,
            _ => n + 1,
        })
    }

    fn put(&mut self, text: &str) {
        if self.indent.is_none() {
            self.indent = Some(self.column());
            self.goes_on = !self.open.is_empty() || self.backslash;
        } else if self.space {
            // Between two words, or two signs that would read as another one.
            let (last, next) = (self.line.chars().last(), text.chars().next());
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            if (word(last) && word(next)) || (last == next && !word(last)) {
                self.line.push(' ');
            }
        }
        self.space = false;
        self.line.push_str(text);
    }

    fn next(&mut self) -> Read {
        let (text, (comments, strings)) = (self.doc.text, self.doc.comments());
        loop {
            #[cfg(test)]
            crate::growth::step();
            let Some(c) = text[self.at.min(text.len())..].chars().next() else {
                self.whole();
                return Read::End;
            };
            while comments.get(self.comment).is_some_and(|r| r.end <= self.at) {
                self.comment += 1;
            }
            if let Some(r) = comments.get(self.comment).filter(|r| r.start <= self.at) {
                let whole = text[self.at..r.end].contains('\n');
                self.at = r.end;
                self.space = true;
                if whole {
                    return Read::Line(self.whole());
                }
                continue;
            }
            while strings.get(self.string).is_some_and(|r| r.end <= self.at) {
                self.string += 1;
            }
            if let Some(r) = strings.get(self.string).filter(|r| r.start <= self.at) {
                // Git may give a text's line ends as the system has them.
                let written = text[self.at..r.end].replace("\r\n", "\n");
                // One not closed on its line ends before the `\n`.
                self.put(written.strip_suffix('\r').unwrap_or(&written));
                self.at = r.end;
                return Read::Text;
            }
            if c == '\n' {
                self.at += 1;
                return Read::Line(self.whole());
            }
            if c.is_whitespace() || c == '\u{feff}' {
                self.at += c.len_utf8();
                self.space = true;
                continue;
            }
            self.put(c.encode_utf8(&mut [0; 4]));
            self.at += c.len_utf8();
            match c {
                '(' | '[' | '{' => self.open.push(c),
                ')' if self.open.last() == Some(&'(') => drop(self.open.pop()),
                ']' if self.open.last() == Some(&'[') => drop(self.open.pop()),
                '}' => {
                    if let Some(k) = self.open.iter().rposition(|o| *o == '{') {
                        self.open.truncate(k);
                    }
                }
                _ => {}
            }
            return Read::Char(c);
        }
    }

    /// End the present line; whether it had code.
    fn whole(&mut self) -> bool {
        self.space = false;
        let Some(indent) = self.indent.take() else {
            return false;
        };
        let mut line = std::mem::take(&mut self.line);
        self.backslash = line.ends_with('\\');
        if let Some(levels) = self.levels.as_mut().filter(|_| !self.goes_on) {
            while levels.last().is_some_and(|l| *l > indent) {
                levels.pop();
            }
            if levels.last() != Some(&indent) {
                levels.push(indent);
            }
            line.insert_str(0, &" ".repeat(levels.len() - 1));
        }
        self.out.push(line);
        true
    }

    fn text(mut self) -> String {
        self.levels = None;
        self.whole();
        self.out.join("\n")
    }

    /// The attribute or decorator that starts here, whole.
    fn attribute(mut self) -> String {
        loop {
            match self.next() {
                Read::End => break,
                Read::Line(true) if self.open.is_empty() => break,
                _ => {}
            }
        }
        self.text()
    }

    /// All code before `end`, where indentation may mean something.
    fn up_to(mut self, end: usize) -> String {
        self.levels = Some(Vec::new());
        while self.at < end && self.next() != Read::End {}
        self.whole();
        self.text()
    }

    /// The function that starts here with its attributes, up to its end.
    fn function(self) -> String {
        match self.doc.format.name() {
            "py" => self.by_indentation(),
            _ => self.by_brackets(),
        }
    }

    /// A function whose body is what is indented below its head. What it says of itself in a
    /// text right below the head is a comment.
    fn by_indentation(mut self) -> String {
        self.levels = Some(Vec::new());
        // The indentation of the head once it is whole, and the lines before the body.
        let mut head: Option<(usize, usize)> = None;
        // The line in `out` at which the present statement starts, and whether it is a text
        // and nothing else.
        let (mut start, mut only_text) = (0, true);
        loop {
            let begins = self.indent.is_none();
            let read = self.next();
            if begins
                && !self.goes_on
                && let (Some(indent), Some((edge, _))) = (self.indent, head)
                && indent <= edge
            {
                // The next piece of code is not this one's.
                self.indent = None;
                self.line.clear();
                break;
            }
            match read {
                Read::Char(_) => only_text = false,
                Read::Text | Read::Line(false) => {}
                Read::Line(true) if !self.open.is_empty() || self.backslash => {}
                Read::Line(true) => {
                    let first = self.out[start].trim_start();
                    match head {
                        None if first.starts_with('@') => {}
                        None if self.out.last().is_some_and(|l| l.ends_with(':')) => {
                            let levels = self.levels.as_ref().and_then(|l| l.last());
                            head = levels.map(|edge| (*edge, self.out.len()));
                        }
                        None => break,
                        Some((_, body)) if only_text && start == body => {
                            self.out.truncate(start);
                            // Another text below it is none of it.
                            head = head.map(|(edge, _)| (edge, usize::MAX));
                        }
                        Some(_) => {}
                    }
                    (start, only_text) = (self.out.len(), true);
                }
                Read::End => break,
            }
        }
        self.text()
    }

    /// A function whose body stands in braces, or a call that is given one.
    fn by_brackets(mut self) -> String {
        let script = matches!(self.doc.format.name(), "js" | "ts");
        let mut edge: Option<usize> = None;
        // Whether a value is given in place of a body: `fun opens() = check(1)`.
        let mut value = false;
        let mut last = ' ';
        loop {
            let inside = !self.open.is_empty();
            let read = self.next();
            let here = self.indent;
            match read {
                Read::Char(c) => {
                    edge = edge.or(here);
                    if self.open.is_empty() {
                        match c {
                            // Of a value it ends one block: `f { … }.also { … }`.
                            '}' if value && inside => {}
                            '}' | ';' => break,
                            ')' if script
                                && !(self.peek()).is_some_and(|c| "({[.`\"=:".contains(c)) =>
                            {
                                break;
                            }
                            '=' => value = true,
                            _ => {}
                        }
                    }
                    last = c;
                }
                Read::Text => last = '"',
                Read::Line(true) => {
                    // Brackets that do not pair, as in two branches of an `#ifdef`, end at the
                    // function's own brace.
                    let line = self.out.last().map_or("", String::as_str);
                    let ends = matches!(line, "}" | "};") && self.ended_at() == edge;
                    if ends && !(value && self.peek() == Some('.')) {
                        break;
                    }
                    if value
                        && self.open.is_empty()
                        && !"=.,+-*/&|?:<".contains(last)
                        && !self.peek().is_some_and(|c| ".?:{(=+-*/&|<>".contains(c))
                    {
                        break;
                    }
                }
                Read::Line(false) => {}
                Read::End => break,
            }
        }
        self.text()
    }

    /// The column at which the line read last starts.
    fn ended_at(&self) -> Option<usize> {
        let text = &self.doc.text[..self.at];
        let line = text.trim_end().rsplit('\n').next()?;
        let code = line.len() - line.trim_start().len();
        Some((line[..code].chars()).fold(0, |n, c| match c {
            '\t' => (n / 8 + 1) * 8,
            _ => n + 1,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "aaaaaaaa-0000-4000-8000-000000000002";

    /// The code of the items A and B of the file `name`, whose text is `text` with `@A` and `@B`
    /// each written as an item in a comment of that mark.
    fn codes(name: &str, text: &str) -> [Option<String>; 2] {
        let mut out = String::new();
        for line in text.split_inclusive('\n') {
            match line.trim_end().split_once('@') {
                Some((mark, n @ ("A" | "B"))) => {
                    let id = if n == "A" { A } else { B };
                    out.push_str(&format!(
                        "{mark}<tyr-item id=\"{id}\" type=\"test\">\n{mark}Says {n}.\n{mark}</tyr-item>\n"
                    ));
                }
                _ => out.push_str(line),
            }
        }
        let dir = Path::new("/proj");
        let yaml = "files:\n  - {name: vhdl, extensions: [.vhd], comments: {line: [\"--\"]}}\nitems:\n  - {name: test, test_function: true}\n";
        let model = Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap();
        let of = |text: &str| {
            let mut all = test_code(&model, &dir.join(name), text, &|_| true);
            [A, B].map(|id| all.remove(id))
        };
        let got = of(&out);
        assert_eq!(got, of(&out.replace('\n', "\r\n")), "{name}, CRLF:\n{out}");
        got
    }

    /// Each file with the code of its test A: the same in another form, and changed.
    const FILES: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a.rs",
            "// @A\n#[test]\nfn opens() {\n    let a = f(1, 2);\n\n    assert!(a);\n}\n",
            &[
                // Its comments, its indentation, its place, spaces.
                "mod t {\n    fn other() {}\n\n    // @A\n    // More.\n    #[test]\n    fn opens() { // here\n        // Say why.\n        let a = f(1, /* two */ 2);\n        assert!( a ); /* and\n        so on */\n    }\n    fn next() {}\n}\n",
                "// @A\n#[test]\nfn opens() {\n\tlet a = f(1,  2);\n\tassert!(a);\n}\n\n#[test]\nfn next() { assert!(b); }\n",
            ],
            &[
                "// @A\n#[test]\nfn opens() {\n}\n",
                "// @A\n#[test]\nfn opens() {\n    let a = f(1, 3);\n\n    assert!(a);\n}\n",
                "// @A\n#[test]\nfn opens() {\n    // let a = f(1, 2);\n\n    assert!(a);\n}\n",
                "// @A\n#[test]\n#[ignore]\nfn opens() {\n    let a = f(1, 2);\n\n    assert!(a);\n}\n",
                "#[ignore]\n// @A\n#[test]\nfn opens() {\n    let a = f(1, 2);\n\n    assert!(a);\n}\n",
            ],
        ),
        (
            "b.rs",
            "#[test]\nfn opens() {\n    // @A\n    let a = \"x  // y\";\n\n    if a { b(); }\n\n    c();\n}\nfn d() {}\n",
            &[
                "#[test]\nfn opens() {\n    // @A\n    let a = \"x  // y\";\n    if a { b(); }\n    c();\n}\n",
            ],
            &[
                "#[test]\nfn opens() {\n    // @A\n    let a = \"x // y\";\n\n    if a { b(); }\n\n    c();\n}\n",
                "#[test]\nfn opens() {\n    // @A\n    let a = \"x  // y\";\n\n    if a { b(); }\n\n    d();\n}\n",
            ],
        ),
        (
            "a.py",
            "# @A\n@mark(\n    1)\ndef test_a(x,\n           y):\n    \"\"\"Says it.\"\"\"\n    d = {}\n\n    if x:\n        f(d)\n    g(d)\n\nh()\n",
            &[
                "class T:\n    # @A\n    @mark(\n        1)\n    def test_a(x,\n        y):\n        \"\"\"Says it\n        otherwise.\"\"\"\n        d = {}  # none\n        # On x.\n        if x:\n            f(d)\n        g(d)\n    def test_b(): pass\n",
                "# @A\n@mark(\n    1)\ndef test_a(x,\n           y):\n  d = {}\n  if x:\n      f(d)\n  g(d)\n",
            ],
            &[
                // What is done only on a condition.
                "# @A\n@mark(\n    1)\ndef test_a(x,\n           y):\n    \"\"\"Says it.\"\"\"\n    d = {}\n\n    if x:\n        f(d)\n        g(d)\n\nh()\n",
                "# @A\n@mark(\n    1)\ndef test_a(x,\n           y):\n    \"\"\"Says it.\"\"\"\n    pass\n",
                "@skip\n# @A\n@mark(\n    1)\ndef test_a(x,\n           y):\n    \"\"\"Says it.\"\"\"\n    d = {}\n\n    if x:\n        f(d)\n    g(d)\n",
            ],
        ),
        (
            "a.cpp",
            "// @A\nTEST(Suite, Opens)\n{\n  int a[] = {1, 2};\n#ifdef X\n  if (a) {\n#else\n  if (b) {\n#endif\n    c();\n  }\n}\n\nint d() { return 1; }\n",
            &[
                "// @A\nTEST(Suite, Opens)\n{\n  int a[] = {1, 2};\n#ifdef X\n  if (a) {\n#else\n  if (b) {\n#endif\n    c(); // now\n  }\n}\n\nint d() { return 2; }\n",
            ],
            &[
                "// @A\nTEST(Suite, Opens)\n{\n  int a[] = {1, 2};\n#ifdef X\n  if (a) {\n#else\n  if (b) {\n#endif\n    d();\n  }\n}\n\nint d() { return 1; }\n",
            ],
        ),
        (
            "a.ts",
            "// @A\nit('opens', async ({ page }) => {\n  f({ a: 1 });\n\n  g();\n})\nh();\n",
            &[
                "describe('all', () => {\n  // @A\n  it('opens', async ({ page }) => {\n    f({ a: 1 });\n    g();\n  })\n  it('closes', () => {});\n});\n",
            ],
            &["// @A\nit('opens', async ({ page }) => {\n  f({ a: 1 });\n})\ng();\n"],
        ),
        (
            "b.ts",
            "// @A\ntest.each([[1], [2]])('opens %i', (n) => {\n  f(n);\n});\ng();\n",
            &["// @A\ntest.each([[1], [2]])('opens %i', (n) => {\n  f(n);\n});\nh();\n"],
            &["// @A\ntest.each([[1], [2]])('opens %i', (n) => {\n});\ng();\n"],
        ),
        (
            "a.kt",
            "// @A\n@Test\nfun opens() = check(1)\n\nfun other() = 1\n",
            &["// @A\n@Test\nfun opens() = check(1)\nfun other() = 2\n"],
            &["// @A\n@Test\nfun opens() = check(2)\n\nfun other() = 1\n"],
        ),
        // Blocks one after the other are all of the value.
        (
            "b.kt",
            "// @A\n@Test\nfun opens() = run { f(1) }.also { check(1) }\n\nfun other() = 1\n",
            &["// @A\n@Test\nfun opens() = run { f(1) }.also { check(1) }\nfun other() = 2\n"],
            &["// @A\n@Test\nfun opens() = run { f(1) }.also { check(2) }\n\nfun other() = 1\n"],
        ),
        (
            "c.kt",
            "class T {\n    // @A\n    @Test\n    fun opens() = run {\n        f(1)\n    }\n    .also { check(1) }\n}\nval a = 1\n",
            &[
                "class T {\n    // @A\n    @Test\n    fun opens() = run {\n        f(1)\n    }\n    .also { check(1) }\n\n    val b = 1\n}\n",
            ],
            &[
                "class T {\n    // @A\n    @Test\n    fun opens() = run {\n        f(1)\n    }\n    .also { check(2) }\n}\nval a = 1\n",
            ],
        ),
        // A quote that opens no text, whose line ends as Windows has it.
        (
            "c.js",
            "// @A\nit('opens', () => {\n  const q = /\"/;\n  f(q);\n});\ng();\n",
            &["// @A\nit('opens', () => {\n  const q = /\"/;\n  f(q);\n});\nh();\n"],
            &["// @A\nit('opens', () => {\n  const q = /\"/;\n  f(1);\n});\ng();\n"],
        ),
        // A language whose tests are not known.
        (
            "a.vhd",
            "-- @A\nassert a;\nassert b;\n\nassert c;\n",
            &["-- @A\n-- More.\n  assert a;\n  assert b;\n\n  assert d;\n"],
            &["-- @A\nassert a;\nassert c;\n\nassert c;\n"],
        ),
    ];

    /// <tyr-item id="90f3d7ff-7c55-4fd5-8a48-1e6e11c307a1" type="unittest">
    /// The code of a test is the same when only its comments, its indentation, its place in the
    /// file, its spaces, its line ends or the code around it changed, and another one when a
    /// line of it, an attribute above or below the comment, a text's spaces or, in Python, what
    /// is done on a condition changed: above a test and in its body, in each kind of language.
    /// <tyr-link type="verifies" target="ece980a0-5ada-4d14-ab0b-f40f3dd2d080"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_as_it_is_compared() {
        for (name, text, same, changed) in FILES {
            let [code, _] = codes(name, text);
            assert!(code.is_some(), "{name}\n{text}");
            for t in *same {
                assert_eq!(codes(name, t)[0], code, "{name}:\n{t}");
            }
            for t in *changed {
                let [now, _] = codes(name, t);
                assert!(now.is_some() && now != code, "{name}:\n{t}\n{now:?}");
            }
        }
    }

    /// <tyr-item id="e495e220-ac20-4455-8763-c161ef64c344" type="unittest">
    /// Of two tests in a file each has its own code; two items at one test have the same, and
    /// an item that stands at no test, or parted from it by a blank line, has none.
    /// <tyr-link type="verifies" target="ece980a0-5ada-4d14-ab0b-f40f3dd2d080"></tyr-link>
    /// </tyr-item>
    #[test]
    fn whose_code_it_is() {
        let [a, b] = codes(
            "a.rs",
            "// @A\n#[test]\nfn a() { x(); }\n// @B\n#[test]\nfn b() { y(); }\n",
        );
        assert_eq!(a.as_deref(), Some("#[test]\nfn a(){x();}"));
        assert_eq!(b.as_deref(), Some("#[test]\nfn b(){y();}"));
        let [a, b] = codes("a.rs", "// @A\n//\n// @B\n#[test]\nfn a() { x(); }\n");
        assert!(a.is_some() && a == b, "{a:?} {b:?}");
        for text in [
            "// @A\nstruct A {}\n",
            "// @A\n\n#[test]\nfn a() {}\n",
            "// @A\n",
        ] {
            assert_eq!(codes("a.rs", text)[0], None, "{text}");
        }
        assert_eq!(codes("a.md", "@A\n"), [None, None]);
    }

    /// <tyr-item id="5b929200-055d-4f86-abfa-164ec59d30f4" type="unittest">
    /// Reading the code of every test of a file takes steps that grow with the file, not with
    /// its square: also in a file of one language whose tests are not known.
    /// <tyr-link type="verifies" target="ece980a0-5ada-4d14-ab0b-f40f3dd2d080"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_grows_with_the_file() {
        for (name, one) in [
            ("a.rs", "// ITEM\n#[test]\nfn a() { let b = \"c\"; }\n"),
            ("a.rs", "#[test]\nfn a() {\n    // ITEM\n    b();\n}\n"),
            ("a.py", "# ITEM\ndef test_a():\n    b()\n"),
            ("a.ts", "// ITEM\nit('a', () => { b(); })\n"),
            ("a.vhd", "-- ITEM\nassert a;\n\n"),
        ] {
            let steps = |n: usize| {
                let text: String = (0..n)
                    .map(|k| {
                        let tag = format!(
                            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-{k:012}\" type=\"test\">T</tyr-item>"
                        );
                        one.replace("ITEM", &tag)
                    })
                    .collect();
                let dir = Path::new("/proj");
                let yaml = "files:\n  - {name: vhdl, extensions: [.vhd], comments: {line: [\"--\"]}}\nitems:\n  - {name: test, test_function: true}\n";
                let model = Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap();
                let (all, steps) = crate::growth::steps(|| {
                    test_code(&model, &dir.join(name), &text, &|_| true).len()
                });
                assert_eq!(all, n, "{name}");
                steps as f64
            };
            let (small, large) = (steps(40), steps(640));
            assert!(
                large / small < crate::growth::LIMIT,
                "{name}: {small}, {large}"
            );
        }
    }
}
