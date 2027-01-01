//! Many changes to a file's items in one pass (ADR 0052): the edits of all items are made of
//! one parse, applied together, parsed again and checked, so that a file of some thousand
//! items is written once, not once per item. Each item's edit is the one a change of that
//! item alone makes ([`set_field`], [`add_link_to`], [`remove_link`] and
//! [`set_links_reviewed`] go through here too), so the bytes are the same either way.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::*;
use crate::lock::cut_off::{self, Planned};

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
    /// Remove the links to `target`, of `link_type` only when given ([`remove_link`]), and
    /// only those with this `project` attribute, or none, when that is given.
    Unlink {
        link_type: Option<String>,
        target: String,
        project: Option<Option<String>>,
    },
    /// Put link `to` where the first link of `link_type` to `target` stands, its `project`
    /// attribute as given: with nothing of the old one but its place ([`retarget_edit`]).
    Retarget {
        link_type: String,
        target: String,
        project: Option<String>,
        to: NewLink,
    },
    /// The new `reviewed` attribute of links, by their place among the item's links
    /// ([`set_links_reviewed`]).
    Reviewed(Vec<(usize, String)>),
    /// Links without their `reviewed` attribute, by their place among the item's links.
    Unreviewed(Vec<usize>),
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
    /// How many files were written.
    pub files: usize,
}

/// The changes of many items, made in memory by [`plan_files`] and not written yet.
pub struct FilesPlan {
    /// The items that cannot be changed, by their place in the order given, each with why.
    /// With one, nothing can be written.
    pub refused: Vec<(usize, crate::Error)>,
    done: Vec<Vec<usize>>,
    /// Each file that changes: its path, its text now and as it will be.
    files: Vec<(PathBuf, String, Doc)>,
}

/// Make the changes of `items`, each with the file it is in, in memory: what
/// [`FilesPlan::write`] then writes, and every item that is in its way.
pub fn plan_files(model: &Model, items: Vec<(PathBuf, ItemChanges)>) -> FilesPlan {
    let mut of_file: Vec<(PathBuf, Vec<usize>)> = Vec::new();
    let mut place: HashMap<PathBuf, usize> = HashMap::new();
    let mut changes = Vec::with_capacity(items.len());
    for (n, (path, item)) in items.into_iter().enumerate() {
        let f = *place.entry(path.clone()).or_insert_with(|| {
            of_file.push((path, Vec::new()));
            of_file.len() - 1
        });
        of_file[f].1.push(n);
        changes.push(Some(item));
    }
    let mut out = FilesPlan {
        refused: Vec::new(),
        done: vec![Vec::new(); changes.len()],
        files: Vec::new(),
    };
    for (path, of) in of_file {
        let here: Vec<ItemChanges> = of.iter().filter_map(|&n| changes[n].take()).collect();
        let loaded = writable(model, &path).and_then(|()| Doc::load(model, &path));
        let made = loaded.and_then(|first| {
            let made = changed(model, &first, &here)?;
            if let Some(now) = &made.now
                && let Err(e) = first.may_become(&now.text, model)
            {
                let refused = changing_code(model, &first, &here);
                if refused.is_empty() {
                    return Err(e);
                }
                let now = None;
                return Ok((
                    first.text,
                    Changes {
                        now,
                        refused,
                        ..made
                    },
                ));
            }
            Ok((first.text, made))
        });
        match made {
            Ok((text, made)) => {
                (out.refused).extend(made.refused.into_iter().map(|(n, e)| (of[n], e)));
                out.files.extend(made.now.map(|now| (path, text, now)));
                for (n, d) in of.into_iter().zip(made.done) {
                    out.done[n] = d;
                }
            }
            // The file's fault: every item of it.
            Err(e) => {
                let why = |&n: &usize| (n, crate::Error::new(e.kind, e.message.clone()));
                out.refused.extend(of.iter().map(why));
            }
        }
    }
    out.refused.sort_by_key(|(n, _)| *n);
    out
}

