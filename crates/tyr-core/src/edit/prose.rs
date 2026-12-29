//! Changes of the text of a document outside its items: headings and paragraphs.

use super::*;

/// Where prose goes in a document: [`edit_prose`].
#[derive(Debug, Clone)]
pub enum ProseEdit {
    /// Replace text outside every item; it must occur once there, or else the first place
    /// it stands on or after `line` (1-based) is replaced.
    Replace {
        old: String,
        new: String,
        line: Option<usize>,
    },
    /// Insert a paragraph (or heading) before the item with this id.
    Before { id: String, text: String },
    /// Insert a paragraph after the item with this id.
    After { id: String, text: String },
    /// Add a paragraph at the end of the file, which is created if missing.
    Append { text: String },
    /// Insert a paragraph (or heading) before a heading (its text, or its line with `#`s),
    /// after its whole chapter, or under it: last in its own text, before its first
    /// subchapter, a heading as its last subchapter.
    AtHeading {
        heading: String,
        side: Side,
        /// Of several that read the same, the first on or after this line.
        line: Option<usize>,
        text: String,
    },
}

/// Change the prose of the document `path`: the text outside its items (headings,
/// introductions, chapters). The items are left as they are: the file is parsed again and
/// the edit refused if any item would change. Returns the line the text put in starts on now,
/// or `None` for a replacement by the same text.
pub fn edit_prose(model: &Model, path: &Path, edit: &ProseEdit) -> Result<Option<usize>> {
    Ok(prose_edited(model, path, edit, true)?.map(|(_, line)| line))
}

/// [`edit_prose`] with the new text, written only with `write`: what it refuses, a look refuses.
pub(crate) fn prose_edited(
    model: &Model,
    path: &Path,
    edit: &ProseEdit,
    write: bool,
) -> Result<Option<(String, usize)>> {
    let text_of = |t: &str| -> Result<()> {
        if has_structure_tags(t) {
            bail!(
                InvalidInput,
                "prose may not contain tyr tags other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>, unless as code within a line of text; create items with `create`"
            );
        }
        Ok(())
    };
    let mut out;
    let doc = if crate::store::exists(path) {
        Some(Doc::load(model, path)?)
    } else {
        None
    };
    match (edit, &doc) {
        (ProseEdit::Append { text }, None) => {
            text_of(text)?;
            if model.file_type_for(path).is_none() {
                bail!(
                    NotAllowed,
                    "{} is not a file type the model knows",
                    path.display()
                );
            }
            out = format!("{}\n", text.trim_end());
            let check = Doc::from_text(model, path, out.clone())?;
            refuse_new_unknown_tags(None, &check)?;
            check.may_become(&out, model)?;
            if write {
                write_atomic(model, path, Was::Absent, out.as_bytes())?;
            }
            return Ok(Some((out, 1)));
        }
        (_, None) => bail!(NotFound, "{} does not exist", path.display()),
        (_, Some(_)) => {}
    }
    let doc = doc.expect("exists");
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "prose is edited in Markdown files; {} is code",
            path.display()
        );
    }
    let nl = doc.nl;
    let items: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    out = doc.text.clone();
    // Where the text put in starts.
    let put = match edit {
        ProseEdit::Replace { old, new, line } => {
            text_of(old)?;
            text_of(new)?;
            if old.is_empty() {
                bail!(InvalidInput, "the text to replace is empty");
            }
            if old == new {
                return Ok(None);
            }
            let old = old.replace("\r\n", "\n").replace('\n', nl);
            let hits: Vec<Range<usize>> = doc
                .text
                .match_indices(old.as_str())
                .map(|(at, m)| at..at + m.len())
                .filter(|r| !items.iter().any(|i| i.start < r.end && r.start < i.end))
                .filter(|r| line.is_none_or(|l| doc.text[..r.start].matches('\n').count() + 1 >= l))
                .take(if line.is_some() { 1 } else { usize::MAX })
                .collect();
            match hits.len() {
                0 if line.is_some() => bail!(
                    NotFound,
                    "the text to replace is not in the prose of {} from line {} on",
                    path.display(),
                    line.unwrap_or(0)
                ),
                0 => bail!(
                    NotFound,
                    "the text to replace is not in the prose of {} (item text is changed with `set`)",
                    path.display()
                ),
                1 => {
                    let new = new.replace("\r\n", "\n").replace('\n', nl);
                    out.replace_range(hits[0].clone(), &new);
                    // Removing prose between blocks leaves its blank lines: one stays.
                    out = squeeze_blank_lines(&out, hits[0].start, hits[0].start + new.len(), nl);
                    hits[0].start
                }
                n => bail!(
                    Ambiguous,
                    "the text to replace occurs {n} times outside items; give more of the text around it, or the line it starts on (`line`)"
                ),
            }
        }
        ProseEdit::Before { id, text } => {
            text_of(text)?;
            let at = doc.item_span(doc.editable(id)?).start;
            out.insert_str(
                at,
                &format!("{}{nl}{nl}", text.trim_end().replace('\n', nl)),
            );
            at
        }
        ProseEdit::After { id, text } => {
            text_of(text)?;
            let end = doc.item_span(doc.editable(id)?).end;
            let lead = if doc.text[..end].ends_with('\n') {
                ""
            } else {
                nl
            };
            out.insert_str(
                end,
                &format!("{lead}{nl}{}{nl}", text.trim_end().replace('\n', nl)),
            );
            end + lead.len() + nl.len()
        }
        ProseEdit::AtHeading {
            heading,
            side,
            line,
            text,
        } => {
            text_of(text)?;
            let s = section_span(model, &doc, heading, *line)?;
            let starts = |t: &str| {
                crate::markdown::headings(t)
                    .first()
                    .is_some_and(|h| h.0 == 0)
            };
            let at = match side {
                Side::Before => s.start,
                Side::Under if !starts(text.trim_start_matches(['\r', '\n'])) => {
                    let line = doc.text[..s.start].matches('\n').count() + 1;
                    under_at(model, &doc, line, false)?
                }
                Side::After | Side::Under => s.end,
            };
            let (lead, trail) = block_around(&doc.text, at, nl);
            out.insert_str(
                at,
                &format!("{lead}{}{trail}", text.trim_end().replace('\n', nl)),
            );
            at + lead.len()
        }
        ProseEdit::Append { text } => {
            text_of(text)?;
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(nl);
            }
            if !out.trim().is_empty() && !out.ends_with(&format!("{nl}{nl}")) {
                out.push_str(nl);
            }
            let at = out.len();
            out.push_str(&text.trim_end().replace('\n', nl));
            out.push_str(nl);
            at
        }
    };
    // The text itself, not blank lines it starts with.
    let put = put.min(out.len());
    let blank = out[put..].len() - out[put..].trim_start_matches(['\r', '\n']).len();
    let line = out[..put + blank].matches('\n').count() + 1;
    let check = Doc::from_text(model, path, out.clone())?;
    refuse_new_unknown_tags(Some(&doc), &check)?;
    if !same_items(&check.parsed, &doc.parsed) {
        bail!(
            InvalidInput,
            "that edit would change an item; give text outside the items"
        );
    }
    // An added text that a comment or a code fence it opens runs on after.
    if !matches!(edit, ProseEdit::Replace { .. }) {
        let grown = out.len() as isize - doc.text.len() as isize;
        let now: std::collections::HashSet<(usize, usize)> = (super::places::heads(&check).iter())
            .map(|h| (h.at, h.level))
            .collect();
        let was = super::places::heads(&doc);
        let lost = was.iter().find(|h| {
            let below = h.at.saturating_add_signed(grown);
            !now.contains(&(h.at, h.level)) && !now.contains(&(below, h.level))
        });
        if let Some(h) = lost {
            bail!(
                InvalidInput,
                "that text would hide the heading '{}' below it: close its comment (`-->`) or code fence",
                h.text
            );
        }
    }
    if write {
        doc.save_checked(&out, model, check)?;
    } else {
        doc.may_become(&out, model)?;
    }
    Ok(Some((out, line)))
}

