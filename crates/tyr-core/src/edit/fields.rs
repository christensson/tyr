//! Edits of an item's own attributes, fields and text: ids, obsolete, reviewed fingerprints,
//! values (also of several lines, ADR 0027) and the wording of its prose.

use super::*;

// ---------------------------------------------------------------------------------------------
// Ids

/// Give every item in the file that has no id, or a blank one, a new UUIDv4. Returns the new
/// ids.
pub fn assign_ids(model: &Model, path: &Path) -> Result<Vec<String>> {
    let doc = Doc::load(model, path)?;
    let mut places = Vec::new();
    for r in doc.parsed.raw.iter().filter(|r| r.written_id().is_none()) {
        // A blank one is written over, where it stands.
        let blank = (r
            .attr("id")
            .and(crate::parse::attr_spans(&doc.scan_view, r.open.clone())))
        .and_then(|(attrs, _)| attrs.into_iter().find(|a| a.name == "id"));
        let behind_name = r.open.start + "<tyr-item".len();
        places.push(blank.map_or(behind_name..behind_name, |a| a.span));
    }
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let (out, ids) = with_ids(&doc.text, &mut places);
    doc.save(&out, model)?;
    Ok(ids)
}

/// `text` with a new id written at each of `places`, over the attribute that stands there or,
/// where the place is empty, behind the tag's name; and the ids in the order of the text. In one
/// pass from the start: inserting into the text once per item would copy the rest of the file
/// each time, which grows with the square of the items.
pub(super) fn with_ids(text: &str, places: &mut [Range<usize>]) -> (String, Vec<String>) {
    places.sort_unstable_by_key(|p| p.start);
    let ids: Vec<String> = places.iter().map(|_| new_id()).collect();
    let mut out = String::with_capacity(text.len() + ids.len() * (" id=\"\"".len() + 36));
    let mut from = 0;
    for (at, id) in places.iter().zip(&ids) {
        #[cfg(test)]
        crate::growth::step_by(at.start - from);
        out.push_str(&text[from..at.start]);
        out.push_str(if at.is_empty() { " id=\"" } else { "id=\"" });
        out.push_str(id);
        out.push('"');
        from = at.end;
    }
    out.push_str(&text[from..]);
    (out, ids)
}

