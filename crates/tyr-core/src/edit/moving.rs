//! Items taken out of a file, turned back into text, and moved within their file or to another
//! (ADR 0019).

use super::*;
use crate::lock::cut_off::{self, Planned};
use crate::parse::{RawField, RawLink};
use std::collections::HashMap;

/// What [`delete_item`] took out of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone {
    /// The document held nothing else and was removed.
    pub file: bool,
    /// The first line that went (1-based), and how many.
    pub line: usize,
    pub lines: usize,
}

/// Remove an item from its file. From a Markdown document its tags, its text and one blank
/// line: an item that shares a tag block with another gets blocks of its own first, so that
/// the other keeps its tags, and a document left with nothing but blank lines is removed too.
/// From a source file its own comment lines ([`leaving::out_of_source`]), never code; the file
/// stays, also when it is empty then.
pub fn delete_item<'a>(model: &Model, path: &Path, which: impl Into<Which<'a>>) -> Result<Gone> {
    let which @ Which { id, .. } = which.into();
    let doc = Doc::load_for(model, path, which)?;
    if doc.editable(id)?.close.is_none() {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    }
    let markdown = doc.layout.markdown;
    let doc = match markdown {
        true => on_its_own(model, doc, id)?,
        false => doc,
    };
    let span = removal_span(model, &doc, doc.item(id)?, DELETED)?;
    let gap = if markdown && joins_prose(&doc.text, &span) && !leaves_list(&doc.text, &span) {
        doc.nl
    } else {
        ""
    };
    let lines = |t: &str| t.matches('\n').count();
    let mut gone = Gone {
        file: false,
        line: lines(&doc.text[..span.start]) + 1,
        lines: lines(&doc.text[span.clone()]),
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
    gone.file = markdown && blank(&out);
    write_source(&doc, &out, model, Some(check))?;
    Ok(gone)
}

/// Refuse what [`delete_item`] (with `keep_text`: [`unwrap_item`]) refuses for how the items
/// stand in their files, the first of `items` first, so that a call for several says it, with
/// the files' own line numbers, before it changes one. A source file is read once for them all.
pub fn check_deletable(model: &Model, items: &[(&Path, Which)], keep_text: bool) -> Result<()> {
    let mut sources: HashMap<&Path, Doc> = HashMap::new();
    for &(path, which @ Which { id, nth }) in items {
        if is_markdown(model, path) {
            let doc = Doc::load_for(model, path, which)?;
            let raw = doc.editable(id)?;
            let text = match keep_text && raw.close.is_some() {
                true => text_range(&doc, raw).map(|_| ()),
                false => Ok(()),
            };
            on_its_own(model, doc, id)?;
            text?;
            continue;
        }
        let doc = source_of(&mut sources, model, path)?;
        doc.nth = nth;
        leaving::out_of_source(model, doc, doc.editable(id)?, DELETED)?;
    }
    Ok(())
}

/// Whether the comments of `items`, all in source files, let them go, as far as their own
/// lines say: for a look at many, which costs one read of each file.
pub fn comments_let_go(model: &Model, items: &[(&Path, Which)]) -> bool {
    let mut sources: HashMap<&Path, Doc> = HashMap::new();
    items.iter().all(|&(path, Which { id, nth })| {
        let Ok(doc) = source_of(&mut sources, model, path) else {
            return false;
        };
        doc.nth = nth;
        let raw = doc.editable(id);
        raw.is_ok_and(|raw| leaving::may_leave(model, doc, raw, DELETED).is_ok())
    })
}

fn is_markdown(model: &Model, path: &Path) -> bool {
    (model.file_type_for(path)).is_some_and(|ft| ft.is_markdown())
}

/// The file at `path`, read when it is first asked for.
fn source_of<'a, 'p>(
    read: &'a mut HashMap<&'p Path, Doc>,
    model: &Model,
    path: &'p Path,
) -> Result<&'a mut Doc> {
    use std::collections::hash_map::Entry;
    Ok(match read.entry(path) {
        Entry::Occupied(e) => e.into_mut(),
        Entry::Vacant(e) => e.insert(Doc::load(model, path)?),
    })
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

/// Whether `span` is an entry of a list whose next entry can follow what is above it with no
/// blank line, which would draw a tight list as a loose one.
fn leaves_list(text: &str, span: &Range<usize>) -> bool {
    // An entry with words: a `-` alone would underline a line of text.
    let entry = |line: Option<&str>| {
        let line = line.unwrap_or("").trim();
        crate::markdown::entry_marker(line)
            .is_some_and(|n| line.get(n..).is_some_and(|t| !t.is_empty()))
    };
    let bullet = |line: Option<&str>| line.is_some_and(|l| l.trim().starts_with(['-', '*', '+']));
    // The indentation and the delimiter of a numbered entry.
    let numbered = |line: Option<&str>| {
        let line = line.unwrap_or("");
        let text = line.trim_start();
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        (rest.len() < text.len()).then(|| (line.len() - text.len(), rest.chars().next()))
    };
    let (above, below) = (
        text[..span.start].lines().next_back(),
        text[span.end..].lines().next(),
    );
    // A number other than 1 starts no list below a line of text, an entry's neither.
    let goes_on = bullet(below) || entry(above) && numbered(above) == numbered(below);
    entry(text[span.clone()].lines().next()) && entry(below) && goes_on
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

/// How a moved item leaves its comment, in the words of a refusal.
const MOVED: &str = "moved out of";

/// How a deleted one does.
const DELETED: &str = "deleted from";

/// What [`move_item`] and [`delete_item`] remove of an item from its file: in Markdown its span with one
/// blank line, so that no gap is left; in a source file what [`leaving::out_of_source`]
/// says, `how` being the words for it there.
fn removal_span(model: &Model, doc: &Doc, raw: &RawItem, how: &str) -> Result<Range<usize>> {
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
    leaving::out_of_source(model, doc, raw, how)
}

/// `block` (whole lines) with `nl` line endings.
pub(super) fn with_line_endings(block: &str, nl: &str) -> String {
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

/// The item `raw` of `doc` as a new item to render in another file type: its text as the
/// data view reads it, its attributes and field nodes, its links with their fingerprints and
/// text, and what attributes of these tyr does not know. Refused where a part of it is
/// none that a new item has. Taken apart by name, without `..`: a new part of an item does
/// not compile until it is decided here how it moves.
fn as_new_item<'a>(model: &Model, doc: &Doc, raw: &'a RawItem) -> Result<NewItem<'a>> {
    let RawItem {
        attrs,
        links,
        fields,
        data,
        open: _,
        body: _,
        close: _,
    } = raw;
    let refuse = |at: usize, what: &str| {
        let line = doc.text[..at].matches('\n').count() + 1;
        err!(
            NotAllowed,
            "{} would lose a tag in the move: {what} ({}:{line}); correct it first",
            name_in(model, doc, raw),
            model.rel_path(&doc.path)
        )
    };
    let node = |f: &RawField| {
        let RawField {
            name,
            value,
            unread_text,
            span,
            unknown,
        } = f;
        let Some(name) = name else {
            return Err(refuse(span.start, "a <tyr-field> without a name"));
        };
        if *unread_text {
            let both = "a <tyr-field> with both a value attribute and text";
            return Err(refuse(span.start, both));
        }
        Ok(NewField {
            name: name.clone(),
            value: value.clone(),
            unknown: unknown.clone(),
        })
    };
    let link = |l: &RawLink| {
        let RawLink {
            link_type,
            target,
            project,
            reviewed,
            text,
            unknown,
            span,
            open: _,
            content: _,
        } = l;
        let (Some(link_type), Some(target)) = (link_type, target) else {
            return Err(refuse(
                span.start,
                "a <tyr-link> without a type or a target",
            ));
        };
        Ok(NewLink {
            link_type: link_type.clone(),
            target: target.clone(),
            project: project.clone(),
            reviewed: reviewed.clone(),
            text: text.clone(),
            unknown: unknown.clone(),
        })
    };
    Ok(NewItem {
        id: raw.attr("id").unwrap_or_default().to_string(),
        item_type: raw.attr("type").unwrap_or_default(),
        body: data.clone(),
        attr_fields: (attrs.iter())
            .filter(|(k, _)| k != "id" && k != "type")
            .cloned()
            .collect(),
        node_fields: fields.iter().map(node).collect::<Result<_>>()?,
        links: links.iter().map(link).collect::<Result<_>>()?,
    })
}

/// How messages name the item `raw` of `doc`: its key, else its short id.
pub(super) fn name_in(model: &Model, doc: &Doc, raw: &RawItem) -> String {
    let id = raw.attr("id").unwrap_or_default();
    (doc.position(id).ok())
        .and_then(|k| crate::graph::key_in(model, &doc.parsed.items[k]))
        .unwrap_or_else(|| crate::scan::short_id(id).to_string())
}

/// Why the source file at `to` did not take the item `name` at `place`, when what it holds
/// is why: in line comments a value of several lines, of which only the first would get the
/// marker, in a block comment what ends one. The value is named by its tag.
fn cannot_hold(
    model: &Model,
    to: &Path,
    name: &str,
    item: &NewItem,
    place: &Placement,
) -> Option<crate::Error> {
    let ft = model.file_type_for(to).filter(|ft| !ft.is_markdown())?;
    if crate::parse::unknown_in_text(&item.body).is_some() {
        return None;
    }
    // The style of the comment it goes to, as `insert_item` takes it.
    let mut style = ft.comment.clone().or(ft.layout().comment);
    if crate::store::exists(to) {
        let doc = Doc::load(model, to).ok()?;
        // An item there without an end takes any new one for a part of itself.
        if doc.parsed.raw.iter().any(|r| r.close.is_none()) {
            return None;
        }
        let near = match place {
            Placement::After { id, .. } => doc.item(id).ok(),
            _ => doc.parsed.raw.last(),
        };
        style = doc.new_style(near.map(|r| r.open.start));
    }
    let nested = |open: &str| ft.format.name() == "rust" && open.starts_with("/*");
    let marks: Vec<String> = match style? {
        CommentStyle::Line { .. } => vec!["\n".into()],
        CommentStyle::Block { open, close, .. } if nested(&open) => vec![close, "/*".into()],
        CommentStyle::Block { close, .. } => vec![close],
    };
    let why = |v: &str| {
        let mark = marks.iter().find(|m| v.contains(m.as_str()))?;
        Some(match mark.as_str() {
            "\n" => "several lines".to_string(),
            m => format!("`{m}` in it"),
        })
    };
    let mut values: Vec<(String, &str)> = Vec::new();
    for (k, v) in &item.attr_fields {
        values.push((format!("the attribute `{k}`"), v));
    }
    for f in &item.node_fields {
        values.push((format!("the field `{}`", f.name), &f.value));
        for (k, v) in &f.unknown {
            values.push((format!("the attribute `{k}` of the field `{}`", f.name), v));
        }
    }
    for l in &item.links {
        let link = format!(
            "`{}` link to {}",
            l.link_type,
            crate::scan::short_id(&l.target)
        );
        if let Some(t) = &l.text {
            values.push((format!("the text of the {link}"), t));
        }
        for (k, v) in &l.unknown {
            values.push((format!("the attribute `{k}` of the {link}"), v));
        }
    }
    // Each line of the text gets the marker.
    if !marks.iter().any(|m| m == "\n") {
        values.push(("the text".to_string(), &item.body));
    }
    let (what, why) = (values.into_iter()).find_map(|(what, v)| Some((what, why(v)?)))?;
    Some(err!(
        NotAllowed,
        "{name} cannot be written in {}: {what} has {why}, which its comments cannot hold; change that first",
        model.rel_path(to)
    ))
}

/// `doc` with the Markdown item `id` in tag blocks of its own, where it shares one with
/// other tags (another item's, the document's): the fence is closed and opened again
/// between them, and nothing else changes; a comment there stays with those. With it, per cut, the 1-based line it follows
/// and how many lines it adds and takes out. `None` when the item shares no block.
#[allow(clippy::type_complexity)]
pub(super) fn in_own_blocks(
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
    (apart.nl, apart.nth, apart.disk) = (nl, doc.nth, doc.disk.clone());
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
pub(super) fn overlaps(doc: &Doc, raw: &RawItem) -> bool {
    let own = doc.item_span(raw);
    (doc.parsed.raw.iter())
        .filter(|r| r.open != raw.open)
        .map(|r| doc.item_span(r))
        .any(|r| r.start < own.end && own.start < r.end)
}

/// Why an item whose tags share a line, or a block that cannot be taken apart, stays.
pub(super) fn shares_lines(model: &Model, doc: &Doc, id: &str) -> crate::Error {
    let name = (doc.item(id)).map_or_else(
        |_| crate::scan::short_id(id).to_string(),
        |raw| name_in(model, doc, raw),
    );
    err!(
        NotAllowed,
        "the tags of item {name} share a line with other tags in {}; put them on lines of their own in the file first",
        model.rel_path(&doc.path)
    )
}

/// What each item of `d` but `without` holds: its id, and the hash of all the rest
/// ([`crate::scan::Item::hash`]), attributes tyr does not know included.
pub(super) fn contents(d: &Doc, without: Option<&str>) -> Vec<(Option<String>, String)> {
    let without = without.map(canonical_id);
    (d.parsed.items.iter())
        .filter(|it| without.is_none() || it.raw_id.as_deref().map(canonical_id) != without)
        .map(|it| (it.raw_id.clone(), it.hash()))
        .collect()
}

/// Which of the items `ids` cannot leave the file at `path` ([`move_item`]), by their place
/// in the list, each with why; and whether the file would hold nothing without them, which
/// removes it when they go to another (a source file stays). One parse for them all.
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
        match doc.layout.markdown {
            true if overlaps(&doc, raw) => Err(shares_lines(model, &doc, id)),
            true => Ok(()),
            false => leaving::may_leave(model, &doc, raw, MOVED),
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
    let empty = doc.layout.markdown && empty && blank(&doc.text[at..]);
    Ok((refused, empty))
}

/// Whether nothing is left in `text`, a byte order mark aside.
pub(super) fn blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}

/// Whether the file at `path` holds nothing.
pub fn is_empty(path: &Path) -> bool {
    crate::store::read(path).is_ok_and(|b| blank(&String::from_utf8_lossy(&b)))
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
/// style from what the item holds, and no code of either file changes ([`leaving`]). An item that shares a tag block with another, or goes
/// next to one that does, gets blocks of its own first. Before a write each file is
/// parsed again and the move refused if anything but the item would change; the caller
/// compares the item itself.
pub fn move_item(model: &Model, from: &Path, id: &str, to: &Path, place: &MoveTo) -> Result<()> {
    let mut src = Doc::load(model, from)?;
    let mut place = place.clone();
    let rewritten =
        !(src.layout.markdown && model.file_type_for(to).is_some_and(FileType::is_markdown));
    if rewritten {
        // What cannot be written again, by its line in the file as it stands.
        as_new_item(model, &src, src.item(id)?)?;
    }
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
    let span = removal_span(model, &src, &raw, MOVED)?;
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if blank(&rest) && from != to && src.layout.markdown {
        rest.clear();
    }
    let others = |d: &Doc| contents(d, Some(id));
    // The source without the item: nothing else changes.
    let mut left = Doc::from_text(model, from, rest.clone())?;
    // The file's line ends, though what is left may hold none.
    (left.nl, left.disk) = (src.nl, src.disk.clone());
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
    if !rewritten {
        let block = src.text[src.item_span(&raw)].to_string();
        let block = if block.ends_with('\n') {
            block
        } else {
            format!("{block}{}", src.nl)
        };
        let (dest, base, left) = if from == to {
            (left, None, None)
        } else {
            let d = Doc::load_or_new(model, to)?;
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
            dest.may_become(&out, model)?;
            // Cut off between the two, the item is in both files, never in neither.
            both_files(model, to, dest.was()?, &src)?;
            write_checked(model, to, dest.was()?, &out, check)?;
            write_source(&src, &rest, model, left)?;
        } else {
            // Below its new place, which the text without it shows.
            if let Some((_, e)) = dest.hides_below(&out) {
                return Err(e);
            }
            src.save_checked(&out, model, check)?;
        }
        return Ok(());
    }
    // Written again in the destination's style.
    let item = as_new_item(model, &src, &raw)?;
    let insert = |placement: &Placement| {
        let name = || name_in(model, &src, &raw);
        insert_item(model, placement, &item).map_err(|e| match e.kind {
            crate::ErrorKind::NotAllowed | crate::ErrorKind::InvalidInput => {
                cannot_hold(model, to, &name(), &item, placement).unwrap_or(e)
            }
            _ => e,
        })
    };
    let placement = match &place {
        MoveTo::Line(line) => Placement::AtLine {
            path: to.to_path_buf(),
            // In one file, the code's line once the item is out of the text above it.
            line: match from == to && src.text[..span.start].matches('\n').count() < *line {
                true => line.saturating_sub(src.text[span.clone()].matches('\n').count()),
                false => *line,
            },
            code: None,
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
        dest.may_become(&dest.text, model)?;
    }
    if from == to {
        write_source(&src, &rest, model, Some(left))?;
        return insert(&placement).map(drop);
    }
    let there = crate::store::read(to).ok();
    let was = there.as_deref().map_or(Was::Absent, Was::Text);
    both_files(model, to, was, &src)?;
    insert(&placement)?;
    write_source(&src, &rest, model, Some(left))
}

/// Note that a move writes `to`, where `was` stands, and then the source `src`.
fn both_files(model: &Model, to: &Path, was: Was, src: &Doc) -> Result<()> {
    let file = |path, was, source| Planned {
        path,
        was,
        now: None,
        source,
    };
    let files = [
        file(to, was.bytes(), false),
        file(&src.path, Some(src.text_read()?), true),
    ];
    cut_off::planned(&model.root, files);
    Ok(())
}

/// Write what is left of a file after an item left it. An emptied document is removed; an
/// emptied source file stays, since a build may name it (`__init__.py`).
fn write_source(src: &Doc, rest: &str, model: &Model, left: Option<Doc>) -> Result<()> {
    if src.layout.markdown && rest.trim_start_matches('\u{feff}').trim().is_empty() {
        remove_file(model, &src.path, src.text_read()?)?;
        return Ok(());
    }
    match left {
        Some(left) => src.save_checked(rest, model, left),
        None => src.save(rest, model),
    }
}
