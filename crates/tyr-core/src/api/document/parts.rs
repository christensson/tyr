//! A document read from a line (`doc`'s `from_line`), and one too long for an answer given in
//! parts, each naming the next: MCP's, which holds its answers to a size.

use super::{DocHeading, DocPart, DocResult};
use crate::{Result, bail};

/// The most headings the first part of a long document lists.
const MOST_HEADINGS: usize = 100;

/// The most characters of a value that alone is larger than an answer.
const LONG_VALUE: usize = 1_000;

/// A place to read a document from: a line, or `LINE+N` in the midst of what starts there (a
/// table's rows, the items a query lists, a long line), as a part of a document names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FromLine {
    pub line: usize,
    /// How much of what starts on the line is passed over: characters, rows or items.
    pub skip: usize,
}

impl std::fmt::Display for FromLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.skip {
            0 => write!(f, "{}", self.line),
            skip => write!(f, "{}+{skip}", self.line),
        }
    }
}

impl std::str::FromStr for FromLine {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<FromLine, String> {
        let (line, skip) = s.trim().split_once('+').unwrap_or((s.trim(), "0"));
        match (line.parse(), skip.parse()) {
            (Ok(line), Ok(skip)) if line > 0 => Ok(FromLine { line, skip }),
            _ => Err(format!(
                "'{s}' is not a line: a number from 1, or the `next_line` of the part before"
            )),
        }
    }
}

impl serde::Serialize for FromLine {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self.skip {
            0 => s.serialize_u64(self.line as u64),
            _ => s.collect_str(self),
        }
    }
}

impl<'de> serde::Deserialize<'de> for FromLine {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<FromLine, D::Error> {
        use serde::de::Error;
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(s) => s.parse(),
            v => v.to_string().parse(),
        }
        .map_err(|e: String| D::Error::custom(format!("`from_line`: {e}")))
    }
}

impl schemars::JsonSchema for FromLine {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "FromLine".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({"type": ["integer", "string"]})
    }
}

/// `doc` from `at` on: what holds that line first, prose cut there. Refused past the end.
pub(super) fn from_line(mut doc: DocResult, at: FromLine) -> Result<DocResult> {
    if at.line > doc.total_lines {
        bail!(
            InvalidInput,
            "'{}' has {} line{}: there is no line {}",
            doc.file.as_deref().unwrap_or_default(),
            doc.total_lines,
            if doc.total_lines == 1 { "" } else { "s" },
            at.line
        );
    }
    doc.lines = Some(doc.total_lines);
    doc.from = Some(at);
    // What starts on the line, before what holds it: a table's note stands within its lines.
    let start = (doc.parts.iter().position(|p| p.line == at.line)).or_else(|| {
        doc.parts
            .iter()
            .position(|p| p.line.max(p.end_line) >= at.line)
    });
    let Some(start) = start else {
        doc.parts.clear();
        return Ok(doc);
    };
    doc.parts.drain(..start);
    if doc.parts[0].line != at.line {
        if doc.parts[0].line < at.line && is_prose(&doc.parts[0]) {
            doc.parts[0] = prose_from(&doc.parts[0], at.line, at.skip);
            doc.skipped = at.skip;
        }
        return Ok(doc);
    }
    let mut skip = at.skip;
    while skip > 0
        && skip >= units(&doc.parts[0])
        && doc.parts.get(1).is_some_and(|p| p.line == at.line)
    {
        skip -= units(&doc.parts[0]);
        doc.parts.remove(0);
    }
    doc.parts[0] = passed_over(&doc.parts[0], skip);
    doc.skipped = at.skip;
    Ok(doc)
}