/// Mark the item `id` obsolete (`obsolete="true"` on its open tag) or, with `obsolete`
/// false, remove the attribute. Other attributes stay as written. Returns whether the file
/// changed; the result is re-parsed to confirm the item reads back as intended.
pub fn set_obsolete(model: &Model, path: &Path, id: &str, obsolete: bool) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.editable(id)?;
    let open = raw.open.clone();
    let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone()).ok_or_else(|| {
        err!(
            Internal,
            "internal error: cannot read the opening tag of {}",
            crate::scan::short_id(id)
        )
    })?;
    let current = attrs.iter().find(|a| a.name == "obsolete");
    let wrapped = doc.text[open.clone()].contains('\n');
    let mut out = doc.text.clone();
    match (current, obsolete) {
        (Some(a), true) => {
            if a.value.trim() == "true" {
                return Ok(false);
            }
            out.replace_range(a.span.clone(), "obsolete=\"true\"");
        }
        (Some(a), false) => {
            // With the whitespace before it, which in a wrapped tag holds a line break and
            // the comment marker of its line (blank in the scan view).
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
        }
        (None, true) => {
            // After the last attribute: on a line of its own in a wrapped tag.
            let at = attrs
                .last()
                .map_or(open.start + "<tyr-item".len(), |a| a.span.end);
            let insert = if wrapped {
                format!(
                    "{}{}  obsolete=\"true\"",
                    doc.nl,
                    doc.lines().continuation_prefix(open.start)
                )
            } else {
                " obsolete=\"true\"".to_string()
            };
            out.insert_str(at, &insert);
        }
        (None, false) => return Ok(false),
    }
    // With a line width, the tag is laid out again: wrapped when it grew too long, back on
    // one line when it fits again. Laid out from the check's parse, which is parsed again
    // only when the layout changed the text.
    let mut check = Doc::from_text(model, path, out.clone())?;
    if let Some(width) = doc.line_width {
        let raw = check.item(id)?;
        if let Some((r, t)) = check
            .lines()
            .layout_edit(raw.open.clone(), width, check.nl, true)
        {
            out.replace_range(r, &t);
            check = Doc::from_text(model, path, out.clone())?;
        }
    }
    let back = check.item(id)?;
    if (back.attr("obsolete").map(str::trim) == Some("true")) != obsolete
        || !others_kept(&doc, &check, id)
    {
        bail!(
            Internal,
            "marking {id} obsolete would change {} unexpectedly",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// Set the `reviewed` attribute of links of item `id`: `values` holds the index of each link
/// among the item's links, in file order, and its new value. The attribute is replaced where
/// the link has one, else added after its last attribute; every other byte is kept. Link
/// tags are not wrapped, as elsewhere. Returns the number of links changed.
pub fn set_links_reviewed(
    model: &Model,
    path: &Path,
    id: &str,
    values: &[(usize, String)],
) -> Result<usize> {
    change_item(model, path, id, Change::Reviewed(values.to_vec()))
}

/// The edit of [`set_links_reviewed`], and with no value for a link the one that removes its
/// attribute with the white space before it; `None` when every link has its value already.
pub(super) fn reviewed_edit<'a>(
    doc: &Doc,
    raw: &RawItem,
    values: impl Iterator<Item = (usize, Option<&'a str>)>,
) -> Result<Option<ItemEdit>> {
    let id = || crate::scan::short_id(raw.attr("id").unwrap_or_default()).to_string();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (index, value) in values {
        let Some(link) = raw.links.get(index) else {
            bail!(
                Internal,
                "internal error: item {} has no link {index}",
                id()
            );
        };
        if link.reviewed.as_deref() == value {
            continue;
        }
        let (attrs, end_at) = link_attrs(&doc.scan_view, link.span.clone()).ok_or_else(|| {
            err!(
                Internal,
                "internal error: cannot read a link tag of {}",
                id()
            )
        })?;
        let there = attrs.iter().position(|a| a.name == "reviewed");
        let Some(value) = value else {
            let Some((n, a)) = there.map(|n| (n, &attrs[n])) else {
                continue;
            };
            // Up to the attribute before it, or to the tag's name.
            let from = match n {
                0 => doc.scan_view[..a.span.start].trim_end().len(),
                n => attrs[n - 1].span.end,
            };
            edits.push((from..a.span.end, String::new()));
            continue;
        };
        let attr = format!("reviewed=\"{}\"", escape_attr(value));
        match there.map(|n| &attrs[n]) {
            Some(a) => edits.push((a.span.clone(), attr)),
            None => {
                let at = attrs.last().map_or(end_at, |a| a.span.end);
                edits.push((at..at, format!(" {attr}")));
            }
        }
    }
    let count = edits.len();
    let start = edits.iter().map(|(r, _)| r.start).min();
    let end = edits.iter().map(|(r, _)| r.end).max();
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(None);
    };
    // One edit, from the first link changed to the last.
    let edits = (edits.into_iter())
        .map(|(r, t)| (r.start - start..r.end - start, t))
        .collect();
    Ok(Some(ItemEdit {
        range: start..end,
        text: apply_edits(&doc.text[start..end], edits),
        tag: false,
        count,
    }))
}

/// The attributes of the link tag starting `span` (which may run on to a closing tag), and
/// where its final `>` or `/>` starts.
fn link_attrs(scan: &str, span: Range<usize>) -> Option<(Vec<crate::parse::AttrSpan>, usize)> {
    scan[span.clone()]
        .match_indices('>')
        .find_map(|(i, _)| crate::parse::attr_spans(scan, span.start..span.start + i + 1))
}

/// What to remove from the text for node or attribute `span` to go: the whole line(s) when
/// it stands alone on them, else just the span.
fn removed_with(doc: &Doc, span: Range<usize>) -> Range<usize> {
    let (ls, first) = doc.line_info(span.start);
    let le = doc.line_end(span.end);
    let alone = first == span.start && doc.data_view[span.end..le].trim().is_empty();
    if !alone || !doc.whole_lines(&span) {
        return span;
    }
    let mut end = if le < doc.text.len() { le + 1 } else { le };
    // In Markdown, not two blank lines where it was between blank lines.
    if doc.layout.markdown
        && ls > 0
        && end < doc.text.len()
        && Doc::blank_line(
            &doc.text,
            doc.text[..ls - 1].rfind('\n').map_or(0, |p| p + 1),
        )
        && Doc::blank_line(&doc.text, end)
    {
        end = (doc.text[end..].find('\n')).map_or(doc.text.len(), |p| end + p + 1);
    }
    ls..end
}

/// Replace `old` with `new` in the text of item `id`: the prose between its tags, title
/// included. `old` must occur exactly once there and may not touch a tag; with `title`,
/// `old` is the item's title, replaced where it is written ([`title_span`]: over the lines
/// of a wrapped sentence, its inline Markdown included), else at its first occurrence. In
/// a source comment, a line break in
/// `old` may be given without the comment marker, and a line break in `new` gets the marker
/// of the line the match starts on. Text not there as given is looked for by its lines, as
/// the item is read ([`by_lines`]: without trailing spaces, a run of blank lines as one);
/// the lines `new` keeps then keep their bytes. The file is parsed again before it is written, and the
/// edit is refused if the item's tags, fields or links, or the other items, would change.
/// Returns `false` when nothing changes. The `title` `old` is given as it is shown, and may be
/// written with markup that an equal `new` leaves out; `#`s at the end of a new one are escaped
/// where they would close its heading. With `dry`, nothing is written.
pub fn replace_text(
    model: &Model,
    path: &Path,
    id: &str,
    old: &str,
    new: &str,
    title: bool,
    dry: bool,
) -> Result<bool> {
    let Some((doc, out, check)) = text_replaced(model, path, id, old, new, title)? else {
        return Ok(false);
    };
    if !dry {
        doc.save_checked(&out, model, check)?;
    }
    Ok(true)
}

/// The file, its text with the replacement made, and that text's parse; `None` when nothing
/// changes.
fn text_replaced(
    model: &Model,
    path: &Path,
    id: &str,
    old: &str,
    new: &str,
    title: bool,
) -> Result<Option<(Doc, String, Doc)>> {
    if old.is_empty() {
        bail!(InvalidInput, "the text to replace is empty");
    }
    if old == new && !title {
        return Ok(None);
    }
    if has_structure_tags(old) || has_structure_tags(new) {
        bail!(
            InvalidInput,
            "the text may not contain tyr tags other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>, unless as code within a line of text; change fields with `set` and links with `link` and `unlink`"
        );
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.editable(id)?;
    let Some(close) = raw.close.clone() else {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    };
    let body = raw.open.end..close.start;
    let tags = raw.tag_spans();
    let nl = doc.nl;
    // Where `old` is in the body, outside every tag: as given, then with comment markers.
    let find = |needle: &str| -> Vec<Range<usize>> {
        doc.text[body.clone()]
            .match_indices(needle)
            .map(|(at, m)| body.start + at..body.start + at + m.len())
            .filter(|r| !tags.iter().any(|t| t.start < r.end && r.start < t.end))
            .collect()
    };
    let as_given = old.replace("\r\n", "\n").replace('\n', nl);
    let written = title
        .then(|| title_span(&doc, body.clone(), &tags, old))
        .flatten();
    // Whether the title is the format's reading of the text: the model sets no `title` source.
    let ft = model.file_type_for(path);
    let from_format = ft.is_some_and(|ft| ft.title.is_none())
        && raw
            .attr("type")
            .and_then(|t| model.item_type(t))
            .is_none_or(|d| d.title.is_none());
    // `#`s at its end would close a heading that starts with them.
    let in_heading = from_format
        && ft.is_some_and(|ft| ft.is_markdown())
        && (written.as_ref()).is_some_and(|(span, _)| {
            let line = doc.text[..span.start].rfind('\n').map_or(0, |p| p + 1);
            doc.text[line..span.start].trim().ends_with('#')
        });
    let new = match in_heading {
        true => crate::formats::title_in_heading(new),
        false => new.into(),
    };
    let new = new.as_ref();
    let mut hits = match &written {
        Some((span, _)) => vec![span.clone()],
        None => find(&as_given),
    };
    if hits.is_empty() && old.contains('\n') {
        let mut forms: Vec<String> = Vec::new();
        for (nl_at, _) in doc.text[body.clone()].match_indices('\n') {
            // The prefix of the next line: up to its first character of content.
            let ls = body.start + nl_at + 1;
            let le = doc.line_end(ls);
            let first = doc.data_view[ls..le]
                .find(|c: char| !c.is_whitespace())
                .map_or(le, |p| ls + p);
            let prefix = doc.lines().prefix(ls, first);
            if !prefix.is_empty() && !forms.contains(&prefix) {
                forms.push(prefix);
            }
        }
        for prefix in forms {
            let blank = prefix.trim_end().to_string();
            let marked: Vec<String> = old
                .split('\n')
                .enumerate()
                .map(|(n, line)| match (n, line.is_empty()) {
                    (0, _) => line.to_string(),
                    (_, true) => blank.clone(),
                    _ => format!("{prefix}{line}"),
                })
                .collect();
            hits = find(&marked.join(nl));
            if !hits.is_empty() {
                break;
            }
        }
    }
    let mut lines = Vec::new();
    if hits.is_empty() && old.contains('\n') {
        lines = by_lines(&doc, body.clone(), &tags, old);
        hits = (lines.iter())
            .map(|m| m[0].span.start..m[m.len() - 1].span.end)
            .collect();
    }
    let at = match hits.len() {
        0 => {
            let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            // Its words follow each other in the item as read, so a tag stands in between.
            let split = !title && !old.trim().is_empty() && words(&raw.data).contains(&words(old));
            bail!(
                NotFound,
                "the text to replace is not in the text of {}{}",
                crate::scan::short_id(id),
                if split { ONLY_SPLIT } else { "" }
            )
        }
        1 => hits[0].clone(),
        _ if title => hits[0].clone(),
        n => bail!(
            Ambiguous,
            "the text to replace occurs {n} times in the item; give more of the text around it"
        ),
    };
    // A line break in the new text continues the comment of the line the match starts on.
    let prefix = doc.prefix_at(at.start);
    let blank = prefix.trim_end().to_string();
    let replacement = if let [found] = lines.as_slice() {
        keep_lines(&doc, found, &new.replace("\r\n", "\n"), &prefix)
    } else {
        new.replace("\r\n", "\n")
            .split('\n')
            .enumerate()
            .map(|(n, line)| match (n, line.is_empty()) {
                (0, _) => line.to_string(),
                (_, true) => blank.clone(),
                _ => format!("{prefix}{line}"),
            })
            .collect::<Vec<_>>()
            .join(nl)
            + written.as_ref().map_or("", |(_, tail)| tail.as_str())
    };
    let what = if title { "the title" } else { "the text" };
    // Text over several comments, as it stands in the file, names their marks itself.
    if doc.stays_in_comment(at.start, what, old).is_ok() {
        doc.stays_in_comment(at.start, what, new)?;
    }
    let mut out = doc.text.clone();
    out.replace_range(at, &replacement);
    if out == doc.text {
        return Ok(None);
    }

    let check = Doc::from_text(model, path, out.clone())?;
    refuse_new_unknown_tags(Some(&doc), &check)?;
    if !only_text_changed(&doc, &check, id)? {
        bail!(
            InvalidInput,
            "replacing that text would change the item's tags or other items; give text between the tags"
        );
    }
    // A title the format takes from the text (the model sets no `title` source) reads back
    // as given: a first sentence that the text goes on after would otherwise run on into it.
    let title_of = |r: &RawItem| doc.format.title(&crate::refs::without_tags(&r.data));
    if title && from_format && title_of(raw).as_deref() == Some(old) {
        let now = title_of(check.item(id)?).unwrap_or_default();
        if now != doc.format.plain_title(new) {
            bail!(
                InvalidInput,
                "the title would read \"{now}\": end it with a full stop, or put a blank line after it"
            );
        }
    }
    Ok(Some((doc, out, check)))
}

/// Whether `check` holds the items of `doc` with the same tags, and only the text of item `id`
/// may be another.
pub(super) fn only_text_changed(doc: &Doc, check: &Doc, id: &str) -> Result<bool> {
    let same_shape = check.parsed.items.len() == doc.parsed.items.len()
        && check
            .parsed
            .items
            .iter()
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (a.id == canonical_id(id) || a.data == b.data));
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            r.fields
                .iter()
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            r.links
                .iter()
                .map(|l| (l.link_type.clone(), l.target.clone(), l.reviewed.clone()))
                .collect::<Vec<_>>(),
        )
    };
    Ok(same_shape && tags_of(check.item(id)?) == tags_of(doc.item(id)?))
}

