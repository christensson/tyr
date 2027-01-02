//! The places of a source file an item can go to: next to the items there, above code that
//! holds none (a test function first of all), at the end. The same [`Outline`] as a
//! Markdown document's, a [`Chapter`] being the code its items stand above.

use super::super::item::{
    AsRead, Codes, after_arguments, after_attributes, attributes_over, code_below_tag,
    comment_line, line_at, line_starts,
};
use super::*;

/// The code that the items of a source file's [`Chapter`] stand above.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    /// As [`super::super::code_below`] names it: `fn too_hot`.
    pub name: String,
    /// The line it starts on, its attributes and decorators first (1-based).
    pub from: usize,
    /// Its own line: what `line` names.
    pub line: usize,
    /// That line as it reads, not indented, below the lines around it where others read so:
    /// what `create` takes as `expected`, equal for no other code of the file
    /// ([`super::super::item::AsRead::code`]).
    #[serde(default)]
    pub text: String,
    /// More than one piece of code offered reads so.
    pub twice: bool,
    /// It reads as a test.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// A test with no item above it, but one first in its body.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
}

impl Code {
    /// Its name, with what tells it from its equals: `fn too_hot (line 23)`.
    pub fn label(&self) -> String {
        match self.twice {
            true => format!("{} (line {})", self.name, self.line),
            false => self.name.clone(),
        }
    }
}

impl Outline {
    /// Above the next test without an item: the first below the item `below`, else, as
    /// without one, the first in the file; `None` when every test has its item.
    pub fn next_test(&self, below: Option<&str>) -> Option<At> {
        let c = below.and_then(|id| self.find(id)).map_or(0, |(c, _)| c);
        let (above, rest) = self.chapters.split_at(c);
        (rest.iter().chain(above)).find_map(|c| {
            let code = c.code.as_ref().filter(|_| c.parts.is_empty())?;
            (code.test && !code.inside).then_some(At::Line(code.line))
        })
    }

    /// The test that the item `id` stands above, and the ids and names of the other items there.
    pub fn others_at_test(&self, id: &str) -> Option<(&Code, Vec<(&str, &str)>)> {
        let (c, _) = self.find(id)?;
        let chapter = &self.chapters[c];
        let others = (chapter.parts.iter()).filter_map(|p| match p {
            Part::Item { id: i, name, .. } if i != id => Some((i.as_str(), name.as_str())),
            _ => None,
        });
        let code = chapter.code.as_ref().filter(|c| c.test)?;
        Some((code, others.collect()))
    }

    /// Whether the item `id` stands at a test: above it, or first in its body.
    pub fn at_test(&self, id: &str) -> bool {
        let Some((c, _)) = self.find(id) else {
            return false;
        };
        let code = |c: usize| self.chapters.get(c).and_then(|c| c.code.as_ref());
        code(c).is_some_and(|k| k.test) || c.checked_sub(1).and_then(code).is_some_and(|k| k.inside)
    }

    /// The code of `was` on `line`, where this outline of the same file has it: the one that
    /// reads the same ([`Code::text`]), else the one of its name, where that is the only one
    /// of it and says more than what is called (`it`). Which of several equal ones it became
    /// is never guessed.
    pub fn same_code(&self, was: &Outline, line: usize) -> Option<usize> {
        let text = |c: &Code| Some(c.text.clone()).filter(|t| !t.is_empty());
        // The name of a call leaves out what tells `it('opens')` from `it('closes')`.
        let named = |c: &Code| {
            let says = !c.twice && c.name.contains([' ', '(']);
            says.then(|| c.name.clone())
        };
        (self.same_by(was, line, text)).or_else(|| self.same_by(was, line, named))
    }

    fn same_by(
        &self,
        was: &Outline,
        line: usize,
        by: impl Fn(&Code) -> Option<String>,
    ) -> Option<usize> {
        let codes = |o: &Outline| -> Vec<(String, usize)> {
            let all = o.chapters.iter().filter_map(|c| c.code.as_ref());
            all.filter_map(|c| Some((by(c)?, c.line))).collect()
        };
        let (old, new) = (codes(was), codes(self));
        let name = &old.iter().find(|c| c.1 == line)?.0;
        let equal = |all: &[(String, usize)]| -> Vec<usize> {
            (all.iter().filter(|c| c.0 == *name)).map(|c| c.1).collect()
        };
        match (&equal(&old)[..], &equal(&new)[..]) {
            ([_], [now]) => Some(*now),
            _ => None,
        }
    }
}

/// Whether the code on line `t`, with the attributes `above` it, reads as a test: by an
/// attribute (`#[test]`, `@Test`, `[Fact]`), a macro or call (`TEST_F(…)`, `it(…)`) or the
/// name of a function (`def test_…`, `void Test…`).
fn is_test(t: &str, above: &[&str]) -> bool {
    let attribute = |a: &&str| {
        let a = a.trim().trim_start_matches(['#', '[', '@']);
        let a = a.split(['(', ']', ',', ' ']).next().unwrap_or_default();
        let last = a.rsplit([':', '.']).next().unwrap_or_default();
        last == "Fact" || last == "Theory" || last.to_lowercase().contains("test")
    };
    let whole = after_arguments(t.trim());
    let t = after_attributes(whole);
    let own = &whole[..whole.len() - t.len()];
    // `);` and `+ test_name(…)` go on with a line above.
    if !t.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | '<' | '[')) {
        return false;
    }
    let class = t.split_whitespace().any(|w| w == "class");
    if !class && (above.iter().any(attribute) || (!own.is_empty() && attribute(&own))) {
        return true;
    }
    let Some((head, _)) = t.split_once('(') else {
        return false;
    };
    // `test_name(…),` stands in a list.
    if t.ends_with(';') || t.ends_with("),") || head.contains('=') {
        return false;
    }
    let words: Vec<&str> = head.split_whitespace().collect();
    let called = |w: &str| w.contains("TEST") && !w.contains(char::is_lowercase);
    match words.as_slice() {
        [] => false,
        [one] => matches!(*one, "it" | "test") || called(one),
        [
            "return" | "await" | "assert" | "if" | "while" | "else" | "new" | "for" | "foreach"
            | "match" | "switch" | "elif" | "with",
            ..,
        ] => false,
        [.., name] => {
            let name = name.trim_start_matches(['*', '&']);
            name.starts_with("test") || name.starts_with("Test")
        }
    }
}

