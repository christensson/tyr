use super::*;

// ---------------------------------------------------------------------------------------------
// Ids

/// Give every item in the file that has no id a new UUIDv4. Returns the new ids.
pub fn assign_ids(model: &Model, path: &Path) -> Result<Vec<String>> {
    let doc = Doc::load(model, path)?;
    let mut opens: Vec<usize> = doc
        .parsed
        .raw
        .iter()
        .filter(|r| r.attr("id").is_none())
        .map(|r| r.open.start)
        .collect();
    if opens.is_empty() {
        return Ok(Vec::new());
    }
    let (out, ids) = with_ids(&doc.text, &mut opens);
    doc.save(&out)?;
    Ok(ids)
}

/// `text` with a new id written into each open tag starting at `opens`, and the ids in the
/// order of the text. In one pass from the start: inserting into the text once per item
/// would copy the rest of the file each time, which grows with the square of the items.
pub(super) fn with_ids(text: &str, opens: &mut [usize]) -> (String, Vec<String>) {
    opens.sort_unstable();
    let ids: Vec<String> = opens.iter().map(|_| new_id()).collect();
    let mut out = String::with_capacity(text.len() + ids.len() * (" id=\"\"".len() + 36));
    let mut from = 0;
    for (o, id) in opens.iter().zip(&ids) {
        let at = o + "<tyr-item".len();
        out.push_str(&text[from..at]);
        out.push_str(" id=\"");
        out.push_str(id);
        out.push('"');
        from = at;
    }
    out.push_str(&text[from..]);
    (out, ids)
}