/// What [`replace_text`] adds when the text is the item's but tags stand inside it.
pub const ONLY_SPLIT: &str = ": tags stand between its parts";

/// A line of the text to replace, found in the file.
struct FoundLine {
    /// The line as given, without trailing white space.
    text: String,
    /// Its bytes in the file, without the line ending: from the line's start (the first:
    /// from where the text starts) to its end with its trailing spaces (the last: to where
    /// the text ends); for a blank line, the whole run of blank lines.
    span: Range<usize>,
    /// Where its text starts, after the comment marker and the item's indentation.
    from: usize,
}

/// Every place in `body` where the lines of `old` stand as the item is read
/// ([`crate::formats::clean_block`]): without comment markers, the indentation they share
/// and trailing white space, a run of blank lines as one. The first line may be the end of
/// a line of the file and the last the start of one; no tag stands between.
fn by_lines(
    doc: &Doc,
    body: Range<usize>,
    tags: &[Range<usize>],
    old: &str,
) -> Vec<Vec<FoundLine>> {
    let data = doc.format.views(&doc.text).data;
    // Each line of the body: its bytes without the line ending, and as read.
    let mut file: Vec<Range<usize>> = Vec::new();
    let mut ls = body.start;
    while ls <= body.end {
        let le = doc.line_end(ls).min(body.end);
        let end = if doc.text[ls..le].ends_with('\r') {
            le - 1
        } else {
            le
        };
        file.push(ls..end);
        ls = le + 1;
    }
    let read = |r: &Range<usize>| data[r.clone()].trim_end();
    let given: Vec<&str> = old.split('\n').collect();
    let last = given.len() - 1;
    // Blank lines inside `old` as one.
    let mut lines: Vec<&str> = Vec::new();
    for (k, l) in given.iter().enumerate() {
        let l = if k == last { l } else { l.trim_end() };
        let inside = k > 1 && k < last;
        if !(inside && l.is_empty() && lines.last().is_some_and(|p| p.is_empty())) {
            lines.push(l);
        }
    }
    let last = lines.len() - 1;
    let at = |first: usize| -> Option<Vec<FoundLine>> {
        let r = file[first].clone();
        let t = read(&r);
        // Starting with blank lines: from the end of the line above them, not from each
        // blank line too.
        if first > 0 && last > 1 && lines[0].is_empty() && lines[1].is_empty() && t.is_empty() {
            return None;
        }
        let start = r.start + t.len().checked_sub(lines[0].len())?;
        if !t.ends_with(lines[0]) {
            return None;
        }
        let mut found = vec![FoundLine {
            text: lines[0].to_string(),
            span: start..r.end,
            from: start,
        }];
        let mut i = first + 1;
        // The indentation of the item's lines, known from the first with text.
        let mut indent: Option<usize> = None;
        for (k, &l) in lines.iter().enumerate().skip(1) {
            let r = file.get(i)?.clone();
            let t = read(&r);
            if l.trim().is_empty() && k < last {
                let run = file[i..].iter().take_while(|r| read(r).is_empty()).count();
                if run == 0 {
                    return None;
                }
                i += run;
                found.push(FoundLine {
                    text: String::new(),
                    span: r.start..file[i - 1].end,
                    from: r.start,
                });
                continue;
            }
            let lead = |s: &str| s.len() - s.trim_start().len();
            let by = match indent {
                Some(by) => by,
                None => lead(t).checked_sub(lead(l))?,
            };
            let rest = t.get(by..).filter(|_| lead(t) >= by)?;
            let whole = rest == l.trim_end();
            if !(whole || k == last && rest.starts_with(l)) {
                return None;
            }
            indent = Some(by);
            let end = if whole { r.end } else { r.start + by + l.len() };
            found.push(FoundLine {
                text: l.trim_end().to_string(),
                span: r.start..end,
                from: r.start + by,
            });
            i += 1;
        }
        let all = start..found[last].span.end;
        (!tags.iter().any(|t| t.start < all.end && all.start < t.end)).then_some(found)
    };
    (0..file.len()).filter_map(at).collect()
}

