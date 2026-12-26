use super::*;

/// Remove an item from its Markdown file: its tags, its text and one blank line. An item
/// that shares a tag block with another gets blocks of its own first, so that the other
/// keeps its tags. A file left with nothing but blank lines is removed too, and the
/// result says so.
pub fn delete_item<'a>(model: &Model, path: &Path, which: impl Into<Which<'a>>) -> Result<bool> {
    let which @ Which { id, .. } = which.into();
    let doc = Doc::load_for(model, path, which)?;
    if doc.editable(id)?.close.is_none() {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    }
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items in source files are deleted by editing the comment; delete removes Markdown items"
        );
    }
    let doc = on_its_own(model, doc, id)?;
    let span = removal_span(model, &doc, doc.item(id)?)?;
    let gap = if joins_prose(&doc.text, &span) {
        doc.nl
    } else {
        ""
    };
    let mut out = doc.text.clone();
    out.replace_range(span, gap);
    let check = Doc::from_text(model, path, out.clone())?;
    if !only_removed(&doc, &check, id) {
        bail!(
            Internal,
            "deleting {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    if out.trim_start_matches('\u{feff}').trim().is_empty() {
        remove_file(path)?;
        return Ok(true);
    }
    doc.save_checked(&out, model, check)?;
    Ok(false)
}

/// Refuse what [`delete_item`] (with `keep_text`: [`unwrap_item`]) refuses for how the item
/// stands in its file, so that a call for several items says it, with the file's own line
/// numbers, before it changes the first.
pub fn check_deletable(
    model: &Model,
    path: &Path,
    which @ Which { id, .. }: Which,
    keep_text: bool,
) -> Result<()> {
    let doc = Doc::load_for(model, path, which)?;
    let raw = doc.editable(id)?;
    let text = match keep_text && raw.close.is_some() {
        true => text_range(&doc, raw).map(|_| ()),
        false => Ok(()),
    };
    on_its_own(model, doc, id)?;
    text
}

/// The Markdown document `doc` with the closed item `id` ready to be taken out: in tag
/// blocks of its own, on lines no other tag or text shares, and with no other item in it.
pub(super) fn on_its_own(model: &Model, doc: Doc, id: &str) -> Result<Doc> {
    let raw = doc.item(id)?;
    let short = crate::scan::short_id(id);
    // A tag with attributes: a bare `<tyr-item>` is only named.
    if let Some(close) = &raw.close
        && doc.scan_view[raw.open.end..close.start.max(raw.open.end)]
            .split("<tyr-item")
            .skip(1)
            .any(|t| t.starts_with(char::is_whitespace))
    {
        bail!(
            InvalidInput,
            "another item opens inside item {short}; close {short} with </tyr-item> before it first, or write that tag as code, between backticks"
        );
    }
    let beside = text_beside(&doc, raw).map(|at| doc.text[..at].matches('\n').count() + 1);
    let doc = in_own_blocks(model, &doc, id)?.map_or(doc, |(apart, _)| apart);
    if overlaps(&doc, doc.item(id)?) {
        return Err(shares_lines(model, &doc, id));
    }
    if let Some(line) = beside {
        bail!(
            NotAllowed,
            "item {short} has text on a line with its tags (line {line}); move the text to a line of its own first"
        );
    }
    Ok(doc)
}

/// Where text or a tag that is not the item's stands on the line of its opening or its
/// closing tag, outside a tag block: a comment, a quote's or a list's marker is none.
fn text_beside(doc: &Doc, raw: &RawItem) -> Option<usize> {
    let close = raw.close.as_ref()?;
    let foreign = |r: Range<usize>| {
        let mut t = doc.text[r].to_string();
        while let Some(a) = t.find("<!--")
            && let Some(b) = t[a..].find("-->")
        {
            t.replace_range(a..a + b + "-->".len(), " ");
        }
        // `> `, `- `, `- [x] `, `1. `
        let mut rest = t.trim_start_matches(|c: char| c.is_whitespace() || ">-*+".contains(c));
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if digits.len() < rest.len() && digits.starts_with(['.', ')']) {
            rest = digits[1..].trim_start();
        }
        rest = (rest.strip_prefix("[x]").or(rest.strip_prefix("[X]"))).unwrap_or(rest);
        rest.contains(char::is_alphanumeric)
    };
    let start = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
    if doc.block_at(raw.open.start).is_none() && foreign(start..raw.open.start) {
        return Some(raw.open.start);
    }
    (doc.block_at(close.start).is_none() && foreign(close.end..doc.line_end(close.end)))
        .then_some(close.end)
}

