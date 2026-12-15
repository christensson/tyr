//! Reading events from a run's files (ADR 0044): `<tyr-event-source>` and `<tyr-event>`
//! tags anywhere in a text, whatever its format, also XML-escaped (`&lt;tyr-event …/&gt;`,
//! as JUnit writers escape `system-out`). Only the tags: what they mean comes from the
//! model, in `api::events`.
//!
//! A self-closing source applies to the events after it, until the next source (a log);
//! a wrapping one to the events inside it (an XML document). In a file read as XML, tags
//! inside `<!-- … -->` are skipped and tags in CDATA sections read.

use std::ops::Range;

use crate::diagnostic::Code;
use crate::parse::{AttrSpan, decode_entities, parse_attrs};

/// A `<tyr-event-source>` as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Line and column (in characters) of its `<`, from 1.
    pub line: usize,
    pub col: usize,
    pub attrs: Vec<(String, String)>,
    /// Written as `<tyr-event-source …>` … `</tyr-event-source>`.
    pub wrapping: bool,
    /// A wrapping source whose closing tag was found.
    pub closed: bool,
    /// Inside a wrapping source, where none may be.
    pub nested: bool,
    /// Written escaped (`&lt;tyr-event-source …&gt;`): only the same form closes it.
    pub escaped: bool,
}

/// A `<tyr-event>` as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub line: usize,
    pub col: usize,
    pub attrs: Vec<(String, String)>,
    /// The source it comes from (an index into [`Read::sources`]), `None` when none comes
    /// before it.
    pub source: Option<usize>,
}

/// A problem with the tags themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub line: usize,
    pub col: usize,
    pub code: Code,
    pub message: String,
}

/// The tags of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub sources: Vec<Source>,
    pub events: Vec<Event>,
    pub issues: Vec<Issue>,
    /// A tag of tyr's that does not parse: the event it was may have failed, or a source
    /// was lost, so no event of the file is relied on.
    pub malformed: bool,
}

impl Read {
    /// Whether the event at `i` is in a source that is nested, or that was never closed,
    /// or in a file with a malformed tag: what it says cannot be relied on.
    pub fn in_broken_source(&self, i: usize) -> bool {
        self.malformed
            || (self.events[i].source).is_some_and(|s| {
                let s = &self.sources[s];
                s.nested || (s.wrapping && !s.closed)
            })
    }
}

const NAME: &str = "tyr-event";
const SOURCE: &str = "tyr-event-source";

/// Line starts, for turning an offset into a line and column.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    /// The last place asked for (offset, line, column): offsets mostly increase, so the
    /// column is counted on from there, not from the line's start (a log of one long
    /// line would be quadratic).
    last: std::cell::Cell<(usize, usize, usize)>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        let mut starts = vec![0];
        starts.extend(memchr::memchr_iter(b'\n', text.as_bytes()).map(|i| i + 1));
        Lines {
            text,
            starts,
            last: std::cell::Cell::new((0, 1, 1)),
        }
    }

    fn at(&self, offset: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|&s| s <= offset);
        let start = self.starts[line - 1];
        let (last, last_line, last_col) = self.last.get();
        let col = if last_line == line && last <= offset {
            last_col + self.text[last..offset].chars().count()
        } else {
            self.text[start..offset].chars().count() + 1
        };
        self.last.set((offset, line, col));
        (line, col)
    }
}

/// The comments of an XML text: `<!-- … -->` outside CDATA sections.
fn xml_comments(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = text[i..].find("<!") {
        let at = i + p;
        let rest = &text[at..];
        if let Some(body) = rest.strip_prefix("<!--") {
            let end = body.find("-->").map_or(text.len(), |e| at + 4 + e + 3);
            out.push(at..end);
            i = end;
        } else if rest.starts_with("<![CDATA[") {
            i = rest.find("]]>").map_or(text.len(), |e| at + e + 3);
        } else {
            i = at + 2;
        }
    }
    out
}

