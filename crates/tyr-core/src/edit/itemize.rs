//! Items made of a document's text where it stands, and turned back into text (ADR 0039).

use super::*;
use crate::markdown::{BlockKind, blocks};

/// Text of a Markdown document found for [`prose_to_items`]: where it stands and what
/// the item made of it is titled by.
#[derive(Debug, Clone)]
pub struct ProseSpot {
    /// Its bytes in the file as read, from its first line's start to its last line's end.
    pub range: Range<usize>,
    /// Its first and last line (1-based).
    pub line: usize,
    pub end_line: usize,
    /// The heading it starts with: (level, title).
    pub heading: Option<(usize, String)>,
    /// The level of the nearest heading of the document's text above it.
    pub section: Option<usize>,
}

/// A Markdown file read for [`find_prose`]: its text, to be handed back to
/// [`prose_to_items`], which refuses it changed since.
pub struct ProseFile {
    pub text: String,
    /// The file's line ending.
    pub nl: &'static str,
}

/// Whether `t` holds a tyr tag other than a reference: what a text made an item may not.
fn has_tags_but_refs(t: &str) -> bool {
    t.match_indices('<').any(|(i, _)| {
        let rest = t[i + 1..].strip_prefix('/').unwrap_or(&t[i + 1..]);
        rest.strip_prefix("tyr-").is_some_and(|name| {
            !name.strip_prefix("ref").is_some_and(|after| {
                after.is_empty()
                    || after.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            })
        })
    })
}