/// Whether taking `span` (whole lines) out of `text` would put a line of prose right below
/// another, which would make them one paragraph, or the upper one a heading.
fn joins_prose(text: &str, span: &Range<usize>) -> bool {
    let above = text[..span.start].lines().next_back().unwrap_or("").trim();
    let below = text[span.end..].lines().next().unwrap_or("").trim();
    // A quote's lines, comment markers, tags and fences are no paragraph to keep apart.
    [above, below].iter().all(|l| {
        !l.is_empty()
            && !["<!--", "-->", "<tyr-", "</tyr-", "```", "~~~", ">"]
                .iter()
                .any(|m| l.starts_with(m))
    })
}

/// The items of the Markdown or source file `path` at `line` (1-based), as their numbers in
/// the file from 0: the one from whose opening to whose closing tag it is, else those whose
/// lines it is on, the fences of their tag blocks included.
pub fn items_at(model: &Model, path: &Path, line: usize) -> Result<Vec<usize>> {
    let doc = Doc::load(model, path)?;
    let on = |r: Range<usize>| {
        let first = doc.text[..r.start].matches('\n').count() + 1;
        let last = first + doc.text[r].trim_end_matches('\n').matches('\n').count();
        (first..=last).contains(&line)
    };
    let having = |lines: &dyn Fn(&RawItem) -> Range<usize>| -> Vec<usize> {
        let raw = doc.parsed.raw.iter().enumerate();
        raw.filter(|(_, r)| on(lines(r))).map(|(k, _)| k).collect()
    };
    let tags = having(&|r| r.open.start..r.close.as_ref().map_or(r.open.end, |c| c.end));
    if !tags.is_empty() {
        return Ok(tags);
    }
    Ok(having(&|r| doc.item_span(r)))
}

/// Whether `after` is `before` without the item `id`, and nothing else is different.
pub(super) fn only_removed(before: &Doc, after: &Doc, id: &str) -> bool {
    after.parsed.items.len() + 1 == before.parsed.items.len()
        && (before.nth.is_some() || after.item(id).is_err())
        && others_kept(before, after, id)
}

/// Where [`move_item`] puts an item: next to the item with this id, under a heading of a
/// Markdown document (its 1-based line; `first`: right below it), above the code on a line
/// of a source file, or at the file's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    Before(String),
    After(String),
    Under { line: usize, first: bool },
    Line(usize),
    End,
}

/// What [`move_item`] removes of an item from its file: in Markdown its span with one
/// blank line, so that no gap is left; in a source file what [`source_span`] says.
fn removal_span(model: &Model, doc: &Doc, raw: &RawItem) -> Result<Range<usize>> {
    let close = raw.close.clone().expect("terminated");
    if doc.layout.markdown {
        let mut span = doc.item_span(raw);
        // The blank line below goes when one stays above; below text it stays between the two.
        let above = &doc.text[..span.start];
        let free = above.trim_start_matches('\u{feff}').is_empty()
            || above.ends_with(&format!("{0}{0}", doc.nl));
        let below = &doc.text[span.end..];
        if below.starts_with(doc.nl)
            && (free || !joins_prose(&doc.text, &(span.start..span.end + doc.nl.len())))
        {
            span.end += doc.nl.len();
        } else if span.end == doc.text.len()
            && doc.text[..span.start].ends_with(&format!("{0}{0}", doc.nl))
        {
            // The last thing of the file; above text, the blank line stays between the two.
            span.start -= doc.nl.len();
        } else if !below.is_empty()
            && !below.starts_with(doc.nl)
            && above.ends_with(&format!("{0}{0}", doc.nl))
            && !joins_prose(&doc.text, &(span.start - doc.nl.len()..span.end))
        {
            // Text right below it, as [`insert_block`] leaves what stood right below the item
            // it was put after: the blank line above came with it.
            span.start -= doc.nl.len();
        }
        return Ok(span);
    }
    source_span(model, doc, raw, &close)
}

