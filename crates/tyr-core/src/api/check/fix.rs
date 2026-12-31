//! What `tyr check --fix` writes, step by step, each file on its own.

use std::collections::BTreeMap;

use super::{Fixed, SelectionChange};
use crate::Result;
use crate::api::Workspace;
use crate::api::scope::Scope;

/// What came into the selections of the files in `scope` and left them since their rows were
/// written, by the selection item.
fn selection_changes(ws: &Workspace, scope: &Scope) -> BTreeMap<usize, crate::query::Changes> {
    let world = ws.snapshot().world();
    let project = ws.project();
    (project.items.iter().enumerate())
        .filter(|&(i, it)| scope.contains(&it.file) && crate::refs::in_selection(&world, Some(i)))
        .filter_map(|(i, _)| Some((i, crate::query::Changes::of(&world, i)?)))
        .collect()
}

/// The files with an unresolved merge conflict.
fn in_conflict(p: &crate::scan::Project) -> std::collections::HashSet<String> {
    p.open_conflicts().into_keys().map(String::from).collect()
}

/// The files that `--fix` leaves as they are while it repairs the others.
struct Left {
    /// Those with a merge conflict, which the check still reports.
    conflicts: std::collections::HashSet<String>,
    /// Those that may not be written ([`crate::edit::writable`]), or not without changing
    /// their code, by file, with why.
    refused: BTreeMap<String, String>,
}

impl Left {
    /// What a fix `done` to the file `rel` made; nothing where the file is left.
    fn unless<T: Default>(&mut self, ws: &Workspace, rel: &str, done: Result<T>) -> Result<T> {
        use crate::ErrorKind;
        match done {
            Err(e) if e.kind == ErrorKind::Conflict && self.conflicts.contains(rel) => {
                Ok(T::default())
            }
            Err(e) if e.kind == ErrorKind::NotAllowed => {
                if !self.refuses(ws, rel) {
                    self.refused.insert(rel.to_string(), e.message);
                }
                Ok(T::default())
            }
            done => done,
        }
    }

    /// Whether the file `rel` may not be written, which is then kept to be told.
    fn refuses(&mut self, ws: &Workspace, rel: &str) -> bool {
        let model = &ws.project().model;
        let Err(why) = crate::edit::writable(model, &model.root.join(rel)) else {
            return false;
        };
        self.refused.insert(rel.to_string(), why.to_string());
        true
    }

    /// What the check's notes say of the files that may not be written.
    fn notes(self) -> impl Iterator<Item = String> {
        (self.refused.into_values()).map(|why| format!("not fixed: {why}"))
    }
}

/// The items that the fixes written by an item's id leave: another item has the id, or it
/// is in a blockquote or its file has a merge conflict, where edits are refused.
fn left_alone(ws: &Workspace) -> std::collections::HashSet<usize> {
    let p = ws.project();
    let conflicts = in_conflict(p);
    let quoted: std::collections::HashSet<(&str, usize)> = (p.diagnostics.iter())
        .filter(|d| d.code == crate::diagnostic::Code::ItemInQuote)
        .map(|d| (d.file.as_str(), d.line))
        .collect();
    let copies = ws.graph().copies.iter();
    let ids: std::collections::HashSet<&str> = copies.map(|&i| p.items[i].id.as_str()).collect();
    (p.items.iter().enumerate())
        .filter(|(_, it)| {
            ids.contains(it.id.as_str())
                || quoted.contains(&(it.file.as_str(), it.line))
                || conflicts.contains(&it.file)
        })
        .map(|(i, _)| i)
        .collect()
}

/// The reviewed links between items of this project that are current: (source id, index
/// of the link among its links, target id).
fn current_links(ws: &Workspace) -> Vec<(String, usize, String)> {
    let (project, left) = (ws.project(), left_alone(ws));
    let by_id: std::collections::HashMap<&str, &crate::scan::Item> = (project.items.iter())
        .map(|it| (it.id.as_str(), it))
        .collect();
    let mut out = Vec::new();
    for (i, it) in project.items.iter().enumerate() {
        if left.contains(&i) {
            continue;
        }
        for (k, l) in it.links.iter().enumerate() {
            let Some(target) = by_id.get(l.target.as_str()).filter(|_| l.project.is_none()) else {
                continue;
            };
            let review = crate::review::link_review(&project.model, l, target, &project.model);
            if review == Some(crate::review::LinkReview::Current) {
                out.push((it.id.clone(), k, target.id.clone()));
            }
        }
    }
    out
}