/// The first part of `doc`, a file read, that takes at most `max` bytes, as JSON and as text
/// (`text`: those of one of its parts), and where the next goes on (`next_line`): what does
/// not fit is cut at a heading, a blank line, a line or a word, a table between its rows. At
/// least something is given, so that every call goes on.
pub fn in_parts(mut doc: DocResult, max: usize, text: &dyn Fn(&DocPart) -> usize) -> DocResult {
    let size = |p: &DocPart| {
        let json = serde_json::to_string(p).map_or(0, |j| j.len() + 1);
        json.max(text(p))
    };
    let all = std::mem::take(&mut doc.parts);
    doc.lines = Some(doc.total_lines);
    if doc.from.is_none() && doc.markdown {
        (doc.headings, doc.headings_left_out) = headings(&all, max / 4);
    }
    // They stand in every part: their long values leave it no room.
    if serde_json::to_string(&doc.fields).map_or(0, |j| j.len()) > max / 4 {
        doc.fields.values_mut().for_each(cut_field);
    }
    // What stands around the parts, and the line that names the next.
    let head = serde_json::to_string(&doc).map_or(0, |j| j.len()) + 400;
    let mut room = max.saturating_sub(head).max(max / 4);
    let mut skipped = doc.skipped;
    for (n, p) in all.iter().enumerate() {
        // How much of what starts on this line comes before it.
        if n > 0 {
            skipped = match all[n - 1].line == p.line {
                true => skipped + units(&all[n - 1]),
                false => 0,
            };
        }
        let takes = size(p);
        if takes <= room {
            room -= takes;
            doc.parts.push(p.clone());
            continue;
        }
        let mut next = FromLine {
            line: p.line,
            skip: skipped,
        };
        if room > max / 4 || doc.parts.is_empty() {
            let force = doc.parts.is_empty();
            if let Some((first, at)) = split(p, next, room, doc.markdown, force, &size) {
                doc.parts.push(first);
                let Some(at) = at else {
                    // Given whole, its long values shortened.
                    room = 0;
                    continue;
                };
                next = at;
            }
        }
        doc.next_line = Some(next);
        break;
    }
    doc
}

/// Whether a part is the document's own prose, not a note of a list in it.
fn is_prose(p: &DocPart) -> bool {
    p.text.is_some() && !p.listed
}

/// How much [`FromLine::skip`] counts for a part.
fn units(p: &DocPart) -> usize {
    match (&p.table, item_text(p)) {
        (Some(t), _) => t.rows.len().max(1),
        (_, Some(t)) => t.chars().count().max(1),
        _ => 1,
    }
}

fn item_text(p: &DocPart) -> Option<&str> {
    p.item.as_ref()?.text.as_deref()
}

/// The byte where the character `n` of `text` starts, its end when it has fewer.
fn byte_of(text: &str, n: usize) -> usize {
    text.char_indices().nth(n).map_or(text.len(), |(b, _)| b)
}

/// The prose `p` from character `skip` of the line `line` of the file on.
fn prose_from(p: &DocPart, line: usize, skip: usize) -> DocPart {
    let text = p.text.as_deref().unwrap_or_default();
    let start = match line - p.line {
        0 => 0,
        n => (text.match_indices('\n').nth(n - 1)).map_or(text.len(), |(b, _)| b + 1),
    };
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    let rest = &rest[byte_of(&rest[..end], skip)..];
    DocPart {
        line,
        text: Some(rest.to_string()),
        continued: true,
        ..p.clone()
    }
}

/// `p` without the first `skip` of its [`units`].
fn passed_over(p: &DocPart, skip: usize) -> DocPart {
    if skip == 0 {
        return p.clone();
    }
    if is_prose(p) {
        return prose_from(p, p.line, skip);
    }
    let mut p = p.clone();
    if let Some(t) = &mut p.table {
        t.rows.drain(..skip.min(t.rows.len()));
        p.continued = true;
    } else if let Some(it) = &mut p.item
        && let Some(text) = &mut it.text
    {
        *text = text[byte_of(text, skip)..].to_string();
        it.placed = None;
        p.continued = true;
    }
    p
}

