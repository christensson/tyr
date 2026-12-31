//! Items that are not read for the way they are written, not for a mistake in a tag: one in a
//! code block that is no tag block, where a document shows examples, one in comment lines that
//! tyr takes for text of a string, and all of a file whose lines end as on old Macs.

use std::collections::HashSet;
use std::ops::Range;

use super::{Code, Diagnostic, LineIndex, Severity};
use crate::formats::Views;
use crate::parse;

const ITEM: &[u8] = b"tyr-item";

/// Whether the only line ends of `text` are CR, but for its last, and it holds a tyr tag: tyr
/// takes it for one line, so its tags and headings do not stand where they seem to.
pub(crate) fn old_mac(text: &str) -> bool {
    let b = text.trim_end().as_bytes();
    memchr::memchr(b'\n', b).is_none()
        && memchr::memchr(b'\r', b).is_some()
        && memchr::memmem::find(b, b"<tyr-").is_some()
}

/// What is wrong with such a file.
pub(crate) const OLD_MAC: &str =
    "the file has old Mac line ends (CR): its items are not read; save it with LF line ends";

/// Where an item opens in a code block that is no tag block and closes in another one, or
/// outside: an example stands in one block, whole. As a document has it, so that half an item,
/// a tag alone, one with a made-up id, one that is read as well, and one in the text of an item
/// are examples too.
pub(super) fn not_read(
    rel: &str,
    text: &str,
    views: &Views,
    items: &[parse::RawItem],
    index: &LineIndex,
) -> Vec<Diagnostic> {
    if views.examples.is_empty() {
        return Vec::new();
    }
    let scan = views.scan.as_bytes();
    let mut out = Vec::new();
    // The blocks from here on, and the item that opened last in one of them.
    let mut blocks = views.examples.iter().enumerate().peekable();
    let mut open: Option<(usize, usize, uuid::Uuid)> = None;
    let ids = std::cell::OnceCell::new();
    let is_read = |id: &uuid::Uuid| {
        let all = || -> HashSet<uuid::Uuid> {
            (items.iter().filter_map(|i| i.attr("id")))
                .filter_map(|i| uuid::Uuid::parse_str(i).ok())
                .collect()
        };
        ids.get_or_init(all).contains(id)
    };
    // The block looked through for a tag block that it shows: how far, and whether one is there.
    let mut looked = (usize::MAX, 0, false);
    // Items that are read, in which the text stands.
    let mut read = 0usize;
    for name in memchr::memmem::find_iter(text.as_bytes(), ITEM) {
        #[cfg(test)]
        crate::growth::step();
        let (closing, at) = match text.as_bytes()[..name] {
            [.., b'<', b'/'] => (true, name - 2),
            [.., b'<'] => (false, name - 1),
            _ => continue,
        };
        while blocks.next_if(|(_, b)| b.content.end <= at).is_some() {}
        let block = blocks.peek().filter(|(_, b)| b.content.contains(&at));
        match (block, closing) {
            // Not read, nor in a block: a code span.
            (None, _) if scan[at] != b'<' => {}
            (Some((k, b)), false) => {
                if looked.0 != *k {
                    looked = (*k, b.content.start, false);
                }
                looked.2 = looked.2 || shows_tag_block(&text[looked.1..at]);
                looked.1 = at;
                open = (opens(text, at, &b.content).filter(|_| !looked.2))
                    .filter(|id| read == 0 && !is_read(id))
                    .map(|id| (*k, at, id));
            }
            (None, false) => {
                let tag = parse::parse_attrs(&views.scan, name + ITEM.len(), false);
                read += usize::from(!matches!(tag, Ok((_, true, _))));
                open = None;
            }
            (None, true) if read > 0 => {
                read -= 1;
                open = None;
            }
            (block, true) => {
                let Some((k, tag, _)) = open.take() else {
                    continue;
                };
                if block.is_some_and(|(j, _)| *j == k) {
                    continue;
                }
                let says = text[views.examples[k].info.clone()].trim();
                let says = match says {
                    "" => "nothing".to_string(),
                    says => format!("\"{says}\""),
                };
                let (line, col) = index.pos(text, tag);
                out.push(Diagnostic {
                    item: None,
                    file: rel.to_string(),
                    line,
                    col,
                    severity: Severity::Warning,
                    code: Code::ItemNotRead,
                    message: format!(
                        "this <tyr-item> is taken for an example, since its code block says \
                         {says}, not \"xml tyr\": write ```xml tyr at both of its blocks. If it \
                         is an example, close it in the same block"
                    ),
                });
            }
        }
    }
    out
}