/// Record again the fingerprint of each link of `current` (as [`current_links`] gave them
/// before the fixes) whose target is one of `hosts` and that the fixes made suspect: what
/// changed in the target's text is a key that became a reference to the same item. The
/// link sources may lie outside the paths the check was given. Returns the files written,
/// with how many links in each.
fn keep_reviewed(
    ws: &mut Workspace,
    current: &[(String, usize, String)],
    hosts: &std::collections::HashSet<String>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    let index = |id: &str| project.items.iter().position(|it| it.id == id);
    let world = ws.snapshot().world();
    let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    for (src, k, target) in current.iter().filter(|(_, _, t)| hosts.contains(t)) {
        let (Some(s), Some(t)) = (index(src), index(target)) else {
            continue;
        };
        let Some(l) = project.items[s].links.get(*k) else {
            continue;
        };
        let review =
            crate::review::link_review(&project.model, l, &project.items[t], &project.model);
        if review == Some(crate::review::LinkReview::Suspect) {
            let value = crate::review::fingerprint_in(&world, crate::graph::ItemRef::local(t));
            by_item.entry(s).or_default().push((*k, value));
        }
    }
    if by_item.is_empty() {
        return Ok(Vec::new());
    }
    let files = write_reviewed(ws, by_item, left)?;
    ws.refresh_written()?;
    Ok(files)
}

/// Write the fingerprints `by_item` (item → its links and their values), each file once,
/// but for the files that `left` keeps.
/// Returns the files written, with how many links in each.
fn write_reviewed(
    ws: &Workspace,
    mut by_item: BTreeMap<usize, Vec<(usize, String)>>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    by_item.retain(|&i, _| !left.refuses(ws, &project.items[i].file));
    let mut changes: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for (i, values) in by_item {
        let it = &project.items[i];
        let item = crate::edit::ItemChanges {
            id: it.id.clone(),
            changes: vec![crate::edit::Change::Reviewed(values)],
        };
        (changes.entry(&it.file).or_default()).push((it.path.clone(), item));
    }
    let mut files: Vec<(String, usize)> = Vec::new();
    for (file, changes) in changes {
        let written = crate::edit::change_files(&project.model, changes);
        let done = left.unless(ws, file, written.map(|w| w.done))?;
        let n = done.iter().flatten().sum::<usize>();
        if n > 0 {
            files.push((file.to_string(), n));
        }
    }
    Ok(files)
}