/// A tag found: its name, whether it closes, its attributes, whether it is
/// self-closing, and the offset just after it.
struct Tag {
    start: usize,
    source: bool,
    closing: bool,
    attrs: Vec<AttrSpan>,
    self_closing: bool,
    end: usize,
}

/// The end of an escaped tag that starts its attributes at `from`: the offset after its
/// `&gt;`, outside quoted values (`&quot;…&quot;`, `'…'`). `None` when it has none.
fn escaped_end(text: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut i = from;
    let mut quote: Option<&[u8]> = None;
    while i < b.len() {
        let rest = &b[i..];
        // The next tag starts: this one has no end, also inside a value never closed
        // (which would otherwise be looked for to the end of the file at every tag).
        if rest.starts_with(b"&lt;tyr-event") || (quote.is_none() && rest.starts_with(b"&lt;")) {
            return None;
        }
        match quote {
            Some(q) if rest.starts_with(q) => {
                i += q.len();
                quote = None;
            }
            Some(_) => i += 1,
            None if rest.starts_with(b"&quot;") => {
                quote = Some(b"&quot;");
                i += 6;
            }
            None if rest.starts_with(b"&apos;") => {
                quote = Some(b"&apos;");
                i += 6;
            }
            None if rest[0] == b'\'' => {
                quote = Some(b"'");
                i += 1;
            }
            None if rest[0] == b'"' => {
                quote = Some(b"\"");
                i += 1;
            }
            None if rest.starts_with(b"&gt;") => return Some(i + 4),
            None => i += 1,
        }
    }
    None
}

/// The tag whose name starts at `name` (just after `<`, `</`, `&lt;` or `&lt;/`), when it
/// is one of the two; `Err` with what is wrong when it does not parse.
fn tag_at(
    text: &str,
    start: usize,
    name: usize,
    closing: bool,
    escaped: bool,
) -> Option<Result<Tag, String>> {
    let rest = &text[name..];
    let source = rest.starts_with(SOURCE);
    let len = if source { SOURCE.len() } else { NAME.len() };
    // `<tyr-events>`, `<tyr-event-sources>` and the like are not tyr's.
    let after = rest[len..].chars().next();
    if !after.is_none_or(|c| c.is_whitespace() || c == '/' || c == '>' || c == '&') {
        return None;
    }
    let from = name + len;
    let parsed = if escaped {
        match escaped_end(text, from) {
            None => Err("the tag is not closed with '&gt;'".to_string()),
            Some(end) => {
                let inner = decode_entities(&text[from..end]);
                parse_attrs(&inner, 0, closing).map(|(a, sc, _)| (a, sc, end))
            }
        }
    } else {
        // Up to the next tag at most: a value never closed is not looked for to the end
        // of the file at every tag.
        let limit = text[from..]
            .find("<tyr-event")
            .map_or(text.len(), |p| from + p);
        parse_attrs(&text[..limit], from, closing)
    };
    Some(parsed.map(|(attrs, self_closing, end)| Tag {
        start,
        source,
        closing,
        attrs,
        self_closing,
        end,
    }))
}