/// What goes before and after a block inserted at `at` (a line's start, or the end) so
/// that a blank line stands around it, and no more than one.
pub(super) fn block_around(text: &str, at: usize, nl: &str) -> (String, String) {
    let lead = if at == 0 || text[..at].ends_with(&format!("{nl}{nl}")) {
        String::new()
    } else if text[..at].ends_with('\n') {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    let rest = &text[at..];
    // At the end, or before a blank line: one line end.
    let trail = if rest.trim().is_empty() || rest.starts_with(nl) {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    (lead, trail)
}

/// `text` with the blank lines around `from..to` (an edited range) cut to one: the run of
/// line ends and blank lines that touches the range becomes a single blank line.
fn squeeze_blank_lines(text: &str, from: usize, to: usize, nl: &str) -> String {
    let blank = |c: char| c == '\n' || c == '\r' || c == ' ' || c == '\t';
    let mut start = from;
    while start > 0 && text[..start].ends_with(blank) {
        start -= 1;
    }
    let mut end = to;
    while end < text.len() && text[end..].starts_with(blank) {
        end += 1;
    }
    // Keep the edited text itself; only a run of whitespace that is all line ends counts.
    let run = &text[start..end];
    if !run.chars().all(blank) || run.matches('\n').count() <= 2 {
        return text.to_string();
    }
    // Spaces at the start of the next line belong to it (indentation).
    let lead = text[start..end].rfind('\n').map_or(end, |p| start + p + 1);
    let sep = if start == 0 {
        String::new()
    } else {
        format!("{nl}{nl}")
    };
    format!("{}{sep}{}", &text[..start], &text[lead..])
}
