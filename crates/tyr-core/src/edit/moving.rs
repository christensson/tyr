use super::*;

/// Remove the item `id` from `path`: its tags, its text, and the blank line after it.
/// Remove an item from its Markdown file; a file left with nothing but blank lines is
/// removed too, and the result says so.
pub fn delete_item(model: &Model, path: &Path, id: &str) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    if raw.close.is_none() {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    }
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items in source files are deleted by editing the comment; delete removes Markdown items"
        );
    }
    let mut span = doc.item_span(raw);
    // One blank line goes with it, so that no gap is left.
    if doc.text[span.end..].starts_with(doc.nl) {
        span.end += doc.nl.len();
    } else if span.start > 0 && doc.text[..span.start].ends_with(&format!("{0}{0}", doc.nl)) {
        span.start -= doc.nl.len();
    }
    let mut out = doc.text.clone();
    out.replace_range(span, "");
    let check = Doc::from_text(model, path, out.clone())?;
    if check.parsed.items.len() + 1 != doc.parsed.items.len()
        || check
            .parsed
            .items
            .iter()
            .any(|it| it.id == canonical_id(id))
    {
        bail!(
            Internal,
            "deleting {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    if out.trim().is_empty() {
        remove_file(path)?;
        return Ok(true);
    }
    doc.save_checked(&out, model, check)?;
    Ok(false)
}

/// Where [`move_item`] puts an item: next to the item with this id, or at the file's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    Before(String),
    After(String),
    End,
}

/// What [`move_item`] removes of an item from its file: in Markdown its span with one
/// blank line, so that no gap is left; in a source file the lines from its opening to its
/// closing tag, refused when they hold more than the item and its comment markers, or end
/// a comment they do not open (or the reverse).
fn removal_span(model: &Model, doc: &Doc, raw: &RawItem) -> Result<Range<usize>> {
    let close = raw.close.clone().expect("terminated");
    if doc.layout.markdown {
        let mut span = doc.item_span(raw);
        if doc.text[span.end..].starts_with(doc.nl) {
            span.end += doc.nl.len();
        } else if span.start > 0 && doc.text[..span.start].ends_with(&format!("{0}{0}", doc.nl)) {
            span.start -= doc.nl.len();
        }
        return Ok(span);
    }
    let start = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
    let le = doc.line_end(close.end);
    let (before, after) = (&doc.text[start..raw.open.start], &doc.text[close.end..le]);
    let marker = |t: &str| t.trim().chars().all(|c| "/*#;!-".contains(c));
    let opens = before.contains("/*");
    let closes = after.contains("*/");
    if !marker(before) || !(after.trim().is_empty() || after.trim() == "*/") || opens != closes {
        bail!(
            NotAllowed,
            "item {} shares its comment or lines with other text in {}; move that text out of the comment first, or edit the file",
            crate::scan::short_id(raw.attr("id").unwrap_or_default()),
            model.rel_path(&doc.path)
        );
    }
    Ok(start..(le + 1).min(doc.text.len()))
}

/// `block` (whole lines) with `nl` line endings.
fn with_line_endings(block: &str, nl: &str) -> String {
    let lf = block.replace("\r\n", "\n");
    if nl == "\n" { lf } else { lf.replace('\n', nl) }
}

/// `text` with `block` (whole lines, ending with a line break) put where `place` says in
/// the Markdown document `doc` holds, a blank line between it and its neighbours.
fn insert_block(doc: &Doc, block: &str, place: &MoveTo) -> Result<String> {
    let nl = doc.nl;
    let block = with_line_endings(block, nl);
    let mut out = doc.text.clone();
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
        }
        MoveTo::Before(id) => {
            let at = doc.item_span(doc.item(id)?).start;
            out.insert_str(at, &format!("{block}{nl}"));
        }
        MoveTo::After(id) => {
            let at = doc.item_span(doc.item(id)?).end;
            let lead = if doc.text[..at].ends_with('\n') {
                nl.to_string()
            } else {
                format!("{nl}{nl}")
            };
            out.insert_str(at, &format!("{lead}{block}"));
        }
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