/// Write what `check --fix` writes in the files of `scope`: what it did in each, and the notes
/// about what it left.
pub(super) fn fix(ws: &mut Workspace, scope: &Scope) -> Result<(Vec<Fixed>, Vec<String>)> {
    let mut fixed = Vec::new();
    let mut left = Left {
        conflicts: Default::default(),
        refused: BTreeMap::new(),
    };
    let mut unfit = None;
    ws.require_write("assign ids")?;
    // Each file on its own: one that fails leaves those before it written.
    let _change = crate::edit::change();
    left.conflicts = in_conflict(ws.project());
    let mut files: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
    for i in crate::check::items_without_id(ws.project()) {
        let it = ws.item(i);
        if scope.contains(&it.file) {
            files.insert(it.file.clone(), it.path.clone());
        }
    }
    for (rel, path) in files {
        let ids = left.unless(
            ws,
            &rel,
            crate::edit::assign_ids(&ws.project().model, &path),
        )?;
        if !ids.is_empty() {
            fixed.push(Fixed {
                file: rel,
                ids,
                ..Fixed::default()
            });
        }
    }
    // Values written under a derived field's name: computed, never written.
    // By file: its path, and each item's id (none for the document) and field name.
    type Written = (std::path::PathBuf, Vec<(Option<String>, String)>);
    let mut written: BTreeMap<String, Written> = BTreeMap::new();
    {
        let (project, alone) = (ws.project(), left_alone(ws));
        let model = &project.model;
        for (i, it) in project.items.iter().enumerate() {
            let Some(def) = model.item_type(&it.item_type) else {
                continue;
            };
            for f in &it.raw_fields {
                if scope.contains(&it.file)
                    && !it.id.is_empty()
                    && !alone.contains(&i)
                    && def.field(&f.name).is_some_and(|d| d.derive.is_some())
                {
                    (written.entry(it.file.clone()))
                        .or_insert_with(|| (it.path.clone(), Vec::new()))
                        .1
                        .push((Some(it.id.clone()), f.name.clone()));
                }
            }
        }
        for doc in &project.docs {
            for f in &doc.raw_fields {
                if scope.contains(&doc.key)
                    && (model.documents.field(&f.name)).is_some_and(|d| d.derive.is_some())
                {
                    (written.entry(doc.key.clone()))
                        .or_insert_with(|| (model.root.join(&doc.key), Vec::new()))
                        .1
                        .push((None, f.name.clone()));
                }
            }
        }
    }
    if !written.is_empty() {
        for (rel, (path, list)) in written {
            let model = &ws.project().model;
            let mut n = 0;
            for (id, name) in &list {
                let done = match id {
                    Some(id) => left.unless(
                        ws,
                        &rel,
                        crate::edit::set_field(model, &path, id, name, None, false),
                    )?,
                    None => left.unless(
                        ws,
                        &rel,
                        crate::edit::set_doc_field(model, &path, name, None),
                    )?,
                };
                n += usize::from(done);
            }
            if n > 0 {
                match fixed.iter_mut().find(|f| f.file == rel) {
                    Some(f) => f.derived = n,
                    None => fixed.push(Fixed {
                        file: rel,
                        derived: n,
                        ..Fixed::default()
                    }),
                }
            }
        }
        ws.refresh_written()?;
    }
    let project = ws.project();
    let mut restyle: BTreeMap<String, std::path::PathBuf> = (project.items.iter())
        .filter(|it| {
            scope.contains(&it.file) && crate::check::wrong_tag_style(project, it).is_some()
        })
        .map(|it| (it.file.clone(), it.path.clone()))
        .collect();
    // Files whose `<tyr-doc>` alone is in the other style.
    for d in &project.docs {
        if scope.contains(&d.key) && crate::check::wrong_doc_tag_style(project, d).is_some() {
            restyle.insert(d.key.clone(), project.model.root.join(&d.key));
        }
    }
    for (rel, path) in restyle {
        let r = left.unless(
            ws,
            &rel,
            crate::edit::convert_tags(&ws.project().model, &path),
        )?;
        if r.items == 0 && !r.doc {
            continue;
        }
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => {
                f.restyled = r.items;
                f.restyled_doc = r.doc;
            }
            None => fixed.push(Fixed {
                file: rel,
                restyled: r.items,
                restyled_doc: r.doc,
                ..Fixed::default()
            }),
        }
    }
    if !fixed.is_empty() {
        ws.refresh_written()?;
    }
    // Long opening tags, after restyling, which may have moved them into tag blocks.
    let long: std::collections::BTreeSet<String> = ws
        .project()
        .diagnostics
        .iter()
        .filter(|d| d.code == crate::diagnostic::Code::LongTag && scope.contains(&d.file))
        .map(|d| d.file.clone())
        .collect();
    let mut rewrapped_any = false;
    for rel in long {
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::wrap_long_tags(&ws.project().model, &path),
        )?;
        if n == 0 {
            continue;
        }
        rewrapped_any = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.rewrapped = n,
            None => fixed.push(Fixed {
                file: rel,
                rewrapped: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrapped_any {
        ws.refresh_written()?;
    }
    // Links written by key, and link text: the items are in their final place.
    let stale = crate::linktext::fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !scope.contains(&rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let targets = list.iter().filter(|f| f.target.is_some()).count();
        let texts = list.iter().filter(|f| f.text.is_some()).count();
        if left.unless(
            ws,
            &rel,
            crate::edit::update_links(&ws.project().model, &path, &list),
        )? == 0
        {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => {
                f.targets = targets;
                f.link_texts = texts;
            }
            None => fixed.push(Fixed {
                file: rel,
                targets,
                link_texts: texts,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    // Keys written as plain text become references by key, which the reference fix
    // below completes. The reviewed links that were current stay so: a reviewer saw
    // the same text.
    let mut keep_current = Vec::new();
    let mut hosts = std::collections::HashSet::new();
    if ws.project().model.plain_keys == Some(crate::model::PlainKeys::Fix) {
        keep_current = current_links(ws);
        let index = crate::check::key_index(ws.project());
        let keys: std::collections::HashMap<&str, &str> = (index.iter())
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let files: Vec<String> = (ws.project().documents())
            .filter(|f| scope.contains(f))
            .map(str::to_string)
            .collect();
        let mut wrote = false;
        for rel in files {
            let path = ws.project().model.root.join(&rel);
            let found = left.unless(
                ws,
                &rel,
                crate::edit::fix_plain_keys(&ws.project().model, &path, &keys),
            )?;
            let n = found.len();
            if n == 0 {
                continue;
            }
            hosts.extend(found.into_iter().filter_map(|p| p.host));
            wrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.plain_keys = n,
                None => fixed.push(Fixed {
                    file: rel,
                    plain_keys: n,
                    ..Fixed::default()
                }),
            }
        }
        if wrote {
            ws.refresh_written()?;
        }
    }
    // References last: the items they name are now in their final place.
    let stale = crate::refs::fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !scope.contains(&rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_refs(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.refs = n,
            None => fixed.push(Fixed {
                file: rel,
                refs: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    if !hosts.is_empty() {
        for (rel, n) in keep_reviewed(ws, &keep_current, &hosts, &mut left)? {
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.reviewed = n,
                None => fixed.push(Fixed {
                    file: rel,
                    reviewed: n,
                    ..Fixed::default()
                }),
            }
        }
    }
    // What the rows of the selections say until now, which is what somebody reviewed.
    let reviewed = selection_changes(ws, scope);
    // Queries after the references: the titles they show are final.
    let stale = crate::refs::query_fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !scope.contains(&rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_queries(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.queries = n,
            None => fixed.push(Fixed {
                file: rel,
                queries: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    let stale = crate::refs::table_fixes(&ws.snapshot().world());
    let mut rewrote = false;
    for (rel, list) in stale {
        if !scope.contains(&rel) {
            continue;
        }
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(
            ws,
            &rel,
            crate::edit::update_tables(&ws.project().model, &path, &list),
        )?;
        if n == 0 {
            continue;
        }
        rewrote = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.tables = n,
            None => fixed.push(Fixed {
                file: rel,
                tables: n,
                ..Fixed::default()
            }),
        }
    }
    if rewrote {
        ws.refresh_written()?;
    }
    // Of the selections, what is written now that was not: a text that waits stays.
    if !reviewed.is_empty() {
        let mut left = selection_changes(ws, scope);
        for (i, before) in reviewed {
            let changes = before.without(&left.remove(&i).unwrap_or_default());
            let it = ws.item(i);
            let Some(f) = fixed.iter_mut().find(|f| f.file == it.file) else {
                continue;
            };
            if changes.is_empty() {
                continue;
            }
            let (came, went, more) = changes.named();
            f.selections.push(SelectionChange {
                item: crate::graph::key_or_short(ws.project(), it),
                came: came.to_vec(),
                went: went.to_vec(),
                more,
                rows_came: changes.rows_came,
                rows_went: changes.rows_went,
            });
        }
    }
    // Fingerprints of an older form that still match: the same review, written in the
    // current form, once the targets' text is final.
    let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    {
        let world = ws.snapshot().world();
        let keep = |it: &crate::scan::Item| scope.contains(&it.file);
        let alone = left_alone(ws);
        let upgrades = crate::review::upgrades(&world, &keep);
        for (i, k, value) in upgrades.into_iter().filter(|u| !alone.contains(&u.0)) {
            by_item.entry(i).or_default().push((k, value));
        }
    }
    if !by_item.is_empty() {
        for (rel, n) in write_reviewed(ws, by_item, &mut left)? {
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.upgraded += n,
                None => fixed.push(Fixed {
                    file: rel,
                    upgraded: n,
                    ..Fixed::default()
                }),
            }
        }
        ws.refresh_written()?;
    }
    // Self-closing tags in documentation comments, last: every other fix writes its
    // own tags paired already.
    let unpaired: std::collections::BTreeSet<String> = ws
        .project()
        .diagnostics
        .iter()
        .filter(|d| d.code == crate::diagnostic::Code::SelfClosingTag && scope.contains(&d.file))
        .map(|d| d.file.clone())
        .collect();
    let mut paired_any = false;
    for rel in unpaired {
        let path = ws.project().model.root.join(&rel);
        let n = left.unless(ws, &rel, crate::edit::pair_tags(&ws.project().model, &path))?;
        if n == 0 {
            continue;
        }
        paired_any = true;
        match fixed.iter_mut().find(|f| f.file == rel) {
            Some(f) => f.paired = n,
            None => fixed.push(Fixed {
                file: rel,
                paired: n,
                ..Fixed::default()
            }),
        }
    }
    if paired_any {
        ws.refresh_written()?;
    }
    // The list of known gaps at the very end: what the fixes before it wrote closed gaps.
    let file = crate::known_gaps::FILE;
    if scope.contains(file)
        && let Some((closed, now)) = crate::known_gaps::without_closed(&ws.snapshot().world())
    {
        let model = ws.project().model.clone();
        match (now, model.known_gaps.text.as_deref()) {
            (Some(now), Some(was)) => {
                let was = crate::edit::Was::Text(was.as_bytes());
                let write = crate::edit::write_known_gaps(&model, was, now.as_bytes());
                if left.unless(ws, file, write.map(|()| true))? {
                    fixed.push(Fixed {
                        file: file.to_string(),
                        known_gaps: closed.len(),
                        closed,
                        ..Fixed::default()
                    });
                    ws.refresh_written()?;
                }
            }
            _ => unfit = Some(closed.len()),
        }
    }
    let mut notes: Vec<String> = left.notes().collect();
    notes.extend(unfit.map(|n| {
        format!(
            "{}: {n} closed gap{} not taken out: the file is not written with each item on a line \
             of its own (`- ID`); take them out by hand",
            crate::known_gaps::FILE,
            if n == 1 { "" } else { "s" }
        )
    }));
    Ok((fixed, notes))
}
