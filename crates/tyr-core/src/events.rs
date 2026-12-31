//! Reading events from a run's files (ADR 0044): `<tyr-event-source>` and `<tyr-event>`
//! tags anywhere in a text, whatever its format, also XML-escaped (`&lt;tyr-event …/&gt;`,
//! as JUnit writers escape `system-out`). Only the tags: what they mean comes from the
//! model, in `api::events`.
//!
//! A self-closing source applies to the events after it, until the next source (a log);
//! a wrapping one to the events inside it (an XML document). In a file read as XML
//! ([`is_xml`]), tags inside `<!-- … -->` are skipped and tags in CDATA sections read.
//! `events/misspelt.rs`: the tags that were meant to be one of the two and are not read.

use std::ops::Range;

use crate::diagnostic::Code;
use crate::parse::{AttrSpan, EVENT as NAME, EVENT_SOURCE as SOURCE, decode_entities, parse_attrs};

mod misspelt;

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
    /// A tag of tyr's that does not parse or is misspelt, or a comment never closed: an event
    /// there may have failed, or a source was lost, so no event of the file is relied on.
    pub malformed: bool,
}

impl Read {
    /// Whether the event at `i` is in a source that is nested, or that was never closed,
    /// or in a file of which something is lost ([`Read::malformed`]): what it says cannot be relied on.
    pub fn in_broken_source(&self, i: usize) -> bool {
        self.malformed
            || (self.events[i].source).is_some_and(|s| {
                let s = &self.sources[s];
                s.nested || (s.wrapping && !s.closed)
            })
    }
}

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

/// Whether a file `name` with `text` is read as XML, its comments skipped: named `.xml`, or
/// starting with `<` (`.trx`, `.junit`, …). Not a log that starts with a self-closing source or
/// an event: XML has one root, and what follows a `<!--` that a test printed there counts; nor
/// one whose first `<` starts no tag, as `<6> boot` of a kernel's log.
pub fn is_xml(name: &std::path::Path, text: &str) -> bool {
    if (name.extension()).is_some_and(|e| e.eq_ignore_ascii_case("xml")) {
        return true;
    }
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let first = || tag_at(text, 0, 1, false, false);
    let name = |c: char| c.is_alphabetic() || matches!(c, '_' | ':' | '?' | '!');
    (text.strip_prefix('<')).is_some_and(|t| t.starts_with(name))
        && !(text[1..].starts_with(NAME)
            && matches!(first(), Some(Ok(t)) if t.self_closing && !t.closing))
}

