//! Links added to an item and removed from it, and where a new tag goes among those it has.

use super::*;

// ---------------------------------------------------------------------------------------------
// Links

pub fn add_link(
    model: &Model,
    path: &Path,
    from_id: &str,
    link_type: &str,
    target: &str,
) -> Result<()> {
    add_link_to(
        model,
        path,
        from_id,
        &NewLink {
            link_type: link_type.to_string(),
            target: target.to_string(),
            project: None,
            reviewed: None,
            text: None,
            unknown: Vec::new(),
        },
    )
}

/// Add a link to an item: its `project` is the id of the target's project when it is
/// another one, `reviewed` the target's fingerprint, `text` what goes between the tags.
pub fn add_link_to(model: &Model, path: &Path, from_id: &str, link: &NewLink) -> Result<()> {
    change_item(model, path, from_id, Change::Link(link.clone()))?;
    Ok(())
}

/// The edit of [`add_link_to`].
pub(super) fn link_edit(doc: &Doc, it: &RawItem, link: &NewLink) -> Result<ItemEdit> {
    let id = || crate::scan::short_id(it.attr("id").unwrap_or_default()).to_string();
    let Some(close) = it.close.clone() else {
        bail!(NotAllowed, "item {} is not terminated", id());
    };
    if close.start == close.end {
        bail!(
            NotAllowed,
            "item {} is self-closing (<tyr-item .../>); give it a body and </tyr-item> first",
            id()
        );
    }
    if let Some(text) = &link.text {
        doc.stays_in_comment(close.start, "the link's text", text)?;
    }
    let tag = link.tag();
    // In a Markdown tag block, into the close tag's block; elsewhere after the last link.
    let fenced = doc.layout.markdown && doc.block_at(close.start).is_some();
    let place = match it.links.iter().max_by_key(|l| l.span.end) {
        Some(l) if !fenced => Place::After(l.span.clone()),
        _ => Place::Close,
    };
    let (at, text) = insert_node(doc, it, &tag, place);
    Ok(ItemEdit {
        range: at..at,
        text,
        tag: false,
        count: 1,
    })
}

/// Where a new node goes among an item's nodes.
pub(super) enum Place {
    /// On the line after this node, when it ends its line.
    After(Range<usize>),
    /// On the line before this node, when it starts its line.
    Before(Range<usize>),
    /// Above the item's close tag.
    Close,
}