/// What [`removal_span`] removes in a source file: the lines from the item's opening to its
/// closing tag, with the empty comment line that kept it apart from what else its comment
/// says; the whole comment when that says nothing else, and at the file's end the blank line
/// above it. Refused when those lines hold more than the item and its comment's markers.
fn source_span(
    model: &Model,
    doc: &Doc,
    raw: &RawItem,
    close: &Range<usize>,
) -> Result<Range<usize>> {
    let text = &doc.text;
    let bom = text.len() - text.trim_start_matches('\u{feff}').len();
    let start_of = |at: usize| text[..at].rfind('\n').map_or(bom, |p| p + 1).max(bom);
    let below = |at: usize| (doc.line_end(at) + 1).min(text.len());
    // The line above the one that starts at `at`, and what it holds.
    let above = |at: usize| {
        let ls = (at > bom).then(|| start_of(at - 1))?;
        Some((ls, text[ls..at].trim()))
    };
    let (comments, _) = doc.comments();
    // The comment the item is in: a block, or the line comments directly above each other.
    let block = (comments.iter())
        .find(|r| r.contains(&raw.open.start))
        .and_then(|r| {
            let of = |s: &&CommentStyle| match s {
                CommentStyle::Block { open, close, .. } => {
                    text[r.clone()].starts_with(open.as_str())
                        && text[..r.end].ends_with(close.as_str())
                }
                CommentStyle::Line { .. } => false,
            };
            match doc
                .styles
                .iter()
                .filter(of)
                .max_by_key(|s| s.name().len())?
            {
                CommentStyle::Block { open, close, .. } => {
                    Some((r.clone(), r.start + open.len()..r.end - close.len()))
                }
                CommentStyle::Line { .. } => None,
            }
        });
    let marker = |t: &str| t.chars().all(|c| c.is_whitespace() || "/*#;!-".contains(c));
    if let Some((whole, inner)) = &block
        && inner.start <= raw.open.start
        && close.end <= inner.end
        && marker(&text[inner.start..raw.open.start])
        && marker(&text[close.end..inner.end])
    {
        let span = start_of(whole.start)..below(whole.end);
        let beside = [&text[span.start..whole.start], &text[whole.end..span.end]];
        if beside.iter().all(|t| t.trim().is_empty()) {
            return Ok(with_blank_above(doc, span));
        }
    }
    let span = start_of(raw.open.start)..below(close.end);
    let (before, after) = (
        &text[span.start..raw.open.start],
        text[close.end..span.end].trim(),
    );
    let opens = before.contains("/*");
    let closes = after.contains("*/");
    if !marker(before) || !(after.is_empty() || after == "*/") || opens != closes {
        bail!(
            NotAllowed,
            "item {} shares its comment or lines with other text in {}; move that text out of the comment first, or edit the file",
            crate::scan::short_id(raw.attr("id").unwrap_or_default()),
            model.rel_path(&doc.path)
        );
    }
    if opens {
        return Ok(with_blank_above(doc, span));
    }
    // The other lines of the comment: whether a line is one of them, and says nothing.
    let within = |ls: usize| match &block {
        Some((r, inner)) => {
            r.start < ls && ls < inner.end && !text[ls..inner.end].trim().is_empty()
        }
        None => super::item::comment_line(text, &comments, ls),
    };
    let says_nothing = |t: &str| match &block {
        Some(_) => matches!(t.trim(), "" | "*"),
        None => (doc.styles.iter())
            .any(|s| matches!(s, CommentStyle::Line { marker } if marker == t.trim())),
    };
    let (mut top, mut end) = (span.start, span.end);
    while let Some((ls, _)) = above(top).filter(|(ls, t)| within(*ls) && says_nothing(t)) {
        top = ls;
    }
    while end < text.len() && within(end) && says_nothing(&text[end..below(end)]) {
        end = below(end);
    }
    let more_above = match &block {
        Some((_, inner)) => !marker(&text[inner.start..top.max(inner.start)]),
        None => above(top).is_some_and(|(ls, _)| within(ls)),
    };
    let more_below = end < text.len() && within(end);
    let mut span = span;
    match (more_above, more_below) {
        // Line comments that say nothing else.
        (false, false) => return Ok(with_blank_above(doc, top..end)),
        // The last of them: what keeps it apart is above it.
        (true, false) if top < span.start => span.start = start_of(span.start - 1),
        (true, true) if top < span.start && end > span.end => span.start = start_of(span.start - 1),
        // Put right above an item: the empty line came with it.
        (true, true)
            if top < span.start
                && [above(top).map(|a| a.1), Some(text[end..below(end)].trim())]
                    .iter()
                    .flatten()
                    .all(|t| t.contains("tyr-item")) =>
        {
            span.start = start_of(span.start - 1)
        }
        (false, true) if end > span.end => span.end = below(span.end),
        _ => {}
    }
    Ok(span)
}

/// `span`, a whole comment of the source file `doc`, with the blank line above it where
/// that only kept it apart: at the file's end, or from the comment of the item it went
/// after, which stood right above the code.
fn with_blank_above(doc: &Doc, span: Range<usize>) -> Range<usize> {
    let text = &doc.text;
    let above = &text[..span.start];
    let Some(rest) = above.strip_suffix(doc.nl).filter(|r| r.ends_with('\n')) else {
        return span;
    };
    let after_item = || {
        let closes = doc.parsed.raw.iter().filter_map(|r| r.close.as_ref());
        let last = closes.map(|c| c.end).filter(|&end| end <= rest.len()).max();
        last.is_some_and(|end| matches!(rest[end..].trim(), "" | "*/"))
            && !text[span.end..]
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .is_empty()
    };
    match span.end == text.len() || after_item() {
        true => rest.len()..span.end,
        false => span,
    }
}

/// `block` (whole lines) with `nl` line endings.
fn with_line_endings(block: &str, nl: &str) -> String {
    let lf = block.replace("\r\n", "\n");
    if nl == "\n" { lf } else { lf.replace('\n', nl) }
}

