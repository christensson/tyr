//! Many changes to a file's items in one pass (ADR 0052): the edits of all items are made of
//! one parse, applied together, parsed again and checked, so that a file of some thousand
//! items is written once, not once per item. Each item's edit is the one a change of that
//! item alone makes ([`set_field`], [`add_link_to`], [`remove_link`] and
//! [`set_links_reviewed`] go through here too), so the bytes are the same either way.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::*;

/// A change to an item's tags.
#[derive(Debug, Clone)]
pub enum Change {
    /// Set field `name`, of one line, or remove it ([`set_field`]).
    Field {
        name: String,
        value: Option<String>,
        /// A new field is written as a `<tyr-field>` node (the model's `show`).
        node: bool,
    },
    /// Add a link ([`add_link_to`]).
    Link(NewLink),
    /// Remove the links to `target`, of `link_type` only when given ([`remove_link`]).
    Unlink {
        link_type: Option<String>,
        target: String,
    },
    /// The new `reviewed` attribute of links, by their place among the item's links
    /// ([`set_links_reviewed`]).
    Reviewed(Vec<(usize, String)>),
}

/// An item and the changes to it, made in this order.
#[derive(Debug, Clone)]
pub struct ItemChanges {
    pub id: String,
    pub changes: Vec<Change>,
}

/// What a change writes: this range of the file, and the text in its place.
pub(super) struct ItemEdit {
    pub(super) range: Range<usize>,
    pub(super) text: String,
    /// The range is the item's opening tag, laid out again when the file type has a
    /// `line_width`.
    pub(super) tag: bool,
    /// How many places it changes: the links marked or removed.
    pub(super) count: usize,
}

/// What [`change_files`] wrote.
#[derive(Debug, Default)]
pub struct Written {
    /// How much each change of each item changed, as [`change_items`] gives it, in the
    /// order given.
    pub done: Vec<Vec<usize>>,
    /// Each file written, with its bytes before.
    pub saved: Vec<(PathBuf, Vec<u8>)>,
}

/// Make the changes of `items`, each with the file it is in, every file written once: all
/// or nothing, so that when one file cannot be written, those before it are put back.
pub fn change_files(model: &Model, items: Vec<(PathBuf, ItemChanges)>) -> Result<Written> {
    let mut files: Vec<(PathBuf, Vec<usize>)> = Vec::new();
    let mut place: HashMap<PathBuf, usize> = HashMap::new();
    let mut changes = Vec::with_capacity(items.len());
    for (n, (path, item)) in items.into_iter().enumerate() {
        let f = *place.entry(path.clone()).or_insert_with(|| {
            files.push((path, Vec::new()));
            files.len() - 1
        });
        files[f].1.push(n);
        changes.push(Some(item));
    }
    let mut out = Written {
        done: vec![Vec::new(); changes.len()],
        saved: Vec::new(),
    };
    for (path, of) in files {
        let here: Vec<ItemChanges> = of.iter().filter_map(|&n| changes[n].take()).collect();
        // Unread, it is not written: the edit says why.
        let before = crate::store::read(&path).ok();
        match change_items(model, &path, &here) {
            Ok(done) => {
                let wrote = done.iter().flatten().any(|n| *n > 0);
                out.saved
                    .extend(before.filter(|_| wrote).map(|b| (path, b)));
                for (n, d) in of.into_iter().zip(done) {
                    out.done[n] = d;
                }
            }
            Err(e) => {
                // This one too: its write may have failed after it was made.
                out.saved.extend(before.map(|b| (path, b)));
                return Err(put_back(&out.saved, "", e));
            }
        }
    }
    Ok(out)
}