/// `new` in place of the lines `found`: a line that stays keeps its bytes (its trailing
/// spaces, the length of a run of blank lines, its line ending), another is written after
/// the comment marker and indentation of the lines around it, or `prefix` when none of
/// them has text.
fn keep_lines(doc: &Doc, found: &[FoundLine], new: &str, prefix: &str) -> String {
    let prefix = (found.iter().skip(1))
        .find(|l| !l.text.is_empty())
        .map_or(prefix, |l| &doc.text[l.span.start..l.from]);
    // What closes the comment of a line that is one of its own (`/** Text. */`).
    let closes = |l: &FoundLine| {
        let ls = doc.text[..l.from].rfind('\n').map_or(0, |p| p + 1);
        let own = |c: &&Range<usize>| c.start >= ls && c.end <= l.span.end;
        let c = doc.block_comment_at(l.from).filter(own);
        c.map_or("", |c| &doc.text[l.from + l.text.len()..c.end])
    };
    let first_closes = closes(&found[0]);
    let closes = (found.iter().skip(1))
        .find(|l| !l.text.is_empty())
        .map_or(first_closes, closes);
    let old: Vec<&str> = found.iter().map(|l| l.text.as_str()).collect();
    let new: Vec<&str> = new.split('\n').collect();
    let mut stays = vec![None; new.len()];
    for (o, n) in crate::diff::same_lines(&old, &new) {
        stays[n] = Some(o);
    }
    let mut out = String::new();
    for (n, (line, stays)) in new.iter().zip(stays).enumerate() {
        let mut nl = doc.nl;
        match stays.map(|o: usize| (o, &found[o])) {
            Some((o, l)) => {
                // The first line of either has no prefix of its own.
                let at = match (n, o) {
                    (0, _) => l.from,
                    (_, 0) => {
                        out.push_str(prefix);
                        l.from
                    }
                    _ => l.span.start,
                };
                out.push_str(&doc.text[at..l.span.end]);
                if o + 1 < found.len() {
                    let end = &doc.text[l.span.end..];
                    nl = if end.starts_with('\r') { "\r\n" } else { "\n" };
                }
            }
            None if n == 0 => {
                out.push_str(line);
                out.push_str(first_closes);
            }
            None if line.is_empty() => {
                out.push_str(prefix.trim_end());
                out.push_str(closes);
            }
            None => {
                out.push_str(prefix);
                out.push_str(line);
                out.push_str(closes);
            }
        }
        if n + 1 < new.len() {
            out.push_str(nl);
        }
    }
    out
}

/// Where the title `title` is written in `body`, outside `tags`: on a heading (its text,
/// after the `#`s, without closing ones), or from the first line of prose to the end of
/// that line or of a sentence on it or a later line of the same paragraph, such that the
/// text there, its lines joined by spaces (comment markers left out) and cleaned as a
/// title is, is `title`. The first such place; `None` when there is none (a title taken
/// from a field, or by a pattern). When the title runs over
/// lines and its last line goes on after it, that rest is moved to a line of its own (with
/// its line's prefix, given as the text to put after the new title), so that the new title
/// is still the first line and the rest does not join it.
fn title_span(
    doc: &Doc,
    body: Range<usize>,
    tags: &[Range<usize>],
    title: &str,
) -> Option<(Range<usize>, String)> {
    let in_tag = |at: usize| tags.iter().any(|t| t.start <= at && at < t.end);
    // Each line's content in the body: from its first character (in the scan view, so
    // without the comment marker) to its end, trailing whitespace left out.
    // A code span is blank in the scan view: one that starts a line is found in the data view.
    let data = doc.format.views(&doc.text).data;
    let mut lines: Vec<Range<usize>> = Vec::new();
    let mut ls = body.start;
    while ls < body.end {
        let le = doc.line_end(ls).min(body.end);
        let first_in = |view: &str| {
            (view[ls..le].find(|c: char| !c.is_whitespace() && c != '\u{feff}'))
                .map_or(le, |p| ls + p)
        };
        let shown = first_in(&data);
        let first = match doc.text[shown..le].starts_with('`') {
            true => shown,
            false => first_in(&doc.scan_view),
        };
        let end = first + doc.text[first..le].trim_end().len();
        lines.push(first..end);
        ls = le + 1;
    }
    let usable = |r: &Range<usize>| !r.is_empty() && !in_tag(r.start);
    let ends_sentence = |c: char| matches!(c, '.' | '?' | '!');
    let fence = |r: &Range<usize>| {
        ["```", "~~~"]
            .iter()
            .any(|f| doc.text[r.clone()].starts_with(f))
    };
    let underline = |r: &Range<usize>| {
        let t = &doc.text[r.clone()];
        !t.is_empty() && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-'))
    };
    // A title starts on the first line of prose or on a heading, which is one line.
    let first = lines.iter().position(|r| usable(r) && !fence(r));
    for (i, line) in lines.iter().enumerate() {
        let heading = usable(line)
            && (doc.text[line.clone()].starts_with('#')
                || lines.get(i + 1).is_some_and(|n| usable(n) && underline(n)));
        if !(heading || first == Some(i)) {
            continue;
        }
        let span = if heading { 1 } else { usize::MAX };
        let content = &doc.text[line.clone()];
        let marks = match heading {
            true => content.len() - content.trim_start_matches('#').len(),
            false => crate::formats::title_start(content),
        };
        let start =
            line.start + marks + (content[marks..].len() - content[marks..].trim_start().len());
        // The lines joined by spaces, and for each line where it starts in `joined` and in
        // the file.
        let mut joined = String::new();
        for (k, next) in lines[i..]
            .iter()
            .take_while(|r| usable(r))
            .take(span)
            .enumerate()
        {
            let from = if k == 0 { start } else { next.start };
            if k > 0 {
                joined.push(' ');
            }
            let at = joined.len();
            let part = &doc.text[from..next.end];
            joined.push_str(part);
            // Candidate ends: after each sentence end, the line's end, and the line's end
            // before a heading's closing `#`s.
            let closing = part.trim_end_matches('#').trim_end().len();
            let ends = part
                .char_indices()
                .filter(|&(_, c)| ends_sentence(c))
                .map(|(p, c)| p + c.len_utf8())
                .filter(|&p| part[p..].is_empty() || part[p..].starts_with(char::is_whitespace))
                .chain([closing, part.len()]);
            for e in ends {
                if doc.format.plain_title(&joined[..at + e]) == title
                    && !tags.iter().any(|t| t.start < from + e && start < t.end)
                {
                    let rest = &doc.text[from + e..next.end];
                    let kept = rest.len() - rest.trim_start().len();
                    if k == 0 || rest.trim().is_empty() {
                        return Some((start..from + e, String::new()));
                    }
                    let ls = doc.text[..next.start].rfind('\n').map_or(0, |p| p + 1);
                    let tail = format!("{}{}", doc.nl, &doc.text[ls..next.start]);
                    return Some((start..from + e + kept, tail));
                }
            }
            if joined.len() > 2 * crate::formats::SENTENCE_MAX + title.len() {
                break;
            }
        }
    }
    None
}