impl FilesPlan {
    /// How many places its changes change: the links marked or removed.
    pub fn changed(&self) -> usize {
        self.done.iter().flatten().sum()
    }

    /// Item `id` of the file at `path` as the plan leaves it; `None` when it does not change
    /// that file.
    pub fn item(&self, path: &Path, id: &str) -> Option<&crate::scan::Item> {
        let (_, _, now) = self.files.iter().find(|(p, ..)| p == path)?;
        now.parsed.items.iter().find(|it| it.id == id)
    }

    /// Write the files: all or nothing, so that when one cannot be written, those before
    /// it are put back ([`together`]). With an item refused, its error and nothing written.
    pub fn write(mut self, model: &Model) -> Result<Written> {
        if !self.refused.is_empty() {
            return Err(nothing_changed("", self.refused.swap_remove(0).1));
        }
        let files = self.files.len();
        together(|| {
            cut_off::planned(
                &model.root,
                (self.files.iter()).map(|(path, was, now)| Planned {
                    path,
                    was: Some(was.as_bytes()),
                    now: Some(Some(now.text.as_bytes())),
                    source: false,
                }),
            );
            self.files.into_iter().try_for_each(|(path, was, now)| {
                let text = now.text.clone();
                write_checked(model, &path, Was::Text(was.as_bytes()), &text, now)
                    .map_err(|e| nothing_changed("", e))
            })
        })?;
        Ok(Written {
            done: self.done,
            files,
        })
    }
}

/// Make the changes of `items`, each with the file it is in, every file written once: all
/// or nothing ([`plan_files`], [`FilesPlan::write`]).
pub fn change_files(model: &Model, items: Vec<(PathBuf, ItemChanges)>) -> Result<Written> {
    plan_files(model, items).write(model)
}

/// Make the changes of `items`, all in the file at `path`, and write it once. Items that
/// share no line are changed together, one change of each at a time; an item with several
/// changes, or sharing a line with another, takes another pass over the text. Returns how
/// much each change of each item changed (0: it was so already), and writes nothing when
/// that is all of them. On an error nothing is written.
pub fn change_items(model: &Model, path: &Path, items: &[ItemChanges]) -> Result<Vec<Vec<usize>>> {
    let first = Doc::load(model, path)?;
    let mut made = changed(model, &first, items)?;
    if let Some((_, e)) = made.refused.pop_first() {
        return Err(e);
    }
    if let Some(now) = made.now {
        let text = now.text.clone();
        first.may_become(&text, model)?;
        write_checked(model, path, first.was()?, &text, now)?;
    }
    Ok(made.done)
}

/// The items of the source file `first` whose own change would change its code, each with why:
/// only one that holds code can.
fn changing_code(
    model: &Model,
    first: &Doc,
    items: &[ItemChanges],
) -> BTreeMap<usize, crate::Error> {
    let why = |item: &ItemChanges| {
        let raw = first.item(&item.id).ok()?;
        first.code_in(raw.open.start..raw.close.as_ref()?.end)?;
        let alone = changed(model, first, std::slice::from_ref(item)).ok()?;
        first.code_changed(&alone.now?.text, model)
    };
    (items.iter().enumerate())
        .filter_map(|(n, item)| Some((n, why(item)?)))
        .collect()
}

/// The text of a file with the changes of items made, as [`changed`] gives it.
struct Changes {
    /// `None` when nothing changes, or an item is refused.
    now: Option<Doc>,
    done: Vec<Vec<usize>>,
    refused: BTreeMap<usize, crate::Error>,
}