/// Make the changes of `items`, all in the file at `path`, and write it once. Items that
/// share no line are changed together, one change of each at a time; an item with several
/// changes, or sharing a line with another, takes another pass over the text. Returns how
/// much each change of each item changed (0: it was so already), and writes nothing when
/// that is all of them. On an error nothing is written.
pub fn change_items(model: &Model, path: &Path, items: &[ItemChanges]) -> Result<Vec<Vec<usize>>> {
    let first = Doc::load(model, path)?;
    let mut done: Vec<Vec<usize>> = items.iter().map(|i| vec![0; i.changes.len()]).collect();
    // The next change of each item.
    let mut next = vec![0; items.len()];
    let mut now: Option<Doc> = None;
    loop {
        let doc = now.as_ref().unwrap_or(&first);
        let Some(after) = pass(model, doc, items, &mut next, &mut done)? else {
            break;
        };
        now = Some(after);
    }
    if let Some(now) = now {
        let text = now.text.clone();
        first.resolves(&text, model)?;
        write_checked(model, path, &text, now)?;
    }
    Ok(done)
}

/// One pass: the next change of every item that shares no line with an item before it in
/// this pass, each on `doc`. `None` when no change is left.
fn pass(
    model: &Model,
    doc: &Doc,
    items: &[ItemChanges],
    next: &mut [usize],
    done: &mut [Vec<usize>],
) -> Result<Option<Doc>> {
    let mut at: HashMap<&str, usize> = HashMap::with_capacity(doc.parsed.items.len());
    for (k, it) in doc.parsed.items.iter().enumerate() {
        at.entry(&it.id).or_insert(k);
    }
    // The lines of the items changed or left for the next pass, by their first byte.
    let mut lines: BTreeMap<usize, usize> = BTreeMap::new();
    let mut edits: Vec<(usize, ItemEdit)> = Vec::new();
    for (n, item) in items.iter().enumerate() {
        if next[n] == item.changes.len() {
            continue;
        }
        let id = canonical_id(&item.id);
        let raw = match at.get(id.as_str()) {
            Some(&k) => &doc.parsed.raw[k],
            None => doc.item(&id)?, // says that it is gone
        };
        doc.refuse_quoted(raw, &id)?;
        let end = raw.close.as_ref().map_or(raw.open.end, |c| c.end);
        let from = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let to = doc.line_end(end.max(raw.open.end));
        let shared = lines
            .range(..=to)
            .next_back()
            .is_some_and(|(_, &e)| e >= from);
        if !shared {
            let mut edit = None;
            while edit.is_none() && next[n] < item.changes.len() {
                edit = match &item.changes[next[n]] {
                    Change::Field { name, value, node } => {
                        field_edit(doc, raw, name, value.as_deref(), *node)?
                    }
                    Change::Link(link) => Some(link_edit(doc, raw, link)?),
                    Change::Unlink { link_type, target } => {
                        unlink_edit(doc, raw, link_type.as_deref(), target)
                    }
                    Change::Reviewed(values) => reviewed_edit(doc, raw, values)?,
                };
                if edit.is_none() {
                    next[n] += 1;
                }
            }
            let Some(edit) = edit else {
                continue;
            };
            edits.push((n, edit));
        }
        let e = lines.entry(from).or_insert(to);
        *e = (*e).max(to);
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by_key(|(_, e)| (e.range.start, e.range.end));
    if edits
        .windows(2)
        .any(|w| w[1].1.range.start < w[0].1.range.end)
    {
        bail!(
            Internal,
            "internal error: changes to several items of {} overlap",
            doc.path.display()
        );
    }
    let mut check = Doc::from_text(model, &doc.path, applied(&doc.text, &edits))?;
    // With a line width, each changed open tag is laid out again: wrapped when it grew too
    // long, back on one line when it fits again.
    if let Some(width) = doc.line_width {
        let mut laid = false;
        let positions = raw_positions(&check);
        for (n, e) in edits.iter_mut().filter(|(_, e)| e.tag) {
            let raw = raw_of(&check, &positions, &items[*n].id)?;
            if let Some((_, t)) =
                (check.lines()).layout_edit(raw.open.clone(), width, check.nl, true)
            {
                e.text = t;
                laid = true;
            }
        }
        if laid {
            check = Doc::from_text(model, &doc.path, applied(&doc.text, &edits))?;
        }
    }
    // Each item reads as asked, the others as before.
    let positions = raw_positions(&check);
    let ids: HashSet<String> = edits
        .iter()
        .map(|(n, _)| canonical_id(&items[*n].id))
        .collect();
    let kept = others_of_kept(doc, &check, &ids);
    for (n, edit) in &edits {
        let id = &items[*n].id;
        let change = &items[*n].changes[next[*n]];
        let now = raw_of(&check, &positions, id)?;
        let was = raw_of(doc, &at, id)?;
        if !reads_as_asked(change, was, now, edit) || !kept {
            return Err(unexpected(doc, change, id, edits.len(), kept));
        }
    }
    for (n, edit) in &edits {
        done[*n][next[*n]] = edit.count;
        next[*n] += 1;
    }
    // The tags written self-closing in documentation comments, paired: what an edit of the
    // item alone would pair, so by the part of the text each changed.
    let mut shift = 0isize;
    let mut changed = Vec::with_capacity(edits.len());
    for (_, e) in &edits {
        changed.push(changed_part(&doc.text, e, shift));
        shift += e.text.len() as isize - e.range.len() as isize;
    }
    let (out, paired) = paired_where(
        &*doc.format,
        &doc.styles,
        Some(&doc.text),
        &check.text,
        &changed,
    )
    .ok_or_else(|| unpaired(&doc.path))?;
    if paired > 0 {
        check = Doc::from_text(model, &doc.path, out)?;
    }
    Ok(Some(check))
}

/// Where each item of `doc` is, by id: the first with it.
fn raw_positions(doc: &Doc) -> HashMap<&str, usize> {
    let mut at = HashMap::with_capacity(doc.parsed.items.len());
    for (k, it) in doc.parsed.items.iter().enumerate() {
        at.entry(it.id.as_str()).or_insert(k);
    }
    at
}

fn raw_of<'a>(doc: &'a Doc, at: &HashMap<&str, usize>, id: &str) -> Result<&'a RawItem> {
    match at.get(canonical_id(id).as_str()) {
        Some(&k) => Ok(&doc.parsed.raw[k]),
        None => doc.item(id),
    }
}