/// Move item `id` from the file at `from` to `to` (the same file, another, or a new one),
/// next to an item there or at its end. Between Markdown files the item's bytes move as
/// they are; into or out of a source file it is written again in the destination's
/// style from what the item holds. Before a write each file is parsed again and the move
/// refused if anything but the item would change; the caller compares the item itself.
pub fn move_item(model: &Model, from: &Path, id: &str, to: &Path, place: &MoveTo) -> Result<()> {
    let src = Doc::load(model, from)?;
    let raw = src.item(id)?.clone();
    let short = crate::scan::short_id(id);
    if raw.close.is_none() || raw.close.as_ref().is_some_and(|c| c.start == c.end) {
        bail!(
            InvalidInput,
            "item {short} is not terminated (or self-closing); fix it first"
        );
    }
    let to_ft = model.file_type_for(to).ok_or_else(|| {
        err!(
            NotAllowed,
            "{} is not a file type the model knows",
            model.rel_path(to)
        )
    })?;
    let to_markdown = to_ft.layout().markdown;
    let span = removal_span(model, &src, &raw)?;
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if rest.trim().is_empty() && from != to {
        rest.clear();
    }
    let others = |d: &Doc| -> Vec<(Option<String>, String, usize, usize)> {
        (d.parsed.items.iter())
            .filter(|it| it.raw_id.as_deref().map(canonical_id) != Some(canonical_id(id)))
            .map(|it| {
                (
                    it.raw_id.clone(),
                    it.data.clone(),
                    it.raw_fields.len(),
                    it.links.len(),
                )
            })
            .collect()
    };
    // The source without the item: nothing else changes.
    let left = Doc::from_text(model, from, rest.clone())?;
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
            let text = if to.exists() {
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
        let out = insert_block(&dest, &block, place)?;
        let check = Doc::from_text(model, to, out.clone())?;
        let moved_ok = check.item(id).is_ok()
            && check.parsed.items.len() == dest.parsed.items.len() + 1
            && others(&check) == base.unwrap_or_else(|| others(&dest))
            && parse_problems(&check) <= parse_problems(&dest);
        if !moved_ok {
            bail!(
                Internal,
                "moving {short} into {} would change it unexpectedly",
                model.rel_path(to)
            );
        }
        if from != to {
            write_source(&src, &rest, model, left)?;
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            write_checked(model, to, &out, check)?;
        } else {
            src.save_checked(&out, model, check)?;
        }
        return Ok(());
    }
    // Written again in the destination's style.
    let item = as_new_item(&raw);
    let placement = match place {
        MoveTo::End => Placement::Append(to.to_path_buf()),
        MoveTo::After(a) => Placement::After {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Before(a) if to_markdown => Placement::Before {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Before(_) => bail!(
            InvalidInput,
            "into a source file, an item goes after another (`after`) or at the end (`to` alone)"
        ),
    };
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
    Heading { text: String, after: bool },
    /// At the end of the file.
    End,
}

/// An ATX heading line's level and text (`## Brakes` → 2, "Brakes").
fn heading_of(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let level = t.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&level) || line.len() - t.len() > 3 {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some((level, rest.trim().trim_end_matches('#').trim_end()))
}

/// The section of `heading` in a Markdown document: from its line to the next heading of
/// the same or a higher level outside items and code, or to the start of an item whose
/// title is such a heading. `heading` is the heading's text, or its whole line with `#`s;
/// it must name one heading outside items.
pub(super) fn section_span(model: &Model, doc: &Doc, heading: &str) -> Result<Range<usize>> {
    let items: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    let in_item = |p: usize| items.iter().find(|r| r.contains(&p)).cloned();
    let want = heading.trim();
    let mut lines = Vec::new();
    let mut ls = 0;
    let mut fence = false;
    // Front matter (`---` on the first line up to the next `---`) holds no heading.
    let mut front = doc.text.trim_start_matches('\u{feff}').starts_with("---");
    // The paragraph so far (its start and text), which a setext underline (`===`, `---`)
    // makes a heading.
    let mut para: Option<(usize, String)> = None;
    while ls < doc.text.len() {
        let le = doc.line_end(ls);
        let line = doc.text[ls..le].trim_end_matches('\r');
        let line = if ls == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let t = line.trim_start();
        let indent = line.len() - t.len();
        let outside = in_item(ls).is_none();
        let u = t.trim_end();
        if front {
            if ls > 0 && u == "---" {
                front = false;
            }
        } else if outside && (t.starts_with("```") || t.starts_with("~~~")) {
            fence = !fence;
            para = None;
        } else if fence {
        } else if let Some((level, text)) = heading_of(line) {
            lines.push((ls, level, text.to_string(), line.trim().to_string()));
            para = None;
        } else if !outside || u.is_empty() || indent > 3 {
            para = None;
        } else if let Some((ps, text)) = para
            .take()
            .filter(|_| u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-'))
        {
            let level = if u.starts_with('=') { 1 } else { 2 };
            lines.push((ps, level, text.clone(), format!("{text}\n{u}")));
        } else if let Some((_, text)) = &mut para {
            text.push(' ');
            text.push_str(u);
        } else if !(u.starts_with(['-', '*', '+', '>', '|', '<'])
            || u.trim_start_matches(|c: char| c.is_ascii_digit()).len() < u.len()
                && u.trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(['.', ')']))
        {
            para = Some((ls, u.to_string()));
        }
        ls = le + 1;
    }
    let found: Vec<&(usize, usize, String, String)> = (lines.iter())
        .filter(|(at, _, text, whole)| in_item(*at).is_none() && (text == want || whole == want))
        .collect();
    let &&(start, level, _, _) = match found.as_slice() {
        [one] => one,
        [] => bail!(
            NotFound,
            "no heading '{want}' outside items in {} (`tyr doc {} --outline` lists them)",
            model.rel_path(&doc.path),
            model.rel_path(&doc.path)
        ),
        many => bail!(
            Ambiguous,
            "{} headings read '{want}' in {}; give the whole line, with its #s",
            many.len(),
            model.rel_path(&doc.path)
        ),
    };
    let end = (lines.iter())
        .filter(|(at, l, _, _)| *at > start && *l <= level)
        .map(|(at, _, _, _)| match in_item(*at) {
            Some(item) => item.start,
            None => *at,
        })
        .find(|&e| e > start)
        .unwrap_or(doc.text.len());
    Ok(start..end)
}

/// Move the section of `heading` (its heading, prose and items) from the Markdown file at
/// `from` to `to` (the same file or another, created if missing), as `place` says. Its bytes
/// move as they are; each file is parsed again and the move refused if an item would be
/// lost, split or changed.
pub fn move_section(
    model: &Model,
    from: &Path,
    heading: &str,
    to: &Path,
    place: &SectionTo,
) -> Result<()> {
    let src = Doc::load(model, from)?;
    if !src.layout.markdown {
        bail!(
            NotAllowed,
            "sections are moved in Markdown documents; {} is not one",
            model.rel_path(from)
        );
    }
    let span = section_span(model, &src, heading)?;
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
    // Not next to what the section holds.
    if from == to {
        let inside = match place {
            SectionTo::Item { id, .. } => src
                .item(id)
                .is_ok_and(|r| span.contains(&src.item_span(r).start)),
            SectionTo::Heading { text, .. } => {
                section_span(model, &src, text).is_ok_and(|s| span.contains(&s.start))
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
        let text = if to.exists() {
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
        SectionTo::Item { id, after: false } => Some(dest.item_span(dest.item(id)?).start),
        SectionTo::Item { id, after: true } => Some(dest.item_span(dest.item(id)?).end),
        SectionTo::Heading { text, after } => {
            let s = section_span(model, &dest, text)?;
            Some(if *after { s.end } else { s.start })
        }
    };
    let mut out = dest.text.clone();
    match at {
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
        }
    }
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
        write_source(&src, &rest, model, Some(left))?;
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        write_checked(model, to, &out, check)?;
    } else {
        src.save_checked(&out, model, check)?;
    }
    Ok(())
}

/// Write what is left of a source file after an item left it; an emptied file is removed.
fn write_source(src: &Doc, rest: &str, model: &Model, left: Option<Doc>) -> Result<()> {
    if rest.trim().is_empty() {
        remove_file(&src.path)?;
        return Ok(());
    }
    match left {
        Some(left) => src.save_checked(rest, model, left),
        None => src.save(rest),
    }
}
