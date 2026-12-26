//! Items made of a document's text where it stands, and turned back into text (ADR 0039).

use super::*;
use crate::markdown::{BlockKind, blocks, with_entries};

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

/// The prose of the Markdown text `text` of the file `path`, as [`find_prose`] finds text
/// to make items of: every line of an item, a tag block or a tag other than a reference
/// blanked. `None` for a file that is not Markdown.
pub fn prose_text(model: &Model, path: &Path, text: String) -> Option<String> {
    let doc = Doc::from_text(model, path, text).ok()?;
    doc.layout.markdown.then(|| prose_only(&doc))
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
    // Entries of a list count as blocks too: each may be an item.
    let whole_ones = with_entries(&masked, &all);
    let starts_at = |k: usize| (all.iter().chain(&whole_ones)).any(|b| b.lines.start == k);
    let ends_at = |k: usize| (all.iter().chain(&whole_ones)).any(|b| b.lines.end == k + 1);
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
        // A byte order mark is the file's, never the item's (a front end's quote may
        // start with it): the text after it starts the first line.
        let q = q.trim_start_matches('\u{feff}').replace('\n', nl);
        let bom = if doc.text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        let line_start = |at: usize| at == bom || at == 0 || doc.text[..at].ends_with('\n');
        let line_end = |at: usize| at == doc.text.len() || doc.text[at..].starts_with(['\n', '\r']);
        // Whole blocks: a match inside a line or a paragraph does not count.
        let whole = |r: &Range<usize>| {
            let (first, last) = (
                line_of(r.start),
                line_of(r.end.saturating_sub(1).max(r.start)),
            );
            line_start(r.start) && line_end(r.end) && starts_at(first) && ends_at(last)
        };
        let found: Vec<Range<usize>> = doc
            .text
            .match_indices(q.as_str())
            .map(|(at, m)| at..at + m.len())
            .filter(|r| !items.iter().any(|i| i.start < r.end && r.start < i.end))
            .filter(|r| line.is_none_or(|l| line_of(r.start) + 1 >= l))
            .collect();
        let mut hits: Vec<Range<usize>> = found.iter().filter(|r| whole(r)).cloned().collect();
        // None whole: the first match, to say where it falls short.
        if hits.is_empty() {
            hits.extend(found.first().cloned());
        }
        if line.is_some() {
            hits.truncate(1);
        }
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
        let at_line_start = line_start(range.start);
        let at_line_end = line_end(range.end);
        let inside = |k: usize| {
            all.iter()
                .find(|b| b.lines.contains(&k))
                .map_or("paragraph", |b| b.kind.noun())
        };
        let starts = at_line_start && starts_at(first);
        if !starts {
            bail!(
                InvalidInput,
                "the text starts inside a {} (line {}); give whole paragraphs, headings, lists, list entries and tables",
                inside(first),
                first + 1
            );
        }
        let ends = at_line_end && ends_at(last);
        if !ends {
            bail!(
                InvalidInput,
                "the text ends inside a {} (line {}); give whole paragraphs, headings, lists, list entries and tables",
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
        if let [b] = held.as_slice()
            && matches!(b.kind, BlockKind::Heading(_))
        {
            bail!(
                InvalidInput,
                "the text is a heading alone (line {}): an item needs text under its title; give the heading with the text under it, or the text alone and `title`",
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
pub(super) fn text_range(doc: &Doc, raw: &RawItem) -> Result<Option<Range<usize>>> {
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
        let left = rest.trim_matches(|c: char| c.is_whitespace() || c == '`' || c == '\u{feff}');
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
/// whole. A tag block shared with another item is split first, as [`delete_item`] does.
pub fn unwrap_item<'a>(
    model: &Model,
    path: &Path,
    which: impl Into<Which<'a>>,
) -> Result<Option<(usize, usize, Option<String>)>> {
    let which @ Which { id, .. } = which.into();
    let doc = Doc::load_for(model, path, which)?;
    if doc.editable(id)?.close.is_none() {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    }
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items in source files are turned into text by editing the comment; this is for Markdown items"
        );
    }
    // Refused with the file's own line numbers, those before a shared block is split.
    let as_it_stands = text_range(&doc, doc.item(id)?);
    let doc = on_its_own(model, doc, id)?;
    as_it_stands?;
    let raw = doc.item(id)?;
    let close = raw.close.clone().expect("terminated");
    let Some(text) = text_range(&doc, raw)? else {
        delete_item(model, path, which)?;
        return Ok(None);
    };
    let mut span = doc.item_span(raw);
    // A byte order mark before the first item stays the file's.
    if doc.text.starts_with('\u{feff}') {
        span.start = span.start.max('\u{feff}'.len_utf8());
    }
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
    if !only_removed(&doc, &check, id) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The Markdown files of a copy of every example, with the model each is read with.
    fn examples() -> (tempfile::TempDir, Vec<(Model, PathBuf)>) {
        let d = tempfile::tempdir().unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        // All of them before any is read: one's model may take definitions from another.
        let mut copies = Vec::new();
        for e in std::fs::read_dir(&from).unwrap().flatten() {
            let to = d.path().join(e.file_name());
            let mut dirs = vec![(e.path(), to.clone())];
            while let Some((a, b)) = dirs.pop() {
                std::fs::create_dir_all(&b).unwrap();
                for f in std::fs::read_dir(&a).unwrap().flatten() {
                    if f.path().is_dir() {
                        dirs.push((f.path(), b.join(f.file_name())));
                    } else {
                        std::fs::copy(f.path(), b.join(f.file_name())).unwrap();
                    }
                }
            }
            copies.push(to);
        }
        let mut out = Vec::new();
        for to in copies {
            let model = crate::scan::Project::load(&to).unwrap().model;
            let mut files = vec![to];
            while let Some(p) = files.pop() {
                if p.is_dir() {
                    files.extend(std::fs::read_dir(&p).unwrap().flatten().map(|f| f.path()));
                } else if p.extension().is_some_and(|x| x == "md") {
                    out.push((model.clone(), p));
                }
            }
        }
        (d, out)
    }

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    /// <tyr-item id="869b0fa3-a303-4fde-9425-41bb99b42e5d" type="unittest">
    /// Over every example: each Markdown item turned back into text and made again of that
    /// text, with its type, fields and links, reads with the same title and text; and each
    /// top-level block of their documents' text made an item and turned back gives the file
    /// byte for byte (a heading alone is refused).
    /// <tyr-link type="verifies" target="20c9ed42-c82a-457d-b345-d3a8c8bf99b3"></tyr-link>
    /// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
    /// </tyr-item>
    #[test]
    fn itemize_round_trips_the_examples() {
        let (_d, files) = examples();
        let (mut items, mut again, mut blocks_made) = (0, 0, 0);
        for (model, path) in &files {
            // (1) Every item: back into text, then made again.
            let ids: Vec<String> = Doc::load(model, path)
                .unwrap()
                .parsed
                .items
                .iter()
                .map(|it| it.id.clone())
                .collect();
            for id in ids {
                let doc = Doc::load(model, path).unwrap();
                let i = doc.parsed.items.iter().position(|it| it.id == id).unwrap();
                let (old, raw) = (&doc.parsed.items[i], &doc.parsed.raw[i]);
                items += 1;
                let Ok(Some((line, end_line, _))) = unwrap_item(model, path, &id) else {
                    continue;
                };
                let text = read(path);
                let quote: Vec<&str> = text
                    .lines()
                    .skip(line - 1)
                    .take(end_line - line + 1)
                    .collect();
                let quote = quote.join("\n");
                let Ok((file, spots)) = find_prose(model, path, &[(quote.clone(), Some(line))])
                else {
                    // A heading inside the text (such an item is made per section), or a
                    // list or table of items, which a text made an item may not hold.
                    let list = ["<tyr-list", "<tyr-table"]
                        .iter()
                        .any(|t| quote.contains(t));
                    assert!(
                        crate::markdown::headings(&quote).len() > 1 || list,
                        "{path:?} {quote}"
                    );
                    std::fs::write(path, &doc.text).unwrap();
                    continue;
                };
                let field = |r: &crate::parse::RawField| {
                    (r.name.clone().unwrap_or_default(), r.value.clone())
                };
                let item = NewItem {
                    id: id.clone(),
                    item_type: old.item_type.as_str(),
                    body: String::new(),
                    attr_fields: (raw.attrs.iter())
                        .filter(|(k, _)| k != "id" && k != "type")
                        .cloned()
                        .collect(),
                    node_fields: raw.fields.iter().map(field).collect(),
                    links: (raw.links.iter())
                        .map(|l| NewLink {
                            link_type: l.link_type.clone().unwrap_or_default(),
                            target: l.target.clone().unwrap_or_default(),
                            project: l.project.clone(),
                            reviewed: l.reviewed.clone(),
                            text: None,
                        })
                        .collect(),
                };
                let at = spots[0].range.clone();
                prose_to_items(
                    model,
                    path,
                    &file,
                    &[ProseItem {
                        at,
                        item,
                        heading: None,
                    }],
                )
                .unwrap();
                let now = Doc::load(model, path).unwrap();
                let new = now.parsed.items.iter().find(|it| it.id == id).unwrap();
                assert_eq!((&new.title, &new.data), (&old.title, &old.data), "{path:?}");
                again += 1;
                std::fs::write(path, &doc.text).unwrap();
            }
            // (2) Every block of the text: made an item and turned back.
            let text = read(path);
            let doc = Doc::load(model, path).unwrap();
            let masked = prose_only(&doc);
            let lines: Vec<&str> = text.lines().collect();
            for b in crate::markdown::blocks(&masked) {
                let quote = lines[b.lines.clone()].join("\n");
                let Ok((file, spots)) =
                    find_prose(model, path, &[(quote.clone(), Some(b.lines.start + 1))])
                else {
                    // Front matter is no prose, and a heading alone is no item's text.
                    assert!(
                        matches!(
                            b.kind,
                            crate::markdown::BlockKind::FrontMatter
                                | crate::markdown::BlockKind::Heading(_)
                        ),
                        "{path:?}: {quote}"
                    );
                    continue;
                };
                let id = new_id();
                let item = NewItem {
                    id: id.clone(),
                    item_type: "x",
                    body: String::new(),
                    attr_fields: vec![("status".into(), "draft".into())],
                    node_fields: vec![("key".into(), "X-1".into())],
                    links: Vec::new(),
                };
                let at = spots[0].range.clone();
                let made = prose_to_items(
                    model,
                    path,
                    &file,
                    &[ProseItem {
                        at,
                        item,
                        heading: None,
                    }],
                );
                made.unwrap_or_else(|e| panic!("{path:?}: {quote}: {e:?}"));
                assert_ne!(read(path), text);
                unwrap_item(model, path, &id).unwrap().unwrap();
                assert_eq!(read(path), text, "{path:?}: {quote}");
                blocks_made += 1;
            }
        }
        assert!(items > 60 && again * 10 > items * 8, "{again} of {items}");
        assert!(blocks_made >= 60, "{blocks_made}");
    }

    /// <tyr-item id="a4dd7c3e-5c15-4e6a-be11-55c15adbf4d8" type="unittest">
    /// A file's byte order mark stays the file's: the first paragraph after it, quoted with
    /// or without it, is made an item after it and turned back byte for byte. Only whole
    /// blocks count: a match inside another paragraph is neither counted nor taken.
    /// <tyr-link type="verifies" target="20c9ed42-c82a-457d-b345-d3a8c8bf99b3"></tyr-link>
    /// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
    /// </tyr-item>
    #[test]
    fn byte_order_mark_and_whole_blocks() {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(
            "items:\n  - name: req\n",
            d.path(),
            &d.path().join("tyr-model.yaml"),
        )
        .unwrap();
        let path = d.path().join("a.md");
        let text = "\u{feff}It shall brake.\n\nNot It shall brake.\n";
        let make = |quote: &str, line: Option<usize>| {
            let (file, spots) = find_prose(&model, &path, &[(quote.to_string(), line)])?;
            let id = new_id();
            let item = NewItem {
                id: id.clone(),
                item_type: "req",
                body: String::new(),
                attr_fields: Vec::new(),
                node_fields: Vec::new(),
                links: Vec::new(),
            };
            let at = spots[0].range.clone();
            prose_to_items(
                &model,
                &path,
                &file,
                &[ProseItem {
                    at,
                    item,
                    heading: None,
                }],
            )?;
            Ok::<_, crate::Error>(id)
        };
        for quote in ["It shall brake.", "\u{feff}It shall brake."] {
            std::fs::write(&path, text).unwrap();
            let id = make(quote, None).unwrap();
            let made = read(&path);
            assert!(made.starts_with("\u{feff}```xml tyr"), "{made:?}");
            unwrap_item(&model, &path, &id).unwrap().unwrap();
            assert_eq!(read(&path), text);
        }
        // From line 2 on, only the match inside a paragraph is left: refused, saying so.
        std::fs::write(&path, text).unwrap();
        let e = make("It shall brake.", Some(2)).unwrap_err();
        assert!(e.to_string().contains("starts inside a paragraph"), "{e}");
    }

    /// <tyr-item id="e64c4c5e-f01c-4745-a4d5-652213e417ae" type="unittest">
    /// An item turned back into text loses its tags, fields and links and keeps its text
    /// byte for byte, also with CRLF and plain tags; an item without text goes whole, and
    /// one whose text shares a line with a tag, or has a tag between its lines, is refused
    /// saying what to move.
    /// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
    /// </tyr-item>
    #[test]
    fn keep_text_keeps_the_text() {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(
            "items:\n  - name: req\n",
            d.path(),
            &d.path().join("tyr-model.yaml"),
        )
        .unwrap();
        let path = d.path().join("a.md");
        let id = "11111111-1111-4111-8111-111111111111";
        for (text, want) in [
            (
                "# T\r\n\r\n```xml tyr\r\n<tyr-item id=\"ID\" type=\"req\">\r\n```\r\n\r\nIt shall.\r\n\r\n- a\r\n\r\n```xml tyr\r\n<tyr-field name=\"k\">v</tyr-field>\r\n</tyr-item>\r\n```\r\n\r\nEnd.\r\n",
                "# T\r\n\r\nIt shall.\r\n\r\n- a\r\n\r\nEnd.\r\n",
            ),
            (
                "<tyr-item id=\"ID\" type=\"req\">\n\n### Title\n\nIt shall.\n\n<tyr-link type=\"x\" target=\"y\"/>\n</tyr-item>\n",
                "### Title\n\nIt shall.\n",
            ),
            (
                "Before.\n\n<tyr-item id=\"ID\" type=\"req\">\n</tyr-item>\n\nAfter.\n",
                "Before.\n\nAfter.\n",
            ),
        ] {
            std::fs::write(&path, text.replace("ID", id)).unwrap();
            unwrap_item(&model, &path, id).unwrap();
            assert_eq!(read(&path), want);
        }
        for (text, says) in [
            (
                "<tyr-item id=\"ID\" type=\"req\">It shall.\n</tyr-item>\n",
                "has text on a line with its tags (line 1)",
            ),
            (
                "<tyr-item id=\"ID\" type=\"req\">\n\nIt shall.\n<tyr-field name=\"k\">v</tyr-field>\nMore.\n</tyr-item>\n",
                "has tags between lines of its text (line 5)",
            ),
        ] {
            std::fs::write(&path, text.replace("ID", id)).unwrap();
            let e = unwrap_item(&model, &path, id).unwrap_err();
            assert!(e.message.contains(says), "{}", e.message);
            assert_eq!(read(&path), text.replace("ID", id));
        }
    }
}
