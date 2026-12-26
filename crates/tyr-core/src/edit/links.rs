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
        },
    )
}

/// Add a link to an item: its `project` is the id of the target's project when it is
/// another one, `reviewed` the target's fingerprint, `text` what goes between the tags.
pub fn add_link_to(model: &Model, path: &Path, from_id: &str, link: &NewLink) -> Result<()> {
    let (link_type, target) = (link.link_type.as_str(), link.target.as_str());
    let doc = Doc::load(model, path)?;
    let it = doc.editable(from_id)?;
    let Some(close) = it.close.clone() else {
        bail!(
            NotAllowed,
            "item {} is not terminated",
            crate::scan::short_id(from_id)
        );
    };
    if close.start == close.end {
        bail!(
            NotAllowed,
            "item {} is self-closing (<tyr-item .../>); give it a body and </tyr-item> first",
            crate::scan::short_id(from_id)
        );
    }
    let tag = link_tag_to(
        link_type,
        target,
        link.project.as_deref(),
        link.reviewed.as_deref(),
        link.text.as_deref(),
    );
    // In a Markdown tag block, into the close tag's block; elsewhere after the last link.
    let fenced = doc.layout.markdown && doc.block_at(close.start).is_some();
    let place = match it.links.iter().max_by_key(|l| l.span.end) {
        Some(l) if !fenced => Place::After(l.span.clone()),
        _ => Place::Close,
    };
    let out = insert_node(&doc, it, &tag, place);
    finish_link(model, path, &doc, out, from_id, link_type, target)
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

/// The file's text with node `tag` (a `<tyr-link>` or `<tyr-field>`) added to item `it`
/// at `place`, written in the item's own style, so that an edit never mixes styles in an
/// item. A place that does not fit the layout falls back to above the close tag.
pub(super) fn insert_node(
    doc: &Doc,
    it: &crate::parse::RawItem,
    tag: &str,
    place: Place,
) -> String {
    let close = it.close.clone().expect("checked by the caller");
    let nl = doc.nl;
    let mut out = doc.text.clone();
    let visible = doc.layout.markdown && doc.text[..close.start].ends_with('`');
    let shown = if visible {
        code_span(tag)
    } else {
        tag.to_string()
    };
    match place {
        Place::After(span) => {
            let le = doc.line_end(span.end);
            if doc.scan_view[span.end..le].trim().is_empty() {
                let (ls, first) = doc.line_info(span.start);
                let prefix = doc.prefix(ls, first);
                // Visible tags are separated by a blank line.
                let blank = if visible {
                    format!("{nl}{}", prefix.trim_end())
                } else {
                    String::new()
                };
                out.insert_str(le, &format!("{blank}{nl}{prefix}{shown}"));
                return out;
            }
        }
        Place::Before(span) => {
            let (ls, first) = doc.line_info(span.start);
            if first == span.start {
                let prefix = doc.prefix(ls, first);
                let blank = if visible {
                    format!("{}{nl}", prefix.trim_end())
                } else {
                    String::new()
                };
                out.insert_str(ls, &format!("{prefix}{shown}{nl}{blank}"));
                return out;
            }
        }
        Place::Close => {}
    }
    if doc.layout.markdown && doc.block_at(close.start).is_some() {
        // In the close tag's tag block, on the line before it.
        let (ls, first) = doc.line_info(close.start);
        let indent = doc.prefix(ls, first);
        out.insert_str(close.start, &format!("{tag}{nl}{indent}"));
        return out;
    }
    let (ls, first) = doc.line_info(close.start);
    if first == close.start {
        // Above the close tag. Code-span tags go before any blank lines that precede it,
        // so the blank line that sets `</tyr-item>` apart is kept; plain Markdown tags join
        // the close tag, as new items write them.
        let prefix = doc.prefix(ls, first);
        let mut at = ls;
        let plain_markdown = doc.layout.markdown && !visible;
        while at > it.open.end && !plain_markdown {
            let pls = doc.text[..at - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
            if pls < it.open.end || !doc.scan_view[pls..at].trim().is_empty() {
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
        out.insert_str(at, &insert);
    } else {
        // Text before the close tag on the same line: break the line.
        let prefix = doc.prefix_at(it.open.start);
        out.insert_str(close.start, &format!("{nl}{prefix}{shown}{nl}{prefix}"));
    }
    out
}

/// Check that the new link parses back, then write.
fn finish_link(
    model: &Model,
    path: &Path,
    doc: &Doc,
    out: String,
    from_id: &str,
    link_type: &str,
    target: &str,
) -> Result<()> {
    let check = Doc::from_text(model, path, out.clone())?;
    let new = check.item(from_id)?;
    if !new.links.iter().any(|l| {
        l.link_type.as_deref() == Some(link_type)
            && l.target.as_deref().map(canonical_id) == Some(canonical_id(target))
    }) {
        bail!(Internal, "internal error: the new link did not parse back");
    }
    if !others_kept(doc, &check, from_id) {
        bail!(
            Internal,
            "adding a link to {} would change {} unexpectedly",
            crate::scan::short_id(from_id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)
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
    let it = doc.editable(from_id)?;
    let target = canonical_id(target);
    let mut spans: Vec<(Range<usize>, String)> = it
        .links
        .iter()
        .filter(|l| {
            l.target.as_deref().map(canonical_id).as_deref() == Some(target.as_str())
                && link_type.is_none_or(|t| l.link_type.as_deref() == Some(t))
        })
        .map(|l| (l.span.clone(), l.link_type.clone().unwrap_or_default()))
        .collect();
    if spans.is_empty() {
        return Ok(Vec::new());
    }
    spans.sort_by_key(|(r, _)| r.start);
    let removed: Vec<String> = spans.iter().map(|(_, t)| t.clone()).collect();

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

    let mut out = doc.text.clone();
    for (span, whole_block) in all {
        if whole_block {
            out.replace_range(span.clone(), "");
            collapse_blank_lines(&mut out, span.start);
            continue;
        }
        let (ls, first) = doc.line_info(span.start);
        let le = doc.line_end(span.end);
        let after_blank = doc.scan_view[span.end..le].trim().is_empty();
        if first == span.start && after_blank {
            // The node is alone on its line(s): remove the whole lines.
            let end = if le < out.len() { le + 1 } else { le };
            out.replace_range(ls..end, "");
            // In Markdown, do not leave two blank lines where the link was between blank
            // lines.
            if doc.layout.markdown {
                collapse_blank_lines(&mut out, ls);
            }
        } else {
            out.replace_range(span.clone(), "");
        }
    }
    // The item keeps all but the links removed, and the file its other items.
    let check = Doc::from_text(model, path, out.clone())?;
    let kept = |d: &Doc| d.item(from_id).map(|it| it.links.len()).ok();
    if kept(&check) != kept(&doc).map(|n| n - removed.len()) || !others_kept(&doc, &check, from_id)
    {
        bail!(
            Internal,
            "removing a link from {} would change {} unexpectedly",
            crate::scan::short_id(from_id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(removed)
}

/// When the lines before and at `ls` (a line start) are both blank, remove the one at `ls`.
pub(super) fn collapse_blank_lines(out: &mut String, ls: usize) {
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