/// The document's text with every line of an item, a tag block or a tag that is not a
/// reference blanked, so that its blocks are the prose's and none runs into an item.
fn prose_only(doc: &Doc) -> String {
    let mut masked: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    for b in &doc.tag_blocks {
        let (open, close) = doc.fence_lines(b);
        masked.push(open.start..close.end);
    }
    let mut out = String::with_capacity(doc.text.len());
    let mut at = 0;
    // Inside a list or table of items: its references and rows are tyr's.
    let mut in_list = false;
    for line in doc.text.split_inclusive('\n') {
        let r = at..at + line.len();
        at = r.end;
        // Tags in code (examples) are text; the scan view leaves code out.
        let scan = doc.scan_view.get(r.clone()).unwrap_or("");
        let was = in_list;
        if scan.contains("</tyr-list") || scan.contains("</tyr-table") {
            in_list = false;
        } else if (scan.contains("<tyr-list") || scan.contains("<tyr-table"))
            && !scan.trim_end().ends_with("/>")
        {
            in_list = true;
        }
        let hidden = was
            || masked.iter().any(|m| m.start < r.end && r.start < m.end)
            || has_tags_but_refs(scan);
        if hidden {
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Find each text of `quotes` (with the line it stands on or after) in the prose of the
/// Markdown document `path`: whole top-level blocks outside every item, starting at a
/// block's first line and ending at a block's last, with no heading after its first line
/// and no tyr tag but references. Returns the file as read and each text's place.
pub fn find_prose(
    model: &Model,
    path: &Path,
    quotes: &[(String, Option<usize>)],
) -> Result<(ProseFile, Vec<ProseSpot>)> {
    let doc = Doc::load(model, path)?;
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items are made of the text of Markdown documents; {} is code (create items there with `tyr create TYPE FILE --line N`)",
            model.rel_path(path)
        );
    }
    let nl = doc.nl;
    let items: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    let masked = prose_only(&doc);
    let all = blocks(&masked);
    let heads = crate::markdown::headings(&masked);
    let line_of = |at: usize| doc.text[..at].matches('\n').count();
    let mut spots = Vec::new();
    for (quote, line) in quotes {
        let q = quote.replace("\r\n", "\n");
        let q = q.trim_matches('\n');
        if q.trim().is_empty() {
            bail!(InvalidInput, "the text to make an item of is empty");
        }
        let tags = || -> Result<()> {
            bail!(
                InvalidInput,
                "the text holds tyr tags (an item's, a document's, a list's or a table's); give text outside items, without them"
            )
        };
        let q = q.replace('\n', nl);
        let hits: Vec<Range<usize>> = doc
            .text
            .match_indices(q.as_str())
            .map(|(at, m)| at..at + m.len())
            .filter(|r| !items.iter().any(|i| i.start < r.end && r.start < i.end))
            .filter(|r| line.is_none_or(|l| line_of(r.start) + 1 >= l))
            .take(if line.is_some() { 1 } else { usize::MAX })
            .collect();
        let rel = model.rel_path(path);
        if hits.is_empty() && has_tags_but_refs(&q) {
            tags()?;
        }
        let range = match hits.len() {
            0 if line.is_some() => bail!(
                NotFound,
                "the text is not in the prose of {rel} from line {} on; read it with `tyr doc {rel} --outline --format json`",
                line.unwrap_or(0)
            ),
            0 => bail!(
                NotFound,
                "the text is not in the prose of {rel}: give it as `tyr doc {rel} --outline --format json` shows it, outside every item"
            ),
            1 => hits[0].clone(),
            n => bail!(
                Ambiguous,
                "the text stands {n} times in the prose of {rel}; give the line it starts on (`line`)"
            ),
        };
        // Tags in code are examples, text; the scan view leaves code out.
        if doc
            .scan_view
            .get(range.clone())
            .is_none_or(has_tags_but_refs)
        {
            tags()?;
        }
        let first = line_of(range.start);
        let last = line_of(range.end.saturating_sub(1).max(range.start));
        let at_line_start = range.start == 0 || doc.text[..range.start].ends_with('\n');
        let at_line_end =
            range.end == doc.text.len() || doc.text[range.end..].starts_with(['\n', '\r']);
        let inside = |k: usize| {
            all.iter()
                .find(|b| b.lines.contains(&k))
                .map_or("paragraph", |b| b.kind.noun())
        };
        let starts = at_line_start && all.iter().any(|b| b.lines.start == first);
        if !starts {
            bail!(
                InvalidInput,
                "the text starts inside a {} (line {}); give whole paragraphs, headings, lists and tables",
                inside(first),
                first + 1
            );
        }
        let ends = at_line_end && all.iter().any(|b| b.lines.end == last + 1);
        if !ends {
            bail!(
                InvalidInput,
                "the text ends inside a {} (line {}); give whole paragraphs, headings, lists and tables",
                inside(last),
                last + 1
            );
        }
        let held: Vec<&crate::markdown::Block> = all
            .iter()
            .filter(|b| b.lines.start >= first && b.lines.end <= last + 1)
            .collect();
        if let Some(b) = held.iter().find(|b| b.kind == BlockKind::FrontMatter) {
            bail!(
                InvalidInput,
                "the text holds the document's front matter (line {}); start below it",
                b.lines.start + 1
            );
        }
        if let Some(b) = held
            .iter()
            .skip(1)
            .find(|b| matches!(b.kind, BlockKind::Heading(_)))
        {
            bail!(
                InvalidInput,
                "a heading inside the text (line {}): headings stay the document's structure; make one item per section, its heading first",
                b.lines.start + 1
            );
        }
        let heading = match held.first().map(|b| b.kind) {
            Some(BlockKind::Heading(level)) => heads
                .iter()
                .find(|(k, _, _)| *k == first)
                .map(|(_, _, t)| (level, t.clone())),
            _ => None,
        };
        let section = heads
            .iter()
            .filter(|(k, _, _)| *k < first)
            .map(|(_, l, _)| *l)
            .next_back();
        spots.push(ProseSpot {
            range,
            line: first + 1,
            end_line: last + 1,
            heading,
            section,
        });
    }
    Ok((
        ProseFile {
            text: doc.text.clone(),
            nl,
        },
        spots,
    ))
}

/// A new item made of text found by [`find_prose`]: `heading` (a title heading, `### Title`)
/// goes above the text, inside the item.
pub struct ProseItem<'a> {
    pub at: Range<usize>,
    pub item: NewItem<'a>,
    pub heading: Option<String>,
}