/// `text` with `block` (whole lines, ending with a line break) put where `place` says in
/// the Markdown document `doc` holds, a blank line between it and its neighbours.
fn insert_block(model: &Model, doc: &Doc, block: &str, place: &MoveTo) -> Result<String> {
    let nl = doc.nl;
    let block = with_line_endings(block, nl);
    let mut out = doc.text.clone();
    // A blank line that ends the file stays its end.
    let ends_blank = !blank(&out) && out.ends_with(&format!("{nl}{nl}"));
    match place {
        MoveTo::End => {
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                if !out.ends_with(&format!("{nl}{nl}")) {
                    out.push_str(nl);
                }
            }
            out.push_str(&block);
            if ends_blank {
                out.push_str(nl);
            }
        }
        MoveTo::Before(id) => {
            let at = doc.item_span(doc.editable(id)?).start;
            // Blank lines at the top were below what stood there.
            let bom = out.len() - out.trim_start_matches('\u{feff}').len();
            let at = if blank(&out[..at]) { bom } else { at };
            out.insert_str(at, &format!("{block}{nl}"));
        }
        MoveTo::After(id) => {
            let at = doc.item_span(doc.editable(id)?).end;
            let lead = if doc.text[..at].ends_with('\n') {
                nl.to_string()
            } else {
                format!("{nl}{nl}")
            };
            out.insert_str(at, &format!("{lead}{block}"));
        }
        MoveTo::Under { line, first } => {
            let at = under_at(model, doc, *line, *first)?;
            out = put_at(&doc.text, at, &block, nl);
            if at == doc.text.len() && ends_blank {
                out.push_str(nl);
            }
        }
        MoveTo::Line(_) => bail!(Internal, "`line` is for source files"),
    }
    Ok(out)
}

/// The item `raw` as a new item to render in another file type: its text as the data view
/// reads it, its attributes and field nodes, its links with their fingerprints and text.
fn as_new_item(raw: &RawItem) -> NewItem<'_> {
    NewItem {
        id: raw.attr("id").unwrap_or_default().to_string(),
        item_type: raw.attr("type").unwrap_or_default(),
        body: raw.data.clone(),
        attr_fields: (raw.attrs.iter())
            .filter(|(k, _)| k != "id" && k != "type")
            .cloned()
            .collect(),
        node_fields: (raw.fields.iter())
            .filter_map(|f| Some((f.name.clone()?, f.value.clone())))
            .collect(),
        links: (raw.links.iter())
            .filter_map(|l| {
                Some(NewLink {
                    link_type: l.link_type.clone()?,
                    target: l.target.clone()?,
                    project: l.project.clone(),
                    reviewed: l.reviewed.clone(),
                    text: l.text.clone(),
                })
            })
            .collect(),
    }
}

/// `doc` with the Markdown item `id` in tag blocks of its own, where it shares one with
/// other tags (another item's, the document's): the fence is closed and opened again
/// between them, and nothing else changes; a comment there stays with those. With it, per cut, the 1-based line it follows
/// and how many lines it adds and takes out. `None` when the item shares no block.
#[allow(clippy::type_complexity)]
fn in_own_blocks(
    model: &Model,
    doc: &Doc,
    id: &str,
) -> Result<Option<(Doc, Vec<(usize, usize, usize)>)>> {
    let raw = doc.editable(id)?;
    let (true, Some(close)) = (doc.layout.markdown, &raw.close) else {
        return Ok(None);
    };
    // What to replace by the fences: the blank between two tags, the later one first.
    let mut cuts: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    if let Some(b) = doc.block_at(close.start) {
        let after = &doc.text[close.end..b.end];
        if holds_tag(doc, close.end..b.end) {
            let next = b.end - after.trim_start().len();
            cuts.push((close.end..next, b));
        }
    }
    if let Some(b) = doc.block_at(raw.open.start) {
        let before = &doc.text[b.start..raw.open.start];
        if holds_tag(doc, b.start..raw.open.start) {
            cuts.push((b.start + before.trim_end().len()..raw.open.start, b));
        }
    }
    if cuts.is_empty() {
        return Ok(None);
    }
    let nl = doc.nl;
    let mut out = doc.text.clone();
    let mut lines = Vec::new();
    for (blank, block) in cuts {
        // On the first line, without the file's byte order mark.
        let open = doc.text[doc.fence_open_start(block.start)..block.start]
            .trim_start_matches('\u{feff}')
            .trim_end();
        let indent = &open[..open.len() - open.trim_start().len()];
        let mark = open.trim_start().chars().next().unwrap_or('`');
        let ticks: String = (open.trim_start().chars())
            .take_while(|&c| c == mark)
            .collect();
        let was = &doc.text[blank.clone()];
        let own = was.rfind('\n').map_or(indent, |p| &was[p + 1..]);
        let fences = format!("{nl}{indent}{ticks}{nl}{nl}{open}{nl}{own}");
        lines.push((
            doc.text[..blank.start].matches('\n').count() + 1,
            fences.matches('\n').count(),
            was.matches('\n').count(),
        ));
        out.replace_range(blank, &fences);
    }
    let mut apart = Doc::from_text(model, &doc.path, out)?;
    (apart.nl, apart.nth) = (nl, doc.nth);
    if contents(&apart, None) != contents(doc, None) || parse_problems(&apart) > parse_problems(doc)
    {
        return Err(shares_lines(model, doc, id));
    }
    Ok(Some((apart, lines)))
}