/// Set field `name` of item `id` to `value`, or remove the field (`None`). A field written as
/// an attribute stays one, and one written as a `<tyr-field>` node stays a node; a new field
/// is written as a node when `node` is true (the model's `show`), else as an attribute.
/// Everything else in the file stays byte for byte. Returns false when nothing changed.
pub fn set_field(
    model: &Model,
    path: &Path,
    id: &str,
    name: &str,
    value: Option<&str>,
    node: bool,
) -> Result<bool> {
    let change = Change::Field {
        name: name.to_string(),
        value: value.map(str::to_string),
        node,
    };
    Ok(change_item(model, path, id, change)? > 0)
}

/// The value of field `name` as written: the attribute, else the node's, trimmed.
pub(super) fn field_value(raw: &RawItem, name: &str) -> Option<String> {
    raw.attr(name).map(str::to_string).or_else(|| {
        (raw.fields.iter())
            .find(|f| f.name.as_deref() == Some(name))
            .map(|f| f.value.trim().to_string())
    })
}

/// The edit of [`set_field`]; `None` when the field has the value already.
pub(super) fn field_edit(
    doc: &Doc,
    raw: &RawItem,
    name: &str,
    value: Option<&str>,
    node: bool,
) -> Result<Option<ItemEdit>> {
    if value.is_some_and(|v| v.contains(['\n', '\r'])) {
        bail!(InvalidInput, "a field value is one line");
    }
    let id = || crate::scan::short_id(raw.attr("id").unwrap_or_default()).to_string();
    let open = raw.open.clone();
    let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone()).ok_or_else(|| {
        err!(
            Internal,
            "internal error: cannot read the opening tag of {}",
            id()
        )
    })?;
    if field_value(raw, name).as_deref() == value {
        return Ok(None);
    }
    if let Some(v) = value {
        doc.stays_in_comment(open.start, &format!("the field `{name}`"), v)?;
    }
    let attr = attrs.iter().find(|a| a.name == name);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    // A value that would not read back as text in a node goes in its value attribute; a
    // link such as `title <https://…>` reads back as it is.
    let node_tag = |v: &str| {
        if v.contains('&')
            || v.contains("</")
            || v.contains("<tyr")
            || crate::parse::may_hold_tags(v)
        {
            format!(
                "<tyr-field name=\"{}\" value=\"{}\"/>",
                escape_attr(name),
                escape_attr(v)
            )
        } else {
            format!("<tyr-field name=\"{}\">{v}</tyr-field>", escape_attr(name))
        }
    };
    // The opening tag with `r` of it replaced.
    let in_tag = |r: Range<usize>, t: &str| ItemEdit {
        range: open.clone(),
        text: format!(
            "{}{t}{}",
            &doc.text[open.start..r.start],
            &doc.text[r.end..open.end]
        ),
        tag: true,
        count: 1,
    };
    let at = |range: Range<usize>, text: String| ItemEdit {
        range,
        text,
        tag: false,
        count: 1,
    };
    Ok(Some(match (attr, field, value) {
        (Some(a), _, Some(v)) => in_tag(a.span.clone(), &format!("{name}=\"{}\"", escape_attr(v))),
        (Some(a), _, None) => {
            // With the whitespace before it, which in a wrapped tag holds a line break and
            // the comment marker of its line (blank in the scan view).
            let start = doc.scan_view[..a.span.start].trim_end().len();
            in_tag(start..a.span.end, "")
        }
        (None, Some(f), Some(v)) => at(f.span.clone(), node_tag(v)),
        (None, Some(f), None) => at(removed_with(doc, f.span.clone()), String::new()),
        (None, None, None) => return Ok(None),
        (None, None, Some(v)) if node => {
            if raw.close.as_ref().is_none_or(|c| c.start == c.end) {
                bail!(
                    NotAllowed,
                    "item {} has no body to hold <tyr-field>; give it </tyr-item> first",
                    id()
                );
            }
            // After the other fields, else before the links, else above the close tag.
            let named = raw.fields.iter().max_by_key(|f| f.span.end);
            let place = match (named, raw.links.iter().min_by_key(|l| l.span.start)) {
                (Some(f), _) => Place::After(f.span.clone()),
                (None, Some(l)) => Place::Before(l.span.clone()),
                (None, None) => Place::Close,
            };
            let (p, text) = insert_node(doc, raw, &node_tag(v), place);
            at(p..p, text)
        }
        (None, None, Some(v)) => {
            // After the last attribute: on a line of its own in a wrapped tag.
            let end = attrs
                .last()
                .map_or(open.start + "<tyr-item".len(), |a| a.span.end);
            let text = format!("{name}=\"{}\"", escape_attr(v));
            let insert = if doc.text[open.clone()].contains('\n') {
                format!(
                    "{}{}  {text}",
                    doc.nl,
                    doc.lines().continuation_prefix(open.start)
                )
            } else {
                format!(" {text}")
            };
            in_tag(end..end, &insert)
        }
    }))
}

/// Set (or with `None` remove) the field `name` of item `id`, a `text` or `markdown` field
/// (`markdown`: its value is Markdown), whose value may hold several lines (ADR 0027). It is
/// always written as a `<tyr-field>` node with the item's other closing tags: in a
/// Markdown tag block, a Markdown value goes between two blocks, as Markdown that renders
/// (the block is split around it), and a text value inside the block, as code that keeps
/// its line breaks; in a source comment, each line gets the comment's marker. The value is
/// kept as [`crate::model::long_value`] gives it. Returns false when nothing changed.
/// Why a value of several lines (ADR 0027) cannot be written, if it cannot: a tag in it
/// would be read as one, and a fence line would end or open the tag blocks around it. A
/// Markdown value may hold code blocks, each closed, but no `xml tyr` block; a text value
/// no fence line at all. Checked before anything is written.
pub fn long_value_problem(value: &str, markdown: bool) -> Option<String> {
    if value.contains("<tyr-") || value.contains("</tyr-") {
        return Some("the value holds `<tyr-`, which would be read as a tag".into());
    }
    if let Some(message) = crate::parse::unknown_in_text(value) {
        return Some(format!("in the value {message}"));
    }
    let fence = |l: &str| -> Option<(char, usize, String)> {
        let t = l.trim_start();
        let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
        let n = t.chars().take_while(|x| *x == c).count();
        (n >= 3).then(|| (c, n, t[n..].trim().to_string()))
    };
    if !markdown {
        return value.lines().any(|l| fence(l).is_some()).then(|| {
            "a line of a text field cannot start with ``` or ~~~ (it would end the tag block); make the field markdown".into()
        });
    }
    let mut open: Option<(char, usize)> = None;
    for l in value.lines() {
        let Some((c, n, info)) = fence(l) else {
            continue;
        };
        match open {
            None if info.starts_with("xml tyr") => {
                return Some(
                    "the value holds an ```xml tyr block, which would be read as tags".into(),
                );
            }
            None => open = Some((c, n)),
            Some((oc, on)) if c == oc && n >= on && info.is_empty() => open = None,
            Some(_) => {}
        }
    }
    open.map(|(c, n)| {
        format!(
            "the value opens a code block it does not close, which would swallow the tags after it; close it with a line of {}",
            c.to_string().repeat(n)
        )
    })
}

