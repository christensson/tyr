//! Which items of a source file stand at no test function (`no-test-function`), for the item
//! types that shall (`test_function: true`). What reads as a test is told by the rule of the
//! places offered ([`super::source`]); here more is let through, since a warning about a test
//! that is there is worse than one missing: a place offered must be a test, one warned about
//! must be none.

use super::super::item::{
    Attribute, Codes, after_arguments, after_attributes, attributes_over, code_from, comment_line,
    line_at, line_starts,
};
use super::source::{first_in_body, test_on};
use super::*;

pub(super) mod off;

/// Where an item stands that shall stand at a test function and does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoTest {
    /// Above this code, named as `code_below` names it: `int main`.
    Above(String),
    /// Above a blank line, and a test below that: its name and line (1-based).
    Parted(String, usize),
    /// Above a blank line or the end of the file.
    Nothing,
    /// At a test in code that the compiler always leaves out: the directive, `#if 0`, and its
    /// line (1-based).
    Off(String, usize),
}

/// The languages whose test functions tyr knows, by the names of their formats. In any other
/// (a script, a data file, a language declared in the model) nothing is said.
pub(super) const LANGUAGES: [&str; 11] = [
    "rust", "c", "cpp", "py", "java", "kotlin", "csharp", "swift", "go", "js", "ts",
];

/// For each item of `raw` that `asked` asks about, in the source file `doc`, by its place in
/// `raw`: where it stands when that is at no test function. At one it stands above it or
/// first in its body.
pub(crate) fn no_test(
    doc: &TextLines,
    raw: &[RawItem],
    asked: impl Fn(usize) -> bool,
) -> Vec<(usize, NoTest)> {
    if !LANGUAGES.contains(&doc.format.name()) || !(0..raw.len()).any(&asked) {
        return Vec::new();
    }
    // The whole file is read for comments and strings only when an item needs it: most stand
    // right above a test that a line or two tell.
    let mut read: Option<Tests> = None;
    let mut out = Vec::new();
    // Mostly none, which the lines tell without the rest of the file.
    let off = off::regions(doc);
    // What the last item asked about stands above, and where that is: the items after it in
    // the same comment stand above the same.
    let mut last: Option<(usize, Option<NoTest>)> = None;
    for (n, it) in raw.iter().enumerate().filter(|(n, _)| asked(*n)) {
        let Some(close) = &it.close else { continue };
        let below = match last.take().filter(|(at, _)| close.end <= *at) {
            Some(known) => known,
            None => match plainly_above_a_test(doc, close.end) {
                Some(at) => {
                    // Every test that scans holds the short way to the whole rule.
                    #[cfg(test)]
                    {
                        let file = read.get_or_insert_with(|| Tests::of(doc));
                        let below = file.below(close, &off).1;
                        let is_off = matches!(below, Some(NoTest::Off(..)));
                        assert!(below.is_none() || is_off, "{}", &doc.text[close.end..]);
                    }
                    (at, None)
                }
                None => (read.get_or_insert_with(|| Tests::of(doc))).below(close, &off),
            },
        };
        let why = below.1.clone().filter(|_| {
            let file = read.get_or_insert_with(|| Tests::of(doc));
            !file.on_its_line(it.open.start) && !file.first_in_a_test(it.open.start)
        });
        // One at a test is off with it.
        let here = || off::at(&off, it.open.start).map(off::Region::said);
        out.extend(why.or_else(here).map(|why| (n, why)));
        last = Some(below);
    }
    out
}

/// Where the code starts that an item closed at `close` stands above, when it is a test that
/// its own line and the one below tell without the rest of the file: below line comments
/// alone, the plain form of a language's tests. `None` says nothing: [`Tests`] tells then.
fn plainly_above_a_test(doc: &TextLines, close: usize) -> Option<usize> {
    let language = doc.format.name();
    let mark = if language == "py" { "#" } else { "//" };
    // One that ends in a backslash goes on below it in C.
    let comment = |line: &str| line.starts_with(mark) && !line.ends_with('\\');
    let line = |ls: usize| (ls < doc.text.len()).then(|| line_at(doc.text, ls).trim());
    let own = doc.text[..close].rfind('\n').map_or(0, |p| p + 1);
    let mut ls = own;
    while comment(line(ls)?) {
        #[cfg(test)]
        crate::growth::step();
        ls = doc.line_end(ls) + 1;
    }
    if ls == own {
        return None;
    }
    let code = line(ls)?;
    // A test commented out as a whole (`/* … */`) is text of a comment, not code.
    let at = ls + line_at(doc.text, ls).find(code)?;
    if doc.scan.as_bytes().get(at) != Some(&b' ') {
        return None;
    }
    let starts = |line: &str, all: &[&str]| all.iter().any(|s| line.starts_with(s));
    let below = || line(doc.line_end(ls) + 1);
    let plain = match language {
        "rust" => code == "#[test]" && starts(below()?, &["fn "]),
        "py" => starts(code, &["def test_", "async def test_"]),
        "c" | "cpp" => starts(code, &["TEST(", "TEST_F(", "TEST_P("]),
        "java" => code == "@Test" && starts(below()?, &["void ", "public void "]),
        "kotlin" => code == "@Test" && starts(below()?, &["fun "]),
        "go" => starts(code, &["func Test"]),
        "js" | "ts" => starts(code, &["it(", "test("]),
        _ => false,
    };
    plain.then_some(ls)
}

