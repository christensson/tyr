//! What tyr writes of references, link text, queries and tables, put back into a file (ADR
//! 0015).

use super::*;

// ---------------------------------------------------------------------------------------------
// References

/// Rewrite references in the file as `fixes` say: the content of each (a self-closing one
/// gets a closing tag), and the target of one written by key. Every other byte stays; the
/// result must read back with the same items, apart from their references. Returns the
/// number of references rewritten.
pub fn update_refs(model: &Model, path: &Path, fixes: &[crate::refs::RefFix]) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let conflict = || {
        err!(
            Conflict,
            "the references in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    for f in fixes {
        let same = (doc.parsed.refs.get(f.nth)).is_some_and(|r| r.target == f.was);
        let raw = (doc.parsed.raw_refs.get(f.nth).filter(|_| same)).ok_or_else(conflict)?;
        match &raw.content {
            // Nothing to hold (a row of a table): `<tyr-ref target="…"/>`.
            Some(_) if f.content.is_empty() => {
                edits.push((raw.open.end - 1..raw.span.end, "/>".to_string()))
            }
            Some(c) => edits.push((c.clone(), f.content.clone())),
            None if f.content.is_empty() => {}
            None => {
                // `<tyr-ref target="…" />` → `<tyr-ref target="…">content</tyr-ref>`
                let tag = &doc.text[raw.open.clone()];
                let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                let start = raw.open.start + body.trim_end().len();
                edits.push((start..raw.open.end, format!(">{}</tyr-ref>", f.content)));
            }
        }
        if let Some(id) = &f.target {
            let (attrs, _) =
                crate::parse::attr_spans(&doc.scan_view, raw.open.clone()).ok_or_else(conflict)?;
            let a = attrs
                .iter()
                .find(|a| a.name == "target")
                .ok_or_else(conflict)?;
            edits.push((a.span.clone(), format!("target=\"{id}\"")));
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_refs(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && fixes.iter().all(|f| {
            check.parsed.refs[f.nth]
                .content
                .as_deref()
                .unwrap_or_default()
                == f.content
        })
        && strip(&doc.parsed) == strip(&check.parsed)
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the references in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Rewrite links in the file as `fixes` say (see [`crate::linktext::fixes`]): the target of
/// one written by key becomes the id (with `project="…"` for another project's item), and
/// the text between the tags becomes the target's key (a self-closing link gets a closing
/// tag). Each link is found by its place, since two items may have one id, and must be the one
/// read. Every other byte stays; the result must read back with the same items and links.
/// Returns the number of links rewritten.
pub fn update_links(
    model: &Model,
    path: &Path,
    fixes: &[crate::linktext::LinkFix],
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let conflict = || {
        err!(
            Conflict,
            "the links in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        // The item that was read, and the target its link had.
        let it = (doc.parsed.items.get(f.at)).filter(|it| it.id == f.item);
        it.and_then(|it| it.links.iter().find(|l| l.nth == f.nth))
            .filter(|l| l.target == f.was)
            .ok_or_else(conflict)?;
        let raw = (doc.parsed.raw[f.at].links.get(f.nth)).ok_or_else(conflict)?;
        if let Some((id, project)) = &f.target {
            let (attrs, _) =
                crate::parse::attr_spans(&doc.scan_view, raw.open.clone()).ok_or_else(conflict)?;
            let a = attrs
                .iter()
                .find(|a| a.name == "target")
                .ok_or_else(conflict)?;
            let project = project
                .as_ref()
                .map(|p| format!(" project=\"{}\"", crate::parse::escape_attr(p)))
                .unwrap_or_default();
            edits.push((a.span.clone(), format!("target=\"{id}\"{project}")));
        }
        if let Some(text) = &f.text {
            match &raw.content {
                Some(c) => edits.push((c.clone(), text.clone())),
                None => {
                    // `<tyr-link … />` → `<tyr-link …>KEY</tyr-link>`
                    let tag = &doc.text[raw.open.clone()];
                    let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                    let start = raw.open.start + body.trim_end().len();
                    edits.push((start..raw.open.end, format!(">{text}</tyr-link>")));
                }
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let read_back = doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            })
        && fixes.iter().all(|f| {
            (check.parsed.raw.get(f.at))
                .and_then(|it| it.links.get(f.nth))
                .is_some_and(|l| {
                    f.target
                        .as_ref()
                        .is_none_or(|(id, _)| l.target.as_deref() == Some(id))
                        && f.text.as_ref().is_none_or(|t| l.text.as_ref() == Some(t))
                })
        });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the links in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// What each row of a query or a table starts with whose line's first tag is at `first`: as a
/// wrapped tag there continues. Where that tag stands right behind the mark that opens its
/// comment, and the item's other text too (each line `/** … */`), the rows stand under that
/// text: less indented, they would indent all of it.
fn row_prefix(doc: &Doc, first: usize) -> String {
    let mut prefix = doc.lines().continuation_prefix(first);
    let of =
        |r: &&RawItem| (r.close.as_ref()).is_some_and(|c| (r.open.end..c.start).contains(&first));
    let opens = doc.block_comment_at(first).is_some() && !doc.goes_on_at(first);
    let Some(raw) = doc.parsed.raw.iter().find(of).filter(|_| opens) else {
        return prefix;
    };
    let end = raw.close.as_ref().map_or(first, |c| c.start);
    let data = doc.format.views(&doc.text).data;
    // From the first whole line on.
    let lines = data[raw.open.end..end].split('\n').skip(1);
    let indent = lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
        .min();
    let has = prefix.chars().count();
    prefix.push_str(&" ".repeat(indent.unwrap_or(0).saturating_sub(has)));
    prefix
}

/// Rewrite the text of the queries named by `fixes` (see [`crate::refs::query_fixes`]) in
/// the file at `path`: one row per line, each with the prefix a wrapped opening tag there
/// continues with (the comment's marker, a blockquote's `>`), and in Markdown a blank line
/// after the opening tag and before the closing one, so that the rows render as a list. The rest of the file keeps every byte. Returns how
/// many queries were rewritten.
pub fn update_queries(
    model: &Model,
    path: &Path,
    fixes: &[crate::refs::QueryFix],
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let nl = doc.nl;
    let conflict = || {
        err!(
            Conflict,
            "the queries in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        let list = (doc.parsed.queries.get(f.nth)).and_then(|q| doc.parsed.lists.get(q.list));
        let same = list.is_some_and(|l| l.hash == f.was);
        let raw = (doc.parsed.raw_queries.get(f.nth).filter(|_| same)).ok_or_else(conflict)?;
        // As a wrapped tag continues: the comment's marker (never code or a block opener
        // before the tag), a blockquote's `>`, the indentation.
        // Taken where the line's first tag starts: the list's tag may open the line.
        let ls = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let first = doc.scan_view[ls..raw.open.start]
            .find("<tyr-")
            .map_or(raw.open.start, |p| ls + p);
        let prefix = row_prefix(&doc, first);
        let blank = prefix.trim_end();
        let content = if f.lines.is_empty() {
            String::new()
        } else if doc.layout.markdown {
            let rows: Vec<String> = f.lines.iter().map(|l| format!("{prefix}{l}")).collect();
            format!("{nl}{blank}{nl}{}{nl}{blank}{nl}{prefix}", rows.join(nl))
        } else {
            let rows: Vec<String> = f.lines.iter().map(|l| format!("{prefix}{l}")).collect();
            format!("{nl}{}{nl}{prefix}", rows.join(nl))
        };
        match &raw.content {
            Some(_) if content.is_empty() => {
                edits.push((raw.open.end - 1..raw.span.end, "/>".to_string()))
            }
            Some(c) => edits.push((c.clone(), content)),
            None if content.is_empty() => {}
            None => {
                // `<tyr-query q="…"/>` → `<tyr-query q="…">rows</tyr-query>`
                let tag = &doc.text[raw.open.clone()];
                let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                let start = raw.open.start + body.trim_end().len();
                edits.push((start..raw.open.end, format!(">{content}</tyr-query>")));
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_contents(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_queries.len() == doc.parsed.raw_queries.len()
        && fixes.iter().all(|f| {
            check.parsed.queries[f.nth]
                .content
                .as_deref()
                .unwrap_or_default()
                == f.lines
        })
        && strip(&doc.parsed) == strip(&check.parsed)
        && check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the queries in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Rewrite the text of the tables named by `fixes` (see [`crate::refs::table_fixes`]) in
/// the file at `path`: after the table's last child up to its closing tag, one line each,
/// with the prefix a wrapped opening tag there continues with, and in Markdown a blank
/// line before and after so that the pipe table renders. The rest of the file keeps every
/// byte. Returns how many tables were rewritten.
pub fn update_tables(model: &Model, path: &Path, fixes: &[crate::refs::TableFix]) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let nl = doc.nl;
    let conflict = || {
        err!(
            Conflict,
            "the tables in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        let same = (doc.parsed.lists.get(f.nth)).is_some_and(|l| l.hash == f.was);
        let raw = (doc.parsed.raw_lists.get(f.nth).filter(|_| same)).ok_or_else(conflict)?;
        if raw.columns.is_none() {
            return Err(conflict());
        }
        let ls = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let first = doc.scan_view[ls..raw.open.start]
            .find("<tyr-")
            .map_or(raw.open.start, |p| ls + p);
        let prefix = row_prefix(&doc, first);
        let blank = prefix.trim_end();
        // A fence's padding lines are blank comment lines.
        let rows: Vec<String> = f
            .lines
            .iter()
            .map(|l| match l.is_empty() {
                true => blank.to_string(),
                false => format!("{prefix}{l}"),
            })
            .collect();
        let content = if f.lines.is_empty() {
            format!("{nl}{prefix}")
        } else if doc.layout.markdown {
            format!("{nl}{blank}{nl}{}{nl}{blank}{nl}{prefix}", rows.join(nl))
        } else {
            format!("{nl}{}{nl}{prefix}", rows.join(nl))
        };
        if raw.close.is_empty() {
            // Self-closing: the rows go between it, written paired, and its closing tag.
            let tag = &doc.text[raw.open.clone()];
            let body = tag.strip_suffix("/>").ok_or_else(conflict)?.trim_end();
            edits.push((raw.open.clone(), format!("{body}>{content}</tyr-table>")));
        } else {
            edits.push((raw.children_end..raw.close.start, content));
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_contents(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_lists.len() == doc.parsed.raw_lists.len()
        && fixes
            .iter()
            .all(|f| check.parsed.lists[f.nth].content == crate::refs::compared(&f.lines))
        && strip(&doc.parsed) == strip(&check.parsed)
        && check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && check.parsed.raw_queries.len() == doc.parsed.raw_queries.len()
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the tables in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Where [`add_refs`] writes: into an item's text, or into a document's text outside items.
pub enum RefHost<'a> {
    Item(&'a str),
    Document,
}

/// How [`add_refs`] writes: in place of a mention, or into a list.
pub enum RefPlace<'a> {
    /// Replace this text, which must stand once in the host's text outside tags and code,
    /// as a word of its own, with the one reference.
    Mention(&'a str),
    /// Add the references (and queries) to the host's last `<tyr-list>`, or to a new list
    /// at the end of its text.
    List,
    /// Add them to a `<tyr-table>`: a new one with these columns, else the host's last
    /// table, else a new one with `key, title`.
    Table(Option<&'a str>),
}

/// The host's text for [`add_refs`]: its region of the file, the item's index (`None` for
/// a document), and the spans in the region that are not text a reference may replace.
struct HostText {
    region: Range<usize>,
    host_index: Option<usize>,
    not_text: Vec<Range<usize>>,
}

fn host_text(doc: &Doc, host: &RefHost, path: &Path) -> Result<HostText> {
    let (region, host_index) = host_region(doc, host, path)?;
    let mut not_text = not_text_common(doc);
    for (k, raw) in doc.parsed.raw.iter().enumerate() {
        if Some(k) == host_index {
            not_text.extend(raw.tag_spans());
        } else {
            let end = raw.close.as_ref().map_or(raw.open.end, |c| c.end);
            not_text.push(raw.open.start..end);
        }
    }
    Ok(HostText {
        region,
        host_index,
        not_text,
    })
}

/// The host's region of the file, and the item's index (`None` for a document).
fn host_region(doc: &Doc, host: &RefHost, path: &Path) -> Result<(Range<usize>, Option<usize>)> {
    Ok(match host {
        RefHost::Item(id) => {
            let raw = doc.editable(id)?;
            let Some(close) = raw.close.clone() else {
                bail!(InvalidInput, "the item is not terminated; fix it first");
            };
            let k = doc
                .parsed
                .raw
                .iter()
                .position(|r| std::ptr::eq(r, raw))
                .expect("found");
            (raw.open.end..close.start, Some(k))
        }
        RefHost::Document => {
            if !doc.layout.markdown {
                bail!(
                    NotAllowed,
                    "{} is not Markdown: references outside items go in a Markdown document; write it in an item's text instead",
                    path.display()
                );
            }
            (0..doc.text.len(), None)
        }
    })
}

/// The spans of a file that are not text a reference may replace, whatever the host: tag
/// blocks, references, queries, tables, list tags, the `<tyr-doc>` tag, links and
/// addresses, and headings. Items' tags are the host's to add.
pub(super) fn not_text_common(doc: &Doc) -> Vec<Range<usize>> {
    let mut not_text: Vec<Range<usize>> = Vec::new();
    for b in &doc.tag_blocks {
        // The fences around a tag block, with its content.
        let from = doc.text[..b.start.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |p| p + 1);
        let to = doc.line_end(b.end);
        not_text.push(from..to);
    }
    not_text.extend(doc.parsed.raw_refs.iter().map(|r| r.span.clone()));
    // A query, its attributes and the rows tyr wrote; a table, whole.
    not_text.extend(doc.parsed.raw_queries.iter().map(|q| q.span.clone()));
    not_text.extend(
        doc.parsed
            .raw_lists
            .iter()
            .filter(|l| l.columns.is_some())
            .map(|l| l.open.start..l.close.end),
    );
    not_text.extend(
        doc.parsed
            .raw_lists
            .iter()
            .flat_map(|l| [l.open.clone(), l.close.clone()]),
    );
    if let Some(d) = &doc.parsed.doc {
        not_text.push(d.span.clone());
    }
    // Links (their label and address), autolinks and bare addresses: a reference there
    // would nest links or break the address.
    not_text.extend((crate::markdown::LINKS.find_iter(&doc.scan_view)).map(|m| m.range()));
    // Headings, in a quote and after a byte order mark too: a reference there would change the
    // heading's anchor.
    let mut ls = 0;
    while ls < doc.text.len() {
        let le = doc.line_end(ls);
        let line = doc.scan_view[ls..le]
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '>' | '\u{feff}'));
        if line.starts_with('#') && line.trim_start_matches('#').starts_with([' ', '\t']) {
            not_text.push(ls..le);
        }
        ls = le + 1;
    }
    not_text
}

/// What else in a file is not prose, for keys written as plain text, as Markdown reads it
/// ([`crate::markdown::not_prose`]), in a comment after its marker. `tyr ref` names its
/// mention; the plain-key fix rewrites without asking, so it leaves out more.
pub(super) fn not_prose(doc: &Doc) -> Vec<Range<usize>> {
    static HTML: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?s)<!--.*?-->|</?[A-Za-z][^<>\n]*>|\[[^\]\n]*\]").expect("valid regex")
    });
    let view = &doc.scan_view;
    let mut out: Vec<Range<usize>> = HTML.find_iter(view).map(|m| m.range()).collect();
    if doc.layout.markdown {
        let bom = doc.text.len() - doc.text.trim_start_matches('\u{feff}').len();
        let found = crate::markdown::not_prose(&doc.text[bom..]);
        out.extend(found.into_iter().map(|r| bom + r.start..bom + r.end));
        return out;
    }
    // The lines of the comments: where each starts and ends, where its text does (its white
    // space as the file has it), and how long the marker before that is, or the code.
    let mut read: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut s = 0;
    while s < view.len() {
        let e = (doc.line_end(s) + 1).min(view.len());
        let shown = view[s..e].trim_end_matches(['\n', '\r']);
        let lead = shown.len() - shown.trim_start().len();
        let marker = doc.text[s..s + lead].trim_end().len();
        read.push((s, e, s + lead, marker));
        s = e;
    }
    // Their text, each line from after the marker and a space on, wherever the code stands; where
    // a comment has none on its lines, without the white space they all start with. And where
    // each line starts there and in the file.
    let mut text = String::with_capacity(view.len());
    let mut lines: Vec<(usize, usize)> = Vec::new();
    for run in read.chunk_by(|a, b| a.3 == 0 && b.3 == 0) {
        let blank = |&(s, e, ..): &(usize, usize, usize, usize)| view[s..e].trim().is_empty();
        let mut common: Option<&str> = None;
        for &(s, _, from, _) in run.iter().filter(|l| !blank(l)) {
            let white = &doc.text[s..from];
            common = Some(match common {
                None => white,
                Some(c) => {
                    let same = c.bytes().zip(white.bytes()).take_while(|(a, b)| a == b);
                    c.get(..same.count()).unwrap_or_default()
                }
            });
        }
        let common = common.unwrap_or_default().len();
        for &(s, e, start, marker) in run {
            let from = match marker {
                0 => (s + common).min(start),
                m => (s + m + 1).min(start),
            };
            lines.push((text.len(), from));
            text.push_str(doc.text.get(from..start).unwrap_or_default());
            text.push_str(&view[start..e]);
        }
    }
    let in_file = |at: usize| {
        let n = lines.partition_point(|l| l.0 <= at).saturating_sub(1);
        lines[n].1 + at - lines[n].0
    };
    let found = crate::markdown::not_prose(&text);
    let found = found.into_iter().filter(|r| !r.is_empty());
    out.extend(found.map(|r| in_file(r.start)..in_file(r.end - 1) + 1));
    out
}

/// Where `text` stands in the host's text as a word of its own.
fn mention_hits(
    doc: &Doc,
    region: &Range<usize>,
    not_text: &[Range<usize>],
    text: &str,
) -> Vec<Range<usize>> {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
    doc.scan_view[region.clone()]
        .match_indices(text)
        .map(|(i, m)| region.start + i..region.start + i + m.len())
        .filter(|r| !not_text.iter().any(|t| t.start < r.end && r.start < t.end))
        .filter(|r| {
            !word(doc.scan_view[..r.start].chars().next_back())
                && !word(doc.scan_view[r.end..].chars().next())
        })
        .collect()
}

/// How often `text` is mentioned in `host` as [`add_refs`] finds mentions: what can become
/// a reference (once).
pub fn mention_count(model: &Model, path: &Path, host: RefHost, text: &str) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let h = host_text(&doc, &host, path)?;
    Ok(mention_hits(&doc, &h.region, &h.not_text, text).len())
}

/// `pos` (a line's end), moved before the line's `\r` in a CRLF file.
fn before_cr(text: &str, pos: usize) -> usize {
    if text[..pos].ends_with('\r') {
        pos - 1
    } else {
        pos
    }
}

/// Write `tags` (`<tyr-ref …/>` tags) into `host` of the file at `path`, as `place` says.
/// The file is parsed again before it is written, and the edit is refused if any item's
/// tags, fields or links, or another item's text, would change. Returns the offset of the
/// first tag written, in the new text.
///
/// `at` places a new list or table in a document (`RefHost::Document`): before or after
/// an item or a heading (after its section); `SectionTo::End` is the default, the
/// document's end, or the host's last list or table of the kind.
pub fn add_refs(
    model: &Model,
    path: &Path,
    host: RefHost,
    tags: &[String],
    place: RefPlace,
    at: &SectionTo,
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let placed = match at {
        SectionTo::End => None,
        _ if !matches!(host, RefHost::Document) => bail!(
            InvalidInput,
            "`before` and `after` place a list or table in a document; in an item it goes at the end of its text"
        ),
        _ if matches!(place, RefPlace::Mention(_)) => bail!(
            InvalidInput,
            "`before` and `after` place a new list or table; a mention becomes a reference where it stands"
        ),
        SectionTo::Item { id, after } => {
            let s = doc.item_span(doc.editable(id)?);
            Some(if *after { s.end } else { s.start })
        }
        SectionTo::Heading { text, side, line } => {
            let s = section_span(model, &doc, text, *line)?;
            Some(if *side == Side::Before {
                s.start
            } else {
                s.end
            })
        }
    };
    let nl = doc.nl;
    let HostText {
        region,
        host_index,
        not_text,
    } = host_text(&doc, &host, path)?;
    let in_text = |r: &Range<usize>| {
        region.start <= r.start
            && r.end <= region.end
            && !not_text.iter().any(|t| t.start < r.end && r.start < t.end)
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let at = match place {
        RefPlace::Mention(text) => {
            let [tag] = tags else {
                bail!(InvalidInput, "a mention becomes one reference");
            };
            let hits = mention_hits(&doc, &region, &not_text, text);
            match hits.as_slice() {
                [] => bail!(NotFound, "'{text}' is not mentioned in the text"),
                [r] => {
                    edits.push((r.clone(), tag.clone()));
                    r.start
                }
                many => bail!(
                    Ambiguous,
                    "'{text}' is mentioned {} times in the text; give a longer piece of it",
                    many.len()
                ),
            }
        }
        RefPlace::List | RefPlace::Table(_) => {
            let table = matches!(place, RefPlace::Table(_));
            let new_columns = match place {
                RefPlace::Table(c) => c,
                _ => None,
            };
            let line_of = |t: &str, prefix: &str, first: bool| -> String {
                crate::refs::child_line(t, prefix, nl, table, first)
            };
            let last = doc
                .parsed
                .raw_lists
                .iter()
                .enumerate()
                .filter(|_| new_columns.is_none() && placed.is_none())
                .rfind(|(_, l)| {
                    l.columns.is_some() == table
                        && l.item == host_index
                        && region.start <= l.open.start
                        && l.close.end <= region.end
                });
            match last {
                Some((li, l)) => {
                    // After the list's last child, else after its opening tag.
                    // (its end, and whether it is a query)
                    let last_child = doc
                        .parsed
                        .raw_refs
                        .iter()
                        .filter(|r| r.list == Some(li))
                        .map(|r| (r.span.end, false))
                        .chain(
                            doc.parsed
                                .raw_queries
                                .iter()
                                .filter(|q| q.list == li)
                                .map(|q| (q.span.end, true)),
                        )
                        .max();
                    let after = last_child.map(|(end, _)| end);
                    let mut prev_query = last_child.is_none_or(|(_, q)| q);
                    let end = after.unwrap_or(l.open.end);
                    let pos = before_cr(&doc.text, doc.line_end(end));
                    // The comment marker (or quote) of the line, up to its content.
                    // That of the container's opening tag: a child's line also holds its
                    // list marker, and a blockquote's `>` is content to `prefix_at`.
                    let prefix = doc.lines().continuation_prefix(l.open.start);
                    let mut add = String::new();
                    let mut first = None;
                    for t in tags {
                        let line = line_of(t, &prefix, prev_query);
                        prev_query = t.starts_with("<tyr-query");
                        first.get_or_insert(pos + add.len() + line.len() - t.len());
                        add.push_str(&line);
                    }
                    edits.push((pos..pos, add));
                    first.unwrap_or(pos)
                }
                None => {
                    // A new list after the host's last line of text (a code block's closing
                    // fence included: code is blank in the scan view); in a document, at its
                    // end.
                    // The host's lists and tables are not text: the new block goes after
                    // the last of them when it ends later than the text.
                    let blocks: Vec<Range<usize>> = doc
                        .parsed
                        .raw_lists
                        .iter()
                        .filter(|l| {
                            l.item == host_index
                                && region.start <= l.open.start
                                && l.close.end <= region.end
                        })
                        .map(|l| l.open.start..l.close.end)
                        .collect();
                    let mut pos = blocks.iter().map(|b| doc.line_end(b.end)).max();
                    // The end of the host's first line of text after its tag's line: its
                    // prefix (a comment's marker, a blockquote's `>`) starts the new
                    // block's lines. The last line's would carry Markdown indentation,
                    // such as a footnote's.
                    let mut first_line = None;
                    let mut fenced = false;
                    let mut ls = region.start;
                    while ls < region.end && host_index.is_some() {
                        let le = doc.line_end(ls).min(region.end);
                        let has_text = doc.scan_view[ls..le].char_indices().any(|(i, c)| {
                            let r = ls + i..ls + i + c.len_utf8();
                            !c.is_whitespace()
                                && in_text(&r)
                                && !blocks.iter().any(|b| b.start < r.end && r.start < b.end)
                        });
                        // The line without its comment marker (code is blank in the scan
                        // view, so the marker is read from the text).
                        let content = doc.text[ls..le]
                            .trim_start_matches(|c: char| c.is_whitespace() || "/#*;!".contains(c))
                            .trim_end();
                        let fence = (content.starts_with("```") || content.starts_with("~~~"))
                            && in_text(&(ls..le));
                        if fence {
                            fenced = !fenced;
                        }
                        if (has_text || fence || fenced) && pos.is_none_or(|p| p < le) {
                            pos = Some(le);
                        }
                        // Not the opening tag's line: what precedes the tag there may be
                        // code.
                        if has_text && first_line.is_none() && ls > region.start {
                            first_line = Some(le);
                        }
                        ls = le + 1;
                    }
                    let (pos, prefix) = match pos {
                        _ if host_index.is_none() => (doc.text.trim_end().len(), String::new()),
                        Some(p) => {
                            let p = before_cr(&doc.text, p);
                            let prefix = match (first_line, host_index) {
                                (Some(l), _) => doc.prefix_at(before_cr(&doc.text, l)),
                                // The text is on the tag's line only.
                                (None, Some(k)) => doc
                                    .lines()
                                    .continuation_prefix(doc.parsed.raw[k].open.start),
                                (None, None) => doc.prefix_at(p),
                            };
                            (p, prefix)
                        }
                        None => bail!(
                            InvalidInput,
                            "the item has no text to add a list after; write some first"
                        ),
                    };
                    let blank = prefix.trim_end();
                    let lead = format!("{nl}{blank}{nl}");
                    let columns = table.then(|| new_columns.unwrap_or("key, title"));
                    let block = crate::refs::new_block(tags, columns, &prefix, nl);
                    let first = block.first.map(|f| lead.len() + f);
                    let mut add = lead + &block.text;
                    if let Some(at) = placed {
                        // A block of its own at `at`, a blank line around it.
                        let block = add.trim_start_matches(['\r', '\n']);
                        let first = first.unwrap_or(0) - (add.len() - block.len());
                        let (lead, trail) = block_around(&doc.text, at, nl);
                        edits.push((at..at, format!("{lead}{block}{trail}")));
                        at + lead.len() + first
                    } else if host_index.is_none() {
                        add.push_str(nl);
                        edits.push((pos..doc.text.len(), add));
                        pos + first.unwrap_or(0)
                    } else {
                        edits.push((pos..pos, add.clone()));
                        pos + first.unwrap_or(0)
                    }
                }
            }
        }
    };
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let host_id = host_index.map(|k| doc.parsed.items[k].id.clone());
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            r.fields
                .iter()
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            r.links
                .iter()
                .map(|l| (l.link_type.clone(), l.target.clone()))
                .collect::<Vec<_>>(),
        )
    };
    // Problems, but not the self-closing tags written here: saving writes them paired.
    let problems = |d: &Doc| {
        d.parsed
            .diagnostics
            .iter()
            .filter(|d| d.code != crate::diagnostic::Code::SelfClosingTag)
            .count()
    };
    let same = check.parsed.items.len() == doc.parsed.items.len()
        && check.parsed.raw_refs.len() + check.parsed.raw_queries.len()
            == doc.parsed.raw_refs.len() + doc.parsed.raw_queries.len() + tags.len()
        && problems(&check) <= problems(&doc)
        && check
            .parsed
            .items
            .iter()
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (Some(&a.id) == host_id.as_ref() || a.data == b.data))
        && check
            .parsed
            .raw
            .iter()
            .zip(&doc.parsed.raw)
            .all(|(a, b)| tags_of(a) == tags_of(b));
    if !same {
        bail!(
            InvalidInput,
            "writing the reference there would change the file's items or tags; write it by hand where it belongs"
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(at)
}

/// What [`remove_refs`] takes out of its host.
pub enum RefRemove<'a> {
    /// The references to these items, each by id with its key if it has one: a mention
    /// keeps its text, a list's or table's entry goes, and a list or table left with no
    /// entry and no query goes whole. With a line: only those in the list or table on
    /// that line.
    Targets(&'a [(String, Option<String>)], Option<usize>),
    /// The list or table (with its queries and the rows tyr wrote) on this line (1-based):
    /// its opening tag's, or any line up to its closing tag's.
    Block(usize),
}

/// What [`remove_refs`] took out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    /// References removed, those in a list or table removed whole included.
    pub refs: usize,
    /// Lists and tables removed whole.
    pub blocks: usize,
    /// The line of the first thing removed.
    pub line: usize,
}

/// Remove references from `host` of the file at `path`, as `what` says, keeping every other
/// byte; the blank lines a removed line leaves are cut to one. The file is parsed again
/// before it is written, and the edit is refused if any item's tags, fields or links, or
/// another item's text, would change.
pub fn remove_refs(model: &Model, path: &Path, host: RefHost, what: RefRemove) -> Result<Removed> {
    let doc = Doc::load(model, path)?;
    let (region, host_index) = host_region(&doc, &host, path)?;
    let text = &doc.text;
    let inside = |r: &Range<usize>| region.start <= r.start && r.end <= region.end;
    let line_of = |off: usize| text[..off].matches('\n').count() + 1;
    // The whole lines `r` stands on, with the last one's line end.
    let lines_of = |r: Range<usize>| -> Range<usize> {
        let start = text[..r.start].rfind('\n').map_or(0, |p| p + 1);
        let end = doc.line_end(r.end.max(r.start));
        start..(end + 1).min(text.len())
    };
    // A line with nothing but its comment marker, quote or list marker.
    let markdown = doc.layout.markdown;
    let empty = |t: &str| {
        t.trim_matches(|c: char| {
            c.is_whitespace()
                || if markdown {
                    ">-*+".contains(c)
                } else {
                    "/#*;!-+>".contains(c)
                }
        })
        .is_empty()
    };
    let lists: Vec<(usize, &crate::parse::RawList)> = (doc.parsed.raw_lists.iter().enumerate())
        .filter(|(_, l)| {
            l.item == host_index && inside(&(l.open.start..l.close.end.max(l.open.end)))
        })
        .collect();
    let block_of = |l: &crate::parse::RawList| lines_of(l.open.start..l.close.end.max(l.open.end));
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut removed = Removed::default();
    let list_at = |line: usize| -> Result<&crate::parse::RawList> {
        match lists.iter().find(|(_, l)| {
            line_of(l.open.start) <= line && line <= line_of(l.close.end.max(l.open.end))
        }) {
            Some((_, l)) => Ok(l),
            None => bail!(
                NotFound,
                "{}",
                crate::hint!(
                    "no list or table at line {line} of {} (`tyr doc {} --outline` gives their lines)",
                    model.rel_path(path),
                    crate::api::name_word(&model.rel_path(path))
                )
            ),
        }
    };
    match what {
        RefRemove::Block(line) => {
            blocks.push(block_of(list_at(line)?));
        }
        RefRemove::Targets(targets, line) => {
            let within = match line {
                Some(n) => Some(block_of(list_at(n)?)),
                None => None,
            };
            let within = |r: &Range<usize>| {
                within
                    .as_ref()
                    .is_none_or(|b| b.start <= r.start && r.end <= b.end)
            };
            let names = |r: &crate::parse::RawRef| {
                let t = r.target.as_deref().unwrap_or_default();
                targets
                    .iter()
                    .any(|(id, key)| id == t || key.as_deref() == Some(t))
            };
            let mut per_list: std::collections::BTreeMap<usize, usize> = Default::default();
            for r in (doc.parsed.raw_refs.iter())
                .filter(|r| r.item == host_index && inside(&r.span) && within(&r.span) && names(r))
            {
                match r.list {
                    Some(li) => {
                        let whole = lines_of(r.span.clone());
                        let rest = format!(
                            "{}{}",
                            &text[whole.start..r.span.start],
                            &text[r.span.end..whole.end]
                        );
                        if empty(&rest) {
                            edits.push((whole, String::new()));
                        } else {
                            edits.push((r.span.clone(), String::new()));
                        }
                        *per_list.entry(li).or_default() += 1;
                    }
                    None => {
                        // A mention keeps the text it reads as, else the target's key.
                        let shown = r
                            .content
                            .as_ref()
                            .map(|c| crate::refs::as_read(&text[c.clone()]).trim().to_string())
                            .filter(|t| !t.is_empty())
                            .or_else(|| {
                                let t = r.target.as_deref().unwrap_or_default();
                                targets
                                    .iter()
                                    .find(|(id, _)| id == t)
                                    .and_then(|(_, k)| k.clone())
                            })
                            .unwrap_or_default();
                        edits.push((r.span.clone(), shown));
                    }
                }
                removed.refs += 1;
            }
            if removed.refs == 0 {
                match line {
                    Some(n) => bail!(
                        NotFound,
                        "the list or table on line {n} of {} names none of them",
                        model.rel_path(path)
                    ),
                    None => bail!(NotFound, "no reference there names it"),
                }
            }
            for (li, n) in per_list {
                let children = (doc.parsed.raw_refs.iter())
                    .filter(|r| r.list == Some(li))
                    .count()
                    + (doc.parsed.raw_queries.iter())
                        .filter(|q| q.list == li)
                        .count();
                if n == children {
                    blocks.push(block_of(&doc.parsed.raw_lists[li]));
                }
            }
        }
    }
    // A whole block replaces the edits inside it; it takes the blank line after it along
    // when one stands before it too.
    for b in &blocks {
        edits.retain(|(r, _)| !(b.start <= r.start && r.end <= b.end));
        removed.refs += (doc.parsed.raw_refs.iter())
            .filter(|r| b.start <= r.span.start && r.span.end <= b.end)
            .count();
    }
    if let RefRemove::Targets(..) = what {
        // The ones counted above, inside the blocks, were counted twice.
        removed.refs = edits.len()
            + blocks
                .iter()
                .map(|b| {
                    (doc.parsed.raw_refs.iter())
                        .filter(|r| b.start <= r.span.start && r.span.end <= b.end)
                        .count()
                })
                .sum::<usize>();
    }
    removed.blocks = blocks.len();
    for b in blocks {
        edits.push((b, String::new()));
    }
    // Whole lines removed after a blank line take it along when a blank line, the host's
    // end, or an item's links, fields or closing tag follow, so that no blank lines pile
    // up where they were; a blank line before the next entry stays.
    let edits: Vec<(Range<usize>, String)> = edits
        .into_iter()
        .map(|(r, with)| {
            let whole_lines = with.is_empty()
                && (r.start == 0 || text[..r.start].ends_with('\n'))
                && (r.end == text.len() || text[..r.end].ends_with('\n'));
            if !whole_lines || r.start == 0 {
                return (r, with);
            }
            let prev = text[..r.start - 1].rfind('\n').map_or(0, |p| p + 1);
            let next = &text[r.end..];
            let next = &next[..next.find('\n').unwrap_or(next.len())];
            let tag = next.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '<');
            let next_free = r.end >= region.end
                || empty(next)
                || ["</tyr-", "<tyr-link", "<tyr-field"]
                    .iter()
                    .any(|t| tag.starts_with(t));
            if prev >= region.start && empty(&text[prev..r.start]) && next_free {
                (prev..r.end, with)
            } else {
                (r, with)
            }
        })
        .collect();
    removed.line = edits
        .iter()
        .map(|(r, _)| line_of(r.start))
        .min()
        .unwrap_or(0);
    let out = apply_edits(text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let host_id = host_index.map(|k| doc.parsed.items[k].id.clone());
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            (r.fields.iter())
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            (r.links.iter())
                .map(|l| (l.link_type.clone(), l.target.clone()))
                .collect::<Vec<_>>(),
        )
    };
    let problems = |d: &Doc| d.parsed.diagnostics.len();
    let same = check.parsed.items.len() == doc.parsed.items.len()
        && check.parsed.raw_refs.len() + removed.refs == doc.parsed.raw_refs.len()
        && problems(&check) <= problems(&doc)
        && (check.parsed.items.iter())
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (Some(&a.id) == host_id.as_ref() || a.data == b.data))
        && (check.parsed.raw.iter())
            .zip(&doc.parsed.raw)
            .all(|(a, b)| tags_of(a) == tags_of(b));
    if !same {
        bail!(
            InvalidInput,
            "removing the reference there would change the file's items or tags; remove it by hand"
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(removed)
}
