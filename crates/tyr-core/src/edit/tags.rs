//! Tags rewritten in another style, hidden or in a fence, and long ones wrapped; the items
//! read the same after.

use super::*;

// ---------------------------------------------------------------------------------------------
// Tag style

/// Rewrite the tags of Markdown items whose style differs from the file type's `tags`
/// setting. `fenced`: each group of tags that follow each other becomes one tag block (a
/// ```` ```xml tyr ```` fence, one tag per line); `hidden`: plain tags. Code spans (the
/// style before fences) are rewritten either way, and so is the document's `<tyr-doc>`
/// (a tag block of its own). Every attribute stays as written. Returns what it rewrote.
pub fn convert_tags(model: &Model, path: &Path) -> Result<Restyled> {
    let doc = Doc::load(model, path)?;
    if !doc.layout.markdown {
        return Ok(Restyled::default());
    }
    let want = doc.tags;
    let off = |d: &Doc, raw: &RawItem| {
        raw.convertible(&d.text) && !raw.written_style(&d.text, &d.views()).is(want)
    };
    // The document's `<tyr-doc>` follows the same style.
    let doc_off = |d: &Doc| {
        d.parsed.doc.as_ref().is_some_and(|t| {
            t.convertible(&d.text) && !t.written_style(&d.text, &d.views()).is(want)
        })
    };
    let count = doc.parsed.raw.iter().filter(|r| off(&doc, r)).count();
    let tag_off = doc_off(&doc);
    if count == 0 && !tag_off {
        return Ok(Restyled::default());
    }

    // 1. Unwrap: tags of those items (and the document's tag) become plain, wherever they
    // are.
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let doc_span = (doc.parsed.doc.as_ref())
        .filter(|_| tag_off)
        .map(|t| t.span.clone());
    let spans = (doc.parsed.raw.iter().filter(|r| off(&doc, r)))
        .flat_map(|r| r.tag_spans())
        .chain(doc_span);
    for span in spans {
        if let Some(b) = doc.block_at(span.start) {
            if !blocks.contains(&b) {
                blocks.push(b);
            }
        } else if doc.text[..span.start].ends_with('`') {
            edits.push(to_plain(&doc, span));
        }
    }
    for b in &blocks {
        let (open, close) = doc.fence_lines(b);
        edits.push((open, String::new()));
        if !close.is_empty() {
            edits.push((close, String::new()));
        }
    }
    let mut out = apply_edits(&doc.text, edits);

    // 2. Wrap: for `fenced`, each group of an item's tags becomes one tag block, and the
    // document's tag one of its own. Those whose block was shared with an unwrapped one are
    // wrapped again here too.
    if want == TagStyle::Fenced {
        let plain = Doc::from_text(model, path, out.clone())?;
        let views = plain.views();
        let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
        for raw in &plain.parsed.raw {
            if !raw.convertible(&plain.text) || raw.written_style(&plain.text, &views).is(want) {
                continue;
            }
            groups.extend(tag_groups(&plain.text, raw));
        }
        // The document's tag joins a group of tags right next to it (they shared a block),
        // else it gets a block of its own.
        if let Some(t) = &plain.parsed.doc
            && t.convertible(&plain.text)
            && !t.written_style(&plain.text, &views).is(want)
        {
            let near = |a: usize, b: usize| plain.text[a..b].trim().is_empty();
            let span = t.span.clone();
            match groups.iter_mut().find(|g| {
                (g[0].start >= span.end && near(span.end, g[0].start))
                    || (g[g.len() - 1].end <= span.start && near(g[g.len() - 1].end, span.start))
            }) {
                Some(g) => {
                    g.push(span);
                    g.sort_by_key(|r| r.start);
                }
                None => groups.push(vec![span]),
            }
        }
        let edits = groups.iter().map(|g| wrap_group(&plain, g)).collect();
        out = apply_edits(&plain.text, edits);
    }

    // The items and the document's tag must read back exactly as before, only in the other
    // style.
    let check = Doc::from_text(model, path, out.clone())?;
    let same_doc =
        doc.parsed.doc.as_ref().map(|t| &t.attrs) == check.parsed.doc.as_ref().map(|t| &t.attrs);
    if !same_items(&doc.parsed, &check.parsed)
        || !same_doc
        || check.parsed.raw.iter().any(|r| off(&check, r))
        || doc_off(&check)
    {
        bail!(
            Internal,
            "internal error: rewriting the tags of {} did not read back the same items",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(Restyled {
        items: count,
        doc: tag_off,
    })
}

/// What [`convert_tags`] rewrote in a file.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Restyled {
    /// Items whose tags it rewrote.
    pub items: usize,
    /// Whether it rewrote the document's `<tyr-doc>`.
    pub doc: bool,
}

/// Whether two scans of a file hold the same items: ids, types, text, fields (as written)
/// and links, in order.
pub(super) fn same_items(a: &FileScan, b: &FileScan) -> bool {
    a.items.len() == b.items.len() && a.items.iter().zip(&b.items).all(|(x, y)| same_item(x, y))
}

/// Whether two items read the same, wherever they stand.
fn same_item(x: &crate::scan::Item, y: &crate::scan::Item) -> bool {
    x.raw_id == y.raw_id
        && x.item_type == y.item_type
        && x.obsolete == y.obsolete
        && x.data == y.data
        && x.raw_fields
            .iter()
            .map(|f| (&f.name, &f.value, f.node))
            .eq(y.raw_fields.iter().map(|f| (&f.name, &f.value, f.node)))
        && x.links
            .iter()
            .map(|l| (&l.link_type, &l.target))
            .eq(y.links.iter().map(|l| (&l.link_type, &l.target)))
}

/// The safeguard of an edit of the item `id` alone: whether every other item of the file
/// reads the same after it, the document's own tag is still there, and no kind of parse
/// problem (an item no longer closed, a stray closing tag) occurs more often than before.
/// The number of items is not enough: an item that lost its closing tag is still counted.
pub(super) fn others_kept(before: &Doc, after: &Doc, id: &str) -> bool {
    others_of_kept(
        before,
        after,
        &std::collections::HashSet::from([canonical_id(id)]),
    )
}

/// [`others_kept`] of an edit of the items `ids` (canonical).
pub(super) fn others_of_kept(
    before: &Doc,
    after: &Doc,
    ids: &std::collections::HashSet<String>,
) -> bool {
    // An item taken out by its place ([`Which`]) is gone after; another may keep its id.
    let others = |d: &'_ Doc, gone: Option<usize>| -> Vec<usize> {
        (0..d.parsed.items.len())
            .filter(|&k| match before.nth {
                Some(_) => gone != Some(k),
                None => !ids.contains(&d.parsed.items[k].id),
            })
            .collect()
    };
    let (a, b) = (others(before, before.nth), others(after, None));
    let problems = |d: &Doc| {
        let mut n = std::collections::HashMap::new();
        for x in &d.parsed.diagnostics {
            // tyr pairs self-closing tags after writing.
            if x.code != crate::diagnostic::Code::SelfClosingTag {
                *n.entry(x.code).or_insert(0usize) += 1;
            }
        }
        n
    };
    let known = problems(before);
    a.len() == b.len()
        && (a.iter().zip(&b))
            .all(|(&x, &y)| same_item(&before.parsed.items[x], &after.parsed.items[y]))
        && before.parsed.doc.is_some() == after.parsed.doc.is_some()
        && (problems(after).iter()).all(|(code, n)| known.get(code).is_some_and(|k| n <= k))
}