/// Where node `tag` (a `<tyr-link>` or `<tyr-field>`) added to item `it` at `place` goes
/// in the file's text, and the text to insert there: written in the item's own style, so that an edit never mixes styles in an
/// item. A place that does not fit the layout falls back to above the close tag.
pub(super) fn insert_node(
    doc: &Doc,
    it: &crate::parse::RawItem,
    tag: &str,
    place: Place,
) -> (usize, String) {
    let close = it.close.clone().expect("checked by the caller");
    let nl = doc.nl;
    let visible = doc.layout.markdown && doc.text[..close.start].ends_with('`');
    let shown = if visible {
        code_span(tag)
    } else {
        tag.to_string()
    };
    match place {
        Place::After(span) => {
            let le = doc.line_end(span.end);
            if doc.data_view[span.end..le].trim().is_empty() && doc.goes_on_below(span.end - 1) {
                let (ls, first) = doc.line_info(span.start);
                let prefix = doc.prefix(ls, first);
                // Visible tags are separated by a blank line.
                let blank = if visible {
                    format!("{nl}{}", prefix.trim_end())
                } else {
                    String::new()
                };
                // Before the whole line ending.
                let at = le - usize::from(doc.text[..le].ends_with('\r'));
                return (at, format!("{blank}{nl}{prefix}{shown}"));
            }
        }
        Place::Before(span) => {
            let (ls, first) = doc.line_info(span.start);
            if first == span.start && doc.goes_on_at(first) {
                let prefix = doc.prefix(ls, first);
                let blank = if visible {
                    format!("{}{nl}", prefix.trim_end())
                } else {
                    String::new()
                };
                return (ls, format!("{prefix}{shown}{nl}{blank}"));
            }
        }
        Place::Close => {}
    }
    if doc.layout.markdown && doc.block_at(close.start).is_some() {
        // In the close tag's tag block, on the line before it.
        let (ls, first) = doc.line_info(close.start);
        let indent = doc.prefix(ls, first);
        return (close.start, format!("{tag}{nl}{indent}"));
    }
    let (ls, first) = doc.line_info(close.start);
    if first == close.start && doc.goes_on_at(first) {
        // Above the close tag. Code-span tags go before any blank lines that precede it,
        // so the blank line that sets `</tyr-item>` apart is kept; plain Markdown tags join
        // the close tag, as new items write them.
        let prefix = doc.prefix(ls, first);
        let mut at = ls;
        let plain_markdown = doc.layout.markdown && !visible;
        while at > it.open.end && !plain_markdown {
            let pls = doc.text[..at - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
            if pls < it.open.end || !doc.data_view[pls..at].trim().is_empty() {
                break;
            }
            at = pls;
        }
        let mut insert = String::new();
        // Plain tags follow each other without blank lines; anything else is set apart.
        if doc.layout.markdown && at > 0 {
            let pls = doc.text[..at - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let prev = doc.text[pls..at].trim();
            let after_plain_tag = prev.starts_with("<tyr-") || prev.starts_with("</tyr-");
            if !prev.is_empty() && (visible || !after_plain_tag) {
                insert.push_str(nl);
            }
        }
        insert.push_str(&prefix);
        insert.push_str(&shown);
        insert.push_str(nl);
        if at == ls && visible {
            // No blank line before `</tyr-item>` yet: add one.
            insert.push_str(nl);
        }
        (at, insert)
    } else {
        // Text, code or the comment's opener before the close tag on its line: break the line.
        let of = match doc.goes_on_at(close.start) {
            true => it.open.start,
            false => close.start,
        };
        let prefix = doc.prefix_at(of);
        (close.start, format!("{nl}{prefix}{shown}{nl}{prefix}"))
    }
}

/// Remove links of `link_type` (or any type, if `None`) from `from_id` to `target`.
/// Returns the link types removed.
pub fn remove_link(
    model: &Model,
    path: &Path,
    from_id: &str,
    link_type: Option<&str>,
    target: &str,
) -> Result<Vec<String>> {
    let doc = Doc::load(model, path)?;
    let removed: Vec<String> = (links_to(doc.editable(from_id)?, link_type, target, None)
        .into_iter())
    .map(|(_, t)| t)
    .collect();
    if !removed.is_empty() {
        let change = Change::Unlink {
            link_type: link_type.map(str::to_string),
            target: target.to_string(),
            project: None,
        };
        change_item(model, path, from_id, change)?;
    }
    Ok(removed)
}

/// The links of `it` to `target`, of `link_type` and with the attribute `project` (or
/// without one) when given: their spans and types, in file order.
pub(super) fn links_to(
    it: &RawItem,
    link_type: Option<&str>,
    target: &str,
    project: Option<Option<&str>>,
) -> Vec<(Range<usize>, String)> {
    let target = canonical_id(target);
    let mut spans: Vec<(Range<usize>, String)> = it
        .links
        .iter()
        .filter(|l| {
            l.target.as_deref().map(canonical_id).as_deref() == Some(target.as_str())
                && link_type.is_none_or(|t| l.link_type.as_deref() == Some(t))
                && project.is_none_or(|p| {
                    // As the scan reads it.
                    let written = l.project.as_deref().map(str::trim);
                    written.filter(|w| !w.is_empty()) == p
                })
        })
        .map(|l| (l.span.clone(), l.link_type.clone().unwrap_or_default()))
        .collect();
    spans.sort_by_key(|(r, _)| r.start);
    spans
}

/// The edit of [`remove_link`]; `None` when the item has no such link.
pub(super) fn unlink_edit(
    doc: &Doc,
    it: &RawItem,
    link_type: Option<&str>,
    target: &str,
    project: Option<Option<&str>>,
) -> Option<ItemEdit> {
    let spans = links_to(it, link_type, target, project);
    if spans.is_empty() {
        return None;
    }
    // The item's lines, from its opening tag's to its closing tag's: its links and the
    // blank lines around them stand in them.
    let from = doc.text[..it.open.start].rfind('\n').map_or(0, |p| p + 1);
    let to = match &it.close {
        Some(c) => doc.line_end(c.end),
        None => doc.text.len(),
    };
    // What to remove: a tag block left with nothing but removed tags goes whole, fences
    // included; other links go one by one.
    let mut units: Vec<Range<usize>> = Vec::new();
    let mut done: Vec<bool> = vec![false; spans.len()];
    for b in &doc.tag_blocks {
        let inside: Vec<usize> = (0..spans.len())
            .filter(|&k| b.contains(&spans[k].0.start))
            .collect();
        if inside.is_empty() {
            continue;
        }
        let mut rest = doc.text[b.clone()].to_string();
        for &k in &inside {
            let r = &spans[k].0;
            rest.replace_range(r.start - b.start..r.end - b.start, &" ".repeat(r.len()));
        }
        if rest.trim().is_empty() {
            let (open, close) = doc.fence_lines(b);
            units.push(open.start..close.end);
            inside.iter().for_each(|&k| done[k] = true);
        }
    }
    let mut singles: Vec<Range<usize>> = (0..spans.len())
        .filter(|&k| !done[k])
        .map(|k| spans[k].0.clone())
        .collect();
    // From the end of the file, so earlier offsets stay valid.
    let mut all: Vec<(Range<usize>, bool)> = units.into_iter().map(|r| (r, true)).collect();
    all.extend(singles.drain(..).map(|r| (r, false)));
    all.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));

    let mut out = doc.text[from..to].to_string();
    for (span, whole_block) in all {
        let here = span.start - from..span.end - from;
        if whole_block {
            out.replace_range(here.clone(), "");
            collapse_blank_lines(&mut out, here.start);
            continue;
        }
        let (ls, first) = doc.line_info(span.start);
        let le = doc.line_end(span.end);
        let after_blank = doc.data_view[span.end..le].trim().is_empty();
        if first == span.start && after_blank && doc.whole_lines(&span) {
            // The node is alone on its line(s): remove the whole lines.
            let end = if le < doc.text.len() { le + 1 } else { le };
            out.replace_range(ls - from..end - from, "");
            // In Markdown, do not leave two blank lines where the link was between blank
            // lines.
            if doc.layout.markdown {
                collapse_blank_lines(&mut out, ls - from);
            }
        } else {
            out.replace_range(here, "");
        }
    }
    Some(ItemEdit {
        range: from..to,
        text: out,
        tag: false,
        count: spans.len(),
    })
}