/// The tags of `text`; `xml`: read as XML, its comments skipped.
pub fn read(text: &str, xml: bool) -> Read {
    let mut out = Read::default();
    if !text.contains(NAME) {
        return out;
    }
    let lines = Lines::new(text);
    let comments = if xml { xml_comments(text) } else { Vec::new() };
    let mut comment = comments.iter().peekable();
    // The wrapping sources open, innermost last, and the last self-closing one.
    let mut open: Vec<usize> = Vec::new();
    let mut current: Option<usize> = None;
    let mut pos = 0;
    let issue = |out: &mut Read, at: usize, code: Code, message: String| {
        let (line, col) = lines.at(at);
        out.issues.push(Issue {
            line,
            col,
            code,
            message,
        });
    };
    while let Some(p) = text[pos..].find(NAME) {
        let name = pos + p;
        pos = name + NAME.len();
        let before = &text[..name];
        let (start, closing, escaped) = if before.ends_with("&lt;/") {
            (name - 5, true, true)
        } else if before.ends_with("&lt;") {
            (name - 4, false, true)
        } else if before.ends_with("</") {
            (name - 2, true, false)
        } else if before.ends_with('<') {
            (name - 1, false, false)
        } else {
            continue;
        };
        while comment.peek().is_some_and(|c| c.end <= start) {
            comment.next();
        }
        if comment.peek().is_some_and(|c| c.contains(&start)) {
            continue;
        }
        let tag = match tag_at(text, start, name, closing, escaped) {
            None => continue,
            Some(Err(why)) => {
                issue(&mut out, start, Code::MalformedTag, why);
                out.malformed = true;
                continue;
            }
            Some(Ok(t)) => t,
        };
        pos = tag.end;
        let (line, col) = lines.at(tag.start);
        let attrs: Vec<(String, String)> =
            (tag.attrs.into_iter()).map(|a| (a.name, a.value)).collect();
        match (tag.source, tag.closing) {
            // `</tyr-event>` after an event written as a pair: refused at its opening tag.
            (false, true) => {}
            (true, true) => match open.last() {
                Some(&s) if out.sources[s].escaped == escaped => {
                    open.pop();
                    out.sources[s].closed = true;
                    // After a wrapping source, an event needs a source of its own.
                    current = None;
                }
                // A closing tag in the other form (a test's output echoing one) closes
                // nothing.
                Some(_) => issue(
                    &mut out,
                    tag.start,
                    Code::StrayClose,
                    format!(
                        "</{SOURCE}> {} closes no <{SOURCE}> of its form: a source opened {} is closed the same way",
                        if escaped { "escaped" } else { "unescaped" },
                        if escaped { "unescaped" } else { "escaped" },
                    ),
                ),
                None => issue(
                    &mut out,
                    tag.start,
                    Code::StrayClose,
                    format!("</{SOURCE}> closes no <{SOURCE}>"),
                ),
            },
            (true, false) => {
                let nested = !open.is_empty();
                if nested {
                    let outer = out.sources[*open.last().unwrap_or(&0)].line;
                    issue(
                        &mut out,
                        tag.start,
                        Code::EventSourceNested,
                        format!(
                            "a <{SOURCE}> inside the wrapping one of line {outer}: a wrapping source holds events only; close it first"
                        ),
                    );
                }
                out.sources.push(Source {
                    line,
                    col,
                    attrs,
                    wrapping: !tag.self_closing,
                    closed: false,
                    nested,
                    escaped,
                });
                let i = out.sources.len() - 1;
                if tag.self_closing {
                    current = Some(i);
                } else {
                    open.push(i);
                }
            }
            (false, false) => {
                if !tag.self_closing {
                    issue(
                        &mut out,
                        tag.start,
                        Code::MalformedTag,
                        format!("an event is one self-closing tag: <{NAME} target=\"…\" …/>"),
                    );
                    continue;
                }
                // Inside a wrapping source, a self-closing one nested in it (refused above)
                // still names the run its events say they are from.
                let source = match (open.last(), current) {
                    (Some(&w), Some(c)) if c > w => Some(c),
                    (Some(&w), _) => Some(w),
                    (None, c) => c,
                };
                if source.is_none() {
                    issue(
                        &mut out,
                        tag.start,
                        Code::EventNoSource,
                        format!(
                            "no <{SOURCE}> comes before this event: nothing says which run it is from"
                        ),
                    );
                }
                out.events.push(Event {
                    line,
                    col,
                    attrs,
                    source,
                });
            }
        }
    }
    for &s in &open {
        let (line, col) = (out.sources[s].line, out.sources[s].col);
        out.issues.push(Issue {
            line,
            col,
            code: Code::EventSourceUnclosed,
            message: format!(
                "this <{SOURCE}> has no closing tag: the file may be cut short, so its events count as not concluded"
            ),
        });
    }
    out.issues.sort_by_key(|i| (i.line, i.col));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(r: &Read) -> Vec<(usize, Option<usize>, String)> {
        (r.events.iter())
            .map(|e| {
                let target = e.attrs.iter().find(|a| a.0 == "target");
                (e.line, e.source, target.map_or("", |t| &t.1).to_string())
            })
            .collect()
    }

    fn codes(r: &Read) -> Vec<(usize, Code)> {
        r.issues.iter().map(|i| (i.line, i.code)).collect()
    }

    /// <tyr-item id="0c7d3a6e-5a8e-4f61-9d0b-2b4c1e7f3a10" type="unittest">
    /// In a log, a self-closing source applies to the events after it until the next one,
    /// among lines of any other text, with CRLF line ends; an event before any source has
    /// none (`event-no-source`); `<tyr-events>` and a mention without `<` are not tags;
    /// a value's `&gt;` reads as `>`.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn log_form() {
        let text = concat!(
            "<tyr-event target=\"a\" status=\"passed\"/>\r\n",
            "build ok\r\n",
            "<tyr-event-source type=\"ci\" commit=\"8c92bf2\"/>\r\n",
            "[ RUN ] x <tyr-event target=\"b\" status=\"failed\" note=\"12 ms &gt; 10 ms\"/>\r\n",
            "<tyr-events> tyr-event target=\"z\"\r\n",
            "<tyr-event-source type=\"hil\"/>\r\n",
            "  <tyr-event target=\"c\" status=\"passed\" />\r\n",
        );
        let r = read(text, false);
        assert_eq!(r.sources.len(), 2);
        assert!(!r.sources[0].wrapping && !r.sources[1].wrapping);
        assert_eq!(
            events(&r),
            [
                (1, None, "a".into()),
                (4, Some(0), "b".into()),
                (7, Some(1), "c".into())
            ]
        );
        assert_eq!(r.events[1].col, 11);
        assert_eq!(r.events[1].attrs[2].1, "12 ms > 10 ms");
        assert_eq!(codes(&r), [(1, Code::EventNoSource)]);
    }

    /// <tyr-item id="5b2e8f14-9c3d-4a7e-b6f0-1d8a2c5e9b37" type="unittest">
    /// In XML, a wrapping source holds the events inside it; after it closes an event has
    /// no source; sources in any root element read; tags in a comment are skipped and in
    /// CDATA read; a source inside a wrapping one is `event-source-nested`, a wrapping one
    /// never closed `event-source-unclosed`, and its events are in a broken source.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn xml_form() {
        let text = concat!(
            "<?xml version=\"1.0\"?>\n",
            "<runs>\n",
            "<tyr-event-source type=\"ci\" commit=\"1\">\n",
            "  <tyr-event target=\"a\" status=\"passed\"/>\n",
            "  <!-- <tyr-event target=\"x\" status=\"passed\"/> -->\n",
            "  <![CDATA[ <tyr-event target=\"b\" status=\"passed\"/> <!-- ]]>\n",
            "</tyr-event-source>\n",
            "<tyr-event target=\"c\" status=\"passed\"/>\n",
            "<tyr-event-source type=\"ci\">\n",
            "  <tyr-event-source type=\"ci\"/>\n",
            "  <tyr-event target=\"d\" status=\"passed\"/>\n",
            "</runs>\n",
        );
        let r = read(text, true);
        assert_eq!(
            events(&r),
            [
                (4, Some(0), "a".into()),
                (6, Some(0), "b".into()),
                (8, None, "c".into()),
                (11, Some(2), "d".into())
            ]
        );
        assert!(r.sources[0].closed && !r.sources[1].closed && r.sources[2].nested);
        assert_eq!(
            codes(&r),
            [
                (8, Code::EventNoSource),
                (9, Code::EventSourceUnclosed),
                (10, Code::EventSourceNested)
            ]
        );
        assert!(!r.in_broken_source(0) && r.in_broken_source(3));
        // Not read as XML, the comment's tag counts.
        assert_eq!(read(text, false).events.len(), 5);
    }

    /// <tyr-item id="e3f1a9c2-7d4b-4e58-8a6c-0b9d2f4e1c75" type="unittest">
    /// Escaped tags, as a JUnit writer leaves them in `system-out`, read as the tags they
    /// escape, a value's doubly escaped `&amp;gt;` as `>` and a quoted `&gt;` as part of
    /// the value; an escaped wrapping source closes with an escaped closing tag; a tag
    /// that does not parse is `malformed-tag`, an event written as a pair too.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn escaped_form() {
        let text = concat!(
            "<system-out>&lt;tyr-event-source type=&quot;ci&quot;&gt;\n",
            "&lt;tyr-event target=&quot;a&quot; status=&quot;failed&quot; note=&quot;12 &amp;gt; 10&quot;/&gt;\n",
            "&lt;tyr-event target=&quot;b&quot; note=&quot;x &gt; y&quot;/&gt;\n",
            "&lt;/tyr-event-source&gt;</system-out>\n",
            "<tyr-event-source type=\"ci\"/>\n",
            "<tyr-event target=\"c\" status=passed/>\n",
            "<tyr-event target=\"d\"></tyr-event>\n",
        );
        let r = read(text, true);
        assert_eq!(
            events(&r),
            [(2, Some(0), "a".into()), (3, Some(0), "b".into())]
        );
        assert_eq!(r.events[0].attrs[2].1, "12 > 10");
        assert_eq!(r.events[1].attrs[1].1, "x > y");
        assert!(r.sources[0].wrapping && r.sources[0].closed);
        assert_eq!(
            codes(&r),
            [(6, Code::MalformedTag), (7, Code::MalformedTag)]
        );
    }

    /// <tyr-item id="05de07f4-2f89-41be-82ff-5c6e87d81010" type="unittest">
    /// What could make a pass wrong or a read slow: a malformed tag makes every event of
    /// its file unsound (it may have been a failure); a closing tag in the other form
    /// (escaped inside a raw source) closes nothing; an escaped value with characters of
    /// several bytes reads; a column after many tags on one line counts characters; and
    /// many values never closed on one long line are read in linear time.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_could_make_a_pass_wrong() {
        let text = concat!(
            "<tyr-event-source type=\"ci\">\n",
            "<tyr-event target=\"a\" status=\"passed\"/>\n",
            "<tyr-event target=\"a\" status=\"failed\" note=\"said \"no\" here\"/>\n",
            "<system-out>&lt;/tyr-event-source&gt;</system-out>\n",
            "</tyr-event-source>\n",
        );
        let r = read(text, false);
        assert!(r.malformed && r.in_broken_source(0));
        assert_eq!(codes(&r), [(3, Code::MalformedTag), (4, Code::StrayClose)]);
        assert!(r.sources[0].closed, "closed by its own form, on line 5");
        let r = read(
            "&lt;tyr-event-source type=&quot;é&quot;/&gt; &lt;tyr-event target=&quot;ü&quot; note=&quot;日本&quot;/&gt;",
            false,
        );
        assert_eq!((r.issues.len(), r.events[0].col), (0, 46));
        assert_eq!(r.events[0].attrs[1].1, "日本");
        let many = "é<tyr-event target=\"x\"/>".repeat(20_000);
        let start = std::time::Instant::now();
        let r = read(&many, false);
        assert_eq!(
            (r.events.len(), r.events[19_999].col),
            (20_000, 19_999 * 24 + 2)
        );
        let open = "<tyr-event target=\"x".repeat(20_000);
        let r = read(&open, false);
        assert_eq!(r.issues.len(), 20_000);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
