//! Merge conflicts left in a file: the three marker lines that `git merge` and other merge
//! programs write around the two sides.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::formats::Format;

mod sides;
mod tag;
pub(crate) mod yaml;

/// The unresolved merge conflicts of `text`, from the start of the line `<<<<<<<` to the end
/// of the line `>>>>>>>`: these two and a `=======` between them, each at the start of a line.
/// None of an example, all of it in ordinary code (blank in the
/// view tags are searched in, `scan`, made here when not given; a tag block is no such block) or in string literals of
/// `format`: with only some of them in code, the conflict is around the code.
pub(crate) fn conflicts(text: &str, scan: Option<&str>, format: &dyn Format) -> Vec<Range<usize>> {
    // All that most files are asked.
    if memchr::memmem::find(text.as_bytes(), b"<<<<<<<").is_none() {
        return Vec::new();
    }
    let made = scan.is_none().then(|| format.views(text).scan);
    let scan = scan.or(made.as_deref()).unwrap_or_default();
    let code = Code::of(text, scan, format);
    // Those of examples: judged again below.
    let (mut examples, mut out): (Vec<_>, Vec<_>) =
        (triples(text).into_iter()).partition(|r| code.holds(r));
    // A code fence that both sides of a conflict open turns text and code about in what
    // follows: with one side alone, a conflict there is none of an example.
    for _ in 0..ROUNDS {
        if out.is_empty() || examples.is_empty() {
            break;
        }
        let one = [true, false].map(|first| sides::alone(text, &out, first));
        let scans = one.each_ref().map(|t| format.views(t).scan);
        let codes = [0, 1].map(|i| Code::of(&one[i], &scans[i], format));
        let (still, more): (Vec<_>, Vec<_>) =
            (examples.into_iter()).partition(|r| codes.iter().any(|c| c.holds(r)));
        examples = still;
        if more.is_empty() {
            break;
        }
        out.extend(more);
        out.sort_by_key(|r| r.start);
    }
    out
}

/// The three marker lines wherever they stand, each at the start of a line and in order.
fn triples(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // The conflict being read: its first line, and whether its sides are parted yet.
    let mut open: Option<(usize, bool)> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_end_matches(['\n', '\r']);
        let end = at + t.len();
        match (marker(t), &mut open) {
            (Some('<'), _) => open = Some((at, false)),
            (Some('='), Some((_, parted))) => *parted = true,
            (Some('>'), Some((start, true))) => {
                out.push(*start..end);
                open = None;
            }
            _ => {}
        }
        at += line.len();
    }
    out
}

/// How many times examples are judged again, each time with the conflicts found before.
const ROUNDS: usize = 4;

type Ranges = Vec<Range<usize>>;

/// Where a text is code: what stands there is an example.
struct Code<'a> {
    /// The view of the text that tags are searched in, blank in ordinary code.
    scan: &'a str,
    /// The comments and the string literals of a source file; in Markdown every line is text.
    source: Option<(Ranges, Ranges)>,
}

impl<'a> Code<'a> {
    fn of(text: &str, scan: &'a str, format: &dyn Format) -> Code<'a> {
        let source =
            (format.comments()).map(|spec| crate::formats::comment::comment_ranges(spec, text));
        Code { scan, source }
    }

    /// Whether all of `r` is in ordinary code or in a string literal.
    fn holds(&self, r: &Range<usize>) -> bool {
        let blank = || {
            (self.scan.get(r.clone())).is_some_and(|t| t.bytes().all(|b| b.is_ascii_whitespace()))
        };
        // Whether one of `ranges` holds the whole of `r`.
        let within = |ranges: &[Range<usize>]| {
            let i = ranges.partition_point(|x| {
                #[cfg(test)]
                crate::growth::step();
                x.start <= r.start
            });
            i > 0 && r.end <= ranges[i - 1].end
        };
        match &self.source {
            None => blank(),
            Some((comments, strings)) => within(strings) || (within(comments) && blank()),
        }
    }
}

/// What to do about each of the conflicts `all` of `text`, for the message that reports it;
/// `multiple` tells the fields that take several values.
pub(crate) fn remedies(
    text: &str,
    format: &dyn Format,
    all: &[Range<usize>],
    multiple: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    if all.is_empty() {
        return Vec::new();
    }
    sides::advice(text, format, all, multiple)
        .into_iter()
        .map(|a| {
            a.unwrap_or_else(|| {
                "keep one side, or both joined, and delete the marker lines".to_string()
            })
        })
        .collect()
}

/// Whether `line` is a marker line of a merge conflict.
pub(crate) fn is_marker(line: &str) -> bool {
    marker(line).is_some()
}

/// The marker line `line` is: exactly seven of `<` or `>`, then nothing or a space and a
/// name; or seven `=` alone.
fn marker(line: &str) -> Option<char> {
    let c = line.chars().next().filter(|c| "<=>".contains(*c))?;
    let rest = line.trim_start_matches(c);
    (line.len() - rest.len() == 7 && (rest.is_empty() || (c != '=' && rest.starts_with(' '))))
        .then_some(c)
}

impl super::Project {
    /// The files that hold an unresolved merge conflict, each with the line of its first.
    /// What stands in them is not to be judged: an item inside a conflict is read as part
    /// of its neighbour, or not at all.
    pub fn open_conflicts(&self) -> BTreeMap<&str, usize> {
        let mut out: BTreeMap<&str, usize> = BTreeMap::new();
        for d in &self.diagnostics {
            if d.code == crate::diagnostic::Code::ConflictMarker {
                let line = out.entry(&d.file).or_insert(d.line);
                *line = d.line.min(*line);
            }
        }
        out
    }

