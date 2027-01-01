//! Keys of items written as plain text where a reference could stand (ADR 0018), found and
//! replaced.

use super::*;

/// A key of this project's item written as plain text where a reference could stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainKey {
    /// Byte range of the key in the file.
    pub span: Range<usize>,
    /// Line and column (1-based, the column in characters) of the key.
    pub line: usize,
    pub col: usize,
    /// The key as written.
    pub key: String,
    /// The id of the item whose text holds it; `None` in a document's prose.
    pub host: Option<String>,
    /// How often the key stands as plain text in the same host's text.
    pub mentions: usize,
}

/// The keys of `keys` (key → the item's id) written as plain text in the file at `path`,
/// in file order: in the texts of items that are not obsolete nor in a quote and, in Markdown, in the
/// prose between items, where [`add_refs`] could write a reference and nothing else reads
/// the word (not in tags, code, links, addresses, paths, HTML, front matter, headings or
/// references); an item's own key in its own text is left out. A key is a word as
/// [`add_refs`] reads a mention: letters, digits, `_` and `-` (a trailing `-` is not part
/// of it).
pub fn plain_keys(
    model: &Model,
    path: &Path,
    keys: &std::collections::HashMap<&str, &str>,
) -> Result<Vec<PlainKey>> {
    if !mentions_a_key(path, keys)? {
        return Ok(Vec::new());
    }
    let doc = Doc::load(model, path)?;
    Ok(plain_keys_in(&doc, keys))
}

/// [`plain_keys`] in `text`, the file at `path` as it was read.
pub fn plain_keys_of(
    model: &Model,
    path: &Path,
    text: &str,
    keys: &std::collections::HashMap<&str, &str>,
) -> Result<Vec<PlainKey>> {
    if !holds_a_key(text, keys) {
        return Ok(Vec::new());
    }
    let doc = Doc::from_text(model, path, text.to_string())?;
    Ok(plain_keys_in(&doc, keys))
}

/// Whether the file holds one of `keys` as a word at all: most files hold none, and are not
/// parsed again.
fn mentions_a_key(path: &Path, keys: &std::collections::HashMap<&str, &str>) -> Result<bool> {
    let Some(text) = read_text(path).with_context(|| format!("cannot read {}", path.display()))?
    else {
        return Ok(false);
    };
    Ok(holds_a_key(&text, keys))
}

/// Whether `text` holds one of `keys` as a word.
pub(crate) fn holds_a_key(text: &str, keys: &std::collections::HashMap<&str, &str>) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.split(|c: char| !word(c))
        .any(|w| keys.contains_key(w.trim_end_matches('-')))
}

/// `spans` sorted by start, overlapping ones joined.
fn merged(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    spans.sort_by_key(|t| t.start);
    let mut out: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for t in spans {
        match out.last_mut() {
            Some(m) if t.start <= m.end => m.end = m.end.max(t.end),
            _ => out.push(t),
        }
    }
    out
}