/// Make the changes of `items` on `first`, in as many passes as they take. An item that
/// cannot be changed is left out of the passes after, so that every such item is found.
fn changed(model: &Model, first: &Doc, items: &[ItemChanges]) -> Result<Changes> {
    let mut out = Changes {
        now: None,
        done: items.iter().map(|i| vec![0; i.changes.len()]).collect(),
        refused: BTreeMap::new(),
    };
    // The next change of each item.
    let mut next = vec![0; items.len()];
    loop {
        let refused = out.refused.len();
        let doc = out.now.as_ref().unwrap_or(first);
        let after = pass(
            model,
            doc,
            items,
            &mut next,
            &mut out.done,
            &mut out.refused,
        )?;
        match after {
            Some(after) => out.now = Some(after),
            // Refused as it was read back: the others again, without it.
            None if out.refused.len() > refused => {}
            None => break,
        }
    }
    if !out.refused.is_empty() {
        out.now = None;
    }
    Ok(out)
}

/// One pass: the next change of every item that shares no line with an item before it in
/// this pass, each on `doc`. An item whose change cannot be made goes to `refused`, and no
/// change of it is left. `None` when nothing changed: no change is left, or one was refused.
fn pass(
    model: &Model,
    doc: &Doc,
    items: &[ItemChanges],
    next: &mut [usize],
    done: &mut [Vec<usize>],
    refused: &mut BTreeMap<usize, crate::Error>,
) -> Result<Option<Doc>> {
    let mut at: HashMap<&str, usize> = HashMap::with_capacity(doc.parsed.items.len());
    for (k, it) in doc.parsed.items.iter().enumerate() {
        at.entry(&it.id).or_insert(k);
    }
    // The lines of the items changed in this pass, by their first byte. An item that shares
    // one waits for the next pass, and holds up no other.
    let mut lines: BTreeMap<usize, usize> = BTreeMap::new();
    let mut edits: Vec<(usize, ItemEdit)> = Vec::new();
    for (n, item) in items.iter().enumerate() {
        if next[n] == item.changes.len() {
            continue;
        }
        let id = canonical_id(&item.id);
        let raw = raw_of(doc, &at, &id).and_then(|raw| {
            doc.refuse_quoted(raw, &id)?;
            Ok(raw)
        });
        let raw = match raw {
            Ok(raw) => raw,
            Err(e) => {
                next[n] = item.changes.len();
                refused.insert(n, e);
                continue;
            }
        };
        let end = raw.close.as_ref().map_or(raw.open.end, |c| c.end);
        let from = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let to = doc.line_end(end.max(raw.open.end));
        let shared = lines
            .range(..=to)
            .next_back()
            .is_some_and(|(_, &e)| e >= from);
        if shared {
            continue;
        }
        while next[n] < item.changes.len() {
            match edit_of(doc, raw, &item.changes[next[n]]) {
                Ok(None) => next[n] += 1,
                Ok(Some(edit)) => {
                    edits.push((n, edit));
                    let e = lines.entry(from).or_insert(to);
                    *e = (*e).max(to);
                    break;
                }
                Err(e) => {
                    next[n] = item.changes.len();
                    refused.insert(n, e);
                }
            }
        }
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
    let mut misread = false;
    for (n, edit) in &edits {
        let id = &items[*n].id;
        let change = &items[*n].changes[next[*n]];
        let now = raw_of(&check, &positions, id)?;
        let was = raw_of(doc, &at, id)?;
        if !reads_as_asked(change, was, now, edit) {
            refused.insert(*n, unexpected(doc, change, id));
            next[*n] = items[*n].changes.len();
            misread = true;
        }
    }
    if misread {
        return Ok(None);
    }
    if !kept {
        let (n, path) = (edits.len(), doc.path.display());
        if let [(n, _)] = edits.as_slice() {
            let item = &items[*n];
            return Err(unexpected(doc, &item.changes[next[*n]], &item.id));
        }
        bail!(
            Internal,
            "changing {n} items would change {path} unexpectedly"
        );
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
        Change::Retarget {
            link_type,
            target,
            project,
            to,
        } => {
            let same = |a: &RawLink, b: &RawLink| {
                (&a.link_type, &a.target, &a.project, &a.reviewed, &a.text)
                    == (&b.link_type, &b.target, &b.project, &b.reviewed, &b.text)
                    && a.unknown == b.unknown
            };
            let at = links_to(was, Some(link_type), target, Some(project.as_deref()));
            now.links.len() == was.links.len()
                && (at.first()).is_some_and(|(at, _)| {
                    (was.links.iter().zip(&now.links)).all(|(a, b)| match a.span == *at {
                        true => is_link(b, to) && b.reviewed.is_none() && b.unknown.is_empty(),
                        false => same(a, b),
                    })
                })
        }
        Change::Reviewed(values) => {
            now.links.len() == was.links.len()
                && (values.iter()).all(|(i, v)| {
                    now.links.get(*i).and_then(|l| l.reviewed.as_deref()) == Some(v.as_str())
                })
        }
        Change::Unreviewed(links) => {
            now.links.len() == was.links.len()
                && (was.links.iter().zip(&now.links).enumerate()).all(|(n, (a, b))| {
                    let due = a.reviewed.as_ref().filter(|_| !links.contains(&n));
                    (
                        &a.link_type,
                        &a.target,
                        &a.project,
                        &a.text,
                        &a.unknown,
                        due,
                    ) == (
                        &b.link_type,
                        &b.target,
                        &b.project,
                        &b.text,
                        &b.unknown,
                        b.reviewed.as_ref(),
                    )
                })
        }
    }
}

/// The edit that makes `change` of the item `raw`; `None` when it is so already.
fn edit_of(doc: &Doc, raw: &RawItem, change: &Change) -> Result<Option<ItemEdit>> {
    match change {
        Change::Field { name, value, node } => field_edit(doc, raw, name, value.as_deref(), *node),
        Change::Link(link) => Ok(Some(link_edit(doc, raw, link)?)),
        Change::Unlink {
            link_type,
            target,
            project,
        } => {
            let project = project.as_ref().map(Option::as_deref);
            Ok(unlink_edit(doc, raw, link_type.as_deref(), target, project))
        }
        Change::Retarget {
            link_type,
            target,
            project,
            to,
        } => retarget_edit(doc, raw, (link_type, target, project.as_deref()), to),
        Change::Reviewed(values) => {
            let values = values.iter().map(|(i, v)| (*i, Some(v.as_str())));
            reviewed_edit(doc, raw, values)
        }
        Change::Unreviewed(links) => reviewed_edit(doc, raw, links.iter().map(|i| (*i, None))),
    }
}

/// The error of a change that does not read back.
fn unexpected(doc: &Doc, change: &Change, id: &str) -> crate::Error {
    let (id, path) = (crate::scan::short_id(id), doc.path.display());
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
        Change::Retarget { .. } => err!(
            Internal,
            "pointing a link of {id} at another item would change {path} unexpectedly"
        ),
        Change::Reviewed(_) => err!(
            Internal,
            "internal error: marking links of {id} reviewed would change {path} unexpectedly"
        ),
        Change::Unreviewed(_) => err!(
            Internal,
            "internal error: taking the reviews off links of {id} would change {path} unexpectedly"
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
            unknown: Vec::new(),
        };
        ItemChanges {
            id: id(n),
            changes: vec![Change::Link(link)],
        }
    }

    /// <tyr-item id="3f6d9b52-7c1a-4e0b-9a3e-5b8c2d7e4f10" type="unittest">
    /// Of several items changed together, each that has code between the tags of the link it
    /// loses refuses the whole change, with the line in the file as it is, also when it takes
    /// a second pass; the others are not named, and no file is written.
    /// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_with_code_between_tags_refuse_the_change() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let item = |n: usize, code: &str| {
            let (id, to) = (id(n), id(9));
            format!(
                "/// <tyr-item id=\"{id}\" type=\"req\">\n/// T.\n/// <tyr-link type=\"refines\" target=\"{to}\">\n{code}/// </tyr-link>\n/// </tyr-item>\nfn f{n}() {{}}\n"
            )
        };
        let files = [
            (
                "a.rs",
                item(1, "") + &item(2, "fn x() {}\n") + &item(3, "fn y() {}\n"),
            ),
            ("b.rs", item(4, "")),
        ];
        for (f, text) in &files {
            std::fs::write(d.path().join(f), text).unwrap();
        }
        let gone = |n: usize| {
            let unlink = Change::Unlink {
                link_type: None,
                target: id(9),
                project: None,
            };
            let changes = vec![status(n, "a").changes.remove(0), unlink];
            let file = if n == 4 { "b.rs" } else { "a.rs" };
            (d.path().join(file), ItemChanges { id: id(n), changes })
        };
        let plan = plan_files(&m, (1..=4).map(gone).collect());
        let said: Vec<_> = (plan.refused.iter())
            .map(|(n, e)| (*n, e.to_string()))
            .collect();
        let why = |line, id: usize| {
            format!(
                "a.rs:{line} holds code between two tags, which this would change; put the closing tag above the code first (`tyr edit 0000000{id}`)"
            )
        };
        assert_eq!(said, [(1, why(10, 2)), (2, why(17, 3))]);
        assert!(plan.write(&m).is_err());
        for (f, text) in &files {
            assert_eq!(std::fs::read_to_string(d.path().join(f)).unwrap(), *text);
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

    /// <tyr-item id="7e2c4d10-58a3-4b7e-9a61-2f8f0b7c3d25" type="unittest">
    /// Items that each start on the line where the one before ends are changed in a few
    /// passes, not one each, as one by one; and of the items that cannot be changed, each is
    /// found, in every file.
    /// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_in_a_chain() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = d.path().join("c.md");
        let item = |n: usize| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\">\nText\n</tyr-item> ",
                id(n)
            )
        };
        let text = format!("{}\n", (0..60).map(item).collect::<String>());
        let changes: Vec<ItemChanges> = (0..60)
            .flat_map(|n| [status(n, "new"), link(n, 99)])
            .collect();
        std::fs::write(&path, &text).unwrap();
        for c in &changes {
            change_items(&m, &path, std::slice::from_ref(c)).unwrap();
        }
        let one_by_one = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text).unwrap();
        drop_handed();
        PARSES.with(|p| p.set(0));
        change_items(&m, &path, &changes).unwrap();
        let parses = PARSES.with(std::cell::Cell::get);
        assert!(parses <= 8, "{parses}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), one_by_one);

        // Quoted, and gone.
        let other = d.path().join("q.md");
        let quoted = format!(
            "> <tyr-item id=\"{}\" type=\"req\">\n> Q\n> </tyr-item>\n",
            id(70)
        );
        std::fs::write(&other, &quoted).unwrap();
        let all = [
            (&other, 70),
            (&path, 80),
            (&path, 1),
            (&path, 81),
            (&other, 82),
        ];
        let all = all.map(|(p, n)| (p.clone(), status(n, "x")));
        let plan = plan_files(&m, all.to_vec());
        let refused: Vec<usize> = plan.refused.iter().map(|(n, _)| *n).collect();
        assert_eq!(refused, [0, 1, 3, 4]);
        assert!(plan.write(&m).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), one_by_one);

        // Changed by another program since: not written over.
        let plan = plan_files(&m, vec![(path.clone(), status(1, "x"))]);
        std::fs::write(&path, &text).unwrap();
        let e = plan.write(&m).unwrap_err();
        assert!(e.message.contains("changed meanwhile"), "{e}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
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
        assert_eq!(done.files, 3);
        for p in &paths {
            let text = std::fs::read_to_string(p).unwrap();
            assert!(text.contains(" status=\"x\">\r\n"), "{text}");
            assert!(!text.replace("\r\n", "").contains('\n'));
        }
    }
}