/// Whether `t` holds a tyr tag other than a reference or a list: text written into an item
/// or into prose may name items (`<tyr-ref>`, `<tyr-list>`), but not make items, fields or
/// links. As the parser reads them: one in code is none, unless it is a visible tag or in a
/// tag block (`xml tyr`). One of an unknown name is judged where it is written
/// ([`refuse_new_unknown_tags`]).
pub(super) fn has_structure_tags(t: &str) -> bool {
    !structure_tags(t, false).is_empty()
}

/// Refuse an edit after which the file (`after`) holds a tag of a `tyr-` name tyr does not
/// know that it did not hold before: `tyr check` would report it. Judged on the file, since
/// where a text goes decides what is an example, and so one there already can be mended.
pub(super) fn refuse_new_unknown_tags(before: Option<&Doc>, after: &Doc) -> Result<()> {
    let of = |d: &Doc| -> Vec<String> {
        (d.parsed.diagnostics.iter())
            .filter(|d| d.code == crate::diagnostic::Code::UnknownTag)
            .map(|d| d.message.clone())
            .collect()
    };
    let mut known = before.map(of).unwrap_or_default();
    for message in of(after) {
        match known.iter().position(|k| *k == message) {
            Some(i) => drop(known.swap_remove(i)),
            None => bail!(InvalidInput, "{message}"),
        }
    }
    Ok(())
}