/// The comments of an XML text, `<!-- … -->` outside CDATA sections, and those that hide what
/// they were not meant to, with what is wrong: never closed, or closed only by the end of
/// another one started in it, with an event between.
fn xml_comments(text: &str) -> (Vec<Range<usize>>, Vec<(usize, &'static str)>) {
    let mut out = Vec::new();
    let mut open = Vec::new();
    let mut i = 0;
    while let Some(p) = text[i..].find("<!") {
        let at = i + p;
        let rest = &text[at..];
        if let Some(body) = rest.strip_prefix("<!--") {
            let end = body.find("-->");
            match end {
                None => open.push((
                    at,
                    "this comment is never closed, so what follows it is not read",
                )),
                // (After the last one opened in it, an event is commented out as it was meant.)
                Some(e) if body[..e].rfind("<!--").is_some_and(|i| body[..i].contains(NAME)) => {
                    open.push((
                    at,
                    "this comment is not closed before another one starts, so what stands between them is not read",
                    ))
                }
                Some(_) => {}
            }
            let end = end.map_or(text.len(), |e| at + 4 + e + 3);
            out.push(at..end);
            i = end;
        } else if rest.starts_with("<![CDATA[") {
            i = rest.find("]]>").map_or(text.len(), |e| at + e + 3);
        } else {
            i = at + 2;
        }
    }
    (out, open)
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
    let lines = Lines::new(text);
    let (comments, open_comments) = match xml {
        true => xml_comments(text),
        false => Default::default(),
    };
    let mut read: Vec<Range<usize>> = Vec::new();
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
        read.push(tag.start..tag.end);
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
    // A file that names no event at all has lost none.
    if text.contains(NAME) {
        for (at, why) in open_comments {
            issue(&mut out, at, Code::MalformedTag, why.to_string());
            out.malformed = true;
        }
    }
    for (at, why) in misspelt::find(text, &read, &comments) {
        issue(&mut out, at, Code::UnknownTag, why);
        out.malformed = true;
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

    /// <tyr-item id="26dfd3d3-ed39-46bb-b956-1822ed3284fc" type="unittest">
    /// A file is XML by its name (`.xml`) or by its first character, `<`, but for one that starts
    /// with a self-closing source or an event, raw, over several lines, or after a byte order
    /// mark and blank lines, or whose `<` is followed by what starts no tag (`<6> boot`): a log,
    /// in which a `<!--` that a test printed hides nothing. One that starts with a wrapping source,
    /// a declaration, a comment or another tag, after a byte order mark or blanks too, is XML.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_xml() {
        let is = |name: &str, text: &str| is_xml(std::path::Path::new(name), text);
        let source = "<tyr-event-source type=\"ci\"/>";
        for log in [
            source.to_string(),
            format!("\u{feff}\r\n  {source}\r\n"),
            "<tyr-event-source\n  type=\"ci\"\n  note=\"a > b\"\n/>".into(),
            "<tyr-event target=\"a\"/>".into(),
            "[ RUN ] <!--".into(),
            "&lt;tyr-event-source type=&quot;ci&quot;/&gt;".into(),
            "<6> boot".into(),
            "\u{feff}\n<6>[    0.000000] boot".into(),
            "< 12:00 > start".into(),
            "<<< start".into(),
            "<-- sent".into(),
            "<".into(),
        ] {
            assert!(!is("run.log", &log), "{log}");
            assert!(is("run.XML", &log), "{log}");
        }
        for xml in [
            "<?xml version=\"1.0\"?>",
            "<TestRun>",
            "<tyr-event-source type=\"ci\">",
            "<tyr-events><tyr-event target=\"a\"/>",
            "<!-- by hand --><tyr-event-source type=\"ci\"/>",
            "\u{feff}<?xml version=\"1.0\"?>",
            "\u{feff}\r\n \t<TestRun>",
            "<_run>",
            "<:run>",
            "<ns:run>",
            "<\u{e9}preuve>",
        ] {
            assert!(is("run.trx", xml), "{xml}");
        }
    }

    /// <tyr-item id="d7c94145-3b67-4c3e-bcca-88c05b4c641c" type="unittest">
    /// In a file read as XML that names an event, a comment never closed is a `malformed-tag` at
    /// its `<!--`, and no event of the file is relied on; so is one closed only by the end of
    /// another started in it, with an event between. Nothing is said of a closed one, of `<!--`
    /// in CDATA or escaped, of one in a file without events, nor in a log.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_comment_never_closed() {
        let head = "<tyr-event-source type=\"ci\">\n<tyr-event target=\"a\"/>\n";
        let end = "</tyr-event-source>\n";
        let failed = "<tyr-event target=\"a\" status=\"failed\"/>";
        for (body, line) in [
            (format!("{end}<!-- cut"), 4),
            (format!("{end}<!-- a --> <!-- cut {failed}"), 4),
            (format!("<!-- one {failed}\n<!-- two -->\n{end}"), 3),
        ] {
            let r = read(&format!("{head}{body}"), true);
            assert_eq!(codes(&r), [(line, Code::MalformedTag)], "{body}");
            assert!(r.malformed && r.in_broken_source(0), "{body}");
        }
        for body in [
            format!("<!-- {failed} -->\r\n{end}"),
            format!("<![CDATA[ <!-- ]]>\n{end}"),
            format!("&lt;!-- \n{end}"),
            format!("<!-- one <!-- two -->\n{end}"),
            format!("<!-- one <!-- {failed} -->\n{end}"),
        ] {
            let r = read(&format!("{head}{body}"), true);
            assert!(
                r.issues.is_empty() && !r.malformed,
                "{body}: {:?}",
                r.issues
            );
        }
        assert!(read("<a>\n<!-- cut", true).issues.is_empty());
        let log = read(&format!("{head}<!-- {failed}\n{end}"), false);
        assert_eq!((log.events.len(), log.issues.len()), (2, 0));
    }

    /// <tyr-item id="d0631dc8-2e04-46d3-9956-4777c0c6ad1f" type="unittest">
    /// A tag that was meant to be an event or a source and is not read is an `unknown-tag` at its
    /// place, once for each name and form with the number of the others, and no event of the file
    /// is relied on: in other letters, with `_`, a letter off or two swapped, raw or escaped, or the right name after a `<` written as a number. Nothing is said without the attribute it
    /// needs, of `<tyr-events>` as a root, of a name further off, of a log quoted in a log, in a
    /// comment of XML or in a value of a tag that is read.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
    /// </tyr-item>
    #[test]
    fn misspelt_tags() {
        let head = "<tyr-event-source type=\"ci\"/>\r\n<tyr-event target=\"a\"/>\r\n";
        for (tag, said) in [
            ("<tyr-evnt target=\"a\"/>", "did you mean `<tyr-event>`?"),
            ("<tyr-evetn target=\"a\"/>", "did you mean `<tyr-event>`?"),
            ("<TYR-EVENT TARGET='a'/>", "did you mean `<tyr-event>`?"),
            (
                "<tyr_event note=\"1 > 0\"\n target = \"a\"/>",
                "`<tyr-event>`?",
            ),
            ("<try-event target=\"a\"/>", "`<tyr-event>`?"),
            ("<tyr-event-sorce type=\"ci\">", "`<tyr-event-source>`?"),
            ("<tyr-event_source type=\"ci\"/>", "`<tyr-event-source>`?"),
            (
                "&lt;tyr-evnt note=&quot;1 &gt; 0&quot; target=&quot;a&quot;/&gt;",
                "`<tyr-event>`?",
            ),
            (
                "&#60;tyr-event target=&#34;a&#34;/&#62;",
                "write `&lt;tyr-event`",
            ),
            (
                "&#x3C;tyr-event-source type='ci'/>",
                "write `&lt;tyr-event-source`",
            ),
            ("&#060;tyr-evnt target='a'/>", "write `&lt;tyr-event`"),
            ("<tyr-evnt note=\"1 < 2\" target=\"a\"/>", "`<tyr-event>`?"),
            (
                "<tyr-evnt status=\"failed\"target=\"a\"/>",
                "`<tyr-event>`?",
            ),
            ("<tyr-evnt status=\"failed target=\"a\"/>", "`<tyr-event>`?"),
            ("<tyr-event: target=\"a\"/>", "may follow the name"),
            (
                "\\u003ctyr-event target=\\\"a\\\"/\\u003e",
                "write `<tyr-event`",
            ),
        ] {
            for xml in [false, true] {
                let r = read(&format!("{head}x {tag} {tag}\r\n"), xml);
                assert_eq!(codes(&r), [(3, Code::UnknownTag)], "{tag}");
                let i = &r.issues[0];
                assert!(i.message.contains(said), "{tag}: {}", i.message);
                assert!(i.message.contains("(1 more"), "{tag}: {}", i.message);
                assert!(i.col == 3 && r.in_broken_source(0), "{tag}");
            }
        }
        for text in [
            "<tyr-events><tyr-event target=\"a\"/></tyr-events>",
            "<tyr-events type=\"all\">",
            "<tyr-evnt> target=\"a\"",
            "<tyr-evnt <a target=\"a\"/>",
            "<tyr-events note=\"1 < 2\"><a target=\"a\"/>",
            "\\u003ctyr-events\\u003e target=\\\"a\\\"",
            "tyr-evnt target=\"a\" of the tyr-event",
            "<tyr-item target=\"a\"/> <tyr-link type=\"a\" target=\"b\"/>",
            "<my-event-source type=\"a\"/> <event target=\"a\"/> <tyr-agent target=\"a\"/>",
            "&amp;lt;tyr-evnt target=\"a\"/&amp;gt; &amp;#60;tyr-event target=\"a\"/>",
            "&#61;tyr-event target=\"a\"/>",
            "<tyr-event target=\"a\" note=\"said &lt;tyr-evnt target='b'/>\"/>",
        ] {
            let r = read(&format!("{head}{text}\r\n"), false);
            assert!(
                r.issues.is_empty() && !r.malformed,
                "{text}: {:?}",
                r.issues
            );
        }
        let r = read(
            &format!("<r>{head}<!-- <tyr-evnt target=\"a\"/> --></r>"),
            true,
        );
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        // Also where nothing else in the file names an event.
        assert!(read("<tyr-evnt target=\"a\"/>", false).malformed);
    }

    /// <tyr-item id="44ac3e47-62a5-40c2-a37c-fbda341ab79e" type="unittest">
    /// Reading grows with the length of the file and not with its square, in one long line of
    /// misspelt tags, of those with a value never closed, and of raw and escaped ones mixed.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn misspelt_tags_are_found_in_linear_time() {
        for tag in [
            "é<tyr-evnt target=\"x\"/>",
            "é<tyr-evnt note=\"x",
            "é&lt;tyr-evnt note=&quot;x <b> &#60;tyr-event ",
        ] {
            let work = |n: usize| {
                let text = tag.repeat(n);
                move || assert!(read(&text, false).events.is_empty())
            };
            let g = crate::growth::growth(625, work(625), work(10_000));
            assert!(g.ratio() < crate::growth::LIMIT, "{tag}: {g}");
        }
    }
}