/// Whether `l` is written as `link`: its type, target and project.
pub(super) fn is_link(l: &RawLink, link: &NewLink) -> bool {
    let written = l.project.as_deref().map(str::trim);
    l.link_type.as_deref() == Some(link.link_type.as_str())
        && l.target.as_deref().map(canonical_id) == Some(canonical_id(&link.target))
        && written.filter(|w| !w.is_empty()) == link.project.as_deref()
}

/// The edit that puts link `to` in the place of the first link of `it` written as `old`, its
/// type, target and project: one tag for another, self-closing or paired as that was, and
/// never with a fingerprint: nobody compared the item with the new target. `None` when the
/// item has no such link; refused when it has got the new one since it was read.
pub(super) fn retarget_edit(
    doc: &Doc,
    it: &RawItem,
    (link_type, target, project): (&str, &str, Option<&str>),
    to: &NewLink,
) -> Result<Option<ItemEdit>> {
    let at = links_to(it, Some(link_type), target, Some(project));
    let Some((span, _)) = at.into_iter().next() else {
        return Ok(None);
    };
    if it.links.iter().any(|l| is_link(l, to)) {
        bail!(
            Conflict,
            "its file changed since it was read, and the item has this link now; try again"
        );
    }
    let paired = (it.links.iter()).any(|l| l.span == span && l.content.is_some());
    let text = to.text.clone().or(paired.then(String::new));
    if let Some(text) = &text {
        doc.stays_in_comment(span.start, "the link's text", text)?;
    }
    let new = NewLink {
        reviewed: None,
        text,
        ..to.clone()
    };
    Ok(Some(ItemEdit {
        range: span,
        text: new.tag(),
        tag: false,
        count: 1,
    }))
}

/// When the lines before and at `ls` (a line start) are both blank, remove the one at `ls`.
fn collapse_blank_lines(out: &mut String, ls: usize) {
    if ls > 0
        && ls < out.len()
        && Doc::blank_line(out, out[..ls - 1].rfind('\n').map(|p| p + 1).unwrap_or(0))
        && Doc::blank_line(out, ls)
    {
        let next = out[ls..]
            .find('\n')
            .map(|p| ls + p + 1)
            .unwrap_or(out.len());
        out.replace_range(ls..next, "");
    }
}