/// Whether a tag of tyr's stands in `range` of a tag block, and not only a comment's words.
fn holds_tag(doc: &Doc, range: Range<usize>) -> bool {
    let text = &doc.scan_view[range];
    text.contains("<tyr-") || text.contains("</tyr-")
}

/// The Markdown document `doc` ready for an item next to `id`: that one in tag blocks of
/// its own; refused where its tags share a line, or its block is not closed.
pub(super) fn ready_beside(model: &Model, doc: Doc, id: &str) -> Result<Doc> {
    let doc = in_own_blocks(model, &doc, id)?.map_or(doc, |(apart, _)| apart);
    let raw = doc.item(id)?;
    if overlaps(&doc, raw) {
        return Err(shares_lines(model, &doc, id));
    }
    if let Some(b) = raw.close.as_ref().and_then(|c| doc.block_at(c.start))
        && b.end == doc.text.len()
    {
        bail!(
            NotAllowed,
            "the tag block at the end of {} is not closed; close it with its fence first",
            model.rel_path(&doc.path)
        );
    }
    Ok(doc)
}

/// Whether the lines of the item `raw`, its tag blocks included, hold a tag of another.
fn overlaps(doc: &Doc, raw: &RawItem) -> bool {
    let own = doc.item_span(raw);
    (doc.parsed.raw.iter())
        .filter(|r| r.open != raw.open)
        .map(|r| doc.item_span(r))
        .any(|r| r.start < own.end && own.start < r.end)
}

/// Why an item whose tags share a line, or a block that cannot be taken apart, stays.
fn shares_lines(model: &Model, doc: &Doc, id: &str) -> crate::Error {
    let name = (doc.position(id).ok())
        .and_then(|k| crate::graph::key_in(model, &doc.parsed.items[k]))
        .unwrap_or_else(|| crate::scan::short_id(id).to_string());
    err!(
        NotAllowed,
        "the tags of item {name} share a line with other tags in {}; put them on lines of their own in the file first",
        model.rel_path(&doc.path)
    )
}

/// What each item of `d` but `without` holds: id, text, and how many fields and links.
fn contents(d: &Doc, without: Option<&str>) -> Vec<(Option<String>, String, usize, usize)> {
    let without = without.map(canonical_id);
    (d.parsed.items.iter())
        .filter(|it| without.is_none() || it.raw_id.as_deref().map(canonical_id) != without)
        .map(|it| {
            (
                it.raw_id.clone(),
                it.data.clone(),
                it.raw_fields.len(),
                it.links.len(),
            )
        })
        .collect()
}

/// Which of the items `ids` cannot leave the file at `path` ([`move_item`]), by their place
/// in the list, each with why; and whether the file would hold nothing without them, which
/// removes it when they go to another. One parse for them all.
#[allow(clippy::type_complexity)]
pub fn not_movable(
    model: &Model,
    path: &Path,
    ids: &[&str],
) -> Result<(Vec<(usize, crate::Error)>, bool)> {
    let doc = Doc::load(model, path)?;
    let why = |id: &str| -> Result<()> {
        let raw = doc.editable(id)?;
        terminated(raw, id)?;
        match doc.layout.markdown && overlaps(&doc, raw) {
            true => Err(shares_lines(model, &doc, id)),
            false => Ok(()),
        }
    };
    let refused: Vec<_> = (ids.iter().enumerate())
        .filter_map(|(n, id)| Some((n, why(id).err()?)))
        .collect();
    let mut spans: Vec<Range<usize>> = (ids.iter())
        .filter_map(|id| Some(doc.item_span(doc.item(id).ok()?)))
        .collect();
    spans.sort_by_key(|s| s.start);
    let mut at = 0;
    let mut empty = true;
    for s in spans {
        empty &= s.start <= at || blank(&doc.text[at..s.start]);
        at = at.max(s.end);
    }
    Ok((refused, empty && blank(&doc.text[at..])))
}

/// Whether nothing is left in `text`, a byte order mark aside.
fn blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}

/// Refuse an item without an end of its own.
fn terminated(raw: &RawItem, id: &str) -> Result<()> {
    if raw.close.as_ref().is_none_or(|c| c.start == c.end) {
        bail!(
            InvalidInput,
            "item {} is not terminated (or self-closing); fix it first",
            crate::scan::short_id(id)
        );
    }
    Ok(())
}

