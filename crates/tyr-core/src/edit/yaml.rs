//! Where a comment of its own may stand in a YAML file: not in a block text, not in open quotes,
//! nor in a plain value that goes on below, each of which it would change or end.

use super::leaving::{YamlLine, closed_at, yaml_line, yaml_text_below};
use super::*;

/// Why an item put on the lines `new` of the YAML file `text` would stand in a text of it;
/// empty where the place is only looked at. Quotes that nothing below closes are no text.
pub(super) fn in_a_text(
    text: &str,
    comments: &[Range<usize>],
    new: Range<usize>,
) -> Option<&'static str> {
    let above = text[..new.start].trim_start_matches('\u{feff}');
    if above.trim().is_empty() {
        return None;
    }
    match yaml_line(text, comments, new.start) {
        YamlLine::Text => Some("a block text (`|` or `>`)"),
        YamlLine::Quoted(q) if closed_at(&text[new.end..], q).is_some() => {
            Some("quotes that a line above opens")
        }
        _ if plain_goes_on(text, new) => Some("a value that goes on over several lines"),
        _ => None,
    }
}

/// Whether the file `text` ends in a block text that keeps the blank lines after it (`|+`).
pub(super) fn keeps_blank_lines(text: &str, comments: &[Range<usize>]) -> bool {
    let below = format!("{text}#");
    yaml_line(&below, comments, text.len()) == YamlLine::Kept
}

/// What a line leaves open for the next.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Nothing,
    /// A plain value: any text further in than its key or dash goes on with it.
    Plain,
    Quote(char),
    /// A block text: the column of its node, and that of its text once that is known.
    Block(isize, Option<usize>),
}

/// The lines of a YAML file read so far.
struct Lines {
    open: Open,
    /// How many `[` and `{` are open.
    depth: usize,
    /// The column of the key or dash that the last value belongs to (-1: the document).
    node: isize,
    /// The line read last holds a key, and the column its first word is in.
    key: bool,
    first: Option<isize>,
}

/// Whether a plain value stands above the lines `new` and goes on below them, with nothing
/// between that ends it, such as a comment.
fn plain_goes_on(text: &str, new: Range<usize>) -> bool {
    let mut lines = Lines {
        open: Open::Nothing,
        depth: 0,
        node: -1,
        key: false,
        first: None,
    };
    let mut next = 0;
    for line in text.split_inclusive('\n') {
        let at = next;
        next += line.len();
        let line = line.trim_start_matches('\u{feff}').trim_end();
        if line.is_empty() || (new.start..new.end).contains(&at) {
            continue;
        }
        if at < new.start {
            #[cfg(test)]
            crate::growth::step();
            lines.read(line);
            continue;
        }
        let word = line.trim_start();
        let indent = (line.len() - word.len()) as isize;
        if lines.open != Open::Plain || word.starts_with('#') {
            return false;
        }
        if lines.depth > 0 {
            return !word.starts_with([',', ']', '}', ':']);
        }
        let node = lines.node;
        lines.open = Open::Nothing;
        lines.read(line);
        // A key further in than a value is no YAML: nothing to keep.
        return indent > node && !marks_document(line) && !lines.key;
    }
    false
}

/// `---` and `...`, which end what stands above them.
fn marks_document(line: &str) -> bool {
    ["---", "..."].iter().any(|m| {
        line.strip_prefix(m)
            .is_some_and(|r| r.is_empty() || r.starts_with(' '))
    })
}

impl Lines {
    /// Read `line`, neither blank nor with blanks at its end.
    fn read(&mut self, line: &str) {
        let indent = line.len() - line.trim_start_matches(' ').len();
        (self.key, self.first) = (false, None);
        let mut from = 0;
        match self.open {
            Open::Quote(q) => match closed_at(line, q) {
                Some(end) => from = end + 1,
                None => return,
            },
            Open::Block(node, column) if column.map_or(indent as isize > node, |c| indent >= c) => {
                self.open = Open::Block(node, Some(column.unwrap_or(indent)));
                return;
            }
            // It goes on, up to a comment.
            Open::Plain if self.depth == 0 && indent as isize > self.node => {
                let word = line.trim_start();
                if word.starts_with('#') || word.contains(" #") {
                    self.open = Open::Nothing;
                }
                return;
            }
            _ => {}
        }
        let inside = self.depth > 0 || from > 0;
        if from == 0 && !inside && marks_document(line) {
            (self.node, from) = (-1, 3);
        }
        self.open = Open::Nothing;
        // A value may start here, not only go on.
        let mut start = from == 0 || !inside;
        let b = line.as_bytes();
        let mut i = from;
        while let Some(&c) = b.get(i) {
            let blank = |at: usize| b.get(at).is_none_or(|c| *c == b' ' || *c == b'\t');
            let flow = self.depth > 0;
            let column = i as isize;
            i += 1;
            match c {
                b' ' | b'\t' => {}
                b'#' if i == 1 || blank(i - 2) => {
                    // A comment ends a value.
                    self.open = Open::Nothing;
                    return self.block(&line[..i - 1]);
                }
                b'"' | b'\'' if start => {
                    start = false;
                    self.first.get_or_insert(column);
                    self.open = Open::Nothing;
                    match closed_at(&line[i..], c as char) {
                        Some(end) => i += end + 1,
                        None => {
                            self.open = Open::Quote(c as char);
                            return;
                        }
                    }
                }
                b'[' | b'{' if start || flow => {
                    (self.depth, self.open, start) = (self.depth + 1, Open::Nothing, true);
                }
                b']' | b'}' if flow => {
                    (self.depth, self.open, start) = (self.depth - 1, Open::Nothing, false);
                }
                b',' if flow => (self.open, start) = (Open::Nothing, true),
                b'-' | b'?' if start && !flow && !self.key && blank(i) => self.node = column,
                b':' if blank(i) || flow && matches!(b[i], b',' | b']' | b'}') => {
                    if !flow && !self.key && !inside {
                        // Without a key before it, it is the value of a `? key`: a node as after a dash.
                        self.key = self.first.is_some();
                        self.node = self.first.unwrap_or(column);
                    }
                    (self.open, start) = (Open::Nothing, true);
                }
                // A tag, an anchor or an alias.
                b'!' | b'&' | b'*' if start => {
                    self.first.get_or_insert(column);
                    i += b[i..]
                        .iter()
                        .take_while(|c| !c.is_ascii_whitespace())
                        .count();
                    start = c != b'*';
                }
                _ => {
                    self.first.get_or_insert(column);
                    (self.open, start) = (Open::Plain, false);
                }
            }
        }
        self.block(line);
    }