pub fn set_long_field(
    model: &Model,
    path: &Path,
    id: &str,
    name: &str,
    value: Option<&str>,
    markdown: bool,
) -> Result<bool> {
    long_field(model, path, id, name, value, markdown, false)
}

/// [`set_long_field`]; with `dry` nothing is written, and what the write refuses is
/// refused.
pub(crate) fn long_field(
    model: &Model,
    path: &Path,
    id: &str,
    name: &str,
    value: Option<&str>,
    markdown: bool,
    dry: bool,
) -> Result<bool> {
    let value = value
        .map(crate::model::long_value)
        .filter(|v| !v.is_empty());
    if let Some(m) = value
        .as_deref()
        .and_then(|v| long_value_problem(v, markdown))
    {
        bail!(InvalidInput, "field '{name}': {m}");
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.editable(id)?;
    let attr_now = raw.attr(name).map(str::to_string);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    let current = attr_now
        .clone()
        .or_else(|| field.map(|f| crate::model::long_value(&f.value)));
    if current == value {
        return Ok(false);
    }
    if let Some(v) = &value {
        doc.stays_in_comment(raw.open.start, &format!("the field `{name}`"), v)?;
    }
    // What is written now goes first: an attribute, or a node wherever it is.
    let mut out = doc.text.clone();
    if attr_now.is_some() {
        let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, raw.open.clone())
            .ok_or_else(|| err!(Internal, "internal error: cannot read the opening tag"))?;
        if let Some(a) = attrs.iter().find(|a| a.name == name) {
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
        }
    } else if let Some(f) = field {
        out.replace_range(removed_with(&doc, f.span.clone()), "");
    }
    if let Some(v) = &value {
        let now = Doc::from_text(model, path, out.clone())?;
        let raw = now.item(id)?;
        let close = (raw.close.clone())
            .filter(|c| c.start < c.end)
            .ok_or_else(|| {
                err!(
                    NotAllowed,
                    "item {} has no body to hold <tyr-field>; give it </tyr-item> first",
                    crate::scan::short_id(id)
                )
            })?;
        let mut tags: Vec<Range<usize>> = (raw.fields.iter().map(|f| f.span.clone()))
            .chain(raw.links.iter().map(|l| l.span.clone()))
            .filter(|r| r.end <= close.start)
            .collect();
        tags.sort_by_key(|r| r.start);
        // Before the first of the closing tags: those in the close tag's block, else those
        // with nothing but space between them and it.
        let block = now.block_at(close.start);
        let mut at = close.start;
        for r in tags.iter().rev() {
            let between = &now.scan_view[r.end..at];
            let together = match &block {
                Some(b) => b.contains(&r.start),
                None => between.trim().is_empty() && !now.text[r.end..at].contains("```"),
            };
            if !together {
                break;
            }
            at = r.start;
        }
        let nl = now.nl;
        let prefix = now.lines().continuation_prefix(at);
        let bare = prefix.trim_end().to_string();
        let comment = now.style_at(at).is_some();
        let line = |l: &str| {
            if l.is_empty() {
                bare.clone()
            } else {
                format!("{prefix}{l}")
            }
        };
        let body: Vec<String> = v.lines().map(line).collect();
        let open = format!("<tyr-field name=\"{}\">", escape_attr(name));
        let insert = match (&block, markdown && !comment) {
            (Some(b), true) => {
                // Close the block, write the value as Markdown, open a block again for the
                // rest of the tags, with the same fence.
                let fence_line = now.text[now.fence_open_start(b.start)..b.start]
                    .trim_end_matches(['\n', '\r'])
                    .trim_start()
                    .to_string();
                let marker: String = fence_line
                    .chars()
                    .take_while(|c| *c == '`' || *c == '~')
                    .collect();
                format!(
                    "{open}{nl}{prefix}{marker}{nl}{bare}{nl}{}{nl}{bare}{nl}{prefix}{fence_line}{nl}{prefix}</tyr-field>{nl}{prefix}",
                    body.join(nl)
                )
            }
            (None, true) => format!(
                "{open}{nl}{bare}{nl}{}{nl}{bare}{nl}{prefix}</tyr-field>{nl}{prefix}",
                body.join(nl)
            ),
            (Some(_), false) => {
                format!(
                    "{open}{nl}{}{nl}{prefix}</tyr-field>{nl}{prefix}",
                    body.join(nl)
                )
            }
            (None, false) => format!(
                "{open}{nl}{}{nl}{prefix}</tyr-field>{nl}{prefix}",
                body.join(nl)
            ),
        };
        out.insert_str(at, &insert);
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let back = check.item(id)?;
    let now = back
        .fields
        .iter()
        .find(|f| f.name.as_deref() == Some(name))
        .map(|f| crate::model::long_value(&f.value));
    if now != value || back.attr(name).is_some() || !others_kept(&doc, &check, id) {
        bail!(
            Internal,
            "setting field '{name}' of {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    match dry {
        true => doc.may_become(&out, model)?,
        false => doc.save_checked(&out, model, check)?,
    }
    Ok(true)
}

/// Set (or with `None` remove) the field `name` of the document `path` (its own field,
/// an attribute of its `<tyr-doc>`). Without a tag one is written: in Markdown, in the
/// file type's tag style, below a heading on its first line or at the top; in a source file, in a
/// line comment at the top (after a `#!` line). Returns whether the file changed.
pub fn set_doc_field(model: &Model, path: &Path, name: &str, value: Option<&str>) -> Result<bool> {
    doc_field(model, path, name, value, false)
}

/// [`set_doc_field`]; with `dry` nothing is written, and what the write refuses is refused.
pub(crate) fn doc_field(
    model: &Model,
    path: &Path,
    name: &str,
    value: Option<&str>,
    dry: bool,
) -> Result<bool> {
    if value.is_some_and(|v| v.contains(['\n', '\r'])) {
        bail!(InvalidInput, "a field value is one line");
    }
    let doc = Doc::load(model, path)?;
    let mut out = doc.text.clone();
    match (&doc.parsed.doc, value) {
        (Some(tag), _) => {
            let open = tag.span.clone();
            let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone())
                .ok_or_else(|| err!(Internal, "internal error: cannot read the <tyr-doc> tag"))?;
            let attr = attrs.iter().find(|a| a.name == name);
            let current = tag
                .attrs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str());
            if current == value {
                return Ok(false);
            }
            match (attr, value) {
                (Some(a), Some(v)) => {
                    out.replace_range(a.span.clone(), &format!("{name}=\"{}\"", escape_attr(v)))
                }
                (Some(a), None) => {
                    let start = doc.scan_view[..a.span.start].trim_end().len();
                    out.replace_range(start..a.span.end, "");
                }
                (None, Some(v)) => {
                    let at = attrs
                        .last()
                        .map_or(open.start + "<tyr-doc".len(), |a| a.span.end);
                    out.insert_str(at, &format!(" {name}=\"{}\"", escape_attr(v)));
                }
                (None, None) => return Ok(false),
            }
        }
        (None, None) => return Ok(false),
        (None, Some(v)) => {
            let tag = format!("<tyr-doc {name}=\"{}\"/>", escape_attr(v));
            let nl = doc.nl;
            if doc.layout.markdown {
                let block = if doc.tags == TagStyle::Fenced {
                    format!("```xml tyr{nl}{tag}{nl}```{nl}{nl}")
                } else {
                    format!("{tag}{nl}{nl}")
                };
                // Below a first heading (`# Title`, or a line underlined with `=`/`-`), else
                // at the top; after front matter (`---` … `---`) either way.
                let text = doc.text.as_str();
                let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |p| at + p + 1);
                let is_blank = |a: usize, b: usize| text[a..b].trim().is_empty();
                let mut top = text.len() - text.trim_start_matches('\u{feff}').len();
                if text[top..line_end(top)].trim_end() == "---" {
                    let mut at = line_end(top);
                    while at < text.len() {
                        let next = line_end(at);
                        if matches!(text[at..next].trim_end(), "---" | "...") {
                            top = next;
                            break;
                        }
                        at = next;
                    }
                    while top < text.len() && is_blank(top, line_end(top)) {
                        top = line_end(top);
                    }
                }
                let first_end = line_end(top);
                let underline = |a: usize, b: usize| {
                    let u = text[a..b].trim();
                    !u.is_empty() && (u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-'))
                };
                let heading_end = if text[top..first_end].starts_with('#') {
                    Some(first_end)
                } else if !is_blank(top, first_end)
                    && first_end < text.len()
                    && underline(first_end, line_end(first_end))
                {
                    Some(line_end(first_end))
                } else {
                    None
                };
                match heading_end {
                    None => out.insert_str(top, &block),
                    Some(hend) => {
                        let mut at = hend;
                        while at < text.len() && is_blank(at, line_end(at)) {
                            at = line_end(at);
                        }
                        if at == text.len() && !text.ends_with('\n') {
                            out.push_str(nl);
                            out.push_str(nl);
                            out.push_str(&block);
                        } else if at == hend {
                            out.insert_str(at, &format!("{nl}{block}"));
                        } else {
                            out.insert_str(at, &block);
                        }
                    }
                }
            } else {
                // A plain line comment (not a doc comment), else a block comment.
                let line = doc
                    .styles
                    .iter()
                    .filter_map(|s| match s {
                        crate::formats::CommentStyle::Line { marker } => Some(marker.as_str()),
                        _ => None,
                    })
                    .min_by_key(|m| m.len());
                let text = match line {
                    Some(m) => format!("{m} {tag}{nl}"),
                    None => match doc.styles.iter().find_map(|s| match s {
                        crate::formats::CommentStyle::Block { open, close, .. } => {
                            Some((open.as_str(), close.as_str()))
                        }
                        _ => None,
                    }) {
                        Some((o, c)) => format!("{o} {tag} {c}{nl}"),
                        None => bail!(
                            NotAllowed,
                            "{} has no comments to hold a <tyr-doc> tag",
                            path.display()
                        ),
                    },
                };
                let at = if doc.text.starts_with("#!") {
                    doc.text.find('\n').map_or(doc.text.len(), |p| p + 1)
                } else {
                    0
                };
                out.insert_str(at, &text);
            }
        }
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let now = (check.parsed.doc.as_ref())
        .and_then(|t| t.attrs.iter().find(|(k, _)| k == name))
        .map(|(_, v)| v.as_str());
    if now != value
        || !same_items(&check.parsed, &doc.parsed)
        || check
            .parsed
            .diagnostics
            .iter()
            .any(|d| d.code == crate::diagnostic::Code::MisplacedDocTag)
    {
        bail!(
            Internal,
            "setting field '{name}' of the document {} would change it unexpectedly",
            path.display()
        );
    }
    match dry {
        true => doc.may_become(&out, model)?,
        false => doc.save_checked(&out, model, check)?,
    }
    Ok(true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    fn model(dir: &Path) -> Model {
        let yaml = "items:\n  - name: req\nlinks:\n  - name: refines\n";
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// <tyr-item id="6665cc1d-de28-47b4-af1f-162461f0bc26" type="unittest">
    /// A document's first field writes its tag below the heading on its first line, after front
    /// matter too, written with `#` or underlined, and at the top where anything else comes
    /// first: words, a comment or a blank line.
    /// <tyr-link type="verifies" target="bbbdefa5-8f88-4a56-b7b0-9cd1e274008d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_place_of_a_documents_tag() {
        let yaml = concat!(
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
            "documents:\n  fields: [{name: owner, type: string}]\n"
        );
        let d = tempfile::tempdir().unwrap();
        let m = Model::from_str(yaml, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let f = d.path().join("a.md");
        for (above, below) in [
            ("# T\n\n", "Words.\n"),
            ("T\n=\n\n", "Words.\n"),
            ("---\na: b\n---\n\n# T\n\n", "Words.\n"),
            ("---\na: b\n---\n\n", "Words.\n\n# T\n"),
            ("", "Words.\n\n# T\n"),
            ("", "<!-- Terms -->\n\n# T\n"),
            ("", "\n# T\n"),
        ] {
            std::fs::write(&f, format!("{above}{below}")).unwrap();
            assert!(set_doc_field(&m, &f, "owner", Some("ana")).unwrap());
            let now = std::fs::read_to_string(&f).unwrap();
            assert_eq!(now, format!("{above}<tyr-doc owner=\"ana\"/>\n\n{below}"));
        }
    }

    /// The file `name` holding `text` after `old` of its item became `new`.
    fn replaced(name: &str, text: &str, old: &str, new: &str) -> Result<String> {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let f = d.path().join(name);
        std::fs::write(&f, text).unwrap();
        replace_text(&m, &f, ID, old, new, false, false)?;
        Ok(std::fs::read_to_string(&f).unwrap())
    }

    /// The text of the item as it is read.
    fn as_read(name: &str, text: &str) -> String {
        let d = tempfile::tempdir().unwrap();
        let doc = Doc::from_text(&model(d.path()), &d.path().join(name), text.into()).unwrap();
        doc.item(ID).unwrap().data.clone()
    }

    /// <tyr-item id="4a7d3f58-35d9-4faf-9b5e-1b88c40f6127" type="unittest">
    /// A text whose lines end in spaces, or that holds several blank lines in a row or a line
    /// of spaces, is replaced as it is read (without them): the lines the new text keeps keep
    /// their bytes, in Markdown, with CRLF and in a source comment, and only the changed ones
    /// are written anew.
    /// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_with_trailing_spaces_and_blank_lines() {
        let md = format!(
            "<tyr-item id=\"{ID}\" type=\"req\">\n\n# Water  \n\n\n\nOne line  \nand two.\n   \nLast one. \n\n</tyr-item>\n"
        );
        let rs = format!(
            "    /// <tyr-item id=\"{ID}\" type=\"req\">\n    /// Water  \n    ///\n    ///\n    ///   indented \n    /// last\n    /// </tyr-item>\n    fn x() {{}}\n"
        );
        for (name, text, from, to) in [
            ("a.md", md.clone(), "two", "2"),
            ("a.md", md.replace('\n', "\r\n"), "two", "2"),
            ("a.rs", rs.clone(), "last", "end"),
            ("a.rs", rs.replace('\n', "\r\n"), "last", "end"),
        ] {
            let old = as_read(name, &text);
            let got = replaced(name, &text, &old, &old.replace(from, to)).unwrap();
            assert_eq!(got, text.replace(from, to), "{name}");
        }
        // A line added, one taken out; the hard break elsewhere stays.
        let old = as_read("a.md", &md);
        let new = old
            .replace("Last one.", "New.\n\nLast one.")
            .replace("# Water", "# Tea");
        assert_eq!(
            replaced("a.md", &md, &old, &new).unwrap(),
            md.replace("Last one. \n", "New.\n\nLast one. \n")
                .replace("# Water  \n", "# Tea\n")
        );
        let old = as_read("a.rs", &rs);
        assert_eq!(
            replaced("a.rs", &rs, &old, &old.replace("last", "a\n\n  b\nlast")).unwrap(),
            rs.replace(
                "    /// last",
                "    /// a\n    ///\n    ///   b\n    /// last"
            )
        );
        // A part copied from the text as read, from inside a line to inside another.
        assert_eq!(
            replaced("a.md", &md, "line\nand", "row\nplus").unwrap(),
            md.replace("line  \nand", "row\nplus")
        );
        // Starting with the blank lines above it: found once.
        assert_eq!(
            replaced("a.md", &md, "\n\nOne line\nand", "\n\n1 line\nand").unwrap(),
            md.replace("One line  ", "1 line")
        );
    }

    /// <tyr-item id="86cb910a-ef32-4b35-a343-9a641b37b22a" type="unittest">
    /// Text looked for by its lines is refused as other text is: when it stands twice in the
    /// item, and when a tag stands between its parts, which the message says; text that is
    /// not there at all is told as before.
    /// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_by_lines_is_refused_when_unclear() {
        let text =
            |body: &str| format!("<tyr-item id=\"{ID}\" type=\"req\">\n{body}\n</tyr-item>\n");
        let refused = |body: &str, old: &str| replaced("a.md", &text(body), old, "x").unwrap_err();
        let e = refused("T\n\na  \nb\n\nc\n\na \nb", "a\nb");
        assert_eq!(e.kind, crate::ErrorKind::Ambiguous, "{}", e.message);
        let split = "T  \n\n<tyr-field name=\"note\">n</tyr-field>\n\nBody.";
        let e = refused(split, &as_read("a.md", &text(split)));
        assert!(e.message.ends_with(ONLY_SPLIT), "{}", e.message);
        let e = refused("T  \nBody.", "T\nOther.");
        assert_eq!(e.kind, crate::ErrorKind::NotFound);
        assert!(!e.message.contains(ONLY_SPLIT), "{}", e.message);
    }

    /// <tyr-item id="7ecb0276-8583-45b8-bff8-af6140f44dab" type="unittest">
    /// In every item of the examples, and one in ten of tyr's own, a word added at the end of
    /// a line of its text, the whole text given as it is read, changes that line of the file
    /// and no other; looked for by its lines, the text is found once and written the same.
    /// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_word_changes_one_line_of_every_item() {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut roots = vec![(top.clone(), 10)];
        for e in std::fs::read_dir(top.join("examples")).unwrap() {
            let p = e.unwrap().path();
            if p.join("tyr-model.yaml").is_file() {
                roots.push((p, 1));
            }
        }
        let mut tried = 0;
        for (root, step) in roots {
            let root = std::fs::canonicalize(&root).unwrap();
            let project = crate::scan::Project::load(&root).unwrap();
            for it in project.items.iter().step_by(step) {
                let lines: Vec<&str> = it.data.lines().collect();
                let Some(k) = lines.iter().rposition(|l| l.ends_with('.')) else {
                    continue;
                };
                let mut new: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                new[k].push_str(" Added.");
                let new = new.join("\n");
                // Text that names a tag of tyr's is not for `set`.
                if has_structure_tags(&it.data) {
                    continue;
                }
                let r = text_replaced(&project.model, &it.path, &it.id, &it.data, &new, false);
                let (doc, out, _) = match r {
                    Ok(Some(r)) => r,
                    Err(e) if e.message.ends_with(ONLY_SPLIT) => continue,
                    r => panic!("{}: {:?}", it.location(), r.err().map(|e| e.message)),
                };
                let (a, b): (Vec<_>, Vec<_>) =
                    (doc.text.split('\n').collect(), out.split('\n').collect());
                assert_eq!(a.len(), b.len(), "{}", it.location());
                let n = a.iter().zip(&b).filter(|(a, b)| a != b).count();
                assert_eq!(n, 1, "{}", it.location());
                // Looked for by its lines, it is written the same.
                if lines.len() > 1 {
                    let raw = doc.item(&it.id).unwrap();
                    let body = raw.open.end..raw.close.clone().unwrap().start;
                    let found = by_lines(&doc, body, &raw.tag_spans(), &it.data);
                    assert_eq!(found.len(), 1, "{}", it.location());
                    let f = &found[0];
                    let mut kept = doc.text.clone();
                    let at = f[0].span.start..f[f.len() - 1].span.end;
                    kept.replace_range(at, &keep_lines(&doc, f, &new, "?"));
                    assert_eq!(kept, out, "{}", it.location());
                }
                tried += 1;
            }
        }
        assert!(tried > 200, "{tried}");
    }
}