pub(super) struct Tests<'a> {
    doc: &'a TextLines<'a>,
    starts: Vec<usize>,
    codes: Codes,
}

impl<'a> Tests<'a> {
    pub(super) fn of(doc: &'a TextLines<'a>) -> Tests<'a> {
        let starts = line_starts(doc.text);
        Tests {
            codes: Codes::of(doc, &starts),
            doc,
            starts,
        }
    }

    /// Where the code of the test starts that item `it` stands at, with its attributes: more
    /// than one place where some stand above the item's comment, the last with the test itself.
    /// `None` for an item at no test.
    pub(super) fn code_at(&self, it: &RawItem, off: &[off::Region]) -> Option<Vec<usize>> {
        let close = it.close.as_ref()?;
        let own = self.comment_start(it.open.start);
        let (first, why) = self.below(close, off);
        let (test, from) = if why.is_none() {
            let from = self.doc.line_end(self.comment_end(close)) + 1;
            (self.line_of(first), from)
        } else {
            let k = match self.on_its_line(it.open.start) {
                true => self.line_of(own),
                false => self.test_around(it.open.start)?,
            };
            (k, self.starts[k])
        };
        let above = from.min(own);
        let mut out: Vec<usize> = (self.attributes_above(test).into_iter())
            .map(|a| self.starts[a.first])
            .filter(|&at| at < above)
            .collect();
        out.reverse();
        out.push(from);
        Some(out)
    }

    fn next_line(&self, at: usize) -> usize {
        (self.doc.line_end(at) + 1).min(self.doc.text.len())
    }

    fn line_of(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at).saturating_sub(1)
    }

    /// Where the comment starts that holds `at`.
    fn comment_start(&self, at: usize) -> usize {
        self.doc.comment_at(at).map_or(at, |c| c.start)
    }

    /// What an item closed at `close` stands above, when that is no test, and where the look
    /// for it ended.
    fn below(&self, close: &Range<usize>, off: &[off::Region]) -> (usize, Option<NoTest>) {
        let find = |from| code_from(self.doc, &self.starts, &self.codes, from, close.end);
        let from = self.doc.line_end(self.comment_end(close)) + 1;
        let first = match find(from) {
            Ok(ls) => ls,
            Err(at) => return (at, Some(self.past_blank_lines(at, close.end))),
        };
        // Past `#ifdef X` and a macro of its own above the code.
        let mut ls = first;
        for _ in 0..20 {
            let k = self.line_of(ls);
            if self.is_test(k) {
                let Some(region) = off::at(off, ls) else {
                    return (first, None);
                };
                // Above the whole condition: the test of its `#else` counts.
                let other = region.goes_on && close.end <= region.start;
                match other.then(|| find(self.next_line(region.end))) {
                    Some(Ok(next)) if next > ls => {
                        ls = next;
                        continue;
                    }
                    _ => return (first, Some(region.said())),
                }
            }
            let directive = self.condition(k);
            // A directive goes on below a line that ends in a backslash.
            while directive && line_at(self.doc.text, ls).trim_end().ends_with('\\') {
                ls = (self.doc.line_end(ls) + 1).min(self.doc.text.len());
            }
            let mut below = (self.doc.line_end(ls) + 1).min(self.doc.text.len());
            while directive && below < self.doc.text.len() && self.blank(below) {
                below = self.doc.line_end(below) + 1;
            }
            let Ok(next) = find(below) else {
                break;
            };
            let macro_above = || {
                let of = self.codes.at(self.doc, &self.starts, self.line_of(next));
                of.is_ok_and(|d| d.maybe == Some(k))
            };
            if !directive && !macro_above() {
                break;
            }
            ls = next;
        }
        let name = self.codes.name(self.doc, &self.starts, self.line_of(first));
        (first, Some(NoTest::Above(name)))
    }

    /// A comment that a blank line at `at` ends stands above nothing; a test right below the
    /// blank lines, with no comment of its own, is named.
    fn past_blank_lines(&self, at: usize, above: usize) -> NoTest {
        let rest = &self.doc.text[at..];
        let code = at + (rest.len() - rest.trim_start().len());
        if code >= self.doc.text.len() {
            return NoTest::Nothing;
        }
        let k = self.line_of(code);
        if comment_line(self.doc.text, &self.doc.comments().0, self.starts[k]) {
            return NoTest::Nothing;
        }
        match code_from(self.doc, &self.starts, &self.codes, self.starts[k], above) {
            Ok(ls) if self.is_test(self.line_of(ls)) => {
                let k = self.line_of(ls);
                NoTest::Parted(self.codes.name(self.doc, &self.starts, k), k + 1)
            }
            _ => NoTest::Nothing,
        }
    }

    fn comment_end(&self, close: &Range<usize>) -> usize {
        (self.doc.comment_at(close.start)).map_or(close.end, |c| c.end.max(close.end))
    }

    /// Whether the item at `at` stands in a comment behind a test on the same line.
    fn on_its_line(&self, at: usize) -> bool {
        let at = self.comment_start(at);
        let k = self.line_of(at);
        !self.doc.text[self.starts[k]..at].trim().is_empty() && self.is_test(k)
    }

    /// Whether the item at `at` is first in the body of a test: a function's head is not
    /// looked for further above than any is long.
    fn first_in_a_test(&self, at: usize) -> bool {
        self.test_around(at).is_some()
    }

    /// The line of the test that the item at `at` is first in the body of.
    fn test_around(&self, at: usize) -> Option<usize> {
        let start = self.comment_start(at);
        let k = self.line_of(start);
        // `{ // …` below the head of a function in C stands at the edge too.
        if !line_at(self.doc.text, self.starts[k]).starts_with([' ', '\t', '{']) {
            return None;
        }
        (k.saturating_sub(200)..k)
            .rev()
            .filter(|&k| !comment_line(self.doc.text, &self.doc.comments().0, self.starts[k]))
            .take(40)
            .inspect(|_| {
                #[cfg(test)]
                crate::growth::step();
            })
            .find(|&k| self.is_test(k) && first_in_body(self.doc, &self.starts, k, at))
    }

    /// Whether line `k` is one that has the compiler leave code out or treat it otherwise,
    /// which a comment may stand above in place of the code itself: `#ifdef X`, `#pragma x`.
    fn condition(&self, k: usize) -> bool {
        let t = line_at(self.doc.text, self.starts[k]).trim_start();
        let Some(word) = t.strip_prefix('#').map(str::trim_start) else {
            return false;
        };
        matches!(self.doc.format.name(), "c" | "cpp" | "csharp" | "swift")
            && ["if", "pragma", "region", "nullable"]
                .iter()
                .any(|d| word.starts_with(d))
    }

    fn blank(&self, ls: usize) -> bool {
        line_at(self.doc.text, ls).trim().is_empty()
    }

    /// Whether the code on line `k` is a test, or may be one.
    fn is_test(&self, k: usize) -> bool {
        // A line of an attribute alone is no function.
        let attributes = &self.codes.attributes;
        let n = attributes.partition_point(|a| a.first <= k);
        if (n.checked_sub(1).map(|n| attributes[n]))
            .is_some_and(|a| k < a.last || (k == a.last && !a.code))
        {
            return false;
        }
        test_on(self.doc, &self.starts, &self.codes, k) || self.may_be_test(k)
    }

    /// Whether the code on line `k` may be a test by what [`test_on`] leaves out, since a new
    /// item had better not be put there: an attribute above a comment, an attribute or a macro
    /// of a framework of its own, a method called on what tests (`it.only(…)`), a name with
    /// the word `test` anywhere in it.
    fn may_be_test(&self, k: usize) -> bool {
        let code = match self.codes.at(self.doc, &self.starts, k) {
            Ok(d) if d.line == k => d.code,
            _ => line_at(self.doc.text, self.starts[k]).to_string(),
        };
        let whole = after_arguments(code.trim());
        let t = after_attributes(whole);
        if t.split(['(', '{', ':'])
            .next()
            .is_some_and(|head| head.split_whitespace().any(|w| w == "class" || w == "mod"))
        {
            return false;
        }
        test_attribute(&whole[..whole.len() - t.len()])
            || test_name(t, self.doc.format.name())
            || (self.attributes_above(k).iter())
                .any(|a| test_attribute(&self.doc.text[self.lines_of(a)]))
    }

    /// The text an attribute's lines have.
    fn lines_of(&self, a: &Attribute) -> Range<usize> {
        self.starts[a.first]..self.doc.line_end(self.starts[a.last])
    }

    /// The attributes above the code on line `k`, also those with comments between.
    fn attributes_above(&self, k: usize) -> Vec<Attribute> {
        let (text, attributes) = (self.doc.text, &self.codes.attributes);
        let mut out = Vec::new();
        let mut top = k;
        // No function has more above it; a file of attributes would take the square of its length.
        const FAR: usize = 200;
        while k - top < FAR {
            for a in attributes_over(attributes, top) {
                top = a.first;
                out.push(a);
            }
            let mut above = top;
            while let Some(k) = above.checked_sub(1)
                && comment_line(text, &self.doc.comments().0, self.starts[k])
            {
                #[cfg(test)]
                crate::growth::step();
                above = k;
            }
            let n = attributes.partition_point(|a| a.first < above);
            let over = n.checked_sub(1).map(|n| attributes[n]);
            match over.filter(|a| above < top && a.last + 1 == above && !a.code) {
                Some(a) => top = a.last,
                None => break,
            }
        }
        out
    }
}