/// The beginning of `p` that takes at most `room`, and where the rest starts; `at` is where
/// `p` does. `None`: nothing of it fits. With `force` something is given all the same: a
/// row, or an item, larger than that alone, its long values shortened and saying so.
fn split(
    p: &DocPart,
    at: FromLine,
    room: usize,
    markdown: bool,
    force: bool,
    size: &dyn Fn(&DocPart) -> usize,
) -> Option<(DocPart, Option<FromLine>)> {
    if let Some(t) = &p.table {
        let mut none = p.clone();
        none.table.iter_mut().for_each(|t| t.rows.clear());
        let with = |n: usize| {
            let mut p = none.clone();
            if let Some(own) = &mut p.table {
                own.rows = t.rows[..n].to_vec();
            }
            p
        };
        // The rows that fit by their data alone: the text of more need not be laid.
        let mut data = 0;
        let few = (t.rows.iter())
            .take_while(|r| {
                data += serde_json::to_string(r).map_or(0, |j| j.len() + 1);
                data <= room
            })
            .count();
        let after = |n: usize| FromLine {
            skip: at.skip + n,
            ..at
        };
        let n = most(few.min(t.rows.len() - 1), |n| size(&with(n)) <= room);
        if n > 0 {
            return Some((with(n), Some(after(n))));
        }
        return force.then(|| (shortened(with(1)), (t.rows.len() > 1).then(|| after(1))));
    }
    let own = is_prose(p);
    let text = match own {
        true => p.text.as_deref(),
        false => item_text(p),
    };
    let Some(text) = text else {
        return force.then(|| (shortened(p.clone()), None));
    };
    let with = |n: usize| {
        let mut p = p.clone();
        let cut = text[..n].trim_end().to_string();
        match (&mut p.item, own) {
            (Some(it), false) => it.text = Some(cut),
            _ => p.text = Some(cut),
        }
        p
    };
    let fits = |p: &dyn Fn(usize) -> DocPart| {
        most(text.len().min(room), |n| {
            size(&p(text.floor_char_boundary(n))) <= room
        })
    };
    let mut n = text.floor_char_boundary(fits(&with));
    let mut short = false;
    if n == 0 && force {
        // The values beside the text leave it no room.
        n = text.floor_char_boundary(fits(&|n| shortened(with(n))));
        short = true;
    }
    if n == 0 {
        return None;
    }
    let given = |n: usize| match short {
        true => shortened(with(n)),
        false => with(n),
    };
    if n == text.len() {
        return Some((given(n), None));
    }
    let n = good_cut(text, n, markdown && own);
    // The blank lines before the rest belong to neither.
    let blank = text[n..].len() - text[n..].trim_start_matches(['\n', '\r']).len();
    let rest = n + blank;
    let next = match own {
        true => {
            let lines = text[..rest].matches('\n').count();
            let start = text[..rest].rfind('\n').map_or(0, |b| b + 1);
            FromLine {
                line: p.line + lines,
                skip: text[start..rest].chars().count() + if lines == 0 { at.skip } else { 0 },
            }
        }
        false => FromLine {
            skip: at.skip + text[..rest].chars().count(),
            ..at
        },
    };
    Some((given(n), (rest < text.len()).then_some(next)))
}

/// The largest number up to `max` that `fits`, which holds up to some number; 0 for none.
fn most(max: usize, fits: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, max);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        match fits(mid) {
            true => low = mid,
            false => high = mid - 1,
        }
    }
    low
}

/// Where to cut `text` at or before the byte `n`: before a heading, after a blank line, after
/// a line or a word, the first of these found in the second half; else at `n`.
fn good_cut(text: &str, n: usize, markdown: bool) -> usize {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(b, _)| b + 1))
        .collect();
    let late = |b: &usize| *b > n / 2 && *b <= n;
    let heading = || {
        let found = markdown.then(|| crate::markdown::headings(text))?;
        (found.into_iter().rev())
            .map(|(k, _, _)| starts[k])
            .find(late)
    };
    let blank = || {
        (starts.windows(2).rev())
            .filter(|w| text[w[0]..w[1]].trim().is_empty())
            .map(|w| w[1])
            .find(late)
    };
    let line = || starts.iter().rev().copied().find(late);
    let word = || text[..n].rfind(' ').map(|b| b + 1).filter(late);
    heading()
        .or_else(blank)
        .or_else(line)
        .or_else(word)
        .unwrap_or(n)
}