/// The languages whose strings tyr reads only roughly: a regular expression, the text of a page,
/// a quote escaped as one server alone has it can open a string where the language has none.
const ROUGH: [&str; 8] = [
    "shell", "kotlin", "js", "ts", "csharp", "swift", "lua", "sql",
];

/// Where a string literal over several lines of such a language holds a whole item with an id,
/// in a block comment or each of its lines starting with a comment's mark: the string may be none. Not in one that
/// never closes, which is told as that.
pub(super) fn in_strings(
    rel: &str,
    text: &str,
    views: &Views,
    format: &dyn crate::formats::Format,
    index: &LineIndex,
) -> Vec<Diagnostic> {
    let Some(spec) = format.comments().filter(|_| ROUGH.contains(&format.name())) else {
        return Vec::new();
    };
    let scan = views.scan.as_bytes();
    let opens_unread = |at: &usize| scan[*at] != b'<';
    let mut tags = memchr::memmem::find_iter(text.as_bytes(), b"<tyr-item")
        .filter(opens_unread)
        .peekable();
    if tags.peek().is_none() {
        return Vec::new();
    }
    let marks: Vec<String> = (spec.styles().iter())
        .map(|s| s.name().to_string())
        .chain(
            spec.block
                .iter()
                .any(|b| b.star_continuation)
                .then(|| "*".into()),
        )
        .collect();
    let marked = |line: &str| {
        let line = line.trim_start();
        line.trim().is_empty() || marks.iter().any(|m| line.starts_with(m.as_str()))
    };
    let mut out = Vec::new();
    let mut close = 0;
    for s in crate::formats::comment::comment_ranges(spec, text).1 {
        while tags.next_if(|at| *at < s.start).is_some() {}
        if views.unclosed.is_some_and(|u| u.at == s.start) {
            break;
        }
        // Whether a block comment is open in the string, as far as it is looked through.
        let (mut looked, mut block) = (s.start, false);
        while let Some(at) = tags.next_if(|at| *at < s.end) {
            #[cfg(test)]
            crate::growth::step();
            if close < at {
                // Also past the string, which a quote of the tag itself may end.
                match memchr::memmem::find(&text.as_bytes()[at..], b"</tyr-item>") {
                    Some(p) => close = at + p,
                    None => return out,
                }
            }
            for b in &spec.block {
                let last = |mark: &str| text[looked..at].rfind(mark);
                let marks = (last(&b.open), last(&b.close));
                if marks != (None, None) {
                    block = marks.0 > marks.1;
                }
            }
            looked = at;
            // One that opens within it is no item.
            if tags.peek().is_some_and(|next| *next < close) {
                continue;
            }
            let top = text[..at].rfind('\n').map_or(0, |p| p + 1);
            let lines = &text[top..close];
            if s.start >= top
                || !lines.contains('\n')
                || !block && !lines.lines().all(marked)
                || opens(text, at, &(at..close)).is_none()
            {
                continue;
            }
            let (line, col) = index.pos(text, at);
            let (opener, _) = index.pos(text, s.start);
            out.push(Diagnostic {
                item: None,
                file: rel.to_string(),
                line,
                col,
                severity: Severity::Warning,
                code: Code::ItemNotRead,
                message: format!(
                    "this <tyr-item> is not read: tyr takes its lines for text of the string that \
                     opens on line {opener}. If it is a comment, a quote above it is read wrongly: \
                     move the item above that line, or write the quote in another way. If it is \
                     text, write no whole id in it"
                ),
            });
        }
    }
    out
}

/// The id of the item that the tag at `at` of the code block `block` opens as a document has
/// one: with a real id, not self-closing.
fn opens(text: &str, at: usize, block: &Range<usize>) -> Option<uuid::Uuid> {
    let end = at + ITEM.len() + 1;
    let Ok((attrs, false, _)) = parse::parse_attrs(&text[..block.end], end, false) else {
        return None;
    };
    let id = attrs.iter().find(|a| a.name == "id")?;
    let id = uuid::Uuid::parse_str(id.value.trim()).ok()?;
    (!id.is_nil()).then_some(id)
}