/// Whether one of the attributes in `written` marks a test: `#[ignore] #[test]`,
/// `[Trait("a", "b"), SkippableFact]`, `@Property`. What an attribute is given does not:
/// `#[cfg(test)]`, `#[allow(clippy::latest)]`; but for `cfg_attr`, which adds attributes.
fn test_attribute(written: &str) -> bool {
    let adds = written.contains("cfg_attr(");
    let mut depth = 0;
    let names = written.replace(
        |c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => return depth > 0 && !adds,
            }
            false
        },
        "",
    );
    names.split(['[', '@', ',']).any(|a| {
        let name = a.trim().split(['(', ')', ']', ' ', '\n', '\r']).next();
        let name = name.unwrap_or_default();
        let last = name.rsplit([':', '.']).next().unwrap_or_default();
        words_of(last).any(|w| w.starts_with("test") || w.ends_with("test"))
            || last.ends_with("Fact")
            || last.ends_with("Theory")
            || [
                "bench",
                "quickcheck",
                "Benchmark",
                "Example",
                "Property",
                "Scenario",
            ]
            .contains(&last)
    })
}

/// `t` without the types a name is given, `it.each<{ a: string }>(` as `it.each(`,
/// `TestOpens[T any](` as `TestOpens(`; cut at one that goes on below the line.
fn without_types(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(at) = rest.find(['<', '[', '(']) {
        let open = rest[at..].chars().next();
        out.push_str(&rest[..at]);
        let named = out.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        if open == Some('(') || !named {
            out.push_str(&rest[at..]);
            return out;
        }
        let mut depth = 0;
        let mut before = ' ';
        let end = rest[at..].char_indices().find(|&(_, c)| {
            match c {
                '<' | '[' | '(' | '{' => depth += 1,
                // Not of `=>` and `->`.
                '>' if matches!(before, '=' | '-') => {}
                '>' | ']' | ')' | '}' => depth -= 1,
                _ => {}
            }
            before = c;
            depth == 0
        });
        match end {
            Some((end, _)) => rest = &rest[at + end + 1..],
            None => return out + "(",
        }
    }
    out + rest
}