fn plain_keys_in(doc: &Doc, keys: &std::collections::HashMap<&str, &str>) -> Vec<PlainKey> {
    // What is not prose, once for the file, sorted and merged.
    let mut common = not_text_common(doc);
    common.extend(not_prose(doc));
    let common = merged(common);
    // Each host: the item's id (`None` for the document), its region, its own tags.
    type Host<'a> = (Option<&'a str>, Range<usize>, Vec<Range<usize>>);
    let mut hosts: Vec<Host> = Vec::new();
    if doc.layout.markdown {
        let items = (doc.parsed.raw.iter())
            .map(|raw| raw.open.start..raw.close.as_ref().map_or(raw.open.end, |c| c.end));
        hosts.push((None, 0..doc.text.len(), items.collect()));
    }
    for raw in &doc.parsed.raw {
        let (Some(id), Some(close)) = (raw.attr("id"), raw.close.as_ref()) else {
            continue;
        };
        if raw.attr("obsolete").map(str::trim) == Some("true") || doc.quoted(raw) {
            continue;
        }
        hosts.push((Some(id), raw.open.end..close.start, raw.tag_spans()));
    }
    let lines = crate::scan::LineIndex::new(&doc.text);
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut out = Vec::new();
    for (host, region, own) in hosts {
        // The spans in the region, merged, so that one pointer walks them as the words go.
        let from = common.partition_point(|t| t.end <= region.start);
        let to = common.partition_point(|t| t.start < region.end);
        let mut excluded: Vec<Range<usize>> = common[from..to.max(from)].to_vec();
        excluded.extend(own);
        let excluded = merged(excluded);
        let mut next = 0; // the first excluded span not wholly before the word
        let text = &doc.scan_view[region.clone()];
        let mut found: Vec<PlainKey> = Vec::new();
        let mut start = None;
        let ends = text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')));
        for (i, c) in ends {
            match (word(c), start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    start = None;
                    let token = text[s..i].trim_end_matches('-');
                    let Some(id) = keys.get(token) else {
                        continue;
                    };
                    if host == Some(*id) {
                        continue;
                    }
                    // Part of a path, address, number or markup: `docs/K.md`, `K.2`, `[K]`.
                    let before = text[..s].chars().next_back();
                    let after = &text[s + token.len()..];
                    let mut rest = after.chars();
                    let (a1, a2) = (rest.next(), rest.next());
                    if before.is_some_and(|c| "/\\.[<\"'=&@#:".contains(c))
                        || a1.is_some_and(|c| "/\\]>\"=@".contains(c))
                        || (matches!(a1, Some('.' | ':')) && a2.is_some_and(word))
                    {
                        continue;
                    }
                    let span = region.start + s..region.start + s + token.len();
                    while next < excluded.len() && excluded[next].end <= span.start {
                        next += 1;
                    }
                    if excluded.get(next).is_some_and(|t| t.start < span.end) {
                        continue;
                    }
                    let (line, col) = lines.pos(&doc.text, span.start);
                    found.push(PlainKey {
                        span,
                        line,
                        col,
                        key: token.to_string(),
                        host: host.map(str::to_string),
                        mentions: 0,
                    });
                }
                _ => {}
            }
        }
        for k in 0..found.len() {
            found[k].mentions = found.iter().filter(|f| f.key == found[k].key).count();
        }
        out.extend(found);
    }
    out.sort_by_key(|p| p.span.start);
    out
}

/// Write each key of `keys` that stands as plain text in the file at `path` (as
/// [`plain_keys`] finds them) as a reference by key, `<tyr-ref target="KEY"/>`, for the
/// reference fix to complete; with `only`, an item's id, those in its text. The file is
/// parsed again before it is written, and the edit is refused if any item's tags, fields or
/// links would change. Returns the keys written, each with the number of its reference among
/// those of the file, as [`crate::refs::RefFix::nth`] counts them.
pub fn fix_plain_keys(
    model: &Model,
    path: &Path,
    keys: &std::collections::HashMap<&str, &str>,
    only: Option<&str>,
) -> Result<Vec<(usize, PlainKey)>> {
    if !mentions_a_key(path, keys)? {
        return Ok(Vec::new());
    }
    let doc = Doc::load(model, path)?;
    let mut found = plain_keys_in(&doc, keys);
    if let Some(id) = only {
        found.retain(|p| p.host.as_deref() == Some(id));
    }
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let mut edits: Vec<(Range<usize>, String)> = Vec::with_capacity(found.len());
    let mut longer = 0; // by how much the references before it made the text longer
    let mut starts = Vec::with_capacity(found.len());
    for p in &found {
        let tag = format!("<tyr-ref target=\"{}\"/>", escape_attr(&p.key));
        starts.push(p.span.start + longer);
        longer += tag.len() - p.span.len();
        edits.push((p.span.clone(), tag));
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let shape = |s: &FileScan| -> Vec<(Option<String>, usize, usize)> {
        (s.items.iter())
            .map(|it| (it.raw_id.clone(), it.raw_fields.len(), it.links.len()))
            .collect()
    };
    let refs = check.parsed.raw_refs.iter().enumerate();
    let nth: Vec<usize> = refs
        .filter(|(_, r)| starts.binary_search(&r.open.start).is_ok())
        .map(|(n, _)| n)
        .collect();
    let read_back = nth.len() == found.len()
        && check.parsed.raw_refs.len() == doc.parsed.raw_refs.len() + found.len()
        && shape(&doc.parsed) == shape(&check.parsed);
    if !read_back {
        bail!(
            Internal,
            "internal error: writing the keys in {} as references did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(nth.into_iter().zip(found).collect())
}