    /// The line's code is `code`: it may open a block text.
    fn block(&mut self, code: &str) {
        if self.depth == 0
            && let Some((node, column)) = yaml_text_below(code)
        {
            self.open = Open::Block(node, column);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// YAML files, each valid, with a comment line possible between any two of their lines or not.
    const FILES: &[&str] = &[
        "a: foo\n  bar\nb: 1\n",
        "a:\n  foo\n\n  bar\n  baz\nb:\n  - 1\n",
        "a: 1\nb: [1,\n  2]\nc: {x: 1,\n  y: don't, z: [a\n  b, c\n  ], w: \"a\n  b\"}\nd: e\n",
        "run: |\n  echo\n\n  # no comment\n  ls\nx: >-\n    a\n     b\ny: 1\n",
        "run: |+\n  echo\n\nb: |2\n   x\n  y\nc: | # why\n  z\n",
        "a: \"x\n  # y\n\n  z\"\nb: 'it''s\n  so' # c\nc: don't\nd: \"p\\\"q\"\n",
        "- a: foo\n  b: bar\n    baz\n- c\n  d\n- - e\n  - f\n   g\n- # h\n  i\n",
        "? a\n: b\n? c\n  d\n: e\n",
        "? c\n: - d\n  - e\n   f\n? g\n: i: 1\n  j: k\n   l\n",
        "foo\nbar\n",
        "--- foo\n  bar\n",
        "%YAML 1.2\n---\na: http://x.y/#z\nb: c:d\n  e\n",
        "a: !t foo\n  - bar\nb: &x\n  c\n  d\ne: *x\n\"k: l\": m\n  n\n",
        "a: foo # why\nb: foo,\n  [x\nc: 1\n",
        "- run: |\n    ls\n  name: x\n- |\n  a\n- b\n",
        "a:\n  - b: [\n      1,\n      'two\n      words'\n    ]\n    c: d\n  - e\n",
        "a: {b: c,\n  \"d\":\n    e, f: g\n  }\n",
    ];

    /// What a reader of YAML makes of `text`.
    fn read(text: &str) -> Option<String> {
        let v: std::result::Result<serde_json::Value, _> = serde_saphyr::from_str(text);
        v.ok().map(|v| v.to_string())
    }

    /// <tyr-item id="b1c5f7c2-6a0b-4d7c-8a57-1f9a3b1a7e02" type="unittest">
    /// Between any two lines of a set of YAML files a comment is refused where, and only where, a
    /// reader of YAML then reads other values: in block texts, open quotes and plain values that go
    /// on, by key, dash, document or in brackets; not between entries, below a value's comment
    /// or beside a quote within a word. With CRLF and a byte order mark too.
    /// <tyr-link type="verifies" target="11831052-6c0e-42fe-a203-a6630f3103bc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_comment_stands_where_it_changes_no_value() {
        let (mut refused, mut fine) = (0, 0);
        let mut specs = crate::formats::comment::builtin_specs().into_iter();
        let yaml = specs.find(|s| s.name == "yaml").unwrap();
        let comments = |text: &str| crate::formats::comment::comment_ranges(&yaml, text).0;
        for file in FILES {
            let was = read(file);
            assert!(was.is_some(), "{file}");
            let starts = super::super::item::line_starts(file);
            for (n, &at) in starts.iter().enumerate() {
                let rest = &file[at..];
                if rest.starts_with('\n') {
                    // Nothing is put above a blank line.
                    continue;
                }
                let indent = &rest[..rest.len() - rest.trim_start_matches(' ').len()];
                let comment = format!("{indent}# \"it's\"\n");
                let now = format!("{}{comment}{rest}", &file[..at]);
                let same = read(&now) == was;
                for (bom, nl) in [("", "\n"), ("", "\r\n"), ("\u{feff}", "\n")] {
                    let (with, end) = (|t: &str| t.replace('\n', nl), at + comment.len());
                    let new =
                        bom.len() + with(&now[..at]).len()..bom.len() + with(&now[..end]).len();
                    let text = format!("{bom}{}", with(&now));
                    let looked = format!("{bom}{}", with(file));
                    let place = new.start..new.start;
                    let new = in_a_text(&text, &comments(&text), new).is_none();
                    assert_eq!(new, same, "line {} of\n{file}", n + 1);
                    let looked = in_a_text(&looked, &comments(&looked), place).is_none();
                    assert_eq!(looked, same, "line {} of\n{file}", n + 1);
                }
                if same { fine += 1 } else { refused += 1 }
            }
        }
        assert!(refused > 20 && fine > 40, "{refused} {fine}");
    }
}