/// Whether the code `t` calls, defines or makes something that is named as a test:
/// `it.each(…)`, `parse_test!(…)`, `SCENARIO("…")`, `static void null_test(void **state)`,
/// and in Go `func (s *Suite) TestX()`, `func BenchmarkX(…)`.
fn test_name(t: &str, language: &str) -> bool {
    let go = language == "go";
    // A method's receiver stands before its name.
    let t = match t.strip_prefix("func (") {
        Some(method) if go => method.split_once(')').map_or(t, |(_, rest)| rest),
        _ => t,
    };
    // `"opens"_test = [] {`
    if language == "cpp" && t.starts_with('"') && t.contains("\"_test") {
        return true;
    }
    let mut t = without_types(t);
    // `it`, its arguments or `.each` on the next line.
    if matches!(language, "js" | "ts") && !t.contains(['(', '{', '!', '`', '=', ';', ':']) {
        t.push('(');
    }
    let Some(end) = t.find(['(', '{', '!', '`']) else {
        return false;
    };
    let name = t[..end].trim_end();
    // Without arguments and without `!` it is a type or a block.
    if t[end..].starts_with('{') || name.contains('=') {
        return false;
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    const STATEMENTS: [&str; 11] = [
        "return", "assert", "if", "while", "else", "new", "for", "foreach", "match", "switch",
        "elif",
    ];
    if words.first().is_some_and(|w| STATEMENTS.contains(w)) {
        return false;
    }
    let Some(name) = words.last().map(|n| n.trim_start_matches(['*', '&'])) else {
        return false;
    };
    let calls = name.split('.').next().unwrap_or_default();
    // Ginkgo's, which may be prefixed: focused, pending.
    const GINKGO: [&str; 4] = ["It", "Specify", "DescribeTable", "Entry"];
    ["it", "fit", "xit", "specify"].contains(&calls)
        || (matches!(language, "js" | "ts") && calls == "bench")
        || ["SCENARIO", "SCENARIO_METHOD", "PROPERTY"].contains(&name)
        || (go
            && (["Benchmark", "Example", "Fuzz", "t.Run"]
                .iter()
                .any(|p| name.starts_with(p))
                || GINKGO.contains(&name.trim_start_matches(['F', 'P', 'X']))))
        || words_of(name).any(|w| {
            // Not `latest`.
            let own = [
                "unittest",
                "proptest",
                "gtest",
                "selftest",
                "xtest",
                "ftest",
                "quickcheck",
            ];
            w.starts_with("test") || own.contains(&w.as_str())
        })
}

/// The words of a name, in lower case: `opensTest`, `boils_test`, `BOOST_TEST`, `a::test`.
fn words_of(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split(|c: char| !c.is_alphanumeric()).flat_map(|part| {
        let mut words = vec![String::new()];
        let mut lower = false;
        for c in part.chars() {
            if c.is_uppercase() && lower {
                words.push(String::new());
            }
            lower = c.is_lowercase() || c.is_numeric();
            if let Some(w) = words.last_mut() {
                w.extend(c.to_lowercase());
            }
        }
        words
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::scan_text;

    fn model(dir: &Path) -> Model {
        let yaml = "files:\n  - {name: vhdl, extensions: [.vhd], comments: {line: [\"--\"]}}\nitems:\n  - {name: test, test_function: true}\n  - name: other\n";
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// `text` with each line `MARK @TYPE` written as an item of TYPE in comments of MARK.
    fn written(text: &str) -> String {
        let mut n = 0;
        let mut out = String::new();
        for line in text.split_inclusive('\n') {
            let Some((mark, ty)) = line.split_once('@').filter(|(m, ty)| {
                ["//", "///", "#", "--", "*", "/*"].contains(&m.trim().rsplit(' ').next().unwrap())
                    && ["test", "other", "obsolete"].contains(&ty.trim())
            }) else {
                out.push_str(line);
                continue;
            };
            n += 1;
            let (ty, more) = match ty.trim() {
                "obsolete" => ("test", " obsolete=\"true\""),
                ty => (ty, ""),
            };
            let id = format!("aaaaaaaa-0000-4000-8000-{n:012}");
            // Behind code, the lines below hold the comment alone.
            let next = match mark.rsplit_once("; ") {
                Some((_, mark)) => mark.to_string(),
                None => mark.replace("/*", " *"),
            };
            let end = if mark.contains("/*") { " */" } else { "" };
            out.push_str(&format!(
                "{mark}<tyr-item id=\"{id}\" type=\"{ty}\"{more}>\n{next}Says it.\n{next}</tyr-item>{end}\n"
            ));
        }
        out
    }

    /// For each item of the file `name` holding `text`: what [`no_test`] says of it, in short.
    pub(super) fn said(name: &str, text: &str) -> Vec<String> {
        let dir = Path::new("/proj");
        let model = model(dir);
        let text = written(text);
        let scan = scan_text(&model, &dir.join(name), name, &text).unwrap();
        (scan.items.iter())
            .map(|it| match it.no_test.as_deref() {
                None => "-".to_string(),
                Some(NoTest::Above(code)) => code.clone(),
                Some(NoTest::Parted(code, _)) => format!("blank, {code}"),
                Some(NoTest::Nothing) => "nothing".to_string(),
                Some(NoTest::Off(condition, line)) => format!("{condition} on {line}"),
            })
            .collect()
    }

    fn all(table: &[(&str, &str, &str)]) {
        for (name, text, want) in table {
            for (how, text) in [
                ("LF", text.to_string()),
                ("CRLF", text.replace('\n', "\r\n")),
            ] {
                let got = said(name, &text).join(" | ");
                assert_eq!(got, *want, "{name}, {how}:\n{}", written(&text));
            }
        }
    }

    /// <tyr-item id="4c0b8a52-0d3f-4b5e-9a76-2f1c7e0d9b11" type="unittest">
    /// An item above a test, or first in its body, is at it, in each language tyr knows tests of:
    /// with attributes, comments, conditions and other items between, an attribute above the
    /// comment, a framework of its own with the word test in it, and its comment behind the
    /// test on one line.
    /// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_that_is_there() {
        all(&[
            // Rust
            ("a.rs", "/// @test\n#[test]\nfn opens() {}\n", "-"),
            (
                "a.rs",
                "/// @test\n#[test]\n#[cfg(unix)]\n#[ignore]\nfn opens() {}\n",
                "-",
            ),
            ("a.rs", "#[test]\n/// @test\nfn opens() {}\n", "-"),
            (
                "a.rs",
                "#[test]\n// Why.\n#[ignore]\n/// @test\n#[cfg(unix)]\nfn opens() {}\n",
                "-",
            ),
            ("a.rs", "/// @test\n#[ignore] #[test]\nfn opens() {}\n", "-"),
            ("a.rs", "/// @test\n#[test] fn opens() {}\n", "-"),
            (
                "a.rs",
                "/// @test\n// Why it is so.\n#[test]\n// And more.\nfn opens() {}\n",
                "-",
            ),
            (
                "a.rs",
                "/// @test\n#[tokio::test(flavor = \"multi_thread\")]\nasync fn opens() {}\n",
                "-",
            ),
            (
                "a.rs",
                "/// @test\n#[test_case(1, 2; \"small\")]\n#[test_case(\n    3,\n    4\n)]\nfn opens(a: u8, b: u8) {}\n",
                "-",
            ),
            (
                "a.rs",
                "/// @test\n#[quickcheck]\nfn opens(a: u8) -> bool { true }\n",
                "-",
            ),
            ("a.rs", "/// @test\nparse_test!(opens, \"a\");\n", "-"),
            ("a.rs", "/// @test\nproptest! {\n}\n", "-"),
            (
                "a.rs",
                "mod tests {\n    /// @test\n    /// @test\n    #[test]\n    fn opens() {}\n}\n",
                "- | -",
            ),
            (
                "a.rs",
                "#[test]\nfn opens() {\n    // @test\n    assert!(true);\n}\n",
                "-",
            ),
            (
                "a.rs",
                "#[test]\nfn opens<T>(\n    a: T,\n) where\n    T: Copy,\n{\n    // @test\n    // @test\n    assert!(true);\n}\n",
                "- | -",
            ),
            // C and C++
            (
                "a.c",
                "/* @test\nstatic void\ntest_opens(void **state)\n{\n}\n",
                "-",
            ),
            (
                "a.c",
                "/* @test\nstatic void opens_test(void **state)\n{\n}\n",
                "-",
            ),
            (
                "a.c",
                "/* @test\n#ifdef HAS_VALVE\nvoid test_opens(void) {}\n#endif\n",
                "-",
            ),
            (
                "a.c",
                "/* @test\n#if defined(A) && \\\n    defined(B)\n/* Why. */\nvoid test_opens(void) {}\n#endif\n",
                "-",
            ),
            ("a.c", "/* @test\nSLOW_ONE\nvoid test_opens(void) {}\n", "-"),
            (
                "a.c",
                "void test_opens(void)\n{\n    /* @test\n    run();\n}\n",
                "-",
            ),
            ("a.cpp", "// @test\nTEST(Kettle, Opens) {}\n", "-"),
            (
                "a.cpp",
                "// @test\nTEST_P(\n    Kettle,\n    Opens)\n{\n}\n",
                "-",
            ),
            (
                "a.cpp",
                "// @test\nBOOST_AUTO_TEST_CASE(opens)\n{\n}\n",
                "-",
            ),
            (
                "a.cpp",
                "// @test\nSCENARIO(\"it opens\", \"[valve]\") {\n}\n",
                "-",
            ),
            (
                "a.cpp",
                "// @test\ntemplate <typename T>\nvoid testOpens() {}\n",
                "-",
            ),
            (
                "a.cpp",
                "TEST_CASE(\"it opens\") {\n  // @test\n  run();\n}\n",
                "-",
            ),
            // Python
            ("a.py", "# @test\ndef test_opens():\n    pass\n", "-"),
            (
                "a.py",
                "# @test\n@pytest.mark.parametrize(\n    \"a\",\n    [1, 2],\n)\nasync def test_opens(a):\n    pass\n",
                "-",
            ),
            (
                "a.py",
                "class TestValve:\n    # @test\n    def test_opens(self):\n        pass\n",
                "-",
            ),
            ("a.py", "def test_opens():\n    # @test\n    pass\n", "-"),
            (
                "a.py",
                "@slow\ndef test_opens(\n    a,\n    b,\n):\n    # @test\n    pass\n",
                "-",
            ),
            // Java, Kotlin, C#, Swift
            (
                "A.java",
                "class A {\n    /* @test\n    @Test\n    @DisplayName(\"it (opens)\")\n    void opens() {}\n}\n",
                "-",
            ),
            (
                "A.java",
                "class A {\n    @ParameterizedTest\n    /* @test\n    @ValueSource(ints = {1, 2})\n    void opens(int a) {}\n}\n",
                "-",
            ),
            (
                "A.java",
                "class A {\n    /* @test\n    @Test public void opens() {}\n}\n",
                "-",
            ),
            (
                "A.kt",
                "class A {\n    // @test\n    @Test\n    fun `it opens`() {}\n}\n",
                "-",
            ),
            (
                "A.cs",
                "class A {\n    // @test\n    [Trait(\"a\", \"b\"), SkippableFact]\n    public void Opens() {}\n}\n",
                "-",
            ),
            (
                "A.cs",
                "class A {\n    #region Valve\n    // @test\n    #if NET8_0\n    [TestMethod]\n    public async Task Opens() {}\n    #endif\n    #endregion\n}\n",
                "-",
            ),
            (
                "A.swift",
                "class A {\n    // @test\n    func testOpens() throws {}\n}\n",
                "-",
            ),
            (
                "A.java",
                "class A {\n    @Test\n    void opens()\n            throws IOException {\n        // @test\n        run();\n    }\n}\n",
                "-",
            ),
            (
                "a.rs",
                "#[test]\nfn opens()\n-> Result<(), Error> {\n    // @test\n    run()\n}\n",
                "-",
            ),
            // Go
            (
                "a_test.go",
                "// @test\nfunc TestOpens(t *testing.T) {\n}\n",
                "-",
            ),
            (
                "a_test.go",
                "// @test\nfunc (s *Suite) TestOpens() {\n}\n",
                "-",
            ),
            (
                "a_test.go",
                "// @test\nfunc BenchmarkOpens(b *testing.B) {\n}\n",
                "-",
            ),
            // JavaScript and TypeScript
            (
                "a.js",
                "describe('valve', () => {\n  // @test\n  it('opens', () => {\n  });\n});\n",
                "-",
            ),
            (
                "a.js",
                "// @test\nit('opens', () => expect(1).toBe(1));\n",
                "-",
            ),
            (
                "a.ts",
                "// @test\ntest.each([1, 2])('opens %i', (a) => {\n});\n",
                "-",
            ),
            (
                "a.ts",
                "// @test\nit.only(`opens`, async () => {\n});\n",
                "-",
            ),
            (
                "a.ts",
                "it('opens', async () => {\n  // @test\n  await run();\n});\n",
                "-",
            ),
            ("a.ts", "test('opens', run); // @test\n", "-"),
            // Named with types, on several lines, or in another framework's way.
            (
                "a.ts",
                "// @test\nit.each<{ a: string }>([\n])('x', () => {});\n",
                "-",
            ),
            (
                "a.ts",
                "// @test\nit.each<[a: string, b: number]>([\n])('x', () => {});\n",
                "-",
            ),
            (
                "a.ts",
                "// @test\ntest.each<{\n  a: string;\n}>([])('x', () => {});\n",
                "-",
            ),
            ("a.ts", "// @test\nit<Valve>('opens', () => {});\n", "-"),
            (
                "a.js",
                "// @test\nit.each`\n  a | b\n`('x', () => {});\n",
                "-",
            ),
            ("a.js", "// @test\nit\n  .each([1])('x', () => {});\n", "-"),
            ("a.js", "// @test\nxtest('opens', () => {});\n", "-"),
            ("a.js", "// @test\nbench('opens', () => {});\n", "-"),
            (
                "a_test.go",
                "// @test\nfunc TestOpens[T any](t *testing.T) {\n}\n",
                "-",
            ),
            (
                "a_test.go",
                "\t// @test\n\tIt(\"opens\", func() {\n\t})\n",
                "-",
            ),
            (
                "a_test.go",
                "\t// @test\n\tFDescribeTable(\"opens\",\n\t)\n",
                "-",
            ),
            ("a.rs", "/// @test\nquickcheck! {\n}\n", "-"),
            (
                "a.rs",
                "/// @test\n#[cfg_attr(unix, test)]\nfn opens() {}\n",
                "-",
            ),
            ("a.cpp", "// @test\n\"opens\"_test = [] {\n};\n", "-"),
            (
                "a.c",
                "/* @test\n#ifndef A\n\nvoid test_opens(void) {}\n#endif\n",
                "-",
            ),
            // First in a body whose head goes on.
            (
                "a.ts",
                "test('opens', async ({\n  page,\n}) => {\n  // @test\n  run();\n});\n",
                "-",
            ),
            (
                "a.ts",
                "test('opens', {\n  timeout: 5,\n}, () => {\n  // @test\n  run();\n});\n",
                "-",
            ),
            (
                "a.ts",
                "it.each([\n  {\n    a: 1,\n  },\n])('opens', () => {\n  // @test\n  run();\n});\n",
                "-",
            ),
            (
                "a.cpp",
                "TEST(Kettle, Opens)\n{ // @test\n  run();\n}\n",
                "-",
            ),
            (
                "A.kt",
                "class A {\n    @Test\n    fun opens() =\n        runTest {\n            // @test\n            run()\n        }\n}\n",
                "-",
            ),
            (
                "A.java",
                "class A {\n    @Test\n    void opens() throws A,\n            B {\n        // @test\n        run();\n    }\n}\n",
                "-",
            ),
            (
                "A.swift",
                "class A {\n    func testOpens()\n        async throws\n    {\n        // @test\n        run()\n    }\n}\n",
                "-",
            ),
            (
                "a.py",
                "def test_opens() -> Dict[\n    str, int\n]:\n    # @test\n    run()\n",
                "-",
            ),
        ]);
    }

    /// <tyr-item id="b7d5e0a3-4c1e-4f7a-8d29-6a0e3c5b7f22" type="unittest">
    /// An item above other code, above nothing, above a blank line, or in a body but not first is
    /// at no test, and the code is named. Said of its type alone: not of a type without the key,
    /// an obsolete item, a document, a script, a data file or a language of the model's.
    /// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_test_that_is_gone() {
        all(&[
            ("a.rs", "/// @test\nfn helper() {}\n", "fn helper"),
            (
                "a.rs",
                "/// @test\n#[cfg(test)]\nmod tests {\n}\n",
                "mod tests",
            ),
            (
                "a.rs",
                "/// @test\n#[cfg(all(test, unix))]\nfn helper() {}\n",
                "fn helper",
            ),
            (
                "a.rs",
                "/// @test\n#[derive(Debug)]\nstruct Latest(u8);\n",
                "struct Latest",
            ),
            ("a.rs", "#[test]\nfn opens() {}\n// @test\n", "nothing"),
            (
                "a.rs",
                "/// @test\n\n/// @test\n#[test]\nfn opens() {}\n",
                "nothing | -",
            ),
            (
                "a.rs",
                "/// @test\n\n#[test]\nfn opens() {}\n",
                "blank, fn opens",
            ),
            ("a.rs", "/// @test\n\nfn helper() {}\n", "nothing"),
            (
                "a.rs",
                "mod tests {\n    #[test]\n    fn opens() {}\n\n    /// @test\n}\n",
                "}",
            ),
            (
                "a.rs",
                "#[test]\nfn opens() {\n    let a = 1;\n    // @test\n    assert!(a == 1);\n}\n",
                "assert!",
            ),
            (
                "a.rs",
                "#[test]\nfn opens() {}\nfn helper() {\n    // @test\n    run();\n}\n",
                "run",
            ),
            (
                "a.rs",
                "/// @test\n/// @test\nfn helper() {}\n/// @test\n#[test]\nfn opens() {}\n",
                "fn helper | fn helper | -",
            ),
            ("a.c", "/* @test\nint main(void)\n{\n}\n", "int main"),
            (
                "a.c",
                "/* @test\n#include <stdio.h>\nvoid test_opens(void) {}\n",
                "#include <stdio.h>",
            ),
            (
                "a.c",
                "/* @test\n#ifdef HAS_VALVE\nint valve;\n#endif\n",
                "#ifdef HAS_VALVE",
            ),
            (
                "a.c",
                "/* @test\nstatic int test_count;\n",
                "static int test_count",
            ),
            (
                "a.py",
                "# @test\nclass TestValve:\n    def test_opens(self):\n        pass\n",
                "class TestValve",
            ),
            (
                "a.py",
                "# @test\n@pytest.fixture\ndef valve():\n    pass\n",
                "def valve",
            ),
            (
                "A.java",
                "class A {\n    /* @test\n    @BeforeEach\n    void open() {}\n}\n",
                "void open",
            ),
            (
                "a.js",
                "// @test\ndescribe('valve', () => {\n});\n",
                "describe",
            ),
            (
                "a.go",
                "// @test\nfunc open(t *testing.T) {\n}\n",
                "func open",
            ),
            (
                "a.rs",
                "/// @test\n#[cfg(any(unix, test))]\nfn helper() {}\n",
                "fn helper",
            ),
            (
                "a.rs",
                "/// @test\n#[allow(dead_code, clippy::latest)]\nfn helper() {}\n",
                "fn helper",
            ),
            (
                "A.cs",
                "class A {\n    // @test\n    [Obsolete(\"old, latest\")]\n    void Open() {}\n}\n",
                "void Open",
            ),
            (
                "a.js",
                "it('opens', () => db('a where b'));\n\n  // @test\n  run();\n",
                "run",
            ),
            (
                "a.js",
                "it('opens', () => {\n  run();\n});\n  // @test\n  close();\n",
                "close",
            ),
            // Not said.
            ("a.rs", "/// @other\nfn helper() {}\n", "-"),
            ("a.rs", "/// @obsolete\nfn helper() {}\n", "-"),
            ("a.sh", "# @test\nopen_valve() {\n}\n", "-"),
            ("a.yaml", "# @test\nvalve: open\n", "-"),
            ("a.vhd", "-- @test\nentity valve is\n", "-"),
        ]);
        let dir = Path::new("/proj");
        let tag = "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"test\">\n\nText.\n\n</tyr-item>\n";
        let scan = scan_text(&model(dir), &dir.join("a.md"), "a.md", tag).unwrap();
        assert!(scan.items.len() == 1 && scan.items[0].no_test.is_none());
    }

    /// <tyr-item id="e2f94b16-7a08-4d3c-b5e1-90c6d8a4f733" type="unittest">
    /// The look at a file grows with its length, not with its square: many items above tests,
    /// many in one comment, many above no test, many first in a body.
    /// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
    /// </tyr-item>
    #[test]
    fn grows_with_the_file() {
        let files: [fn(usize) -> String; 6] = [
            |n| "/// @test\n#[test]\nfn opens() { let a = \"b\"; }\n\n".repeat(n),
            |n| format!("{}#[test]\nfn opens() {{}}\n", "/// @test\n".repeat(n)),
            |n| format!("{}fn helper() {{}}\n", "/// @test\n".repeat(n)),
            |n| "    /// @test\n    fn helper() { let a = \"b\"; }\n".repeat(n),
            |n| "    /// @test\n    #[a(\"x\")]\n".repeat(n),
            |n| "#[test]\nfn opens() {\n    // @test\n    let a = \"b\";\n}\n".repeat(n),
        ];
        for (k, file) in files.iter().enumerate() {
            let work = |n: usize| {
                let text = written(&file(n));
                let model = model(Path::new("/proj"));
                crate::growth::steps(|| {
                    scan_text(&model, Path::new("/proj/a.rs"), "a.rs", &text).unwrap()
                })
                .1
            };
            let (small, large) = (work(40), work(640));
            assert!(small > 40, "file {k}: {small} steps");
            let ratio = large as f64 / small as f64;
            assert!(
                ratio < crate::growth::LIMIT,
                "file {k}: {small} and {large} steps"
            );
        }
    }
}