/// `s` cut to a readable length, saying how much is left out and, in `whole`, where it is.
fn cut_long(s: &mut String, whole: &str) {
    let more = s.chars().count().saturating_sub(LONG_VALUE);
    if more > 0 {
        s.truncate(byte_of(s, LONG_VALUE));
        s.push_str(&format!("… ({more} more characters{whole})"));
    }
}

/// A document's field with its long texts cut.
fn cut_field(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => cut_long(s, " in the file's `<tyr-doc>`"),
        serde_json::Value::Array(a) => a.iter_mut().for_each(cut_field),
        _ => {}
    }
}

/// `p` with each cell of its rows and each value its item's layout places cut to a readable
/// length, saying how much is left out.
fn shortened(mut p: DocPart) -> DocPart {
    let cut = |s: &mut String| cut_long(s, ": `tyr show` the item");
    for r in p.table.iter_mut().flat_map(|t| &mut t.rows) {
        r.cells.iter_mut().for_each(cut);
        if let Some(t) = r.item.as_mut().and_then(|it| it.text.as_mut()) {
            cut(t);
        }
    }
    if let Some(l) = p.item.as_mut().and_then(|it| it.placed.as_mut()) {
        for v in [&mut l.left, &mut l.right, &mut l.before, &mut l.after] {
            for v in v {
                if let serde_json::Value::String(s) = &mut v.value {
                    cut(s);
                }
            }
        }
    }
    p
}