/// `t` with the tyr tags that would make items, fields or links written as text (`&lt;tyr-item>`),
/// for a text typed as prose; references and lists stay.
pub fn structure_tags_as_text(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut at = 0;
    for i in structure_tags(t, true) {
        out.push_str(&t[at..i]);
        out.push_str("&lt;");
        at = i + 1;
    }
    out.push_str(&t[at..]);
    out
}

/// Where the tags of tyr's other than references and lists start, and with `unknown` also
/// those of a name tyr does not know.
fn structure_tags(t: &str, unknown: bool) -> Vec<usize> {
    let t = crate::formats::code_but_tags_blanked(t);
    (t.match_indices('<').map(|(i, _)| i))
        .filter(|&i| match crate::parse::tag_name_at(&t, i) {
            Some(Ok(name)) => !["tyr-ref", "tyr-list", "tyr-query", "tyr-table"].contains(&name),
            Some(Err(_)) => unknown,
            None => false,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Long opening tags

/// Wrap every opening tag in the file that has a line longer than the file type's
/// `line_width`: id and type on the first line, every other attribute on a line of its own,
/// in the comment style the tag is in. Attributes stay as written. Returns the number of
/// tags wrapped.
pub fn wrap_long_tags(model: &Model, path: &Path) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let Some(width) = doc.line_width else {
        return Ok(0);
    };
    let lines = doc.lines();
    let edits: Vec<(Range<usize>, String)> = doc
        .parsed
        .raw
        .iter()
        .filter(|raw| !doc.quoted(raw))
        .filter_map(|raw| lines.wrap_edit(raw.open.clone(), width, doc.nl))
        .collect();
    if edits.is_empty() {
        return Ok(0);
    }
    let count = edits.len();
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let still = (check.parsed.raw.iter())
        .filter(|raw| !check.quoted(raw))
        .any(|raw| {
            check
                .lines()
                .wrap_edit(raw.open.clone(), width, check.nl)
                .is_some()
        });
    if !same_items(&doc.parsed, &check.parsed) || still {
        bail!(
            Internal,
            "internal error: wrapping the opening tags of {} did not read back the same items",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(count)
}

/// Apply non-overlapping edits, given in any order, in one pass over the text.
pub(super) fn apply_edits(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    // Of several insertions at one place, the last given comes first.
    edits.reverse();
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let grown: usize = edits.iter().map(|(_, s)| s.len()).sum();
    let mut out = String::with_capacity(text.len() + grown);
    let mut from = 0;
    for (r, s) in edits {
        out.push_str(&text[from..r.start]);
        out.push_str(&s);
        from = r.end;
    }
    out.push_str(&text[from..]);
    out
}

/// The item's tags in groups: tags with only whitespace between them belong together.
fn tag_groups(text: &str, raw: &RawItem) -> Vec<Vec<Range<usize>>> {
    let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
    for span in raw.tag_spans() {
        match groups.last_mut() {
            Some(g)
                if text[g.last().map_or(0, |r| r.end)..span.start]
                    .trim()
                    .is_empty() =>
            {
                g.push(span)
            }
            _ => groups.push(vec![span]),
        }
    }
    groups
}

/// The edit that puts a group of plain tags into one tag block, one tag per line, with the
/// indentation of the group's first line. Text before or after the group on its lines stays
/// there, on lines of its own.
fn wrap_group(doc: &Doc, group: &[Range<usize>]) -> (Range<usize>, String) {
    let text = &doc.text;
    let nl = doc.nl;
    let (first, last) = (&group[0], &group[group.len() - 1]);
    let ls = text[..first.start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let le = doc.line_end(last.end);
    let before = &text[ls..first.start];
    // In a list item, the block goes on the lines after the marker, lined up with the item's
    // content (`- ` → two spaces), so it stays in the item; tyr reads a fence only at the
    // start of a line.
    let container = is_container_prefix(before.trim_start_matches('\u{feff}'));
    let indent: String = if container {
        doc.lines().continuation_prefix(first.start)
    } else {
        before
            .trim_start_matches('\u{feff}')
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    };
    // One line per tag line: a wrapped opening tag keeps its continuation lines, less the
    // group's indentation, which the block adds back.
    let tags: Vec<String> = group
        .iter()
        .flat_map(|r| {
            text[r.clone()].split('\n').enumerate().map(|(i, l)| {
                let l = l.trim_end_matches('\r');
                if i == 0 {
                    l
                } else {
                    l.strip_prefix(indent.as_str()).unwrap_or(l)
                }
                .to_string()
            })
        })
        .collect();
    let block: Vec<String> = tag_block(&tags)
        .into_iter()
        .map(|l| format!("{indent}{l}"))
        .collect();
    // A blank line sets the block apart from text above and below it.
    let prev_line = text[..ls.saturating_sub(1)]
        .rsplit('\n')
        .next()
        .unwrap_or("");
    let next_line = text.get(le + 1..).and_then(|t| t.split('\n').next());
    let mut rep = String::new();
    let start = if container {
        rep.push_str(nl);
        ls + before.trim_end().len()
    } else if before.trim_start_matches('\u{feff}').trim().is_empty() {
        if ls > 0 && !prev_line.trim().is_empty() {
            rep.push_str(nl);
        }
        // Keep a byte-order mark at the start of the file.
        ls + (before.len() - before.trim_start_matches('\u{feff}').len())
    } else {
        rep.push_str(nl);
        rep.push_str(nl);
        ls + before.trim_end().len()
    };
    rep.push_str(&block.join(nl));
    let after = &text[last.end..le];
    let end = if after.trim().is_empty() {
        if next_line.is_some_and(|l| !l.trim().is_empty()) {
            rep.push_str(nl);
        }
        // Up to the line end, keeping a `\r` of a CRLF line ending.
        if after.ends_with('\r') { le - 1 } else { le }
    } else {
        rep.push_str(nl);
        rep.push_str(nl);
        rep.push_str(&indent);
        last.end + (after.len() - after.trim_start().len())
    };
    (start..end, rep)
}

/// Whether `before` (the text before a tag on its line) is one Markdown list marker (`-`,
/// `*`, `+`, `1.`, `1)`) whose content starts within three columns, where tyr still reads a
/// fence. Blockquotes are not containers here: tyr does not read fences inside them.
fn is_container_prefix(before: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:[-*+]|\d[.)]) {1,2}$").expect("valid regex")
    });
    RE.is_match(before)
}

/// The edit that turns the visible tag at `span` back into a plain tag.
fn to_plain(doc: &Doc, span: Range<usize>) -> (Range<usize>, String) {
    let text = &doc.text;
    let ls = text[..span.start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let le = doc.line_end(span.end);
    let before = text[ls..span.start]
        .trim_end_matches(' ')
        .trim_end_matches('`');
    let after = text[span.end..le]
        .trim_start_matches(' ')
        .trim_start_matches('`');
    (ls + before.len()..le - after.len(), text[span].to_string())
}