/// Move item `id` from the file at `from` to `to` (the same file, another, or a new one),
/// next to an item there or at its end. Between Markdown files the item's bytes move as
/// they are; into or out of a source file it is written again in the destination's
/// style from what the item holds. An item that shares a tag block with another, or goes
/// next to one that does, gets blocks of its own first. Before a write each file is
/// parsed again and the move refused if anything but the item would change; the caller
/// compares the item itself.
pub fn move_item(model: &Model, from: &Path, id: &str, to: &Path, place: &MoveTo) -> Result<()> {
    let mut src = Doc::load(model, from)?;
    let mut place = place.clone();
    if let Some((apart, cuts)) = in_own_blocks(model, &src, id)? {
        src = apart;
        if let MoveTo::Under { line, .. } = &mut place
            && from == to
        {
            // The heading's line below the fences added.
            let was = *line;
            *line = (cuts.iter().filter(|(at, ..)| *at < was))
                .fold(was, |l, (_, added, gone)| l + added - gone);
        }
    }
    let raw = src.item(id)?.clone();
    let short = crate::scan::short_id(id);
    terminated(&raw, id)?;
    let to_ft = model.file_type_for(to).ok_or_else(|| {
        err!(
            NotAllowed,
            "{} is not a file type the model knows",
            model.rel_path(to)
        )
    })?;
    let to_markdown = to_ft.layout().markdown;
    if src.layout.markdown && overlaps(&src, &raw) {
        return Err(shares_lines(model, &src, id));
    }
    let span = removal_span(model, &src, &raw)?;
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if blank(&rest) && from != to {
        rest.clear();
    }
    let others = |d: &Doc| contents(d, Some(id));
    // The source without the item: nothing else changes.
    let mut left = Doc::from_text(model, from, rest.clone())?;
    // The file's line ends, though what is left may hold none.
    left.nl = src.nl;
    if others(&left) != others(&src)
        || left.parsed.items.len() + 1 != src.parsed.items.len()
        || parse_problems(&left) > parse_problems(&src)
    {
        bail!(
            Internal,
            "moving {short} out of {} would change it unexpectedly",
            model.rel_path(from)
        );
    }
    // The problems the item brings along, such as a comment in its tag block.
    let taken = parse_problems(&src).saturating_sub(parse_problems(&left));
    if src.layout.markdown && to_markdown {
        let block = src.text[src.item_span(&raw)].to_string();
        let block = if block.ends_with('\n') {
            block
        } else {
            format!("{block}{}", src.nl)
        };
        let (dest, base, left) = if from == to {
            (left, None, None)
        } else {
            let text = if crate::store::exists(to) {
                read_text(to)
                    .with_context(|| format!("cannot read {}", to.display()))?
                    .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", to.display()))?
            } else {
                String::new()
            };
            let d = Doc::from_text(model, to, text)?;
            let others = others(&d);
            (d, Some(others), Some(left))
        };
        // The item it goes next to, in blocks of its own.
        let dest = match &place {
            MoveTo::Before(a) | MoveTo::After(a) => ready_beside(model, dest, a)?,
            _ => dest,
        };
        // In one file, the heading's line once the item is out of the text above it.
        let place = match &place {
            MoveTo::Under { line, first } if from == to => {
                let above = src.text[..span.start].matches('\n').count() < *line;
                let gone = src.text[span.clone()].matches('\n').count();
                &MoveTo::Under {
                    line: if above { line - gone.min(*line) } else { *line },
                    first: *first,
                }
            }
            p => p,
        };
        let out = insert_block(model, &dest, &block, place)?;
        let check = Doc::from_text(model, to, out.clone())?;
        let moved_ok = check.item(id).is_ok()
            && check.parsed.items.len() == dest.parsed.items.len() + 1
            && others(&check) == base.unwrap_or_else(|| others(&dest))
            && parse_problems(&check) <= parse_problems(&dest) + taken;
        if !moved_ok {
            bail!(
                Internal,
                "moving {short} into {} would change it unexpectedly",
                model.rel_path(to)
            );
        }
        if from != to {
            dest.resolves(&out, model)?;
            write_source(&src, &rest, model, left)?;
            crate::store::create_parent(to)?;
            write_checked(model, to, &out, check)?;
        } else {
            src.save_checked(&out, model, check)?;
        }
        return Ok(());
    }
    // Written again in the destination's style.
    let item = as_new_item(&raw);
    let placement = match &place {
        MoveTo::Line(line) => Placement::AtLine {
            path: to.to_path_buf(),
            // In one file, the code's line once the item is out of the text above it.
            line: match from == to && src.text[..span.start].matches('\n').count() < *line {
                true => line.saturating_sub(src.text[span.clone()].matches('\n').count()),
                false => *line,
            },
        },
        MoveTo::End => Placement::Append(to.to_path_buf()),
        MoveTo::After(a) => Placement::After {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Before(a) if to_markdown => Placement::Before {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Under { line, first } => Placement::Under {
            path: to.to_path_buf(),
            line: *line,
            first: *first,
        },
        MoveTo::Before(_) => bail!(
            InvalidInput,
            "into a source file, an item goes `after` another, above the code on a `line`, or at the end (`to` alone)"
        ),
    };
    if from != to && crate::store::exists(to) {
        let dest = Doc::load(model, to)?;
        dest.resolves(&dest.text, model)?;
    }
    write_source(&src, &rest, model, Some(left))?;
    insert_item(model, &placement, &item)?;
    Ok(())
}

/// Where [`move_section`] puts a section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionTo {
    /// Before or after the item with this id.
    Item { id: String, after: bool },
    /// Before this heading, or after its whole section.
    Heading {
        text: String,
        after: bool,
        /// Of several that read the same, the first on or after this line.
        line: Option<usize>,
    },
    /// At the end of the file.
    End,
}

/// The section of `heading` in a Markdown document: from its line to the next heading of
/// the same or a higher level outside items and code, or to the start of an item whose
/// title (its first heading) is such a heading. `heading` is the heading's text, or its
/// whole line with `#`s, outside items; `line` takes the first one on or after it.
pub(super) fn section_span(
    model: &Model,
    doc: &Doc,
    heading: &str,
    line: Option<usize>,
) -> Result<Range<usize>> {
    section_beside(model, doc, heading, line, &(0..0))
}

/// [`section_span`] of a heading outside `moving`, the section that goes next to it.
fn section_beside(
    model: &Model,
    doc: &Doc,
    heading: &str,
    line: Option<usize>,
    moving: &Range<usize>,
) -> Result<Range<usize>> {
    let want = heading.trim();
    let lines = heads(doc);
    let found: Vec<&Head> = (lines.iter())
        .filter(|h| h.item.is_none() && (h.text == want || h.whole == want))
        .filter(|h| !moving.contains(&h.at))
        .collect();
    let one = match (found.as_slice(), line) {
        (many @ [.., last], Some(n)) => match many.iter().find(|h| h.line >= n) {
            Some(one) => *one,
            None => bail!(
                NotFound,
                "no heading '{want}' on or after line {n} of {}; the last one is on line {}",
                model.rel_path(&doc.path),
                last.line
            ),
        },
        ([one], None) => *one,
        ([], _) => bail!(
            NotFound,
            "no heading '{want}' outside items in {} (`tyr doc {} --outline` lists them)",
            model.rel_path(&doc.path),
            model.rel_path(&doc.path)
        ),
        (many, None) => {
            let lines: Vec<String> = many.iter().map(|h| h.line.to_string()).collect();
            bail!(
                Ambiguous,
                "{} headings read '{want}' in {}, on lines {}; say which with `--line`, such as {}",
                many.len(),
                model.rel_path(&doc.path),
                lines.join(", "),
                many[1].line
            )
        }
    };
    let end = (lines.iter())
        .filter(|h| h.at > one.at && h.level <= one.level)
        .map(|h| h.item.unwrap_or(h.at))
        .find(|&e| e > one.at)
        .unwrap_or(doc.text.len());
    Ok(one.at..end)
}

/// `e`, of a heading to go next to that stands several times, when `line` already says
/// which section moves and cannot say this too.
fn line_is_taken(line: Option<usize>, e: crate::Error) -> crate::Error {
    match e.message.split_once("; say which") {
        Some((several, _)) if line.is_some() => err!(
            Ambiguous,
            "{several}, and `--line` says which section moves; go next to an item, or a heading \
             that stands once"
        ),
        _ => e,
    }
}

/// Move the section of `heading` (its heading, prose and items) from the Markdown file at
/// `from` to `to` (the same file or another, created if missing), as `place` says. Its bytes
/// move as they are; each file is parsed again and the move refused if an item would be
/// lost, split or changed. `line`: of several such headings, the first on or after it.
/// Returns the line of `to` it starts on now.
pub fn move_section(
    model: &Model,
    from: &Path,
    heading: &str,
    line: Option<usize>,
    to: &Path,
    place: &SectionTo,
) -> Result<usize> {
    let src = Doc::load(model, from)?;
    if !src.layout.markdown {
        bail!(
            NotAllowed,
            "sections are moved in Markdown documents; {} is not one",
            model.rel_path(from)
        );
    }
    let span = section_span(model, &src, heading, line)?;
    let mut block = src.text[span.clone()].to_string();
    while block.ends_with(&format!("{0}{0}", src.nl)) {
        block.truncate(block.len() - src.nl.len());
    }
    if !block.ends_with('\n') {
        block.push_str(src.nl);
    }
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if span.end == src.text.len() {
        // The last section: no blank line left at the end.
        while rest.ends_with(&format!("{0}{0}", src.nl)) {
            rest.truncate(rest.len() - src.nl.len());
        }
    }
    // The heading it goes next to, looked for in the text as it is, so that a message
    // gives the lines the user sees; not next to what the section holds.
    let mut beside = None;
    if from == to {
        let inside = match place {
            SectionTo::Item { id, .. } => src
                .item(id)
                .is_ok_and(|r| span.contains(&src.item_span(r).start)),
            SectionTo::Heading { text, line: at, .. } => {
                match section_beside(model, &src, text, *at, &span) {
                    Ok(s) => {
                        // Where the section was the first, its line names it.
                        let own = at.is_some()
                            && section_span(model, &src, text, *at)
                                .is_ok_and(|s| span.contains(&s.start));
                        beside = Some(src.text[..s.start].matches('\n').count() + 1);
                        own
                    }
                    Err(e) if e.kind == crate::ErrorKind::Ambiguous => {
                        return Err(line_is_taken(line, e));
                    }
                    // Only what the section holds reads so, or nothing does.
                    Err(e) => match section_span(model, &src, text, *at) {
                        Err(all) if all.kind == crate::ErrorKind::NotFound => return Err(e),
                        _ => true,
                    },
                }
            }
            SectionTo::End => false,
        };
        if inside {
            bail!(
                InvalidInput,
                "the section '{}' cannot be moved next to what it holds",
                heading.trim()
            );
        }
    }
    let ids = |d: &Doc| -> Vec<String> {
        let mut v: Vec<String> = d
            .parsed
            .items
            .iter()
            .filter_map(|it| it.raw_id.clone())
            .collect();
        v.sort();
        v
    };
    let left = Doc::from_text(model, from, rest.clone())?;
    let moving: Vec<String> = {
        let after = ids(&left);
        ids(&src)
            .into_iter()
            .filter(|i| !after.contains(i))
            .collect()
    };
    let dest_text = |left: &Doc| -> Result<Doc> {
        if from == to {
            return Doc::from_text(model, to, left.text.clone());
        }
        let text = if crate::store::exists(to) {
            read_text(to)
                .with_context(|| format!("cannot read {}", to.display()))?
                .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", to.display()))?
        } else {
            String::new()
        };
        Doc::from_text(model, to, text)
    };
    let dest = dest_text(&left)?;
    if !dest.layout.markdown {
        bail!(
            NotAllowed,
            "a section goes into a Markdown document; {} is not one",
            model.rel_path(to)
        );
    }
    let block = with_line_endings(&block, dest.nl);
    let nl = dest.nl;
    let at = match place {
        SectionTo::End => None,
        SectionTo::Item { id, after: false } => Some(dest.item_span(dest.editable(id)?).start),
        SectionTo::Item { id, after: true } => Some(dest.item_span(dest.editable(id)?).end),
        SectionTo::Heading {
            text,
            after,
            line: at_line,
        } => {
            // In one file, that line once the section is out of the text above it.
            let first = src.text[..span.start].matches('\n').count() + 1;
            let gone = src.text[span.clone()].matches('\n').count();
            let at = beside.map(|l| if l > first { l - gone } else { l });
            let s = section_span(model, &dest, text, at.or(*at_line))
                .map_err(|e| line_is_taken(line, e))?;
            Some(if *after { s.end } else { s.start })
        }
    };
    let mut out = dest.text.clone();
    let put = match at {
        None => {
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                if !out.ends_with(&format!("{nl}{nl}")) {
                    out.push_str(nl);
                }
            }
            out.push_str(&block);
            out.len() - block.len()
        }
        Some(at) => {
            let lead = if at == 0 || out[..at].ends_with(&format!("{nl}{nl}")) {
                String::new()
            } else if out[..at].ends_with('\n') {
                nl.to_string()
            } else {
                format!("{nl}{nl}")
            };
            let trail = if at >= out.len() { "" } else { nl };
            out.insert_str(at, &format!("{lead}{block}{trail}"));
            at + lead.len()
        }
    };
    let line = out[..put].matches('\n').count() + 1;
    let check = Doc::from_text(model, to, out.clone())?;
    let mut expected = ids(&dest);
    expected.extend(moving.iter().cloned());
    expected.sort();
    if ids(&check) != expected || parse_problems(&check) > parse_problems(&dest) {
        bail!(
            Internal,
            "moving the section '{}' into {} would change its items unexpectedly",
            heading.trim(),
            model.rel_path(to)
        );
    }
    if from != to {
        dest.resolves(&out, model)?;
        write_source(&src, &rest, model, Some(left))?;
        crate::store::create_parent(to)?;
        write_checked(model, to, &out, check)?;
    } else {
        src.save_checked(&out, model, check)?;
    }
    Ok(line)
}

/// Write what is left of a source file after an item left it; an emptied file is removed.
fn write_source(src: &Doc, rest: &str, model: &Model, left: Option<Doc>) -> Result<()> {
    if rest.trim_start_matches('\u{feff}').trim().is_empty() {
        remove_file(&src.path)?;
        return Ok(());
    }
    match left {
        Some(left) => src.save_checked(rest, model, left),
        None => src.save(rest, model),
    }
}