/// Whether the line `k` (0-based) of the source file `doc` is the code of a test
/// ([`is_test`]).
pub(super) fn test_on(doc: &TextLines, starts: &[usize], codes: &Codes, k: usize) -> bool {
    let (text, ls, attributes) = (doc.text, starts[k], &codes.attributes);
    // Cheap first: most lines are no test.
    if line_at(text, ls).trim().is_empty() {
        return false;
    }
    // One that has no code on its line, or an argument of one.
    let n = attributes.partition_point(|a| a.first <= k);
    if (n.checked_sub(1)).is_some_and(|n| k < attributes[n].last + usize::from(!attributes[n].code))
    {
        return false;
    }
    let above: Vec<&str> = (attributes_over(attributes, k).iter())
        .filter(|a| a.first < k)
        .map(|a| line_at(text, starts[a.first]))
        .collect();
    let (comments, strings) = doc.comments();
    // A line of a string, that starts with one, or that names something in one only, is no
    // function.
    let named_in_one = || {
        let bracket = line_at(text, ls).find('(').map(|p| ls + p);
        bracket.is_some_and(|b| {
            let next = strings.get(strings.partition_point(|r| r.end <= b));
            next.is_some_and(|r| r.contains(&b))
        })
    };
    // In C and C++ only the line of a declaration with its name, read with those above it.
    let own = (codes.names(starts, k))
        .then(|| codes.at(doc, starts, k).ok())
        .flatten()
        .filter(|d| d.line == k);
    own.is_some_and(|d| is_test(&d.code, &above))
        && !comment_line(text, comments, ls)
        && !comment_line(text, strings, ls)
        && !named_in_one()
}

/// Whether what starts at `at` (an item's tag) is first in the body of the function on line `k`
/// (0-based): stepped in below it, with nothing but the rest of its head and comments between.
pub(super) fn first_in_body(doc: &TextLines, starts: &[usize], k: usize, at: usize) -> bool {
    let (comments, strings) = doc.comments();
    let within = |all: &[Range<usize>], p: usize| {
        let n = all.partition_point(|r| r.end <= p);
        all.get(n).filter(|r| r.contains(&p)).cloned()
    };
    let at = within(comments, at).map_or(at, |r| r.start);
    let indent = |p: usize| {
        let ls = starts[starts.partition_point(|&s| s <= p) - 1];
        let line = line_at(doc.text, ls);
        line.len() - line.trim_start().len()
    };
    // `{ // …` below a head stands at its edge.
    let ls = starts[starts.partition_point(|&s| s <= at) - 1];
    if indent(at) <= indent(starts[k]) && doc.text[ls..at].trim() != "{" {
        return false;
    }
    let clauses = matches!(doc.format.name(), "rust" | "csharp" | "swift" | "kotlin");
    let mut head = true;
    // How many brackets are open, and how many braces.
    let (mut open, mut braces) = (0, 0);
    let mut clause = false;
    // The rest of the line from `p`, without a comment.
    let rest = |p: usize| {
        let line = line_at(doc.text, p);
        let n = comments.partition_point(|r| r.end <= p);
        let end = (comments.get(n)).map_or(line.len(), |r| r.start.saturating_sub(p));
        line[..end.min(line.len())].trim()
    };
    // How many braces are open of a value among the arguments: `{ timeout: 5 },`, `({ page }) =>`.
    let mut value = 0;
    let mut last = ' ';
    let mut p = starts[k];
    while let Some(c) = doc.text[p..at].chars().next() {
        if let Some(r) = within(comments, p).or_else(|| within(strings, p)) {
            p = r.end.min(at);
            continue;
        }
        p += c.len_utf8();
        let before = last;
        if !c.is_whitespace() {
            last = c;
        }
        if head && (value > 0 || open > 0 && matches!(before, '(' | '[' | ',' | ':')) {
            match c {
                '{' => value += 1,
                '}' => value -= 1,
                _ => {}
            }
            if value > 0 || c == '}' {
                continue;
            }
        }
        match c {
            '[' if head => open += 1,
            ']' if head => open -= 1,
            '(' => open += 1,
            ')' => {
                open -= 1;
                // `) where`
                clause |= clauses
                    && head
                    && open == 0
                    && rest(p).split_whitespace().any(|w| w == "where");
            }
            // A `where` below a function of Rust is of its head, as is what it gives or, in
            // Java, throws.
            '\n' if open <= 0 => {
                clause |= head
                    && (matches!(before, ',' | '=')
                        || (["where", "->", "throws", "async"].iter())
                            .any(|w| rest(p).starts_with(w)));
                head &= clause;
            }
            '{' => {
                braces += 1;
                // `it('boils', () => {`: the bracket around the body stays open.
                head &= !rest(p).is_empty();
            }
            '}' => {
                braces -= 1;
                // Past the body.
                if !head && braces <= 0 {
                    return false;
                }
            }
            // `#ifdef`, or an attribute of what follows.
            '#' if !head => p = at.min(p + line_at(doc.text, p).len()),
            c if !head && (c.is_alphanumeric() || c == '_') => return false,
            _ => {}
        }
    }
    // Only Python has a body without a brace.
    head || braces > 0 || doc.format.name() == "py"
}