/// `text` with `edits`, sorted and apart, made.
fn applied(text: &str, edits: &[(usize, ItemEdit)]) -> String {
    let grown: usize = edits.iter().map(|(_, e)| e.text.len()).sum();
    let mut out = String::with_capacity(text.len() + grown);
    let mut from = 0;
    for (_, e) in edits {
        out.push_str(&text[from..e.range.start]);
        out.push_str(&e.text);
        from = e.range.end;
    }
    out.push_str(&text[from..]);
    out
}

/// The part of the text `e` changes, between the common start and end of `old` and `old`
/// with `e` alone made: in `old`, and moved by `shift` in the text with every edit made.
fn changed_part(old: &str, e: &ItemEdit, shift: isize) -> Changed {
    let (r, new) = (&e.range, e.text.as_bytes());
    let bytes = old.as_bytes();
    let len = old.len() - r.len() + new.len();
    let start = r.start
        + (new.iter().chain(&bytes[r.end..]))
            .zip(&bytes[r.start..])
            .take_while(|(a, b)| a == b)
            .count();
    let max = old.len().min(len) - start;
    let tail = old.len() - r.end;
    let end = (tail
        + (new.iter().rev().chain(bytes[..r.start].iter().rev()))
            .zip(bytes[..r.end].iter().rev())
            .take_while(|(a, b)| a == b)
            .count())
    .min(max);
    let moved = |p: usize| p.checked_add_signed(shift).unwrap_or(p);
    Changed {
        new: moved(start)..moved(len - end),
        old: start..old.len() - end,
    }
}