/// The lines of an item before and after its text, for a text spliced in where it stands.
fn around_text(doc: &Doc, item: &NewItem, heading: Option<&str>) -> (String, String) {
    const MARK: &str = "\u{1}text\u{1}";
    let probe = NewItem {
        id: item.id.clone(),
        item_type: item.item_type,
        body: MARK.to_string(),
        attr_fields: item.attr_fields.clone(),
        node_fields: item.node_fields.clone(),
        links: item
            .links
            .iter()
            .map(|l| NewLink {
                link_type: l.link_type.clone(),
                target: l.target.clone(),
                project: l.project.clone(),
                reviewed: l.reviewed.clone(),
                text: l.text.clone(),
            })
            .collect(),
    };
    let lines = item_lines(
        &doc.layout,
        doc.tags,
        &probe,
        avail(doc.line_width, "", None),
    );
    let k = lines
        .iter()
        .position(|l| l == MARK)
        .expect("the text's line");
    let nl = doc.nl;
    let mut head: String = lines[..k].iter().map(|l| format!("{l}{nl}")).collect();
    if let Some(h) = heading {
        head.push_str(&format!("{h}{nl}{nl}"));
    }
    let tail: String = lines[k + 1..].iter().map(|l| format!("{nl}{l}")).collect();
    (head, tail)
}

/// Make each of `items` of the text at its place in the Markdown document `path`, whose
/// text must still be `read` (as [`find_prose`] gave it): the tags go around the text,
/// which stays byte for byte, in one write. Returns each item's first line (1-based).
pub fn prose_to_items(
    model: &Model,
    path: &Path,
    read: &ProseFile,
    items: &[ProseItem],
) -> Result<Vec<usize>> {
    let doc = Doc::load(model, path)?;
    if doc.text != read.text {
        bail!(
            Conflict,
            "{} changed while the items were made; read it again",
            model.rel_path(path)
        );
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| items[i].at.start);
    for w in order.windows(2) {
        if items[w[0]].at.end > items[w[1]].at.start {
            bail!(
                InvalidInput,
                "item {} and item {} of {} share text; give each its own blocks",
                w[0].min(w[1]) + 1,
                w[0].max(w[1]) + 1,
                items.len()
            );
        }
    }
    let mut out = doc.text.clone();
    // Bottom-up, so that the places above stay where they are.
    for &i in order.iter().rev() {
        let p = &items[i];
        let (head, tail) = around_text(&doc, &p.item, p.heading.as_deref());
        out.insert_str(p.at.end, &tail);
        out.insert_str(p.at.start, &head);
    }
    let check = Doc::from_text(model, path, out.clone())?;
    if parse_problems(&check) > parse_problems(&doc) {
        bail!(
            InvalidInput,
            "the text holds a tyr tag, which would end or start an item there; write it as code, between backticks"
        );
    }
    let old: Vec<&str> = doc.parsed.items.iter().map(|it| it.id.as_str()).collect();
    let kept = check
        .parsed
        .items
        .iter()
        .filter(|it| old.contains(&it.id.as_str()))
        .count();
    if kept != old.len() || check.parsed.items.len() != old.len() + items.len() {
        bail!(
            Internal,
            "making the items would change the other items of {}",
            model.rel_path(path)
        );
    }
    let mut lines = vec![0; items.len()];
    for (i, p) in items.iter().enumerate() {
        let raw = check.item(&p.item.id)?;
        let at = text_range(&check, raw)?.unwrap_or(0..0);
        let mut want = doc.text[p.at.clone()].to_string();
        if let Some(h) = &p.heading {
            want = format!("{h}{0}{0}{want}", doc.nl);
        }
        if check.text[at] != want || raw.links.len() != p.item.links.len() {
            bail!(
                InvalidInput,
                "the text of item {} of {} would not read back as given; it may hold a tag or an unclosed code fence",
                i + 1,
                items.len()
            );
        }
        lines[i] = check.text[..raw.open.start].matches('\n').count() + 1;
    }
    doc.save_checked(&out, model, check)?;
    Ok(lines)
}