/// Whether a line of `text` opens a tag block.
fn shows_tag_block(text: &str) -> bool {
    #[cfg(test)]
    crate::growth::step_by(text.len());
    text.lines().any(|l| {
        let l = l.trim_start();
        let info = l.trim_start_matches(['`', '~']);
        l.len() - info.len() >= 3 && crate::formats::is_tag_block_info(info)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use crate::scan::scan_text;

    fn scan(name: &str, text: &str) -> (usize, Vec<(usize, String)>) {
        let model = "items:\n  - name: req\n    files: [markdown, rust]\n";
        let model = Model::from_str(model, "/p".as_ref(), "/p/tyr-model.yaml".as_ref()).unwrap();
        let path = std::path::Path::new("/p").join(name);
        let fs = scan_text(&model, &path, name, text).unwrap();
        let told = (fs.diagnostics.iter())
            .filter(|d| d.code == Code::ItemNotRead)
            .map(|d| (d.line, d.message.clone()))
            .collect();
        (fs.items.len(), told)
    }

    const ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    /// An item as a document has it, its blocks opened by `first` and `last`.
    fn item(first: &str, last: &str) -> String {
        let end = |f: &str| {
            f.trim_start()
                .split(|c| c != '`' && c != '~')
                .next()
                .unwrap()
                .to_string()
        };
        format!(
            "{first}\n<tyr-item id=\"{ID}\" type=\"req\">\n{}\n\n### A\n\nText.\n\n{last}\n\
             </tyr-item>\n{}\n",
            end(first),
            end(last)
        )
    }

    /// <tyr-item id="d00b4eea-596e-4a7f-a1c2-bcd5c1741400" type="unittest">
    /// An item in code blocks that are no tag blocks is told at its tag, with what the block
    /// says: another word, none, `tyr` alone, `~~~`, the first block alone, CR LF, after an
    /// item that is read and after an example.
    /// <tyr-link type="verifies" target="9bf6d0f6-cf22-4aa1-9898-f76ef6b8678d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_in_another_block_is_told() {
        for (text, items, line, says) in [
            (item("```xml", "```xml"), 0, 2, "\"xml\""),
            (item("```", "```"), 0, 2, "nothing"),
            (item("```tyr", "```tyr"), 0, 2, "\"tyr\""),
            (item("~~~~ xml", "~~~~ xml"), 0, 2, "\"xml\""),
            (item("  ```tyr xml", "```tyr xml"), 0, 2, "\"tyr xml\""),
            (item("```xml", "```xml tyr"), 0, 2, "\"xml\""),
            (
                item("```xml", "").replace("\n\n\n", "\n\n"),
                0,
                2,
                "\"xml\"",
            ),
            (
                item("```xml", "```xml").replace('\n', "\r\n"),
                0,
                2,
                "\"xml\"",
            ),
            (
                item("```xml tyr", "```xml tyr").replace("0001\"", "0002\"")
                    + "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000003\" type=\"req\"/>\n"
                    + "```xml\n<tyr-item id=\"…\" type=\"req\">\nText.\n</tyr-item>\n```\n"
                    + &item("```xml", "```xml"),
                2,
                19,
                "\"xml\"",
            ),
        ] {
            let (n, told) = scan("a.md", &text);
            assert_eq!(n, items, "{text}");
            let message = format!(
                "this <tyr-item> is taken for an example, since its code block says {says}, not \
                 \"xml tyr\": write ```xml tyr at both of its blocks. If it is an example, close \
                 it in the same block"
            );
            assert_eq!(told, [(line, message)], "{text}");
        }
    }

    /// <tyr-item id="05c6c449-495b-4b20-aa48-6c8bfcf88dfc" type="unittest">
    /// What a document shows as an example is not told: an item whole in its block, also with
    /// nested fences, two of them, in a list and in a quote; half an item with no end in the
    /// file, with a made-up id, self-closing, inside a tag block that is shown, in the text of
    /// an item, in a code span, and of an item that the file has; and no fence of a comment in a
    /// source file.
    /// <tyr-link type="verifies" target="9bf6d0f6-cf22-4aa1-9898-f76ef6b8678d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_example_is_not_told() {
        let whole = format!("<tyr-item id=\"{ID}\" type=\"req\">\nText.\n</tyr-item>\n");
        let open = format!("<tyr-item id=\"{ID}\" type=\"req\">\n");
        let block = |info: &str, text: &str| format!("```{info}\n{text}```\n\n");
        let close = block("xml", "</tyr-item>\n");
        let indented = |by: &str, text: &str| -> String {
            text.lines().map(|l| format!("{by}{l}\n")).collect()
        };
        for text in [
            block("xml", &whole),
            block("xml", &whole) + &block("rust", &indented("/// ", &whole)),
            block("xml", &format!("{whole}{whole}")) + &close,
            format!("````markdown\n{}````\n", item("```xml tyr", "```xml tyr")),
            format!("~~~\n{}~~~\n", item("```xml", "```xml")),
            format!("- One:\n\n{}", indented("  ", &block("xml", &whole))),
            indented("> ", &block("xml", &whole)),
            // Half of one.
            block("xml", &open),
            format!(
                "Open it:\n\n{}and close it with `</tyr-item>`.\n",
                block("xml", &open)
            ),
            block("xml", &open) + &block("xml", &whole),
            block("xml", &open.replace(ID, "8b8e724f-…")) + &close,
            block(
                "xml",
                &open.replace(ID, "00000000-0000-0000-0000-000000000000"),
            ) + &close,
            block("xml", &open.replace(&format!("id=\"{ID}\" "), "")) + &close,
            block("xml", &open.replace("\">", "\"/>")) + &close,
            format!("````\n{}````\n", block("xml tyr", &open)) + &close,
            block("", "</tyr-item>\n") + &block("", "</tyr-items>\n<tyr-items>\n"),
        ] {
            for text in [text.clone(), text.replace('\n', "\r\n")] {
                assert_eq!(scan("a.md", &text).1, [], "{text}");
            }
        }
        // In an item's text, whose end is no end of the example; and beside the item itself.
        let half = block("xml", &open);
        let other = ID.replace("0001", "0002");
        let text = format!(
            "<tyr-item id=\"{other}\" type=\"req\">\nWrite:\n\n{half}and\n\n{close}</tyr-item>\n"
        );
        assert_eq!(scan("a.md", &text), (1, vec![]), "{text}");
        let text = format!("{whole}\n{half}{close}");
        assert_eq!(scan("a.md", &text), (1, vec![]), "{text}");
        let text = indented("/// ", &item("```xml", "```xml")) + "fn a() {}\n";
        assert_eq!(scan("a.rs", &text), (0, vec![]), "{text}");
    }

    /// <tyr-item id="6f1189d8-543c-412a-a8d0-c0a1e1568a50" type="unittest">
    /// A file whose lines all end in CR, but for a last LF, is told at its first line, with tags in any style and in
    /// a source file, and nothing of it is read; not one with a tag and LF or CR LF line ends,
    /// also with a lone CR in it, one on a single line, nor one without a tag.
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_with_old_mac_line_ends_is_told() {
        let fenced = item("```xml tyr", "```xml tyr");
        let hidden = format!("<tyr-item id=\"{ID}\" type=\"req\">\nText.\n</tyr-item>\n");
        let code: String = hidden.lines().map(|l| format!("// {l}\n")).collect();
        for (name, text) in [("a.md", &fenced), ("a.md", &hidden), ("a.rs", &code)] {
            let mac = text.replace('\n', "\r");
            for mac in [mac.clone(), mac + "\n"] {
                let told = (0, vec![(1, OLD_MAC.to_string())]);
                assert_eq!(scan(name, &mac), told, "{name}: {text}");
            }
            for right in [
                text.clone(),
                text.replace('\n', "\r\n"),
                text.replace("Text.", "Te\rxt."),
            ] {
                assert_eq!(scan(name, &right), (1, vec![]), "{name}: {right}");
            }
        }
        assert_eq!(scan("a.md", &hidden.replace('\n', " ")).0, 1);
        assert_eq!(scan("a.md", "One\rtwo <tyr>\r"), (0, vec![]));
    }

    /// <tyr-item id="bb6fa09f-1047-4010-928d-8bd429c2da19" type="unittest">
    /// Looking for items in code blocks takes work that grows with the file: sixteen times as
    /// many examples, items and items in the wrong blocks, or whole items in one block, take less than 64 times the steps
    /// and allocations.
    /// <tyr-link type="verifies" target="9bf6d0f6-cf22-4aa1-9898-f76ef6b8678d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_blocks_take_linear_time() {
        use crate::growth::{LIMIT, growth};
        let text = |n: usize| -> String {
            let of = |k: usize, i: usize| ID.replace("00000001", &format!("{:08}", 4 * i + k));
            (0..n)
                .map(|i| {
                    let right = item("```xml tyr", "```xml tyr").replace(ID, &of(1, i));
                    let wrong = item("```xml", "```xml").replace(ID, &of(2, i));
                    format!("{right}\n{wrong}\n```\n<tyr-item id=\"…\">\n</tyr-item>\n```\n\n")
                })
                .collect()
        };
        let run = |t: &str, n| assert_eq!(scan("a.md", t).1.len(), n);
        let (small, large) = (text(50), text(800));
        let g = growth(150, || run(&small, 50), || run(&large, 800));
        assert!(g.ratio() < LIMIT, "{g}");
        // All of them in one block.
        let one = |n: usize| -> String {
            let whole = (0..n).map(|i| {
                let id = ID.replace("00000001", &format!("{i:08}"));
                format!("<tyr-item id=\"{id}\" type=\"req\">\nText.\n</tyr-item>\n")
            });
            format!("```xml\n{}```\n", whole.collect::<String>())
        };
        let (small, large) = (one(50), one(800));
        let g = growth(50, || run(&small, 0), || run(&large, 0));
        assert!(g.ratio() < LIMIT, "{g}");
    }

    /// <tyr-item id="b9e61f27-0d4c-4b8a-97a3-5c2e8d7f1046" type="unittest">
    /// In a language whose strings are read only roughly, an item in comment lines that a string
    /// over several lines takes is told at its tag, with the line the string opens on: after a
    /// regular expression, in a block comment, in a here-document, several of them, with CR LF.
    /// Not told: one read, one without marks before its lines, without an id, without an end or on
    /// one line, one in a string that nothing closes, and one in a Python or Rust string.
    /// <tyr-link type="verifies" target="8e721373-ecee-409d-b970-4d04673ed49a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_in_a_string_is_told() {
        let told = |name: &str, text: &str| {
            let yaml = "items:\n  - name: req\n";
            let model = Model::from_str(yaml, "/p".as_ref(), "/p/tyr-model.yaml".as_ref());
            let path = std::path::Path::new("/p").join(name);
            let fs = scan_text(&model.unwrap(), &path, name, text).unwrap();
            (fs.diagnostics.iter())
                .filter(|d| d.code == Code::ItemNotRead)
                .map(|d| (d.line, d.message.contains("opens on line 1.")))
                .collect::<Vec<_>>()
        };
        let item = |mark: &str| {
            format!("{mark} <tyr-item id=\"{ID}\" type=\"req\">\n{mark} A\n{mark} </tyr-item>\n")
        };
        let (js, sh) = (item("//"), item("#"));
        let block = format!("/** <tyr-item id=\"{ID}\" type=\"req\">\n * A\n * </tyr-item> */\n");
        for (name, text, lines) in [
            ("a.ts", format!("x = /`/;\n{js}y = /`/;\n"), vec![2]),
            ("a.js", format!("x = /`/;\n{js}{js}y = /`/;\n"), vec![2, 5]),
            ("a.ts", format!("x = /`/;\n{block}y = `;\n"), vec![2]),
            ("a.sh", format!("cat <<EOF >a.py\n{sh}EOF\n"), vec![2]),
            (
                "a.sql",
                format!("x 'it\\'s';\n{}y 'z\n';\n", item("--")),
                vec![2],
            ),
            // The quote of the tag itself ends the string; no mark on the lines but `/*`.
            (
                "a.sql",
                format!("x 'it\\'s';\n/*\n{}*/\ny 'z\n';\n", item("")),
                vec![3],
            ),
            ("a.sh", format!("x \"$[ \\\"\n{sh}"), vec![2]),
            ("a.ts", format!("x = `a`;\n{js}y = `b`;\n"), vec![]),
            ("a.ts", format!("x = `\n{}`;\n", item("")), vec![]),
            (
                "a.ts",
                format!("x = `\n{}`;\n", js.replace(ID, "${id}")),
                vec![],
            ),
            (
                "a.ts",
                format!("x = `\n{}`;\n", js.replace("</tyr-item>", "")),
                vec![],
            ),
            (
                "a.ts",
                format!("x = `\n{}`;\n", js.replace("\n// ", " ")),
                vec![],
            ),
            ("a.ts", format!("x = `\n{js}"), vec![]),
            ("a.py", format!("x = \"\"\"\n{sh}\"\"\"\n"), vec![]),
            ("a.rs", format!("let x = \"\n{js}\";\n"), vec![]),
        ] {
            let want: Vec<_> = lines.into_iter().map(|l| (l, true)).collect();
            assert_eq!(told(name, &text), want, "{name}: {text}");
            assert_eq!(
                told(name, &text.replace('\n', "\r\n")),
                want,
                "{name}: {text}"
            );
        }
    }
}