/// Whether the item, `was` before, reads `now` as `change` asks.
fn reads_as_asked(change: &Change, was: &RawItem, now: &RawItem, edit: &ItemEdit) -> bool {
    match change {
        Change::Field { name, value, .. } => field_value(now, name) == *value,
        Change::Link(link) => {
            let target = canonical_id(&link.target);
            now.links.len() == was.links.len() + 1
                && (now.links.iter()).any(|l| {
                    l.link_type.as_deref() == Some(&link.link_type)
                        && l.target.as_deref().map(canonical_id).as_ref() == Some(&target)
                })
        }
        Change::Unlink { .. } => now.links.len() + edit.count == was.links.len(),
        Change::Reviewed(values) => {
            now.links.len() == was.links.len()
                && (values.iter()).all(|(i, v)| {
                    now.links.get(*i).and_then(|l| l.reviewed.as_deref()) == Some(v.as_str())
                })
        }
    }
}

/// The error of a change that does not read back: of the item alone, or of `n` items
/// together when another item reads differently after them.
fn unexpected(doc: &Doc, change: &Change, id: &str, n: usize, kept: bool) -> crate::Error {
    let (id, path) = (crate::scan::short_id(id), doc.path.display());
    if n > 1 && !kept {
        return err!(
            Internal,
            "changing {n} items would change {path} unexpectedly"
        );
    }
    match change {
        Change::Field { name, .. } => err!(
            Internal,
            "setting field '{name}' of {id} would change {path} unexpectedly"
        ),
        Change::Link(_) => err!(
            Internal,
            "adding a link to {id} would change {path} unexpectedly"
        ),
        Change::Unlink { .. } => err!(
            Internal,
            "removing a link from {id} would change {path} unexpectedly"
        ),
        Change::Reviewed(_) => err!(
            Internal,
            "internal error: marking links of {id} reviewed would change {path} unexpectedly"
        ),
    }
}