/// The item's text in the file: from its first non-blank line that holds no tag to the end
/// of its last one. `None` for an item without text; refused when a line holds both text
/// and a tag, or a tag stands between lines of the text, which then cannot stay alone.
fn text_range(doc: &Doc, raw: &RawItem) -> Result<Option<Range<usize>>> {
    let span = doc.item_span(raw);
    let mut tags: Vec<Range<usize>> = raw.tags().collect();
    for b in &doc.tag_blocks {
        if span.start <= b.start && b.end <= span.end {
            let (open, close) = doc.fence_lines(b);
            tags.push(open.start..close.end);
        }
    }
    let mut text_lines: Vec<Range<usize>> = Vec::new();
    let mut tag_after_text = false;
    let mut at = span.start;
    for line in doc.text[span.clone()].split_inclusive('\n') {
        let r = at..at + line.trim_end_matches(['\n', '\r']).len();
        at += line.len();
        let mut rest = doc.text[r.clone()].to_string();
        let mut tagged = false;
        // What is left of the line without its tags (and their code-span backticks).
        for t in tags
            .iter()
            .filter(|t| t.start < r.end.max(r.start + 1) && r.start < t.end)
        {
            tagged = true;
            let (a, b) = (t.start.max(r.start) - r.start, t.end.min(r.end) - r.start);
            rest.replace_range(a..b, &" ".repeat(b - a));
        }
        let left = rest.trim_matches(|c: char| c.is_whitespace() || c == '`');
        if tagged {
            if !left.is_empty() {
                bail!(
                    NotAllowed,
                    "item {} has text on a line with its tags (line {}); move the text to a line of its own first",
                    crate::scan::short_id(raw.attr("id").unwrap_or_default()),
                    doc.text[..r.start].matches('\n').count() + 1
                );
            }
            if !text_lines.is_empty() {
                tag_after_text = true;
            }
        } else if !left.is_empty() || !rest.trim().is_empty() {
            if tag_after_text {
                bail!(
                    NotAllowed,
                    "item {} has tags between lines of its text (line {}); move them below the text first",
                    crate::scan::short_id(raw.attr("id").unwrap_or_default()),
                    doc.text[..r.start].matches('\n').count() + 1
                );
            }
            text_lines.push(r);
        }
    }
    Ok(match (text_lines.first(), text_lines.last()) {
        (Some(a), Some(b)) => Some(a.start..b.end),
        _ => None,
    })
}

/// Turn the item `id` of the Markdown document `path` back into text: its tags, fields and
/// links go, its text stays in its place byte for byte. Returns the text's first and last
/// line (1-based) and the heading it starts with, or `None` when it had no text and went
/// whole.
pub fn unwrap_item(
    model: &Model,
    path: &Path,
    id: &str,
) -> Result<Option<(usize, usize, Option<String>)>> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let Some(close) = raw.close.clone() else {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    };
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items in source files are turned into text by editing the comment; this is for Markdown items"
        );
    }
    let Some(text) = text_range(&doc, raw)? else {
        delete_item(model, path, id)?;
        return Ok(None);
    };
    let span = doc.item_span(raw);
    // Up to the line end, which the text's last line keeps (CRLF too).
    let mut end = doc.item_end(&close);
    if end > 0 && doc.text[..end].ends_with('\r') {
        end -= 1;
    }
    let mut out = String::with_capacity(doc.text.len());
    out.push_str(&doc.text[..span.start]);
    out.push_str(&doc.text[text.clone()]);
    out.push_str(&doc.text[end..]);
    let check = Doc::from_text(model, path, out.clone())?;
    if check.parsed.items.len() + 1 != doc.parsed.items.len()
        || check
            .parsed
            .items
            .iter()
            .any(|it| it.id == canonical_id(id))
    {
        bail!(
            NotAllowed,
            "item {}'s text would be read as tags once alone; write them as code first",
            crate::scan::short_id(id)
        );
    }
    let line = doc.text[..span.start].matches('\n').count() + 1;
    let kept = &doc.text[text];
    let end_line = line + kept.matches('\n').count();
    let heading = crate::markdown::headings(kept)
        .into_iter()
        .find(|(k, _, _)| *k == 0)
        .map(|(_, level, t)| format!("{} {t}", "#".repeat(level)));
    doc.save_checked(&out, model, check)?;
    Ok(Some((line, end_line, heading)))
}