/// The tests of the source file at `path` that have no item left once the items `gone` are
/// deleted: for each the place in `gone` of the first item above it, its name, and its line as
/// the file is now (1-based). None in Markdown.
pub fn tests_left(
    model: &Model,
    path: &Path,
    gone: &[Which],
) -> Result<Vec<(usize, String, usize)>> {
    if (model.file_type_for(path)).is_some_and(|ft| ft.is_markdown()) {
        return Ok(Vec::new());
    }
    let mut doc = Doc::load(model, path)?;
    let mut at = Vec::new();
    for w in gone {
        doc.nth = w.nth;
        at.push(doc.position(w.id)?);
    }
    let (lines, starts) = (doc.lines(), line_starts(&doc.text));
    let codes = Codes::of(&lines, &starts);
    let below: Vec<Option<usize>> = (doc.parsed.raw.iter())
        .map(|r| code_below_tag(&lines, &starts, &codes, r.close.as_ref()?))
        .collect();
    let mut out: Vec<(usize, String, usize)> = Vec::new();
    for (n, &i) in at.iter().enumerate() {
        let Some(ls) = below[i] else { continue };
        let k = starts.partition_point(|&s| s <= ls) - 1;
        let keeps_one = |(j, b): (usize, &Option<usize>)| *b == Some(ls) && !at.contains(&j);
        if out.iter().any(|(.., line)| *line == k + 1)
            || below.iter().enumerate().any(keeps_one)
            || !test_on(&lines, &starts, &codes, k)
        {
            continue;
        }
        out.push((n, codes.name(&lines, &starts, k), k + 1));
    }
    Ok(out)
}