/// [`change_items`] of one change to one item: how much it changed.
pub(super) fn change_item(model: &Model, path: &Path, id: &str, change: Change) -> Result<usize> {
    let one = ItemChanges {
        id: id.to_string(),
        changes: vec![change],
    };
    Ok(change_items(model, path, &[one])?[0][0])
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = concat!(
        "files:\n  - name: markdown\n  - {name: rust, line_width: 90}\n",
        "items:\n  - name: req\n    fields:\n      - {name: status, type: string}\n",
        "links:\n  - name: refines\n",
    );

    fn model(dir: &Path) -> Model {
        Model::from_str(MODEL, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    fn status(n: usize, value: &str) -> ItemChanges {
        let change = Change::Field {
            name: "status".into(),
            value: Some(value.into()),
            node: false,
        };
        ItemChanges {
            id: id(n),
            changes: vec![change],
        }
    }

    fn link(n: usize, to: usize) -> ItemChanges {
        let link = NewLink {
            link_type: "refines".into(),
            target: id(to),
            project: None,
            reviewed: None,
            text: None,
        };
        ItemChanges {
            id: id(n),
            changes: vec![Change::Link(link)],
        }
    }

    /// <tyr-item id="0a6c2a0e-93b5-4d0e-8a55-6f0d5b1f7a32" type="unittest">
    /// Items that share a tag block or a line, and items in a documentation comment whose
    /// links the user wrote self-closing, are changed in one call as one by one: the tags
    /// tyr writes there are paired, the user's kept.
    /// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_close_together() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let open = |n: usize| format!("<tyr-item id=\"{}\" type=\"req\">", id(n));
        let to = |n: usize| format!("<tyr-link type=\"refines\" target=\"{}\"/>", id(n));
        let shared = format!(
            "# D\n\n```xml tyr\n{}\n{}\n</tyr-item>\n{}\n{}\n</tyr-item>\n```\n",
            open(1),
            to(8),
            open(2),
            to(8)
        );
        let line = format!(
            "{}One</tyr-item> {}Two</tyr-item>\n\n{}\n\nThree\n\n</tyr-item>\n",
            open(1),
            open(2),
            open(3)
        );
        let rust = format!(
            "/// {}\n/// One\n/// {}\n/// </tyr-item>\nfn a() {{}}\n\n/// {}\n/// Two\n/// {}\n/// </tyr-item>\nfn b() {{}}\n",
            open(1),
            to(9),
            open(2),
            to(8)
        );
        for (file, text) in [("s.md", &shared), ("l.md", &line), ("r.rs", &rust)] {
            let path = d.path().join(file);
            let changes = [
                link(1, 8),
                status(2, "a-rather-long-status-that-wraps"),
                link(2, 9),
                status(1, "new"),
            ];
            std::fs::write(&path, text).unwrap();
            for c in &changes {
                change_items(&m, &path, std::slice::from_ref(c)).unwrap();
            }
            let one_by_one = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, text).unwrap();
            // An item given twice is changed twice.
            change_items(&m, &path, &changes).unwrap();
            let many = std::fs::read_to_string(&path).unwrap();
            assert_eq!(many, one_by_one, "{file}");
            assert_ne!(&many, text);
        }
        // One by one, in each item: the user's link stays, the new one is paired.
        let text = std::fs::read_to_string(d.path().join("r.rs")).unwrap();
        assert_eq!(text.matches("/>").count(), 2, "{text}");
        assert_eq!(text.matches("></tyr-link>").count(), 2, "{text}");
    }

    /// <tyr-item id="c1d9b9d6-61ff-4b38-9a52-1a1f1e9c4d57" type="unittest">
    /// A file is parsed as often for three hundred items as for one: read, checked, and
    /// once more where tags are laid out to a line width.
    /// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_pass_for_many_items() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        for (file, mark, parses) in [("a.md", "", 2), ("a.rs", "// ", 3)] {
            let path = d.path().join(file);
            let item = |n: usize| {
                format!(
                    "{mark}<tyr-item id=\"{}\" type=\"req\">\n{mark}Text\n{mark}</tyr-item>\n\n",
                    id(n)
                )
            };
            std::fs::write(&path, (0..300).map(item).collect::<String>()).unwrap();
            for many in [1, 300] {
                drop_handed();
                PARSES.with(|p| p.set(0));
                let value = format!("a-status-long-enough-to-wrap-{many}");
                let changes: Vec<ItemChanges> = (0..many).map(|n| status(n, &value)).collect();
                change_items(&m, &path, &changes).unwrap();
                assert_eq!(PARSES.with(std::cell::Cell::get), parses, "{file} {many}");
                let text = std::fs::read_to_string(&path).unwrap();
                assert_eq!(text.matches(&value).count(), many, "{file}");
            }
        }
    }

    /// <tyr-item id="5f0c8b1e-2b0a-4c0d-8f6e-3f6d2f6f9b10" type="unittest">
    /// When a file of several cannot be changed, those written before it are put back byte
    /// for byte, CRLF line endings included, and the error says that nothing was changed.
    /// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn all_files_or_none() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let text = |n: usize| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\">\r\n\r\nText\r\n\r\n</tyr-item>\r\n",
                id(n)
            )
        };
        let paths: Vec<PathBuf> = (0..3).map(|n| d.path().join(format!("{n}.md"))).collect();
        for (n, p) in paths.iter().enumerate() {
            std::fs::write(p, text(n)).unwrap();
        }
        let changes = |last: usize| -> Vec<(PathBuf, ItemChanges)> {
            let ids = [0, 1, last];
            (paths.iter().cloned())
                .zip(ids.map(|n| status(n, "x")))
                .collect()
        };
        let e = change_files(&m, changes(7)).unwrap_err();
        assert!(e.message.ends_with("; nothing was changed"), "{e}");
        for (n, p) in paths.iter().enumerate() {
            assert_eq!(std::fs::read_to_string(p).unwrap(), text(n));
        }
        let done = change_files(&m, changes(2)).unwrap();
        assert_eq!(done.done, [[1], [1], [1]]);
        assert_eq!(done.saved.len(), 3);
        for p in &paths {
            let text = std::fs::read_to_string(p).unwrap();
            assert!(text.contains(" status=\"x\">\r\n"), "{text}");
            assert!(!text.replace("\r\n", "").contains('\n'));
        }
    }
}