/// The headings of the prose `parts` that take at most `max` bytes, the higher levels first
/// where there are too many, in file order, and how many are left out.
fn headings(parts: &[DocPart], max: usize) -> (Vec<DocHeading>, usize) {
    let mut found: Vec<DocHeading> = Vec::new();
    for p in parts.iter().filter(|p| is_prose(p)) {
        let text = p.text.as_deref().unwrap_or_default();
        found.extend(
            (crate::markdown::headings(text).into_iter()).map(|(k, level, text)| DocHeading {
                line: p.line + k,
                level,
                text: match text.chars().count() > 120 {
                    true => format!("{}…", &text[..byte_of(&text, 119)]),
                    false => text,
                },
                hash: None,
            }),
        );
    }
    let all = found.len();
    let size = |h: &DocHeading| serde_json::to_string(h).map_or(0, |j| j.len() + 1);
    let deepest = (1..=6).rev().find(|l| {
        let kept = || found.iter().filter(|h| h.level <= *l);
        kept().count() <= MOST_HEADINGS && kept().map(size).sum::<usize>() <= max
    });
    match deepest {
        Some(l) if found.iter().any(|h| h.level <= l) => found.retain(|h| h.level <= l),
        _ => {
            let top = found.iter().map(|h| h.level).min();
            found.retain(|h| Some(h.level) == top);
            let mut taken = 0;
            let fit = (found.iter().take(MOST_HEADINGS))
                .take_while(|h| {
                    taken += size(h);
                    taken <= max
                })
                .count();
            found.truncate(fit);
        }
    }
    let left_out = all - found.len();
    (found, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> DocResult {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "documents:\n  fields:\n    - {name: owner, type: string}\nitems:\n  - name: req\n",
        )
        .unwrap();
        std::fs::write(d.path().join("a.md"), text).unwrap();
        let ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
        let args = super::super::DocArgs {
            file: Some("a.md".into()),
            item_text: true,
            ..Default::default()
        };
        super::super::run_doc(&ws, &args).unwrap()
    }

    fn text_size(p: &DocPart) -> usize {
        p.text.as_ref().map_or(10, |t| t.len() + 10)
    }

    /// <tyr-item id="be50dde3-c2b7-406c-be03-6d5e73a19cba" type="unittest">
    /// Where a document has more than 100 headings, the higher levels are listed, or the first
    /// 100 of one level, and how many are left out is said; a heading in a code block is none.
    /// <tyr-link type="verifies" target="f770d495-a836-47d4-8f52-a23fde07fea8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_headings_that_fit() {
        let mut text = String::from("# T\n\n```sh\n# no heading\n```\n");
        for n in 0..50 {
            text.push_str(&format!("\n## C{n}\n\n### A\n\nx\n\n### B\n"));
        }
        let r = in_parts(doc(&text), 40_000, &text_size);
        assert_eq!((r.headings.len(), r.headings_left_out), (51, 100));
        assert!(r.headings.iter().all(|h| h.level < 3));
        let flat: String = (0..130).map(|n| format!("# H{n}\n\n")).collect();
        let r = in_parts(doc(&flat), 40_000, &text_size);
        assert_eq!((r.headings.len(), r.headings_left_out), (100, 30));
        let last = &r.headings[99];
        assert_eq!((last.line, last.text.as_str()), (199, "H99"));
        // Long ones, and the document's own long fields, leave room for the text.
        let wide = "見出し".repeat(40);
        let mut text = format!("<tyr-doc owner=\"{}\"/>\n\n", "o".repeat(36_000));
        (0..99).for_each(|n| text.push_str(&format!("## {n}{wide}\n\nText.\n\n")));
        let r = in_parts(doc(&text), 40_000, &text_size);
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.len() <= 40_000, "{}", json.len());
        assert_eq!(r.headings.len() + r.headings_left_out, 99);
        assert!(r.headings.len() > 20 && r.headings_left_out > 20);
    }

    /// <tyr-item id="01f8fd89-0e14-464c-9931-5562618eee77" type="unittest">
    /// Prose is cut before a heading where one stands late in the part, else at a blank line,
    /// a line or a word, never within a character; a row of a table larger than an answer is
    /// given with its value cut, saying by how much, and the next part goes on after it.
    /// <tyr-link type="verifies" target="f770d495-a836-47d4-8f52-a23fde07fea8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cut_where_a_reader_would() {
        let line = "åäö ".repeat(20);
        let more = line.repeat(20);
        let cases = [
            (format!("{line}\n\n{line}\n## Next\n\n{more}"), "## Next"),
            (format!("{line}\n{line}\n\nNew {more}"), "New "),
            (format!("{line}\n{line}\nNew {more}"), "New "),
            (format!("a {more}"), "åäö "),
        ];
        let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        for (text, next) in cases {
            let p = DocPart {
                line: 1,
                text: Some(text.clone()),
                ..Default::default()
            };
            let at = FromLine { line: 1, skip: 0 };
            let (first, then) = split(&p, at, 450, true, true, &text_size).unwrap();
            let (first, then) = (first.text.unwrap(), then.unwrap());
            assert!(text.starts_with(&first) && first.len() <= 450);
            let rest = prose_from(&p, then.line, then.skip).text.unwrap();
            assert!(rest.starts_with(next), "{next}: {rest}");
            assert_eq!([words(&first), words(&rest)].concat(), words(&text));
        }
        let long = "x".repeat(9000);
        let mut text = String::new();
        for n in 1..=2 {
            text.push_str(&format!(
                "<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"req\">\n{long}{n}\n</tyr-item>\n\n"
            ));
        }
        text.push_str("<tyr-table columns=\"title\">\n<tyr-query q=\"true\"/>\n</tyr-table>\n");
        let whole = doc(&text);
        let table = whole.parts.iter().find(|p| p.table.is_some()).unwrap();
        let at = FromLine {
            line: table.line,
            skip: 0,
        };
        let size = |p: &DocPart| serde_json::to_string(p).unwrap().len();
        let (row, then) = split(table, at, 3000, true, true, &size).unwrap();
        assert_eq!(then, Some(FromLine { skip: 1, ..at }));
        let cell = &row.table.unwrap().rows[0].cells[0];
        assert!(
            cell.contains("… (") && cell.contains("more characters"),
            "{cell}"
        );
    }
}