/// Mark the item `id` obsolete (`obsolete="true"` on its open tag) or, with `obsolete`
/// false, remove the attribute. Other attributes stay as written. Returns whether the file
/// changed; the result is re-parsed to confirm the item reads back as intended.
pub fn set_obsolete(model: &Model, path: &Path, id: &str, obsolete: bool) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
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
        || check.parsed.items.len() != doc.parsed.items.len()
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
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (index, value) in values {
        let Some(link) = raw.links.get(*index) else {
            bail!(
                Internal,
                "internal error: item {} has no link {index}",
                crate::scan::short_id(id)
            );
        };
        if link.reviewed.as_deref() == Some(value.as_str()) {
            continue;
        }
        let attr = format!("reviewed=\"{}\"", escape_attr(value));
        let (attrs, end_at) = link_attrs(&doc.scan_view, link.span.clone()).ok_or_else(|| {
            err!(
                Internal,
                "internal error: cannot read a link tag of {}",
                crate::scan::short_id(id)
            )
        })?;
        match attrs.iter().find(|a| a.name == "reviewed") {
            Some(a) => edits.push((a.span.clone(), attr)),
            None => {
                let at = attrs.last().map_or(end_at, |a| a.span.end);
                edits.push((at..at, format!(" {attr}")));
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let count = edits.len();
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let back = check.item(id)?;
    let as_set = values
        .iter()
        .all(|(i, v)| back.links.get(*i).and_then(|l| l.reviewed.as_deref()) == Some(v.as_str()));
    if !as_set || !same_items(&doc.parsed, &check.parsed) {
        bail!(
            Internal,
            "internal error: marking links of {} reviewed would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(count)
}

/// The attributes of the link tag starting `span` (which may run on to a closing tag), and
/// where its final `>` or `/>` starts.
fn link_attrs(scan: &str, span: Range<usize>) -> Option<(Vec<crate::parse::AttrSpan>, usize)> {
    scan[span.clone()]
        .match_indices('>')
        .find_map(|(i, _)| crate::parse::attr_spans(scan, span.start..span.start + i + 1))
}

/// The text with node or attribute `span` removed: the whole line(s) when it stands alone
/// on them, else just the span.
fn remove_node(doc: &Doc, out: &mut String, span: Range<usize>) {
    let (ls, first) = doc.line_info(span.start);
    let le = doc.line_end(span.end);
    if first == span.start && doc.scan_view[span.end..le].trim().is_empty() {
        let end = if le < out.len() { le + 1 } else { le };
        out.replace_range(ls..end, "");
        if doc.layout.markdown {
            collapse_blank_lines(out, ls);
        }
    } else {
        out.replace_range(span, "");
    }
}

/// Replace `old` with `new` in the text of item `id`: the prose between its tags, title
/// included. `old` must occur exactly once there and may not touch a tag; with `title`,
/// `old` is the item's title, replaced where it is written ([`title_span`]: over the lines
/// of a wrapped sentence, its inline Markdown included), else at its first occurrence. In
/// a source comment, a line break in
/// `old` may be given without the comment marker, and a line break in `new` gets the marker
/// of the line the match starts on. The file is parsed again before it is written, and the
/// edit is refused if the item's tags, fields or links, or the other items, would change.
/// Returns `false` when `old` and `new` are the same. With `dry`, nothing is written.
pub fn replace_text(
    model: &Model,
    path: &Path,
    id: &str,
    old: &str,
    new: &str,
    title: bool,
    dry: bool,
) -> Result<bool> {
    if old.is_empty() {
        bail!(InvalidInput, "the text to replace is empty");
    }
    if old == new {
        return Ok(false);
    }
    if has_structure_tags(old) || has_structure_tags(new) {
        bail!(
            InvalidInput,
            "the text may not contain tyr tags other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>; change fields with `set` and links with `link` and `unlink`"
        );
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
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
            let first = doc.scan_view[ls..le]
                .find(|c: char| !c.is_whitespace())
                .map_or(le, |p| ls + p);
            let prefix = doc.prefix(ls, first);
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
    let at = match hits.len() {
        0 => bail!(
            NotFound,
            "the text to replace is not in the text of {}",
            crate::scan::short_id(id)
        ),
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
    let replacement = new
        .replace("\r\n", "\n")
        .split('\n')
        .enumerate()
        .map(|(n, line)| match (n, line.is_empty()) {
            (0, _) => line.to_string(),
            (_, true) => blank.clone(),
            _ => format!("{prefix}{line}"),
        })
        .collect::<Vec<_>>()
        .join(nl)
        + written.as_ref().map_or("", |(_, tail)| tail.as_str());
    let mut out = doc.text.clone();
    out.replace_range(at, &replacement);

    let check = Doc::from_text(model, path, out.clone())?;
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
    if !same_shape || tags_of(check.item(id)?) != tags_of(raw) {
        bail!(
            InvalidInput,
            "replacing that text would change the item's tags or other items; give text between the tags"
        );
    }
    // A title the format takes from the text (the model sets no `title` source) reads back
    // as given: a first sentence that the text goes on after would otherwise run on into it.
    let title_of = |r: &RawItem| doc.format.title(&crate::refs::without_tags(&r.data));
    let from_format = model
        .file_type_for(path)
        .is_some_and(|ft| ft.title.is_none())
        && raw
            .attr("type")
            .and_then(|t| model.item_type(t))
            .is_none_or(|d| d.title.is_none());
    if title && from_format && title_of(raw).as_deref() == Some(old) {
        let now = title_of(check.item(id)?).unwrap_or_default();
        if now != crate::formats::clean_title(new) {
            bail!(
                InvalidInput,
                "the title would read \"{now}\": end it with a full stop, or put a blank line after it"
            );
        }
    }
    if !dry {
        doc.save_checked(&out, model, check)?;
    }
    Ok(true)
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
    let mut lines: Vec<Range<usize>> = Vec::new();
    let mut ls = body.start;
    while ls < body.end {
        let le = doc.line_end(ls).min(body.end);
        let first = doc.scan_view[ls..le]
            .find(|c: char| !c.is_whitespace() && c != '\u{feff}')
            .map_or(le, |p| ls + p);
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
        let hashes = content.len() - content.trim_start_matches('#').len();
        let start =
            line.start + hashes + (content[hashes..].len() - content[hashes..].trim_start().len());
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
                if crate::formats::clean_title(&joined[..at + e]) == title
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
    if value.is_some_and(|v| v.contains(['\n', '\r'])) {
        bail!(InvalidInput, "a field value is one line");
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let open = raw.open.clone();
    let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone()).ok_or_else(|| {
        err!(
            Internal,
            "internal error: cannot read the opening tag of {}",
            crate::scan::short_id(id)
        )
    })?;
    let attr = attrs.iter().find(|a| a.name == name);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    let current = raw
        .attr(name)
        .map(str::to_string)
        .or_else(|| field.map(|f| f.value.trim().to_string()));
    if current.as_deref() == value {
        return Ok(false);
    }
    // A value that would not read back as text in a node goes in its value attribute; a
    // link such as `title <https://…>` reads back as it is.
    let node_tag = |v: &str| {
        if v.contains('&') || v.contains("</") || v.contains("<tyr") {
            format!(
                "<tyr-field name=\"{}\" value=\"{}\"/>",
                escape_attr(name),
                escape_attr(v)
            )
        } else {
            format!("<tyr-field name=\"{}\">{v}</tyr-field>", escape_attr(name))
        }
    };
    let wrapped = doc.text[open.clone()].contains('\n');
    let mut out = doc.text.clone();
    let mut tag_changed = false;
    match (attr, field, value) {
        (Some(a), _, Some(v)) => {
            out.replace_range(a.span.clone(), &format!("{name}=\"{}\"", escape_attr(v)));
            tag_changed = true;
        }
        (Some(a), _, None) => {
            // With the whitespace before it, which in a wrapped tag holds a line break and
            // the comment marker of its line (blank in the scan view).
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
            tag_changed = true;
        }
        (None, Some(f), Some(v)) => out.replace_range(f.span.clone(), &node_tag(v)),
        (None, Some(f), None) => remove_node(&doc, &mut out, f.span.clone()),
        (None, None, None) => return Ok(false),
        (None, None, Some(v)) if node => {
            if raw.close.as_ref().is_none_or(|c| c.start == c.end) {
                bail!(
                    NotAllowed,
                    "item {} has no body to hold <tyr-field>; give it </tyr-item> first",
                    crate::scan::short_id(id)
                );
            }
            // After the other fields, else before the links, else above the close tag.
            let named = raw.fields.iter().max_by_key(|f| f.span.end);
            let place = match (named, raw.links.iter().min_by_key(|l| l.span.start)) {
                (Some(f), _) => Place::After(f.span.clone()),
                (None, Some(l)) => Place::Before(l.span.clone()),
                (None, None) => Place::Close,
            };
            out = insert_node(&doc, raw, &node_tag(v), place);
        }
        (None, None, Some(v)) => {
            // After the last attribute: on a line of its own in a wrapped tag.
            let at = attrs
                .last()
                .map_or(open.start + "<tyr-item".len(), |a| a.span.end);
            let text = format!("{name}=\"{}\"", escape_attr(v));
            let insert = if wrapped {
                format!(
                    "{}{}  {text}",
                    doc.nl,
                    doc.lines().continuation_prefix(open.start)
                )
            } else {
                format!(" {text}")
            };
            out.insert_str(at, &insert);
            tag_changed = true;
        }
    }
    // With a line width, a changed open tag is laid out again, as `obsolete` does.
    let mut check = Doc::from_text(model, path, out.clone())?;
    if tag_changed && let Some(width) = doc.line_width {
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
    let now = back.attr(name).map(str::to_string).or_else(|| {
        back.fields
            .iter()
            .find(|f| f.name.as_deref() == Some(name))
            .map(|f| f.value.trim().to_string())
    });
    if now.as_deref() != value || check.parsed.items.len() != doc.parsed.items.len() {
        bail!(
            Internal,
            "setting field '{name}' of {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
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
    let raw = doc.item(id)?;
    let attr_now = raw.attr(name).map(str::to_string);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    let current = attr_now
        .clone()
        .or_else(|| field.map(|f| crate::model::long_value(&f.value)));
    if current == value {
        return Ok(false);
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
        remove_node(&doc, &mut out, f.span.clone());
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
    if now != value
        || back.attr(name).is_some()
        || check.parsed.items.len() != doc.parsed.items.len()
    {
        bail!(
            Internal,
            "setting field '{name}' of {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// Set (or with `None` remove) the field `name` of the document `path` (its own field,
/// an attribute of its `<tyr-doc>`). Without a tag one is written: in Markdown, in the
/// file type's tag style, below the first heading or at the top; in a source file, in a
/// line comment at the top (after a `#!` line). Returns whether the file changed.
pub fn set_doc_field(model: &Model, path: &Path, name: &str, value: Option<&str>) -> Result<bool> {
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
        || check.parsed.items.len() != doc.parsed.items.len()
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
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}