    /// Whether a merge still waits for somebody to resolve it: in a file with items, or in
    /// the list of known gaps. A model in conflict is not read at all.
    pub fn in_conflict(&self) -> bool {
        !self.open_conflicts().is_empty() || self.model.known_gaps.in_conflict()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="d4a1f0b7-52c6-4e39-8b7d-0c61e2a95f13" type="unittest">
    /// What an unresolved merge conflict is and what only looks like one: a setext heading,
    /// an indented, quoted or fenced example, a string literal, markers out of order.
    /// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
    /// </tyr-item>
    #[test]
    fn conflicts_are_the_three_marker_lines() {
        let c = "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> branch\n";
        let base = "<<<<<<< HEAD\nours\n||||||| 1a2b3c4\nold\n=======\ntheirs\n>>>>>>> b\n";
        let open = "<tyr-item type=\"req\">\n";
        let tag = "```xml tyr\n<<<<<<< a\n<tyr-item type=\"req\">\n=======\n<tyr-item type=\"x\">\n>>>>>>> b\n```\n";
        let cases: Vec<(&str, String, Vec<usize>)> = vec![
            ("a.md", c.to_string(), vec![1]),
            ("a.md", c.replace('\n', "\r\n"), vec![1]),
            ("a.md", base.to_string(), vec![1]),
            ("a.md", format!("x\n\n{c}\n{c}"), vec![3, 9]),
            ("a.md", "<<<<<<<\n=======\n>>>>>>>".into(), vec![1]),
            // A side with a heading underlined so, or empty.
            ("a.md", c.replace("ours", "Title\n======="), vec![1]),
            // In a tag block, around a fence, and from before a fence into it.
            ("a.md", tag.to_string(), vec![2]),
            (
                "a.md",
                format!("<<<<<<< a\n```\nx\n```\n=======\n{}", "y\n>>>>>>> b\n"),
                vec![1],
            ),
            (
                "a.md",
                "<<<<<<< a\n```\nx\n=======\n```\ny\n>>>>>>> b\n```\n".into(),
                vec![1],
            ),
            // From one code block into another.
            (
                "a.md",
                "```\n<<<<<<< a\nx\n```\ntext\n```\n=======\n>>>>>>> b\n```\n".into(),
                vec![2],
            ),
            // Never closed, before one that is.
            ("a.md", format!("<<<<<<< a\nx\n{c}"), vec![3]),
            // No conflict.
            ("a.md", "Title\n=======\n\ntext\n".into(), vec![]),
            ("a.md", "<<<<<<<\n\ntext\n".into(), vec![]),
            (
                "a.md",
                format!("<<<<<<< a\nx\n{}", "Title\n=======\n"),
                vec![],
            ),
            ("a.md", ">>>>>>> b\n=======\n<<<<<<< a\n".into(), vec![]),
            ("a.md", c.replace("=======", "========"), vec![]),
            ("a.md", c.replace("<<<<<<<", "<<<<<<<<"), vec![]),
            ("a.md", c.replace("<<<<<<< HEAD", "<<<<<<<HEAD"), vec![]),
            ("a.md", format!("```\n{c}```\n"), vec![]),
            ("a.md", format!("~~~~ text\n{c}~~~~\n"), vec![]),
            (
                "a.md",
                format!("    {}\n", c.trim_end().replace('\n', "\n    ")),
                vec![],
            ),
            (
                "a.md",
                format!("> {}\n", c.trim_end().replace('\n', "\n> ")),
                vec![],
            ),
            ("a.rs", format!("fn a() {{\n{c}}}\n"), vec![2]),
            ("a.rs", format!("/*\n{c}*/\n"), vec![2]),
            (
                "a.rs",
                c.replace("ours", "/// ours")
                    .replace("theirs", "/// theirs"),
                vec![1],
            ),
            ("a.rs", format!("const A: &str = \"\n{c}\";\n"), vec![]),
            ("a.rs", format!("/**\n```text\n{c}```\n*/\n"), vec![]),
            (
                "a.rs",
                "// <<<<<<< a\n// =======\n// >>>>>>> b\n".into(),
                vec![],
            ),
        ];
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: req\n    files: [markdown, rust]\n",
        )
        .unwrap();
        let model = crate::model::Model::load(&d.path().join("tyr-model.yaml")).unwrap();
        for (name, text, lines) in cases {
            for before in ["", open] {
                let text = format!("{before}{text}");
                let path = d.path().join(name);
                let format = &model.file_type_for(&path).unwrap().format;
                let found: Vec<usize> = conflicts(&text, None, &**format)
                    .iter()
                    .map(|r| text[..r.start].matches('\n').count() + 1)
                    .collect();
                let more = before.lines().count();
                let expected: Vec<usize> = lines.iter().map(|l| l + more).collect();
                assert_eq!(found, expected, "{name}:\n{text}");
            }
        }
    }
}