/// The source file `doc` as places.
pub(super) fn outline_of(model: &Model, doc: &Doc) -> Outline {
    let text = &doc.text;
    let starts = line_starts(text);
    let comments = &doc.comments().0;
    let lines = doc.lines();
    let codes = Codes::of(&lines, &starts);
    let read = AsRead::of(doc, &starts);
    let line_no = |at: usize| starts.partition_point(|&s| s <= at);
    let code = |ls: usize| {
        let line = line_no(ls);
        Code {
            name: codes.name(&lines, &starts, line - 1),
            from: codes
                .at(&lines, &starts, line - 1)
                .map_or(line, |d| d.first + 1),
            line,
            text: read.code(line - 1),
            twice: false,
            test: test_on(&lines, &starts, &codes, line - 1),
            inside: false,
        }
    };
    // Where each piece of code or loose comment stands, with its items.
    let mut found: Vec<(usize, Chapter)> = Vec::new();
    let mut end = 0;
    for (raw, it) in doc.parsed.raw.iter().zip(&doc.parsed.items) {
        let Some(close) = &raw.close else { continue };
        let part = Part::Item {
            id: it.id.clone(),
            name: name_of(model, it),
            level: None,
        };
        let below = code_below_tag(&lines, &starts, &codes, close).map(code);
        // Of one comment, though no code follows it.
        let same = found.last().is_some_and(|(_, c)| match (&c.code, &below) {
            (Some(a), Some(b)) => a.line == b.line,
            (None, None) => {
                let first = line_no(end);
                (first..line_no(raw.open.start))
                    .all(|k| comment_line(text, comments, starts[k - 1]))
            }
            _ => false,
        });
        match found.last_mut().filter(|_| same) {
            Some((_, c)) => c.parts.push(part),
            None => found.push((
                raw.open.start,
                Chapter {
                    heading: None,
                    code: below,
                    parts: vec![part],
                },
            )),
        }
        end = close.end;
    }
    let taken: std::collections::HashSet<usize> = (found.iter())
        .filter_map(|(_, c)| c.code.as_ref().map(|c| c.line))
        .collect();
    for (k, &ls) in starts.iter().enumerate() {
        if !taken.contains(&(k + 1)) && test_on(&lines, &starts, &codes, k) {
            let c = Chapter {
                heading: None,
                code: Some(code(ls)),
                parts: Vec::new(),
            };
            found.push((ls, c));
        }
    }
    found.sort_by_key(|(at, _)| *at);
    for n in 1..found.len() {
        let (above, below) = found.split_at_mut(n);
        let ((_, c), (at, next)) = (&mut above[n - 1], &below[0]);
        if let Some(code) = c.code.as_mut().filter(|_| c.parts.is_empty()) {
            code.inside =
                !next.parts.is_empty() && first_in_body(&lines, &starts, code.line - 1, *at);
        }
    }
    let mut chapters: Vec<Chapter> = found.into_iter().map(|(_, c)| c).collect();
    let names: Vec<String> = (chapters.iter())
        .filter_map(|c| c.code.as_ref().map(|c| c.name.clone()))
        .collect();
    for c in chapters.iter_mut().filter_map(|c| c.code.as_mut()) {
        c.twice = names.iter().filter(|n| **n == c.name).count() > 1;
    }
    // What goes to the end stands above no code.
    chapters.push(Chapter {
        heading: None,
        code: None,
        parts: Vec::new(),
    });
    Outline {
        file: model.rel_path(&doc.path),
        source: true,
        chapters,
        start: None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::item::{attributes_of, code_name};
    use super::*;
    use crate::edit::moving::{MoveTo, move_item};

    const A: &str = "aaaaaaaa-0000-4000-8000-00000000000a";
    const B: &str = "bbbbbbbb-0000-4000-8000-00000000000b";
    const C: &str = "cccccccc-0000-4000-8000-00000000000c";

    fn model(dir: &Path) -> Model {
        let yaml = "items:\n  - name: test\n";
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    fn words(o: &Outline) -> Vec<String> {
        o.places_down().into_iter().map(|(_, p)| p.text).collect()
    }

    /// Three items as the comments of functions, with a function of each file that has none:
    /// A and B share a comment, C has a description of its code above it.
    fn files() -> Vec<(&'static str, String)> {
        let tag = |p: &str, id: &str, title: &str| {
            format!("{p}<tyr-item id=\"{id}\" type=\"test\">\n{p}{title}\n{p}</tyr-item>\n")
        };
        let rs = |p: &str| {
            format!(
                "//! Tests.\n\n{}{}\n{}#[test]\nfn first() {{}}\n\nmod inner {{\n    #[test]\n    #[ignore]\n    fn plain() {{}}\n\n    {p}Says what it does.\n    {}\n{}    #[test]\n    fn third() {{}}\n}}\n",
                tag(p, A, "One"),
                p.trim_end(),
                tag(p, B, "Two"),
                p.trim_end(),
                tag(&format!("    {p}"), C, "Three"),
            )
        };
        let cpp = format!(
            "#include <x>\n\n/**\n{} *\n{} */\nTEST(Kettle, First) {{}}\n\nTEST_F(Kettle, Plain) {{\n  test_helper(1);\n}}\n\n/**\n * Says what it does.\n *\n{} */\nvoid testThird() {{}}\n",
            tag(" * ", A, "One"),
            tag(" * ", B, "Two"),
            tag(" * ", C, "Three"),
        );
        let py = format!(
            "import x\n\n{}#\n{}def test_first():\n    pass\n\n@x.mark.parametrize(\n    1,\n)\ndef test_plain():\n    pass\n\n# Says what it does.\n#\n{}async def test_third():\n    pass\n",
            tag("# ", A, "One"),
            tag("# ", B, "Two"),
            tag("# ", C, "Three"),
        );
        vec![("a.rs", rs("/// ")), ("a.cpp", cpp), ("a.py", py)]
    }

    /// <tyr-item id="0a2fc5ae-8368-4cbf-ace5-ec9246c5417c" type="unittest">
    /// A source file as places, in Rust, C++ and Python: after each item, above each test
    /// function without one and at the end, by the code's name and with its line where two read the same; a helper that is called, a test module and a
    /// class are none.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_source_files_places() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        for (file, text) in files() {
            let path = m.root.join(file);
            std::fs::write(&path, &text).unwrap();
            let o = outline(&m, &path).unwrap();
            let plain = match file {
                "a.rs" => "above fn plain",
                "a.cpp" => "above TEST_F(Kettle, Plain)",
                _ => "above def test_plain",
            };
            let mut want = vec![
                "after aaaaaaaa".to_string(),
                "after bbbbbbbb".to_string(),
                plain.to_string(),
                "after cccccccc".to_string(),
                format!("at the end of {file}"),
            ];
            assert_eq!(words(&o), want, "{file}");
            // Without its item, the code is a place by its name.
            let rest = words(&o.without(&[C.to_string()]));
            want[3] = match file {
                "a.rs" => "above fn third",
                "a.cpp" => "above void testThird",
                _ => "above async def test_third",
            }
            .to_string();
            assert_eq!(rest, want, "{file}");
        }
        let path = m.root.join("b.rs");
        let text = "#[cfg(test)]\nmod tests {\n    #[tokio::test]\n    async fn a() {}\n    fn test_it() {\n        test_b();\n    }\n}\nmod more {\n    fn test_it() {}\n}\n";
        std::fs::write(&path, text).unwrap();
        assert_eq!(
            words(&outline(&m, &path).unwrap()),
            [
                "above async fn a",
                "above fn test_it (line 5)",
                "above fn test_it (line 10)",
                "at the end of b.rs"
            ]
        );
        assert!(is_test("class Lamp {", &["@Test"]).eq(&false));
        assert!(is_test("it('boils', () => {", &[]) && is_test("public void Boils()", &["[Fact]"]));
    }

    /// <tyr-item id="227b7caa-ec20-4e45-9002-711c185dec5a" type="unittest">
    /// An item moved from any place of a source file to any other and back leaves every byte
    /// of a file laid out as tyr does as it was: no empty comment line, comment or blank line stays behind, in line and block
    /// comments, above attributes, indented, with LF and with CRLF.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn there_and_back_in_a_source_file() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let mut moves = 0;
        for (file, text) in files() {
            let path = m.root.join(file);
            for text in [text.clone(), text.replace('\n', "\r\n")] {
                let read = || std::fs::read_to_string(&path).unwrap();
                let go = |id: &str, at: &At| {
                    let to = match at {
                        At::After(a) => MoveTo::After(a.clone()),
                        At::Line(l) => MoveTo::Line(*l),
                        _ => MoveTo::End,
                    };
                    move_item(&m, &path, id, &path, &to).unwrap();
                };
                // B stands after A, C alone.
                for id in [B, C] {
                    std::fs::write(&path, &text).unwrap();
                    let was = outline(&m, &path).unwrap();
                    let rest = was.without(&[id.to_string()]);
                    let here = |at: &At| was.stand_at(&[id.to_string()], at);
                    let all = rest.places_down();
                    let own = all.iter().find(|(at, _)| here(at)).unwrap().0.clone();
                    for (at, _) in all.iter().filter(|(at, _)| !here(at)) {
                        // The line as the user sees it, with the item still in the file.
                        std::fs::write(&path, &text).unwrap();
                        go(id, at);
                        let mid = outline(&m, &path).unwrap();
                        assert!(mid.find(id).is_some() && !here(&At::End));
                        if text.contains('\r') {
                            assert_eq!(
                                read().matches('\n').count(),
                                read().matches("\r\n").count()
                            );
                        }
                        let back = match &own {
                            At::Line(l) => {
                                let name = &rest.chapters[rest.index(&own).unwrap().0].code;
                                let name = name.as_ref().unwrap().name.clone();
                                assert_eq!(name, code_name(text.lines().nth(l - 1).unwrap()));
                                let l = read().lines().position(|l| code_name(l) == name);
                                At::Line(l.unwrap() + 1)
                            }
                            own => own.clone(),
                        };
                        go(id, &back);
                        assert_eq!(read(), text, "{file}: {id} to {at:?} and back");
                        moves += 1;
                    }
                }
            }
        }
        assert_eq!(moves, 3 * 2 * (3 + 4));
    }

    /// <tyr-item id="82a08003-597e-4e8e-90a5-19a87ee6ef5b" type="unittest">
    /// An item moved away leaves the others with the code they are about: the blank line that
    /// keeps a loose item from the function below stays, in line and block comments, and an
    /// item put after the one above a function takes it from none, though it gets a comment
    /// of its own.
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_others_stay_with_their_code() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let about = |path: &Path, id: &str| crate::edit::code_below(&m, path, id).unwrap();
        // All but C at the end, which is written as tyr lays it out.
        let back = |path: &Path, text: &str| {
            let rest = &text[..text.rfind("<tyr-item").unwrap() - 4];
            std::fs::read_to_string(path).unwrap().starts_with(rest)
        };
        for (open, close) in [("// ", ""), ("/** ", " */")] {
            let path = m.root.join("a.rs");
            let tag = |id: &str| {
                format!("{open}<tyr-item id=\"{id}\" type=\"test\">One</tyr-item>{close}\n")
            };
            let code = "#[test]\nfn b() {}\n\nfn c() {}\n";
            let text = format!("{}\n{}{code}", tag(A), tag(B));
            for to in [MoveTo::Line(7), MoveTo::After(A.into()), MoveTo::End] {
                std::fs::write(&path, &text).unwrap();
                move_item(&m, &path, B, &path, &to).unwrap();
                assert_eq!(about(&path, A), None, "{to:?}");
            }
            // And of one that comes and goes.
            let text = format!("{}\n{code}\n{}", tag(A), tag(C));
            std::fs::write(&path, &text).unwrap();
            for to in [MoveTo::Line(4), MoveTo::End] {
                move_item(&m, &path, C, &path, &to).unwrap();
                assert_eq!(about(&path, A), None, "{to:?}");
            }
            assert!(back(&path, &text));

            let text = format!("{}{code}\n{}", tag(A), tag(C));
            std::fs::write(&path, &text).unwrap();
            move_item(&m, &path, C, &path, &MoveTo::After(A.into())).unwrap();
            for id in [A, C] {
                assert_eq!(about(&path, id).as_deref(), Some("fn b"), "{open}");
            }
            move_item(&m, &path, C, &path, &MoveTo::End).unwrap();
            assert!(back(&path, &text));
        }
    }

    /// <tyr-item id="3e6648f5-e103-4cec-8e38-265a69e5a63e" type="unittest">
    /// A test with its attribute on its own line is a place by its name, and an item goes
    /// above that one, not above those before it; so does one above a C++ template.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn attributes_on_the_line_of_the_code() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let cases = [
            (
                "a.rs",
                "//",
                "#[test] fn a() {}\n#[test] fn b() {}\n#[test]\nfn c() {}\n",
                vec![(1, "fn a"), (2, "fn b"), (4, "fn c")],
            ),
            (
                "A.java",
                "//",
                "@Test void a() {}\n@Test(timeout = 1) void b() {}\n@A(x = \")\") // why\n@Test\nvoid c() {}\n",
                vec![(1, "void a"), (2, "void b"), (5, "void c")],
            ),
            (
                "a.cpp",
                "//",
                "int x;\ntemplate <typename T>\nvoid test_a(T t) {}\n",
                vec![(3, "void test_a")],
            ),
        ];
        for (file, c, code, want) in cases {
            let path = m.root.join(file);
            let item = format!("\n{c} <tyr-item id=\"{A}\" type=\"test\">One</tyr-item>\n");
            let text = format!("{code}{item}");
            std::fs::write(&path, &text).unwrap();
            let o = outline(&m, &path).unwrap();
            let codes = o.chapters.iter().filter_map(|c| c.code.as_ref());
            let codes: Vec<_> = codes.map(|c| (c.line, c.name.as_str())).collect();
            assert_eq!(codes, want, "{file}");
            for (line, name) in want {
                std::fs::write(&path, &text).unwrap();
                move_item(&m, &path, A, &path, &MoveTo::Line(line)).unwrap();
                let below = crate::edit::code_below(&m, &path, A).unwrap();
                assert_eq!(below.as_deref(), Some(name), "{file}");
            }
        }
        for line in [
            "#[a(b[0])]",
            "@x.mark(",
            "@a.b[0](1)",
            "[Fact]",
            "#[a] #[b] // c",
        ] {
            assert!(attribute_line(line), "{line}");
        }
    }

    /// <tyr-item id="a385b7bd-b51d-4eb9-aaef-a57ddb89b71f" type="unittest">
    /// The places of a C file whose macro's call takes 16 times as many lines take less than
    /// 64 times the counted steps (quadratic: 256 times).
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_grow_with_a_long_call() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let steps = |n: usize| {
            let path = m.root.join("a.c");
            std::fs::write(&path, format!("DATA(1,\n{})\n", "  0,\n".repeat(n))).unwrap();
            crate::growth::steps(|| outline(&m, &path).unwrap()).1
        };
        let (few, many) = (steps(200), steps(3200));
        assert!(few >= 200 && many < 64 * few, "{few}, {many}");
    }

    /// <tyr-item id="4debeb13-cea5-48c1-993b-a1e6484144c9" type="unittest">
    /// In C and C++ a test is offered by its name wherever its declaration breaks its lines, once,
    /// with its type and its first line; a prototype, a call and an argument's line are none.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tests_of_several_lines() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let code = concat!(
            "static void\ntest_a(int a,\n       int b);\n\nstatic void\ntest_a(int a,\n",
            "       int b)\n{\n  test_a(1,\n    2);\n}\n\nTEST(Kettle,\n     Boils)\n{\n}\n\n",
            "__attribute__((unused)) static int\n#ifdef WIDE\ntest_b(long a)\n#else\n",
            "test_c(int a)\n#endif\n{\n}\n",
        );
        for file in ["a.c", "a.cpp"] {
            let path = m.root.join(file);
            std::fs::write(&path, code).unwrap();
            let o = outline(&m, &path).unwrap();
            let codes = o.chapters.iter().filter_map(|c| c.code.as_ref());
            let codes: Vec<_> = codes.map(|c| (c.from, c.line, c.name.as_str())).collect();
            let want = vec![
                (5, 6, "static void test_a"),
                (13, 13, "TEST(Kettle, Boils)"),
                (18, 20, "static int test_b"),
            ];
            assert_eq!(codes, want, "{file}");
        }
    }

    /// <tyr-item id="0a51545d-776e-46ef-80d8-78e58daad9a7" type="unittest">
    /// A place above code is found again by the line as it was read, which a source file's
    /// places give, also where the names of several are equal (`it("opens")`), and by its
    /// name, the only one of it, once the line reads otherwise; not by what is called alone
    /// (`it`, `test`).
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_is_found_again_by_its_line() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = d.path().join("a.js");
        let outline = |lines: &str| {
            std::fs::write(&path, lines).unwrap();
            crate::edit::places::outline(&m, &path).unwrap()
        };
        let was = outline("  it('opens', () => {\n  });\nit('closes', () => {\n});\n");
        let codes = was.chapters.iter().filter_map(|c| c.code.as_ref());
        let texts: Vec<&str> = codes.map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["it('opens', () => {", "it('closes', () => {"]);
        let swapped = outline("it('closes', () => {\n});\n\nit('opens', () => {\n});\n");
        assert_eq!(swapped.same_code(&was, 1), Some(4));
        assert_eq!(swapped.same_code(&was, 3), Some(1));
        // Gone, and another of its name: neither is it.
        let other = outline("it('closes', () => {\n});\nit('locks', () => {\n});\n");
        assert_eq!(other.same_code(&was, 1), None);
        let was = outline("test('opens', () => {\n});\nit('closes', () => {\n});\n");
        let changed = outline("\ntest('opens late', () => {\n});\nit('closes', () => {\n});\n");
        assert_eq!(changed.same_code(&was, 1), None);
    }

    /// <tyr-item id="2fe65e62-371e-4e1f-a98c-25c6244ef149" type="unittest">
    /// Functions whose lines read the same are told apart by the lines around them, and are
    /// found again so when they change places; one more that reads so, or one less, is asked
    /// about, and so are those that nothing tells apart once the file changes. A write given
    /// the code as read refuses them too, on whichever line it is given. A changed signature
    /// leaves a function the one of its name.
    /// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn equal_functions_are_not_confused() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = m.root.join("a.py");
        let outline = |text: &str| {
            std::fs::write(&path, text).unwrap();
            outline(&m, &path).unwrap()
        };
        let class = |n: &str| format!("class Test{n}:\n    def test_o(self):\n        pass\n\n");
        let (a, b, c) = (class("A"), class("B"), class("C"));
        let was = outline(&format!("{a}{b}"));
        let code = was.code_at(&At::Line(6)).unwrap().to_string();
        assert_eq!(code, "class TestB:\ndef test_o(self):");
        let holds = |line: usize, code: &str| {
            crate::edit::check_code_line(&m, &path, line, Some(code)).is_ok()
        };
        assert!(holds(6, &code) && !holds(2, &code) && !holds(6, "def test_o(self):"));
        for (now, line) in [
            (format!("{b}{a}"), Some(2)),
            (format!("{c}{a}{b}"), Some(10)),
            (format!("{a}{c}"), None),
            (format!("{a}{b}{b}"), None),
        ] {
            let o = outline(&now);
            assert_eq!(o.same_code(&was, 6), line, "{now}");
            for l in 1..=now.lines().count() {
                assert_eq!(holds(l, &code), Some(l) == line, "{l}: {now}");
            }
        }
        // Alone when it was read, and one more that reads so now.
        let was = outline(&b);
        let code = was.code_at(&At::Line(2)).unwrap().to_string();
        assert_eq!(code, "def test_o(self):");
        assert_eq!(outline(&format!("{a}{b}")).same_code(&was, 2), None);
        assert!(!holds(2, &code) && !holds(6, &code));
        // Nothing tells them apart: only while the file is as it was read.
        let twice = "def test_o():\n    pass\n\n";
        let was = outline(&twice.repeat(2));
        let code = was.code_at(&At::Line(4)).unwrap().to_string();
        assert!(holds(4, &code));
        assert_eq!(
            outline(&format!("\n{}", twice.repeat(2))).same_code(&was, 4),
            None
        );
        assert!(!holds(4, &code) && !holds(5, &code));
        let was = outline("def test_a():\n    pass\n");
        let now = outline("import x\n\ndef test_a(x):\n    pass\n");
        assert_eq!(now.same_code(&was, 1), Some(3));
    }

    /// <tyr-item id="0f1dc8a7-9e2c-44a7-8a28-c095fc43e66a" type="unittest">
    /// The next test without an item is found below an item, else from the top: past tests with an
    /// item above them or first in their body (after a comment, arguments of several lines or a
    /// brace on its own line), and past code that is no test. An item further down in a body, or
    /// in the function after a test of one line, leaves the test without one.
    /// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_next_test_without_an_item() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let tag = |mark: &str, id: &str| {
            format!("{mark} <tyr-item id=\"{id}\" type=\"test\">One</tyr-item>\n")
        };
        let (a, b, c) = (tag("//", A), tag("//", B), tag("//", C));
        let (pa, pb) = (tag("#", A), tag("#", B));
        // The file, its text, the item asked from, whether it stands at a test, and the line.
        let cases = [
            // Below it, else the first in the file, else none.
            ("a.rs", format!("#[test]\nfn a() {{}}\n\n{a}#[test]\nfn b() {{}}\n\n#[test]\nfn c() {{}}\n"), Some(A), true, Some(9)),
            ("a.rs", format!("#[test]\nfn a() {{}}\n\n{a}#[test]\nfn b() {{}}\n"), Some(A), true, Some(2)),
            ("a.rs", format!("#[test]\nfn a() {{}}\n\n{a}#[test]\nfn b() {{}}\n"), None, false, Some(2)),
            ("a.rs", format!("{a}#[test]\nfn b() {{}}\n"), Some(A), true, None),
            // Past one that has an item, and past what is no test.
            ("a.cpp", format!("{a}TEST(K, A) {{}}\n\n{b}TEST(K, B) {{}}\n\nvoid help() {{}}\n\nTEST(K, C) {{}}\n"), Some(A), true, Some(9)),
            ("a.cpp", format!("{a}struct K {{}};\n\nTEST(K, C) {{}}\n"), Some(A), false, Some(4)),
            // First in its body.
            ("a.py", format!("def test_a():\n    {pa}    assert 1\n\ndef test_b():\n    pass\n"), Some(A), true, Some(5)),
            ("a.py", format!("def test_a(\n    x,\n) -> None:\n    # Why (1).\n    {pa}\n    assert 1\n"), Some(A), true, None),
            ("a.cpp", format!("TEST(K, A)\n{{\n  {a}  f();\n}}\n"), Some(A), true, None),
            ("a.cpp", "TEST(K, A) {\n  /**\n   * <tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000a\" type=\"test\">One</tyr-item>\n   */\n  f();\n}\n".to_string(), Some(A), true, None),
            ("a.js", format!("it('a', () => {{\n  {a}  f();\n}});\n"), Some(A), true, None),
            // Not first in it, or not in it.
            ("a.js", format!("it('a', () => {{\n  f();\n  {a}  g();\n}});\n"), Some(A), false, Some(1)),
            ("a.py", format!("def test_a():\n    x = 1\n    {pa}    assert x\n"), Some(A), false, Some(1)),
            ("a.cpp", format!("TEST(K, A) {{}}\n/**\n * {}*/\nstruct X {{}};\n", tag("", A).trim_start()), Some(A), false, Some(1)),
            ("a.rs", format!("#[test]\nfn a() {{}}\n\nmod x {{\n    {a}    fn h() {{}}\n}}\n"), Some(A), false, Some(2)),
            // A comment behind the brace; past the body; a head of several lines; what
            // stands before the item without being code.
            ("a.js", format!("it('a', () => {{ // Slow.\n  f();\n  {a}  g();\n}});\n"), Some(A), false, Some(1)),
            ("a.js", format!("it('a', () => {{ // Slow.\n  {a}  g();\n}});\n"), Some(A), true, None),
            ("a.cpp", format!("TEST(K, A) {{\n}}\n  {a}  struct X {{}};\n"), Some(A), false, Some(1)),
            ("a.rs", format!("#[test]\nfn a<T>()\nwhere\n    T: X,\n{{\n    {a}    f();\n}}\n"), Some(A), true, None),
            ("a.cpp", format!("TEST(K, A) {{\n#ifdef X\n  {a}  f();\n#endif\n}}\n"), Some(A), true, None),
            // Two in one body, and one gone.
            ("a.py", format!("def test_a():\n    {pa}    {pb}    assert 1\n\ndef test_b():\n    pass\n"), Some(B), true, Some(6)),
            ("a.rs", format!("{c}#[test]\nfn a() {{}}\n\n#[test]\nfn b() {{}}\n"), Some(A), false, Some(6)),
        ];
        for (file, text, from, at_test, want) in cases {
            let path = m.root.join(file);
            std::fs::write(&path, &text).unwrap();
            let o = outline(&m, &path).unwrap();
            assert_eq!(o.next_test(from), want.map(At::Line), "{text}");
            assert_eq!(from.is_some_and(|id| o.at_test(id)), at_test, "{text}");
        }
    }

    /// <tyr-item id="5c2eb5ad-c2cf-490b-b915-3275520be96b" type="unittest">
    /// An attribute or a decorator is one with its arguments, however many lines they take,
    /// with brackets, blank lines and comments in them: the code below it is what an item
    /// above stands over, an argument's line is taken for that code, and no line in a
    /// function's body is offered as a test, such as one after a `);`.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_attribute_is_one_with_its_arguments() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let many: String = (0..60).map(|n| format!("    ({n}, ')'),\n")).collect();
        let py = format!(
            "@pytest.mark.parametrize(\n    \"test_a\",\n    # don't (\n\n    [\n{many}    ],\n)\n@b\ndef test_c():\n    x(\n        1,\n    )\n    test_d(\n        1)\n"
        );
        let below = py.lines().position(|l| l == "def test_c():").unwrap() + 1;
        let rs = concat!(
            "#[test]\nfn a() {\n    f(\n        1,\n    );\n    assert_eq!(\n        [\n",
            "            1,\n        ],\n        b\n    );\n    let e = 1;\n    g(\n",
            "        \"it(\\'a\\')\",\n    );\n}\n",
            "#[cfg(\n    unix\n)]\n#[test]\nfn b<'a>() {}\n"
        );
        let cs =
            "[InlineData(1,\n  2)]\n[Theory]\nvoid Boils() {}\nint[] a =\n[\n  1\n];\nint b;\n";
        let cpp = "template <typename T,\n          int N>\nvoid test_a(T t) {}\n";
        // What compares or shifts in a template's head is no bracket.
        let heads = concat!(
            "template <typename T, typename = enable_if_t<(sizeof(T) > 4)>>\nvoid test_a(T t) {}\n",
            "template <int N, bool B = (N <= 8), int M = (1 << N)>\nvoid test_b() {}\n",
            "template <int N, bool B = N <= 8, typename T = A<B<int>>>\nvoid test_c() {}\n",
            "void test_d() { return a > b; }\n",
        );
        let java = "@Test(\n    timeout = 1\n) void a() {}\n";
        for (file, mark, code, want) in [
            ("a.py", "#", py.as_str(), vec![(1, below, "def test_c")]),
            ("a.rs", "//", rs, vec![(1, 2, "fn a"), (17, 21, "fn b<'a>")]),
            ("a.cs", "//", cs, vec![(1, 4, "void Boils")]),
            ("a.cpp", "//", cpp, vec![(1, 3, "void test_a")]),
            ("a.java", "//", java, vec![(1, 3, "void a")]),
            (
                "b.cpp",
                "//",
                heads,
                vec![
                    (1, 2, "void test_a"),
                    (3, 4, "void test_b"),
                    (5, 6, "void test_c"),
                    (7, 7, "void test_d"),
                ],
            ),
        ] {
            let path = m.root.join(file);
            let item = format!("\n{mark} <tyr-item id=\"{A}\" type=\"test\">One</tyr-item>\n");
            let text = format!("{code}{item}");
            std::fs::write(&path, &text).unwrap();
            let o = outline(&m, &path).unwrap();
            let codes = o.chapters.iter().filter_map(|c| c.code.as_ref());
            let codes: Vec<_> = codes.map(|c| (c.from, c.line, c.name.as_str())).collect();
            assert_eq!(codes, want, "{file}");
            // Asked for on any line of it, the item goes above the first.
            for (from, line, name) in want {
                for l in from..=line {
                    std::fs::write(&path, &text).unwrap();
                    if crate::edit::check_code_line(&m, &path, l, None).is_err() {
                        continue;
                    }
                    move_item(&m, &path, A, &path, &MoveTo::Line(l)).unwrap();
                    let now = std::fs::read_to_string(&path).unwrap();
                    let at = now.lines().position(|t| t.contains("<tyr-item"));
                    assert_eq!(at, Some(from - 1), "{file}:{l}");
                    let below = crate::edit::code_below(&m, &path, A).unwrap();
                    assert_eq!(below.as_deref(), Some(name), "{file}:{l}");
                }
            }
        }
    }

    /// <tyr-item id="d1f9d942-2148-4f01-bdf9-0d04b3d67d84" type="unittest">
    /// The attributes of a file 16 times as long are found in less than 64 times the counted
    /// steps (quadratic: 256 times), also where none of their brackets ever ends.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn attributes_are_found_in_linear_time() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        for (file, line) in [
            ("a.py", "@a(\n"),
            ("a.py", "@a(1)\n"),
            ("a.cpp", "template <a\n"),
        ] {
            let of =
                |lines: usize| Doc::from_text(&m, &m.root.join(file), line.repeat(lines)).unwrap();
            let (small, large) = (of(1000), of(16_000));
            let look = |doc: &Doc, n: usize| {
                assert_eq!(
                    attributes_of(&doc.lines(), &line_starts(&doc.text)).len(),
                    n
                );
            };
            let n = if file == "a.cpp" { 0 } else { 1 };
            let g =
                crate::growth::growth(1000, || look(&small, 1000 * n), || look(&large, 16_000 * n));
            assert!(g.ratio() < crate::growth::LIMIT, "{line}: {g}");
        }
    }
}
